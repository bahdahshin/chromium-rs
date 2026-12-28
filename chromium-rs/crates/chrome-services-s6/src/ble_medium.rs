// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/ble_medium.{h,cc}`.
//!
//! The C++ class calls the synchronous methods of `bluetooth::mojom::Adapter`
//! and receives `AdapterObserver` events from the browser. Those calls are
//! the traits [`AdapterSync`], [`AdvertisementSync`] and
//! [`DiscoverySessionSync`], which the caller supplies.
//!
//! The Rust `BleMedium` is a handle to shared state. The observer and the
//! disconnect handlers keep only a `Weak` reference to that state, so there is
//! no reference cycle. The state is not borrowed while the adapter or a Nearby
//! callback runs, so either may call back into the medium.

use std::cell::RefCell;
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_mojom::device::bluetooth::public::mojom::adapter::AdapterObserver;
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use crate::ble_peripheral::{ApiBlePeripheral, BlePeripheral, ByteArray};

/// `kScanClientName`: the client name for logging in BLE scanning.
const SCAN_CLIENT_NAME: &str = "Nearby Connections";

/// `LogStartAdvertisingResult`.
fn log_start_advertising_result(histograms: &Histograms, success: bool) {
    histograms.record(
        "Nearby.Connections.Bluetooth.LEMedium.StartAdvertising.Result",
        i64::from(success),
    );
}

/// `LogStopAdvertisingResult`.
fn log_stop_advertising_result(histograms: &Histograms, success: bool) {
    histograms.record(
        "Nearby.Connections.Bluetooth.LEMedium.StopAdvertising.Result",
        i64::from(success),
    );
}

/// `LogStartScanningResult`.
fn log_start_scanning_result(histograms: &Histograms, success: bool) {
    histograms.record(
        "Nearby.Connections.Bluetooth.LEMedium.StartScanning.Result",
        i64::from(success),
    );
}

/// `LogStopScanningResult`.
fn log_stop_scanning_result(histograms: &Histograms, success: bool) {
    histograms.record(
        "Nearby.Connections.Bluetooth.LEMedium.StopScanning.Result",
        i64::from(success),
    );
}

/// `api::BleSocket`. Its header is not in the source tree. [`BleMedium::connect`]
/// never returns one, so this trait has no methods here.
pub trait ApiBleSocket {}

/// `api::CancellationFlag`. Its header is not in the source tree. The connect
/// call does not read it.
pub trait CancellationFlag {}

/// The synchronous calls of `bluetooth::mojom::Adapter` that this file makes.
pub trait AdapterSync {
    /// `is_bound()` of the adapter's `SharedRemote`.
    fn is_bound(&self) -> bool;

    /// `RegisterAdvertisement(service_uuid, service_data, use_scan_response,
    /// connectable, &pending)`. Returns `None` if the call failed or the
    /// returned remote is not valid.
    fn register_advertisement(
        &self,
        service_uuid: &BluetoothUuid,
        service_data: Vec<u8>,
        use_scan_response: bool,
        connectable: bool,
    ) -> Option<Box<dyn AdvertisementSync>>;

    /// `AddObserver(observer)`. The adapter keeps a `Weak` reference, so the
    /// observer receives events only while the caller holds it. Returns the
    /// result of the call.
    fn add_observer(&self, observer: &Rc<dyn AdapterObserver>) -> bool;

    /// `StartDiscoverySession(client_name, &pending)`. Returns `None` if the
    /// call failed or the returned remote is not valid.
    fn start_discovery_session(&self, client_name: &str) -> Option<Box<dyn DiscoverySessionSync>>;
}

/// A `bluetooth::mojom::Advertisement` remote. Dropping it closes the pipe.
pub trait AdvertisementSync {
    /// `Unregister()`. Returns the result of the call.
    fn unregister(&self) -> bool;

    /// `set_disconnect_handler`. The adapter calls `handler` when its side of
    /// the pipe closes. Dropping the remote does not call it.
    fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>);
}

/// A `bluetooth::mojom::DiscoverySession` remote. Dropping it closes the pipe.
pub trait DiscoverySessionSync {
    /// `Stop(&success)`. `Some(success)` if the message was delivered, `None`
    /// if it was not.
    fn stop(&self) -> Option<bool>;

    /// `set_disconnect_handler`. The adapter calls `handler` when its side of
    /// the pipe closes.
    fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>);
}

/// `peripheral_discovered_cb(peripheral, service_id, fast_advertisement)`.
pub type PeripheralDiscoveredCb = Rc<dyn Fn(&dyn ApiBlePeripheral, &str, bool)>;

/// `peripheral_lost_cb(peripheral, service_id)`.
pub type PeripheralLostCb = Rc<dyn Fn(&dyn ApiBlePeripheral, &str)>;

/// `api::BleMedium::DiscoveredPeripheralCallback`.
#[derive(Clone)]
pub struct DiscoveredPeripheralCallback {
    /// `peripheral_discovered_cb`.
    pub peripheral_discovered_cb: PeripheralDiscoveredCb,
    /// `peripheral_lost_cb`.
    pub peripheral_lost_cb: PeripheralLostCb,
}

/// The state of a [`BleMedium`]. Its `Drop` is the C++ destructor.
struct Inner {
    adapter: Rc<dyn AdapterSync>,
    histograms: Histograms,

    /// Service ID (e.g. "NearbySharing") to its fast advertisement UUID.
    registered_service_id_to_fast_advertisement_service_uuid_map: BTreeMap<String, BluetoothUuid>,
    /// Keyed by service UUID of the advertisement.
    registered_advertisements_map: BTreeMap<BluetoothUuid, Box<dyn AdvertisementSync>>,
    /// Service ID to fast advertisement UUID used to filter scan results. The
    /// mapping is one-to-one. Insertions and deletions mirror those of
    /// `discovered_peripheral_callbacks_map`.
    discovery_service_id_to_fast_advertisement_service_uuid_map: BTreeMap<String, BluetoothUuid>,
    /// Keyed by requested service UUID. Discovery is active as long as this
    /// map is non-empty.
    discovered_peripheral_callbacks_map: BTreeMap<BluetoothUuid, DiscoveredPeripheralCallback>,
    /// Only set while discovery is active.
    discovery_session: Option<Box<dyn DiscoverySessionSync>>,
    /// Only set while discovery is active.
    adapter_observer: Option<Rc<dyn AdapterObserver>>,
    /// Keyed by address of the advertising remote device.
    discovered_ble_peripherals_map: BTreeMap<String, BlePeripheral>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Note: the C++ call is blocking.
        for advertisement in self.registered_advertisements_map.values() {
            advertisement.unregister();
        }
    }
}

impl Inner {
    /// `IsScanning()`.
    fn is_scanning(&self) -> bool {
        debug_assert_eq!(
            self.discovered_peripheral_callbacks_map.is_empty(),
            self.discovery_service_id_to_fast_advertisement_service_uuid_map
                .is_empty()
        );
        self.adapter_observer.is_some()
            && self.discovery_session.is_some()
            && !self.discovered_peripheral_callbacks_map.is_empty()
    }

    /// Gives every discovered peripheral the current service ID map.
    fn update_all_id_to_uuid_maps(&mut self) {
        let map = self
            .discovery_service_id_to_fast_advertisement_service_uuid_map
            .clone();
        for peripheral in self.discovered_ble_peripherals_map.values_mut() {
            peripheral.update_id_to_uuid_map(map.clone());
        }
    }

    /// `AdvertisementReleased`: the adapter closed the advertisement pipe.
    fn advertisement_released(&mut self, service_uuid: &BluetoothUuid) {
        self.registered_advertisements_map.remove(service_uuid);
    }

    /// `GetDiscoveredBlePeripheral`. Returns `None` if no peripheral at
    /// `address` exists.
    fn get_discovered_ble_peripheral(&self, address: &str) -> Option<&BlePeripheral> {
        self.discovered_ble_peripherals_map.get(address)
    }
}

/// `nearby::chrome::BleMedium`. It implements `api::BleMedium` with the
/// methods below.
pub struct BleMedium {
    shared: Rc<RefCell<Inner>>,
}

impl BleMedium {
    /// `BleMedium(adapter)`. The adapter must be bound.
    pub fn new(adapter: Rc<dyn AdapterSync>, histograms: Histograms) -> Self {
        debug_assert!(adapter.is_bound());
        let inner = Inner {
            adapter,
            histograms,
            registered_service_id_to_fast_advertisement_service_uuid_map: BTreeMap::new(),
            registered_advertisements_map: BTreeMap::new(),
            discovery_service_id_to_fast_advertisement_service_uuid_map: BTreeMap::new(),
            discovered_peripheral_callbacks_map: BTreeMap::new(),
            discovery_session: None,
            adapter_observer: None,
            discovered_ble_peripherals_map: BTreeMap::new(),
        };
        Self {
            shared: Rc::new(RefCell::new(inner)),
        }
    }

    /// `StartAdvertising`. Only fast advertisements are supported, so
    /// `fast_advertisement_service_uuid` must be given.
    pub fn start_advertising(
        &self,
        service_id: &str,
        advertisement: &ByteArray,
        fast_advertisement_service_uuid: &str,
    ) -> bool {
        debug_assert!(!fast_advertisement_service_uuid.is_empty());

        self.stop_advertising(service_id);

        let service_uuid = BluetoothUuid::new(fast_advertisement_service_uuid);

        // The adapter is called with no borrow of the state held: an event that
        // the adapter sends during a call may call back into the medium.
        let (adapter, histograms) = {
            let inner = self.shared.borrow();
            (Rc::clone(&inner.adapter), inner.histograms.clone())
        };
        let Some(remote) = adapter.register_advertisement(
            &service_uuid,
            advertisement.clone(),
            /*use_scan_response=*/ true,
            /*connectable=*/ false,
        ) else {
            log_start_advertising_result(&histograms, false);
            return false;
        };

        let mut guard = self.shared.borrow_mut();
        let inner: &mut Inner = &mut guard;

        inner
            .registered_service_id_to_fast_advertisement_service_uuid_map
            .entry(service_id.to_owned())
            .or_insert_with(|| service_uuid.clone());

        // `emplace` does not replace an entry. A remote that is not stored is
        // closed here, as the C++ temporary is.
        match inner
            .registered_advertisements_map
            .entry(service_uuid.clone())
        {
            Entry::Vacant(entry) => {
                entry.insert(remote);
            }
            Entry::Occupied(_) => drop(remote),
        }

        let weak = Rc::downgrade(&self.shared);
        let released_uuid = service_uuid.clone();
        if let Some(stored) = inner.registered_advertisements_map.get(&service_uuid) {
            stored.set_disconnect_handler(Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    shared.borrow_mut().advertisement_released(&released_uuid);
                }
            }));
        }

        log_start_advertising_result(&inner.histograms, true);
        true
    }

    /// `StopAdvertising`.
    pub fn stop_advertising(&self, service_id: &str) -> bool {
        let (advertisement, histograms) = {
            let mut guard = self.shared.borrow_mut();
            let inner: &mut Inner = &mut guard;
            let histograms = inner.histograms.clone();

            let Some(service_uuid) = inner
                .registered_service_id_to_fast_advertisement_service_uuid_map
                .remove(service_id)
            else {
                log_stop_advertising_result(&histograms, true);
                return true;
            };

            let Some(advertisement) = inner.registered_advertisements_map.remove(&service_uuid)
            else {
                log_stop_advertising_result(&histograms, true);
                return true;
            };
            (advertisement, histograms)
        };

        // The adapter is called with no borrow of the state held.
        let success = advertisement.unregister();
        // Erasing the remote closes its pipe.
        drop(advertisement);

        log_stop_advertising_result(&histograms, success);
        success
    }

    /// `StartScanning`.
    pub fn start_scanning(
        &self,
        service_id: &str,
        fast_advertisement_service_uuid: &str,
        discovered_peripheral_callback: DiscoveredPeripheralCallback,
    ) -> bool {
        let service_uuid = BluetoothUuid::new(fast_advertisement_service_uuid);

        let (adapter, histograms, starts_discovery) = {
            let mut guard = self.shared.borrow_mut();
            let inner: &mut Inner = &mut guard;

            // The ID-to-UUID map should always be in sync with the callbacks map.
            debug_assert_eq!(
                inner
                    .discovered_peripheral_callbacks_map
                    .contains_key(&service_uuid),
                inner
                    .discovery_service_id_to_fast_advertisement_service_uuid_map
                    .contains_key(service_id)
            );

            if inner.is_scanning()
                && inner
                    .discovered_peripheral_callbacks_map
                    .contains_key(&service_uuid)
            {
                log_start_scanning_result(&inner.histograms, true);
                return true;
            }

            // The ID-to-UUID map should always be in sync with the callbacks map.
            debug_assert_eq!(
                inner.discovered_peripheral_callbacks_map.is_empty(),
                inner
                    .discovery_service_id_to_fast_advertisement_service_uuid_map
                    .is_empty()
            );

            (
                Rc::clone(&inner.adapter),
                inner.histograms.clone(),
                // Discovery starts only if no other discovery request is active.
                inner.discovered_peripheral_callbacks_map.is_empty(),
            )
        };

        if starts_discovery {
            self.shared
                .borrow_mut()
                .discovered_ble_peripherals_map
                .clear();

            // The adapter is called with no borrow of the state held.
            let observer: Rc<dyn AdapterObserver> = Rc::new(AdapterObserverTarget {
                medium: Rc::downgrade(&self.shared),
            });
            if !adapter.add_observer(&observer) {
                log_start_scanning_result(&histograms, false);
                return false;
            }
            self.shared.borrow_mut().adapter_observer = Some(observer);

            let Some(session) = adapter.start_discovery_session(SCAN_CLIENT_NAME) else {
                self.shared.borrow_mut().adapter_observer = None;
                log_start_scanning_result(&histograms, false);
                return false;
            };

            let weak = Rc::downgrade(&self.shared);
            session.set_disconnect_handler(Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    BleMedium { shared }.discovering_changed(false);
                }
            }));
            self.shared.borrow_mut().discovery_session = Some(session);
        }

        let mut guard = self.shared.borrow_mut();
        let inner: &mut Inner = &mut guard;

        // A different callback is passed on each call, so each one is kept
        // and associated with its service UUID. `insert` does not replace.
        inner
            .discovered_peripheral_callbacks_map
            .entry(service_uuid.clone())
            .or_insert(discovered_peripheral_callback);
        inner
            .discovery_service_id_to_fast_advertisement_service_uuid_map
            .entry(service_id.to_owned())
            .or_insert_with(|| service_uuid.clone());
        inner.update_all_id_to_uuid_maps();

        log_start_scanning_result(&inner.histograms, true);
        true
    }

    /// `StopScanning(service_id)`.
    pub fn stop_scanning(&self, service_id: &str) -> bool {
        let (session, histograms) = {
            let mut guard = self.shared.borrow_mut();
            let inner: &mut Inner = &mut guard;

            if let Some(service_uuid) = inner
                .discovery_service_id_to_fast_advertisement_service_uuid_map
                .remove(service_id)
            {
                debug_assert!(inner
                    .discovered_peripheral_callbacks_map
                    .contains_key(&service_uuid));
                inner
                    .discovered_peripheral_callbacks_map
                    .remove(&service_uuid);
                inner.update_all_id_to_uuid_maps();
            }

            // The ID-to-UUID map should always be in sync with the callbacks map.
            debug_assert_eq!(
                inner.discovered_peripheral_callbacks_map.is_empty(),
                inner
                    .discovery_service_id_to_fast_advertisement_service_uuid_map
                    .is_empty()
            );

            if !inner.discovered_peripheral_callbacks_map.is_empty() {
                log_stop_scanning_result(&inner.histograms, true);
                return true;
            }

            // The session is taken out, so that the state is not borrowed while
            // the session is called.
            (inner.discovery_session.take(), inner.histograms.clone())
        };

        // A failed call and a call that reports failure both give false.
        let mut stop_discovery_success = true;
        if let Some(session) = &session {
            stop_discovery_success = session.stop().unwrap_or(false);
        }

        self.shared.borrow_mut().adapter_observer = None;
        drop(session);

        log_stop_scanning_result(&histograms, stop_discovery_success);
        stop_discovery_success
    }

    /// `StartAcceptingConnections`. Nothing is started, because BLE
    /// connections are not yet supported. The result is true so that BLE
    /// advertising can continue. The callback type is not in the source tree,
    /// and this file never calls it.
    pub fn start_accepting_connections<F>(&self, _service_id: &str, _callback: F) -> bool {
        // The C++ comment asks whether this is still needed in NCv2.
        true
    }

    /// `StopAcceptingConnections`. Nothing is done, and the result is false.
    pub fn stop_accepting_connections(&self, _service_id: &str) -> bool {
        false
    }

    /// `Connect`. BLE connections are not yet supported, so this returns
    /// `None`.
    pub fn connect(
        &self,
        _ble_peripheral: &dyn ApiBlePeripheral,
        _service_id: &str,
        _cancellation_flag: Option<&dyn CancellationFlag>,
    ) -> Option<Box<dyn ApiBleSocket>> {
        None
    }

    /// `IsScanning()`.
    fn is_scanning(&self) -> bool {
        self.shared.borrow().is_scanning()
    }

    /// `StopScanning()`: ends discovery for all requested services.
    fn stop_all_scanning(&self) {
        loop {
            let next = self
                .shared
                .borrow()
                .discovery_service_id_to_fast_advertisement_service_uuid_map
                .keys()
                .next()
                .cloned();
            let Some(service_id) = next else {
                break;
            };
            self.stop_scanning(&service_id);
        }
        debug_assert!(self
            .shared
            .borrow()
            .discovered_peripheral_callbacks_map
            .is_empty());
    }

    /// `PresentChanged`.
    fn present_changed(&self, present: bool) {
        if !present {
            self.stop_all_scanning();
        }
    }

    /// `PoweredChanged`.
    fn powered_changed(&self, powered: bool) {
        if !powered {
            self.stop_all_scanning();
        }
    }

    /// `DiscoveringChanged`.
    fn discovering_changed(&self, discovering: bool) {
        if !discovering {
            self.stop_all_scanning();
        }
    }

    /// `DeviceAdded`. Also used for `DeviceChanged`.
    fn device_added(&self, device: DeviceInfo) {
        if !self.is_scanning() {
            return;
        }

        // Best-effort attempt to filter out BT Classic devices. All BLE
        // advertisements that are of interest are in `service_data_map`.
        if device.service_data_map.is_empty() {
            return;
        }

        // An existing BlePeripheral keeps its entry and is updated in place.
        let address = device.address.clone();
        {
            let mut guard = self.shared.borrow_mut();
            let inner: &mut Inner = &mut guard;
            if let Some(existing) = inner.discovered_ble_peripherals_map.get_mut(&address) {
                existing.update_device_info(device);
            } else {
                let id_map = inner
                    .discovery_service_id_to_fast_advertisement_service_uuid_map
                    .clone();
                inner
                    .discovered_ble_peripherals_map
                    .insert(address.clone(), BlePeripheral::new(device, id_map));
            }
        }

        // Iterate over a copy, because a callback may end scanning.
        let id_uuid_map = self
            .shared
            .borrow()
            .discovery_service_id_to_fast_advertisement_service_uuid_map
            .clone();
        for (service_id, service_uuid) in &id_uuid_map {
            let callback = self
                .shared
                .borrow()
                .discovered_peripheral_callbacks_map
                .get(service_uuid)
                .cloned();
            // A callback is missing if it was removed during the loop.
            let Some(callback) = callback else {
                continue;
            };

            // The peripheral is fetched again, because it may have changed
            // during the loop. The callback gets a copy of it.
            let peripheral = self
                .shared
                .borrow()
                .discovered_ble_peripherals_map
                .get(&address)
                .cloned();
            let Some(peripheral) = peripheral else {
                continue;
            };

            // No filtering here: Nearby Connections filters the peripherals.
            (callback.peripheral_discovered_cb)(
                &peripheral,
                service_id,
                /*fast_advertisement=*/ true,
            );
        }
    }

    /// `DeviceRemoved`.
    fn device_removed(&self, device: DeviceInfo) {
        if !self.is_scanning() {
            return;
        }

        let address = device.address;
        if self
            .shared
            .borrow()
            .get_discovered_ble_peripheral(&address)
            .is_none()
        {
            return;
        }

        let id_uuid_map = self
            .shared
            .borrow()
            .discovery_service_id_to_fast_advertisement_service_uuid_map
            .clone();
        for (service_id, service_uuid) in &id_uuid_map {
            let callback = self
                .shared
                .borrow()
                .discovered_peripheral_callbacks_map
                .get(service_uuid)
                .cloned();
            let Some(callback) = callback else {
                continue;
            };

            let peripheral = self
                .shared
                .borrow()
                .discovered_ble_peripherals_map
                .get(&address)
                .cloned();
            let Some(peripheral) = peripheral else {
                continue;
            };

            (callback.peripheral_lost_cb)(&peripheral, service_id);
        }
    }
}

/// The `AdapterObserver` that the browser calls. It holds a `Weak` reference
/// to the medium, as the mojo receiver is owned by the medium in C++.
struct AdapterObserverTarget {
    medium: Weak<RefCell<Inner>>,
}

impl AdapterObserverTarget {
    fn medium(&self) -> Option<BleMedium> {
        self.medium.upgrade().map(|shared| BleMedium { shared })
    }
}

impl AdapterObserver for AdapterObserverTarget {
    fn present_changed(&self, present: bool) {
        if let Some(medium) = self.medium() {
            medium.present_changed(present);
        }
    }

    fn powered_changed(&self, powered: bool) {
        if let Some(medium) = self.medium() {
            medium.powered_changed(powered);
        }
    }

    fn discoverable_changed(&self, _discoverable: bool) {
        // Nothing to do. BleMedium does not manage the discoverable state.
    }

    fn discovering_changed(&self, discovering: bool) {
        if let Some(medium) = self.medium() {
            medium.discovering_changed(discovering);
        }
    }

    fn device_added(&self, device: DeviceInfo) {
        if let Some(medium) = self.medium() {
            medium.device_added(device);
        }
    }

    fn device_changed(&self, device: DeviceInfo) {
        if let Some(medium) = self.medium() {
            medium.device_added(device);
        }
    }

    fn device_removed(&self, device: DeviceInfo) {
        if let Some(medium) = self.medium() {
            medium.device_removed(device);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;

    use super::*;

    const SERVICE_ID_1: &str = "NearbySharing";
    const SERVICE_ID_2: &str = "PhoneHub";
    const FAST_ADVERTISEMENT_SERVICE_ID_1: &str = "00000000-0000-0000-0000-000000000001";
    const FAST_ADVERTISEMENT_SERVICE_ID_2: &str = "00000000-0000-0000-0000-000000000002";
    const DEVICE_ADDRESS: &str = "DeviceAddress";
    const DEVICE_SERVICE_DATA_1: &str = "Device_Advertisement1";
    const DEVICE_SERVICE_DATA_2: &str = "Device_Advertisement2";

    fn bytes(text: &str) -> Vec<u8> {
        text.as_bytes().to_vec()
    }

    fn mojom_uuid(text: &str) -> UUID {
        UUID {
            uuid: text.to_owned(),
        }
    }

    /// One fake adapter for the tests. It keeps the state that
    /// `chrome/services/sharing/nearby/test_support/fake_adapter.cc` keeps.
    #[derive(Default)]
    struct FakeState {
        should_advertisement_registration_succeed: bool,
        should_discovery_succeed: bool,
        /// Keyed by service UUID; the value is the service data.
        registered_advertisements: BTreeMap<BluetoothUuid, Vec<u8>>,
        /// Keyed by service UUID.
        advertisement_disconnect_handlers: BTreeMap<BluetoothUuid, Box<dyn FnOnce()>>,
        observers: Vec<Weak<dyn AdapterObserver>>,
        discovery_session_active: bool,
        discovery_session_disconnect_handler: Option<Box<dyn FnOnce()>>,
        advertisement_destroyed_count: usize,
        discovery_session_destroyed_count: usize,
        /// The `use_scan_response` and `connectable` of each registration.
        registration_flags: Vec<(bool, bool)>,
        /// Whether the session sends a `DiscoveringChanged(false)` event during `Stop`.
        observer_event_on_stop: bool,
    }

    struct FakeAdvertisement {
        state: Rc<RefCell<FakeState>>,
        service_uuid: BluetoothUuid,
    }

    impl AdvertisementSync for FakeAdvertisement {
        fn unregister(&self) -> bool {
            true
        }

        fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>) {
            self.state
                .borrow_mut()
                .advertisement_disconnect_handlers
                .insert(self.service_uuid.clone(), handler);
        }
    }

    impl Drop for FakeAdvertisement {
        fn drop(&mut self) {
            // OnAdvertisementDestroyed.
            let mut state = self.state.borrow_mut();
            state.registered_advertisements.remove(&self.service_uuid);
            state
                .advertisement_disconnect_handlers
                .remove(&self.service_uuid);
            state.advertisement_destroyed_count += 1;
        }
    }

    struct FakeDiscoverySession {
        state: Rc<RefCell<FakeState>>,
    }

    impl DiscoverySessionSync for FakeDiscoverySession {
        fn stop(&self) -> Option<bool> {
            let observers: Vec<Rc<dyn AdapterObserver>> = {
                let state = self.state.borrow();
                if !state.observer_event_on_stop {
                    return Some(true);
                }
                state.observers.iter().filter_map(Weak::upgrade).collect()
            };
            // The event is sent while the call is in progress, as the adapter
            // does, and the observer may call back into the medium.
            for observer in observers {
                observer.discovering_changed(false);
            }
            Some(true)
        }

        fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>) {
            self.state.borrow_mut().discovery_session_disconnect_handler = Some(handler);
        }
    }

    impl Drop for FakeDiscoverySession {
        fn drop(&mut self) {
            // OnDiscoverySessionDestroyed.
            let mut state = self.state.borrow_mut();
            state.discovery_session_active = false;
            state.discovery_session_disconnect_handler = None;
            state.discovery_session_destroyed_count += 1;
        }
    }

    struct FakeAdapter {
        state: Rc<RefCell<FakeState>>,
    }

    impl AdapterSync for FakeAdapter {
        fn is_bound(&self) -> bool {
            true
        }

        fn register_advertisement(
            &self,
            service_uuid: &BluetoothUuid,
            service_data: Vec<u8>,
            use_scan_response: bool,
            connectable: bool,
        ) -> Option<Box<dyn AdvertisementSync>> {
            let mut state = self.state.borrow_mut();
            if !state.should_advertisement_registration_succeed {
                return None;
            }
            // `insert` does not replace an existing entry.
            state
                .registered_advertisements
                .entry(service_uuid.clone())
                .or_insert(service_data);
            state
                .registration_flags
                .push((use_scan_response, connectable));
            Some(Box::new(FakeAdvertisement {
                state: Rc::clone(&self.state),
                service_uuid: service_uuid.clone(),
            }))
        }

        fn add_observer(&self, observer: &Rc<dyn AdapterObserver>) -> bool {
            self.state
                .borrow_mut()
                .observers
                .push(Rc::downgrade(observer));
            true
        }

        fn start_discovery_session(
            &self,
            _client_name: &str,
        ) -> Option<Box<dyn DiscoverySessionSync>> {
            let mut state = self.state.borrow_mut();
            debug_assert!(!state.discovery_session_active);
            if !state.should_discovery_succeed {
                return None;
            }
            state.discovery_session_active = true;
            Some(Box::new(FakeDiscoverySession {
                state: Rc::clone(&self.state),
            }))
        }
    }

    /// What the peripheral callbacks recorded.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Seen {
        name: String,
        service_id: String,
        bytes: Vec<u8>,
    }

    #[derive(Default)]
    struct Recorder {
        discovered: Vec<Seen>,
        lost: Vec<Seen>,
    }

    fn make_callback(recorder: &Rc<RefCell<Recorder>>) -> DiscoveredPeripheralCallback {
        let discovered = Rc::clone(recorder);
        let lost = Rc::clone(recorder);
        DiscoveredPeripheralCallback {
            peripheral_discovered_cb: Rc::new(
                move |peripheral: &dyn ApiBlePeripheral, service_id: &str, fast: bool| {
                    assert!(fast);
                    discovered.borrow_mut().discovered.push(Seen {
                        name: peripheral.get_name(),
                        service_id: service_id.to_owned(),
                        bytes: peripheral.get_advertisement_bytes(service_id),
                    });
                },
            ),
            peripheral_lost_cb: Rc::new(
                move |peripheral: &dyn ApiBlePeripheral, service_id: &str| {
                    lost.borrow_mut().lost.push(Seen {
                        name: peripheral.get_name(),
                        service_id: service_id.to_owned(),
                        bytes: peripheral.get_advertisement_bytes(service_id),
                    });
                },
            ),
        }
    }

    fn device_info(address: &str, service_data: &[(&str, &str)]) -> DeviceInfo {
        // Do not set `name`. This is how Chrome represents a BLE advertisement.
        let mut info = DeviceInfo {
            name_for_display: address.to_owned(),
            address: address.to_owned(),
            ..Default::default()
        };
        for (uuid, data) in service_data {
            info.service_data_map.insert(mojom_uuid(uuid), bytes(data));
        }
        info
    }

    struct Fixture {
        fake: Rc<RefCell<FakeState>>,
        medium: BleMedium,
        histograms: Histograms,
        recorder: Rc<RefCell<Recorder>>,
        scanning_service_ids: BTreeSet<String>,
    }

    impl Fixture {
        fn new() -> Self {
            let fake = Rc::new(RefCell::new(FakeState {
                should_advertisement_registration_succeed: true,
                should_discovery_succeed: true,
                ..Default::default()
            }));
            let histograms = Histograms::default();
            let adapter: Rc<dyn AdapterSync> = Rc::new(FakeAdapter {
                state: Rc::clone(&fake),
            });
            Self {
                fake,
                medium: BleMedium::new(adapter, histograms.clone()),
                histograms,
                recorder: Rc::new(RefCell::new(Recorder::default())),
                scanning_service_ids: BTreeSet::new(),
            }
        }

        fn registered_data(&self, uuid: &str) -> Option<Vec<u8>> {
            self.fake
                .borrow()
                .registered_advertisements
                .get(&BluetoothUuid::new(uuid))
                .cloned()
        }

        fn discovery_session_active(&self) -> bool {
            self.fake.borrow().discovery_session_active
        }

        fn advertisement_destroyed_count(&self) -> usize {
            self.fake.borrow().advertisement_destroyed_count
        }

        fn discovery_session_destroyed_count(&self) -> usize {
            self.fake.borrow().discovery_session_destroyed_count
        }

        fn start_scanning(&mut self, service_id: &str, fast_advertisement_service_uuid: &str) {
            assert_eq!(
                !self.scanning_service_ids.is_empty(),
                self.discovery_session_active()
            );
            self.scanning_service_ids.insert(service_id.to_owned());
            assert!(self.medium.start_scanning(
                service_id,
                fast_advertisement_service_uuid,
                make_callback(&self.recorder),
            ));
            assert!(self.discovery_session_active());
        }

        fn stop_scanning(&mut self, service_id: &str) {
            let is_last_service = self.scanning_service_ids.len() == 1;
            let destroyed_before = self.discovery_session_destroyed_count();

            self.medium.stop_scanning(service_id);

            if is_last_service {
                assert_eq!(
                    destroyed_before + 1,
                    self.discovery_session_destroyed_count()
                );
            }
            assert_eq!(!is_last_service, self.discovery_session_active());
            self.scanning_service_ids.remove(service_id);
        }

        /// Clears the recorded calls, as `SetOnExpectedPeripheralsDiscoveredCallback`
        /// does, and then notifies the adapter's observers.
        fn notify(&self, notify: impl Fn(&FakeAdapterNotifier)) {
            self.recorder.borrow_mut().discovered.clear();
            self.recorder.borrow_mut().lost.clear();
            notify(&FakeAdapterNotifier {
                observers: self.live_observers(),
            });
        }

        fn live_observers(&self) -> Vec<Rc<dyn AdapterObserver>> {
            self.fake
                .borrow()
                .observers
                .iter()
                .filter_map(Weak::upgrade)
                .collect()
        }

        fn notify_device_added(&self, info: DeviceInfo) {
            self.notify(|n| n.device_added(&info));
        }

        fn notify_device_changed(&self, info: DeviceInfo) {
            self.notify(|n| n.device_changed(&info));
        }

        fn notify_device_removed(&self, info: DeviceInfo) {
            self.notify(|n| n.device_removed(&info));
        }

        fn discovered(&self) -> Vec<Seen> {
            self.recorder.borrow().discovered.clone()
        }

        fn lost(&self) -> Vec<Seen> {
            self.recorder.borrow().lost.clone()
        }
    }

    /// Calls the observers of the fake adapter, as the browser does.
    struct FakeAdapterNotifier {
        observers: Vec<Rc<dyn AdapterObserver>>,
    }

    impl FakeAdapterNotifier {
        fn device_added(&self, info: &DeviceInfo) {
            for observer in &self.observers {
                observer.device_added(info.clone());
            }
        }

        fn device_changed(&self, info: &DeviceInfo) {
            for observer in &self.observers {
                observer.device_changed(info.clone());
            }
        }

        fn device_removed(&self, info: &DeviceInfo) {
            for observer in &self.observers {
                observer.device_removed(info.clone());
            }
        }
    }

    #[test]
    fn test_advertising() {
        let f = Fixture::new();
        assert!(f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_1).is_none());
        assert!(f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_2).is_none());

        assert!(f.medium.start_advertising(
            SERVICE_ID_1,
            &bytes(DEVICE_SERVICE_DATA_1),
            FAST_ADVERTISEMENT_SERVICE_ID_1,
        ));
        assert_eq!(
            Some(bytes(DEVICE_SERVICE_DATA_1)),
            f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_1)
        );
        assert!(f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_2).is_none());

        assert!(f.medium.start_advertising(
            SERVICE_ID_2,
            &bytes(DEVICE_SERVICE_DATA_2),
            FAST_ADVERTISEMENT_SERVICE_ID_2,
        ));
        assert!(f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_1).is_some());
        assert_eq!(
            Some(bytes(DEVICE_SERVICE_DATA_2)),
            f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_2)
        );

        // The advertisement is destroyed when it is stopped.
        let destroyed_before = f.advertisement_destroyed_count();
        f.medium.stop_advertising(SERVICE_ID_1);
        assert_eq!(destroyed_before + 1, f.advertisement_destroyed_count());

        assert!(f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_1).is_none());
        assert!(f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_2).is_some());

        let destroyed_before = f.advertisement_destroyed_count();
        f.medium.stop_advertising(SERVICE_ID_2);
        assert_eq!(destroyed_before + 1, f.advertisement_destroyed_count());

        assert!(f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_1).is_none());
        assert!(f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_2).is_none());
    }

    #[test]
    fn advertisements_use_scan_response_and_are_not_connectable() {
        let f = Fixture::new();
        assert!(f.medium.start_advertising(
            SERVICE_ID_1,
            &bytes(DEVICE_SERVICE_DATA_1),
            FAST_ADVERTISEMENT_SERVICE_ID_1,
        ));
        assert_eq!(vec![(true, false)], f.fake.borrow().registration_flags);
    }

    #[test]
    fn failed_advertisement_registration_returns_false() {
        let f = Fixture::new();
        f.fake
            .borrow_mut()
            .should_advertisement_registration_succeed = false;
        assert!(!f.medium.start_advertising(
            SERVICE_ID_1,
            &bytes(DEVICE_SERVICE_DATA_1),
            FAST_ADVERTISEMENT_SERVICE_ID_1,
        ));
        assert!(f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_1).is_none());
        assert_eq!(
            1,
            f.histograms.count(
                "Nearby.Connections.Bluetooth.LEMedium.StartAdvertising.Result",
                0
            )
        );
    }

    #[test]
    fn advertisement_released_by_the_adapter_is_removed() {
        let f = Fixture::new();
        assert!(f.medium.start_advertising(
            SERVICE_ID_1,
            &bytes(DEVICE_SERVICE_DATA_1),
            FAST_ADVERTISEMENT_SERVICE_ID_1,
        ));
        let handler = f
            .fake
            .borrow_mut()
            .advertisement_disconnect_handlers
            .remove(&BluetoothUuid::new(FAST_ADVERTISEMENT_SERVICE_ID_1))
            .expect("a disconnect handler");
        // The adapter closes its side of the pipe.
        handler();
        assert!(f.registered_data(FAST_ADVERTISEMENT_SERVICE_ID_1).is_none());
    }

    #[test]
    fn test_scanning_one_service() {
        let mut f = Fixture::new();
        f.start_scanning(SERVICE_ID_1, FAST_ADVERTISEMENT_SERVICE_ID_1);

        let service_data = [(FAST_ADVERTISEMENT_SERVICE_ID_1, DEVICE_SERVICE_DATA_1)];
        f.notify_device_added(device_info(DEVICE_ADDRESS, &service_data));
        assert_eq!(1, f.discovered().len());
        let first = f.discovered()[0].clone();
        assert_eq!(SERVICE_ID_1, first.service_id);
        assert_eq!(bytes(DEVICE_SERVICE_DATA_1), first.bytes);

        // The same information is returned on a DeviceChanged event.
        f.notify_device_changed(device_info(DEVICE_ADDRESS, &service_data));
        assert_eq!(1, f.discovered().len());
        let changed = f.discovered()[0].clone();
        // Pointer identity of the BlePeripheral is not kept: the callback gets
        // a copy. The device name is the same.
        assert_eq!(first.name, changed.name);
        assert_eq!(SERVICE_ID_1, changed.service_id);
        assert_eq!(bytes(DEVICE_SERVICE_DATA_1), changed.bytes);

        // The same peripheral is marked as lost.
        f.notify_device_removed(device_info(DEVICE_ADDRESS, &[]));
        assert_eq!(1, f.lost().len());
        let lost = f.lost()[0].clone();
        assert_eq!(first.name, lost.name);
        assert_eq!(SERVICE_ID_1, lost.service_id);

        f.stop_scanning(SERVICE_ID_1);
    }

    #[test]
    fn test_scanning_multiple_services() {
        let mut f = Fixture::new();
        f.start_scanning(SERVICE_ID_1, FAST_ADVERTISEMENT_SERVICE_ID_1);
        f.start_scanning(SERVICE_ID_2, FAST_ADVERTISEMENT_SERVICE_ID_2);

        let service_data = [
            (FAST_ADVERTISEMENT_SERVICE_ID_1, DEVICE_SERVICE_DATA_1),
            (FAST_ADVERTISEMENT_SERVICE_ID_2, DEVICE_SERVICE_DATA_2),
        ];
        // A device with two desired service IDs triggers both callbacks.
        f.notify_device_added(device_info(DEVICE_ADDRESS, &service_data));
        let discovered = f.discovered();
        assert_eq!(2, discovered.len());
        assert_eq!(SERVICE_ID_1, discovered[0].service_id);
        assert_eq!(bytes(DEVICE_SERVICE_DATA_1), discovered[0].bytes);
        assert_eq!(SERVICE_ID_2, discovered[1].service_id);
        assert_eq!(bytes(DEVICE_SERVICE_DATA_2), discovered[1].bytes);

        f.notify_device_removed(device_info(DEVICE_ADDRESS, &[]));
        assert_eq!(2, f.lost().len());

        f.stop_scanning(SERVICE_ID_1);
        f.stop_scanning(SERVICE_ID_2);
    }

    #[test]
    fn device_without_service_data_is_ignored() {
        let mut f = Fixture::new();
        f.start_scanning(SERVICE_ID_1, FAST_ADVERTISEMENT_SERVICE_ID_1);
        // A BT Classic device has no service data.
        f.notify_device_added(device_info(DEVICE_ADDRESS, &[]));
        assert!(f.discovered().is_empty());
        f.stop_scanning(SERVICE_ID_1);
    }

    #[test]
    fn test_start_accepting_connections() {
        let f = Fixture::new();
        // StartAcceptingConnections() should do nothing but still return true.
        assert!(f.medium.start_accepting_connections(SERVICE_ID_1, ()));
    }

    #[test]
    fn test_connect() {
        let f = Fixture::new();
        let ble_peripheral = BlePeripheral::new(DeviceInfo::default(), BTreeMap::new());

        // Connect() does nothing and does not return a valid BleSocket.
        assert!(f
            .medium
            .connect(&ble_peripheral, SERVICE_ID_1, None)
            .is_none());
    }

    #[test]
    fn adapter_event_during_stop_may_call_back_into_the_medium() {
        let mut f = Fixture::new();
        f.start_scanning(SERVICE_ID_1, FAST_ADVERTISEMENT_SERVICE_ID_1);
        f.fake.borrow_mut().observer_event_on_stop = true;
        assert!(f.medium.stop_scanning(SERVICE_ID_1));
        assert!(!f.discovery_session_active());
        f.scanning_service_ids.clear();
    }

    #[test]
    fn discovery_session_disconnect_ends_scanning() {
        let mut f = Fixture::new();
        f.start_scanning(SERVICE_ID_1, FAST_ADVERTISEMENT_SERVICE_ID_1);
        let handler = f
            .fake
            .borrow_mut()
            .discovery_session_disconnect_handler
            .take()
            .expect("a disconnect handler");
        // The adapter closes its side of the session pipe.
        handler();
        assert!(!f.discovery_session_active());
        f.scanning_service_ids.clear();
    }

    #[test]
    fn present_change_to_false_ends_scanning() {
        let mut f = Fixture::new();
        f.start_scanning(SERVICE_ID_1, FAST_ADVERTISEMENT_SERVICE_ID_1);
        let observers = f.live_observers();
        observers[0].present_changed(false);
        assert!(!f.discovery_session_active());
        f.scanning_service_ids.clear();
    }

    #[test]
    fn failed_discovery_returns_false_and_records_it() {
        let f = Fixture::new();
        f.fake.borrow_mut().should_discovery_succeed = false;
        let recorder = Rc::new(RefCell::new(Recorder::default()));
        assert!(!f.medium.start_scanning(
            SERVICE_ID_1,
            FAST_ADVERTISEMENT_SERVICE_ID_1,
            make_callback(&recorder)
        ));
        assert!(!f.discovery_session_active());
        assert_eq!(
            1,
            f.histograms.count(
                "Nearby.Connections.Bluetooth.LEMedium.StartScanning.Result",
                0
            )
        );
    }
}
