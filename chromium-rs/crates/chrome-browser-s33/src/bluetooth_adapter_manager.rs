// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/nearby/bluetooth_adapter_manager.{h,cc}`.
//!
//! The C++ class owns a `bluetooth::Adapter` (the Mojo service for the device
//! adapter) and a Mojo receiver that binds it. Both are taken as traits here:
//! [`NearbyAdapterService`] is the `bluetooth::Adapter`, and [`AdapterBinder`]
//! creates it and binds it to a pending receiver, returning the receiver.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use device_bluetooth_1::platform::BluetoothRole;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// The histogram that [`log_bluetooth_adapter_advertising_support`] records.
pub const ADVERTISING_SUPPORT_HISTOGRAM: &str = "Nearby.BluetoothAdapter.AdvertisingSupport";

/// `device::BluetoothAdapter`, as the manager uses it.
pub trait DeviceBluetoothAdapter {
    fn is_extended_advertisements_available(&self) -> bool;
    fn get_supported_roles(&self) -> Vec<BluetoothRole>;
    /// `SetDiscoverable`. The callbacks are the ones the C++ passes.
    fn set_discoverable(
        &self,
        discoverable: bool,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
    );
    fn set_standard_chrome_os_adapter_name(&self);
}

/// `bluetooth::Adapter`: the Mojo service that wraps the device adapter.
pub trait NearbyAdapterService {
    /// `AllowConnectionsForUuid`.
    fn allow_connections_for_uuid(&self, uuid: &BluetoothUuid);
}

/// The Mojo receiver of `bluetooth::mojom::Adapter` that the manager holds.
pub trait AdapterReceiver {
    /// `mojo::Receiver::reset()`: closes the pipe.
    fn reset(&mut self);
}

/// Creates the `bluetooth::Adapter` service and binds it to a pending receiver.
pub trait AdapterBinder<P> {
    /// `std::make_unique<bluetooth::Adapter>(adapter)`.
    fn create_service(
        &self,
        adapter: Rc<dyn DeviceBluetoothAdapter>,
    ) -> Box<dyn NearbyAdapterService>;
    /// `std::make_unique<mojo::Receiver<...>>(service, pending_receiver)`.
    fn bind(&self, service: &dyn NearbyAdapterService, pending: P) -> Box<dyn AdapterReceiver>;
}

/// Records which advertising modes the adapter supports.
pub fn log_bluetooth_adapter_advertising_support(
    histograms: &Histograms,
    bluetooth_adapter: &dyn DeviceBluetoothAdapter,
) {
    let is_extended_advertisement_supported =
        bluetooth_adapter.is_extended_advertisements_available();
    let is_scatternet_dual_role_supported = bluetooth_adapter
        .get_supported_roles()
        .contains(&BluetoothRole::CentralPeripheral);

    // The values of NearbyBluetoothAdapterAdvertisingSupport.
    let sample = match (
        is_extended_advertisement_supported,
        is_scatternet_dual_role_supported,
    ) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (false, false) => 3,
    };
    histograms.record(ADVERTISING_SUPPORT_HISTOGRAM, sample);
}

/// Owns the Nearby Bluetooth adapter service and its Mojo receiver.
#[derive(Default)]
pub struct BluetoothAdapterManager {
    device_bluetooth_adapter: Option<Rc<dyn DeviceBluetoothAdapter>>,
    bluetooth_adapter: Option<Box<dyn NearbyAdapterService>>,
    bluetooth_receiver: Option<Box<dyn AdapterReceiver>>,
}

impl BluetoothAdapterManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// `GetWeakPtr()`: a weak handle to the manager, which is kept in an `Rc`.
    pub fn get_weak_ptr(this: &Rc<RefCell<Self>>) -> Weak<RefCell<Self>> {
        Rc::downgrade(this)
    }

    /// `Initialize`. Logs the advertising support, keeps the device adapter,
    /// allows the Nearby client UUIDs and binds the service.
    pub fn initialize<P>(
        &mut self,
        histograms: &Histograms,
        binder: &dyn AdapterBinder<P>,
        pending_receiver: P,
        bluetooth_adapter: Rc<dyn DeviceBluetoothAdapter>,
        client_uuids: &[BluetoothUuid],
    ) {
        log_bluetooth_adapter_advertising_support(histograms, bluetooth_adapter.as_ref());

        // The device adapter stays alive through `bluetooth_adapter`, which
        // holds the same object until this manager is shut down.
        self.device_bluetooth_adapter = Some(Rc::clone(&bluetooth_adapter));
        let service = binder.create_service(bluetooth_adapter);
        // Nearby Connections clients will be initiating and listening for
        // connections from the untrusted Nearby utility process. Their UUIDs are
        // allowed here in the browser process.
        for uuid in client_uuids {
            service.allow_connections_for_uuid(uuid);
        }
        self.bluetooth_receiver = Some(binder.bind(service.as_ref(), pending_receiver));
        self.bluetooth_adapter = Some(service);
    }

    /// `Shutdown`. Closes the pipe, leaves high-visibility mode and drops the
    /// adapter. Does nothing if `initialize` has not run.
    pub fn shutdown(&mut self) {
        if self.bluetooth_adapter.is_none() {
            return;
        }
        // Closing the pipe interrupts and unblocks the pending calls of the
        // other side.
        if let Some(receiver) = self.bluetooth_receiver.as_mut() {
            receiver.reset();
        }
        // Leaves high-visibility mode. This is always safe, because Nearby is the
        // only consumer of the APIs that change the device name and the
        // discoverable status.
        if let Some(device) = self.device_bluetooth_adapter.as_ref() {
            device.set_discoverable(false, Box::new(|| {}), Box::new(|| {}));
            device.set_standard_chrome_os_adapter_name();
        }
        self.device_bluetooth_adapter = None;
        self.bluetooth_adapter = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Stands in for `device::MockBluetoothAdapter` (a NiceMock): the answers
    /// are set per test, and the calls that the manager makes are recorded.
    struct FakeAdapter {
        extended: bool,
        roles: Vec<BluetoothRole>,
        discoverable_calls: RefCell<Vec<bool>>,
        standard_name_calls: Cell<u32>,
    }

    impl FakeAdapter {
        fn new(extended: bool, roles: Vec<BluetoothRole>) -> Self {
            Self {
                extended,
                roles,
                discoverable_calls: RefCell::new(Vec::new()),
                standard_name_calls: Cell::new(0),
            }
        }
    }

    impl DeviceBluetoothAdapter for FakeAdapter {
        fn is_extended_advertisements_available(&self) -> bool {
            self.extended
        }
        fn get_supported_roles(&self) -> Vec<BluetoothRole> {
            self.roles.clone()
        }
        fn set_discoverable(
            &self,
            discoverable: bool,
            _callback: Box<dyn FnOnce()>,
            _error_callback: Box<dyn FnOnce()>,
        ) {
            self.discoverable_calls.borrow_mut().push(discoverable);
        }
        fn set_standard_chrome_os_adapter_name(&self) {
            self.standard_name_calls
                .set(self.standard_name_calls.get() + 1);
        }
    }

    /// Stands in for `bluetooth::Adapter`: it records the UUIDs it allows.
    struct FakeService {
        allowed: Rc<RefCell<Vec<BluetoothUuid>>>,
    }

    impl NearbyAdapterService for FakeService {
        fn allow_connections_for_uuid(&self, uuid: &BluetoothUuid) {
            self.allowed.borrow_mut().push(uuid.clone());
        }
    }

    struct FakeReceiver {
        resets: Rc<Cell<u32>>,
    }

    impl AdapterReceiver for FakeReceiver {
        fn reset(&mut self) {
            self.resets.set(self.resets.get() + 1);
        }
    }

    struct FakeBinder {
        allowed: Rc<RefCell<Vec<BluetoothUuid>>>,
        resets: Rc<Cell<u32>>,
    }

    impl AdapterBinder<()> for FakeBinder {
        fn create_service(
            &self,
            _adapter: Rc<dyn DeviceBluetoothAdapter>,
        ) -> Box<dyn NearbyAdapterService> {
            Box::new(FakeService {
                allowed: Rc::clone(&self.allowed),
            })
        }
        fn bind(
            &self,
            _service: &dyn NearbyAdapterService,
            _pending: (),
        ) -> Box<dyn AdapterReceiver> {
            Box::new(FakeReceiver {
                resets: Rc::clone(&self.resets),
            })
        }
    }

    fn binder() -> FakeBinder {
        FakeBinder {
            allowed: Rc::new(RefCell::new(Vec::new())),
            resets: Rc::new(Cell::new(0)),
        }
    }

    fn initialize(
        manager: &mut BluetoothAdapterManager,
        histograms: &Histograms,
        binder: &FakeBinder,
        adapter: &Rc<FakeAdapter>,
    ) {
        let device: Rc<dyn DeviceBluetoothAdapter> = adapter.clone();
        manager.initialize(histograms, binder, (), device, &[]);
    }

    const SUPPORT: &str = ADVERTISING_SUPPORT_HISTOGRAM;

    #[test]
    fn shutdown() {
        let histograms = Histograms::default();
        let binder = binder();
        let adapter = Rc::new(FakeAdapter::new(false, Vec::new()));
        let mut manager = BluetoothAdapterManager::new();
        initialize(&mut manager, &histograms, &binder, &adapter);
        manager.shutdown();
        assert_eq!(1, adapter.standard_name_calls.get());
        assert_eq!(vec![false], *adapter.discoverable_calls.borrow());
        assert_eq!(1, binder.resets.get());
    }

    #[test]
    fn shutdown_never_initialized() {
        let mut manager = BluetoothAdapterManager::new();
        manager.shutdown();
        // Nothing is called and nothing crashes.
    }

    #[test]
    fn shutdown_after_shutdown_does_nothing() {
        let histograms = Histograms::default();
        let binder = binder();
        let adapter = Rc::new(FakeAdapter::new(false, Vec::new()));
        let mut manager = BluetoothAdapterManager::new();
        initialize(&mut manager, &histograms, &binder, &adapter);
        manager.shutdown();
        manager.shutdown();
        assert_eq!(1, adapter.standard_name_calls.get());
        assert_eq!(1, binder.resets.get());
    }

    #[test]
    fn initialize_allows_client_uuids() {
        let histograms = Histograms::default();
        let binder = binder();
        let adapter = Rc::new(FakeAdapter::new(false, Vec::new()));
        let uuid = BluetoothUuid::default();
        let device: Rc<dyn DeviceBluetoothAdapter> = adapter.clone();
        let mut manager = BluetoothAdapterManager::new();
        manager.initialize(
            &histograms,
            &binder,
            (),
            device,
            std::slice::from_ref(&uuid),
        );
        assert_eq!(vec![uuid], *binder.allowed.borrow());
    }

    #[test]
    fn adapter_advertising_support_is_logged_extended_and_scatternet() {
        let histograms = Histograms::default();
        let binder = binder();
        let adapter = Rc::new(FakeAdapter::new(
            true,
            vec![BluetoothRole::CentralPeripheral],
        ));
        let mut manager = BluetoothAdapterManager::new();
        initialize(&mut manager, &histograms, &binder, &adapter);
        manager.shutdown();
        assert_eq!(1, histograms.count(SUPPORT, 0));
    }

    #[test]
    fn adapter_advertising_support_is_logged_extended_only() {
        let histograms = Histograms::default();
        let binder = binder();
        let adapter = Rc::new(FakeAdapter::new(true, vec![BluetoothRole::Peripheral]));
        let mut manager = BluetoothAdapterManager::new();
        initialize(&mut manager, &histograms, &binder, &adapter);
        manager.shutdown();
        assert_eq!(1, histograms.count(SUPPORT, 1));
    }

    #[test]
    fn adapter_advertising_support_is_logged_scatternet_only() {
        let histograms = Histograms::default();
        let binder = binder();
        let adapter = Rc::new(FakeAdapter::new(
            false,
            vec![BluetoothRole::CentralPeripheral],
        ));
        let mut manager = BluetoothAdapterManager::new();
        initialize(&mut manager, &histograms, &binder, &adapter);
        manager.shutdown();
        assert_eq!(1, histograms.count(SUPPORT, 2));
    }

    #[test]
    fn adapter_advertising_support_is_logged_legacy_only() {
        let histograms = Histograms::default();
        let binder = binder();
        let adapter = Rc::new(FakeAdapter::new(false, vec![BluetoothRole::Peripheral]));
        let mut manager = BluetoothAdapterManager::new();
        initialize(&mut manager, &histograms, &binder, &adapter);
        manager.shutdown();
        assert_eq!(1, histograms.count(SUPPORT, 3));
    }
}
