// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/bluetooth_devices_observer.{h,cc}`: observes the Bluetooth adapter and
//! its devices, and calls back when the adapter or a device changes.
//!
//! The adapter is `device::BluetoothAdapter`, which is not used here directly.
//! The calls that this class makes on it are [`BluetoothAdapterHandle`], and
//! the adapter factory is [`BluetoothAdapterFactory`]. The devices are
//! [`BluetoothDeviceInfo`].
//!
//! The adapter holds the observer through a small target that holds a `Weak`
//! reference, so that the adapter does not keep this class alive.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_events_s1::input_device::InputDevice;

/// The calls of `device::BluetoothDevice` that this class makes.
pub trait BluetoothDeviceInfo {
    fn is_connected(&self) -> bool;
    /// `GetVendorID()`.
    fn vendor_id(&self) -> u16;
    /// `GetProductID()`.
    fn product_id(&self) -> u16;
}

/// The observer methods of `device::BluetoothAdapter::Observer` that this class
/// overrides.
pub trait BluetoothAdapterObserver {
    fn adapter_present_changed(&self, present: bool);
    fn adapter_powered_changed(&self, powered: bool);
    fn device_added(&self, device: &dyn BluetoothDeviceInfo);
    fn device_changed(&self, device: &dyn BluetoothDeviceInfo);
}

/// The calls of `device::BluetoothAdapter` that this class makes.
pub trait BluetoothAdapterHandle {
    /// `IsPresent()`.
    fn is_present(&self) -> bool;
    /// `IsPowered()`.
    fn is_powered(&self) -> bool;
    /// `IsInitialized()`.
    fn is_initialized(&self) -> bool;
    /// `GetDevices()`.
    fn get_devices(&self) -> Vec<Rc<dyn BluetoothDeviceInfo>>;
    /// `AddObserver(observer)`. The adapter keeps the observer until it is
    /// removed, so the observer must be a target that holds a `Weak` reference.
    fn add_observer(&self, observer: Rc<dyn BluetoothAdapterObserver>);
    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothAdapterObserver>);
}

/// `BluetoothAdapterFactory`: gets the adapter, once it is ready.
pub trait BluetoothAdapterFactory {
    /// `IsBluetoothSupported()`.
    fn is_bluetooth_supported(&self) -> bool;
    /// `GetAdapter(callback)`: calls `callback` with the adapter when it is
    /// ready. The callback is called later, not from inside this call, if the
    /// adapter is not ready yet.
    fn get_adapter(&self, callback: Box<dyn FnOnce(Rc<dyn BluetoothAdapterHandle>)>);
}

/// `AdapterOrDeviceChangedCallback`: gets the device, or `None` when only the
/// adapter status changes.
pub type AdapterOrDeviceChangedCallback = Box<dyn Fn(Option<&dyn BluetoothDeviceInfo>)>;

/// The state of the observer, reached by the adapter through a `Weak`
/// reference.
struct Inner {
    /// Reference to the underlying Bluetooth Adapter. Used to listen for
    /// bluetooth device change event.
    bluetooth_adapter: RefCell<Option<Rc<dyn BluetoothAdapterHandle>>>,
    /// Called when the bluetooth adapter's status or a bluetooth device's
    /// status changes.
    adapter_or_device_changed_callback: AdapterOrDeviceChangedCallback,
    /// The target that the adapter holds, kept to remove it on destruction.
    observer_target: RefCell<Option<Rc<dyn BluetoothAdapterObserver>>>,
}

impl Inner {
    /// `InitializeOnAdapterReady`.
    fn initialize_on_adapter_ready(self: &Rc<Self>, adapter: Rc<dyn BluetoothAdapterHandle>) {
        *self.bluetooth_adapter.borrow_mut() = Some(adapter.clone());
        let target: Rc<dyn BluetoothAdapterObserver> = Rc::new(ObserverTarget {
            inner: Rc::downgrade(self),
        });
        *self.observer_target.borrow_mut() = Some(target.clone());
        adapter.add_observer(target);
    }
}

/// The observer that the adapter holds. It passes the calls on while the
/// observer is alive.
struct ObserverTarget {
    inner: Weak<Inner>,
}

impl BluetoothAdapterObserver for ObserverTarget {
    fn adapter_present_changed(&self, _present: bool) {
        if let Some(inner) = self.inner.upgrade() {
            (inner.adapter_or_device_changed_callback)(None);
        }
    }

    fn adapter_powered_changed(&self, _powered: bool) {
        if let Some(inner) = self.inner.upgrade() {
            (inner.adapter_or_device_changed_callback)(None);
        }
    }

    fn device_added(&self, device: &dyn BluetoothDeviceInfo) {
        if let Some(inner) = self.inner.upgrade() {
            (inner.adapter_or_device_changed_callback)(Some(device));
        }
    }

    fn device_changed(&self, device: &dyn BluetoothDeviceInfo) {
        if let Some(inner) = self.inner.upgrade() {
            (inner.adapter_or_device_changed_callback)(Some(device));
        }
    }
}

/// `BluetoothDevicesObserver`.
pub struct BluetoothDevicesObserver {
    inner: Rc<Inner>,
}

impl BluetoothDevicesObserver {
    /// Starts observing. If Bluetooth is not supported, the callback is called
    /// at once with no device.
    pub fn new(
        factory: &dyn BluetoothAdapterFactory,
        device_changed_callback: AdapterOrDeviceChangedCallback,
    ) -> Self {
        let inner = Rc::new(Inner {
            bluetooth_adapter: RefCell::new(None),
            adapter_or_device_changed_callback: device_changed_callback,
            observer_target: RefCell::new(None),
        });
        if factory.is_bluetooth_supported() {
            let weak = Rc::downgrade(&inner);
            factory.get_adapter(Box::new(move |adapter| {
                if let Some(inner) = weak.upgrade() {
                    inner.initialize_on_adapter_ready(adapter);
                }
            }));
        } else {
            (inner.adapter_or_device_changed_callback)(None);
        }
        Self { inner }
    }

    /// `IsConnectedBluetoothDevice`.
    pub fn is_connected_bluetooth_device(&self, input_device: &InputDevice) -> bool {
        self.get_connected_bluetooth_device(input_device).is_some()
    }

    /// `GetConnectedBluetoothDevice`: the connected device with the same vendor
    /// and product ids as `input_device`, if the adapter is ready and powered.
    ///
    /// Several identical devices can match, so the first match is returned.
    pub fn get_connected_bluetooth_device(
        &self,
        input_device: &InputDevice,
    ) -> Option<Rc<dyn BluetoothDeviceInfo>> {
        // The adapter is taken out of the cell before it is used, so that no
        // borrow is held while it is called.
        let adapter = self.inner.bluetooth_adapter.borrow().clone()?;
        if !adapter.is_present() || !adapter.is_initialized() || !adapter.is_powered() {
            return None;
        }
        // There is no map from an InputDevice to a BluetoothDevice, so the
        // vendor id and the product id are compared to guess a match.
        adapter.get_devices().into_iter().find(|device| {
            device.is_connected()
                && device.vendor_id() == input_device.vendor_id
                && device.product_id() == input_device.product_id
        })
    }
}

impl Drop for BluetoothDevicesObserver {
    /// `~BluetoothDevicesObserver`: removes the observer from the adapter.
    fn drop(&mut self) {
        let adapter = self.inner.bluetooth_adapter.borrow_mut().take();
        let target = self.inner.observer_target.borrow_mut().take();
        if let (Some(adapter), Some(target)) = (adapter, target) {
            adapter.remove_observer(&target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Clone, Copy)]
    struct FakeDevice {
        connected: bool,
        vendor_id: u16,
        product_id: u16,
    }

    impl BluetoothDeviceInfo for FakeDevice {
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn vendor_id(&self) -> u16 {
            self.vendor_id
        }
        fn product_id(&self) -> u16 {
            self.product_id
        }
    }

    /// An adapter that the test drives. Its observers are kept as the adapter
    /// keeps them.
    #[derive(Default)]
    struct FakeAdapter {
        present: Cell<bool>,
        powered: Cell<bool>,
        initialized: Cell<bool>,
        devices: RefCell<Vec<FakeDevice>>,
        observers: RefCell<Vec<Rc<dyn BluetoothAdapterObserver>>>,
    }

    impl BluetoothAdapterHandle for FakeAdapter {
        fn is_present(&self) -> bool {
            self.present.get()
        }
        fn is_powered(&self) -> bool {
            self.powered.get()
        }
        fn is_initialized(&self) -> bool {
            self.initialized.get()
        }
        fn get_devices(&self) -> Vec<Rc<dyn BluetoothDeviceInfo>> {
            self.devices
                .borrow()
                .iter()
                .map(|device| Rc::new(*device) as Rc<dyn BluetoothDeviceInfo>)
                .collect()
        }
        fn add_observer(&self, observer: Rc<dyn BluetoothAdapterObserver>) {
            self.observers.borrow_mut().push(observer);
        }
        fn remove_observer(&self, observer: &Rc<dyn BluetoothAdapterObserver>) {
            self.observers
                .borrow_mut()
                .retain(|kept| !Rc::ptr_eq(kept, observer));
        }
    }

    impl FakeAdapter {
        fn notify(&self, call: impl Fn(&dyn BluetoothAdapterObserver)) {
            let observers: Vec<Rc<dyn BluetoothAdapterObserver>> = self.observers.borrow().clone();
            for observer in observers {
                call(observer.as_ref());
            }
        }
    }

    struct FakeFactory {
        supported: bool,
        adapter: Rc<FakeAdapter>,
    }

    impl BluetoothAdapterFactory for FakeFactory {
        fn is_bluetooth_supported(&self) -> bool {
            self.supported
        }
        fn get_adapter(&self, callback: Box<dyn FnOnce(Rc<dyn BluetoothAdapterHandle>)>) {
            callback(self.adapter.clone());
        }
    }

    /// Records the callback calls: `None` for an adapter change, otherwise the
    /// device's vendor id.
    type Calls = Rc<RefCell<Vec<Option<u16>>>>;

    fn recording_callback(calls: &Calls) -> AdapterOrDeviceChangedCallback {
        let calls = calls.clone();
        Box::new(move |device| {
            calls
                .borrow_mut()
                .push(device.map(BluetoothDeviceInfo::vendor_id));
        })
    }

    fn input_device(vendor_id: u16, product_id: u16) -> InputDevice {
        InputDevice {
            vendor_id,
            product_id,
            ..InputDevice::default()
        }
    }

    #[test]
    fn unsupported_bluetooth_calls_back_with_no_device() {
        let calls = Calls::default();
        let adapter = Rc::new(FakeAdapter::default());
        let factory = FakeFactory {
            supported: false,
            adapter: adapter.clone(),
        };
        let _observer = BluetoothDevicesObserver::new(&factory, recording_callback(&calls));
        assert_eq!(vec![None], *calls.borrow());
        assert!(adapter.observers.borrow().is_empty());
    }

    #[test]
    fn adapter_and_device_changes_are_reported() {
        let calls = Calls::default();
        let adapter = Rc::new(FakeAdapter::default());
        let factory = FakeFactory {
            supported: true,
            adapter: adapter.clone(),
        };
        let _observer = BluetoothDevicesObserver::new(&factory, recording_callback(&calls));
        assert_eq!(1, adapter.observers.borrow().len());
        assert!(calls.borrow().is_empty());

        adapter.notify(|observer| observer.adapter_present_changed(true));
        adapter.notify(|observer| observer.adapter_powered_changed(true));
        let device = FakeDevice {
            connected: true,
            vendor_id: 0x1234,
            product_id: 0x5678,
        };
        adapter.notify(|observer| observer.device_added(&device));
        adapter.notify(|observer| observer.device_changed(&device));
        assert_eq!(
            vec![None, None, Some(0x1234), Some(0x1234)],
            *calls.borrow()
        );
    }

    #[test]
    fn connected_device_needs_a_ready_adapter_and_matching_ids() {
        let calls = Calls::default();
        let adapter = Rc::new(FakeAdapter::default());
        adapter.devices.borrow_mut().push(FakeDevice {
            connected: true,
            vendor_id: 0x046d,
            product_id: 0xc52b,
        });
        let factory = FakeFactory {
            supported: true,
            adapter: adapter.clone(),
        };
        let observer = BluetoothDevicesObserver::new(&factory, recording_callback(&calls));
        let keyboard = input_device(0x046d, 0xc52b);

        // Not present, not initialized, not powered: no device.
        assert!(!observer.is_connected_bluetooth_device(&keyboard));

        adapter.present.set(true);
        adapter.initialized.set(true);
        adapter.powered.set(true);
        assert!(observer.is_connected_bluetooth_device(&keyboard));
        assert!(!observer.is_connected_bluetooth_device(&input_device(1, 2)));

        // A device that is not connected does not match.
        adapter.devices.borrow_mut()[0].connected = false;
        assert!(observer.get_connected_bluetooth_device(&keyboard).is_none());
    }

    #[test]
    fn dropping_the_observer_removes_it_from_the_adapter() {
        let calls = Calls::default();
        let adapter = Rc::new(FakeAdapter::default());
        let factory = FakeFactory {
            supported: true,
            adapter: adapter.clone(),
        };
        let observer = BluetoothDevicesObserver::new(&factory, recording_callback(&calls));
        assert_eq!(1, adapter.observers.borrow().len());
        drop(observer);
        assert!(adapter.observers.borrow().is_empty());
        // The adapter can still call the observers it has.
        adapter.notify(|observer| observer.adapter_present_changed(true));
        assert!(calls.borrow().is_empty());
    }
}
