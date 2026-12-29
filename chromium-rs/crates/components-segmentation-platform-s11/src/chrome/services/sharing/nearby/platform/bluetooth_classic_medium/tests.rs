// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `bluetooth_classic_medium.rs`, ported from
//! `bluetooth_classic_medium_unittest.cc`.
//!
//! The C++ fake adapter (`chrome/services/sharing/nearby/test_support/
//! fake_adapter.cc`) is replaced by [`FakeAdapter`]. Its observer events are
//! delivered at once, where the C++ sends them on a Mojo pipe and the test waits
//! for them with a run loop. The order of the events is the same.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chrome_services_s1::sharing::nearby::platform::Exception;
use chrome_services_s2::sharing::nearby::platform::bluetooth_device::BluetoothDevice;
use chrome_services_s2::sharing::nearby::platform::bluetooth_socket::BluetoothSocketRemote;
use chrome_services_s3::sharing::nearby::platform::bluetooth_server_socket::{
    AcceptConnectionResult, ServerSocketRemote,
};
use chrome_services_s6::wifi_lan_medium::CancellationFlag;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_mojom::bindings::{data_pipe, DataPipeConsumer, DataPipeProducer};
use chromium_mojom::device::bluetooth::public::mojom::adapter::AdapterObserver;
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
use components_autofill_s13::nearby_features::ENABLE_NEARBY_BLUETOOTH_CLASSIC_SCANNING;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use super::{
    AdapterSync, BluetoothClassicMedium, ConnectToServiceResult, DiscoveryCallback,
    DiscoverySessionRemote,
};

const DEVICE_ADDRESS_1: &str = "DeviceAddress1";
const DEVICE_ADDRESS_2: &str = "DeviceAddress2";
const DEVICE_NAME_1: &str = "DeviceName1";
const DEVICE_NAME_2: &str = "DeviceName2";
// Names intentionally exceed the small-string optimization buffer and differ in
// length so concurrent updates exercise heap-allocated string replacement.
const LONG_DEVICE_NAME_1: &str = "LongBluetoothDeviceNameOneExceedingSmallStringOptimization";
const LONG_DEVICE_NAME_2: &str =
    "LongBluetoothDeviceNameTwoExceedingSmallStringOptimization_Updated";
const NEARBY_SHARING_SERVICE_NAME: &str = "NearbySharing";

/// The data pipes of a fake socket hold this many bytes.
const PIPE_CAPACITY: usize = 1 << 16;

/// `CreateDeviceInfo(address, name)`.
fn create_device_info(address: &str, name: &str) -> DeviceInfo {
    DeviceInfo {
        name: Some(name.to_owned()),
        name_for_display: name.to_owned(),
        address: address.to_owned(),
        ..DeviceInfo::default()
    }
}

/// The state of the fake adapter, shared by its handles.
#[derive(Default)]
struct FakeState {
    /// `observers_`: the observers that were added and are still alive.
    observers: Vec<Weak<dyn AdapterObserver>>,
    should_discovery_succeed: bool,
    /// `discovery_session_ != nullptr`.
    discovery_session_active: bool,
    on_discovery_session_destroyed: Option<Box<dyn FnOnce()>>,
    on_socket_destroyed: Option<Box<dyn FnOnce()>>,
    /// `allowed_connections_for_address_and_uuid_pair_`.
    allowed_connections: Vec<(String, BluetoothUuid)>,
    /// `allowed_connections_for_service_name_and_uuid_pair_`.
    allowed_incoming: Vec<(String, BluetoothUuid)>,
}

/// `bluetooth::FakeAdapter`, with the calls that the tests make. Clones share
/// the same state.
#[derive(Clone)]
struct FakeAdapter {
    state: Rc<RefCell<FakeState>>,
}

impl FakeAdapter {
    fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(FakeState {
                should_discovery_succeed: true,
                ..FakeState::default()
            })),
        }
    }

    /// `SetShouldDiscoverySucceed()`.
    fn set_should_discovery_succeed(&self, should_discovery_succeed: bool) {
        self.state.borrow_mut().should_discovery_succeed = should_discovery_succeed;
    }

    /// `IsDiscoverySessionActive()`.
    fn is_discovery_session_active(&self) -> bool {
        self.state.borrow().discovery_session_active
    }

    /// `SetDiscoverySessionDestroyedCallback()`.
    fn set_discovery_session_destroyed_callback(&self, callback: impl FnOnce() + 'static) {
        self.state.borrow_mut().on_discovery_session_destroyed = Some(Box::new(callback));
    }

    /// `SetSocketDestroyedCallback()`.
    fn set_socket_destroyed_callback(&self, callback: impl FnOnce() + 'static) {
        self.state.borrow_mut().on_socket_destroyed = Some(Box::new(callback));
    }

    /// `AllowConnectionForAddressAndUuidPair()`.
    fn allow_connection_for_address_and_uuid_pair(&self, address: &str, service_uuid: &str) {
        self.state
            .borrow_mut()
            .allowed_connections
            .push((address.to_owned(), BluetoothUuid::new(service_uuid)));
    }

    /// `AllowIncomingConnectionForServiceNameAndUuidPair()`.
    fn allow_incoming_connection_for_service_name_and_uuid_pair(
        &self,
        service_name: &str,
        service_uuid: &str,
    ) {
        self.state
            .borrow_mut()
            .allowed_incoming
            .push((service_name.to_owned(), BluetoothUuid::new(service_uuid)));
    }

    /// The observers that are still alive. The list is copied, so that an
    /// observer may add or remove observers while it runs.
    fn live_observers(&self) -> Vec<Rc<dyn AdapterObserver>> {
        let mut state = self.state.borrow_mut();
        state
            .observers
            .retain(|observer| observer.strong_count() > 0);
        state.observers.iter().filter_map(Weak::upgrade).collect()
    }

    /// `NotifyDeviceAdded()`.
    fn notify_device_added(&self, device_info: DeviceInfo) {
        for observer in self.live_observers() {
            observer.device_added(device_info.clone());
        }
    }

    /// `NotifyDeviceChanged()`.
    fn notify_device_changed(&self, device_info: DeviceInfo) {
        for observer in self.live_observers() {
            observer.device_changed(device_info.clone());
        }
    }

    /// `NotifyDeviceRemoved()`.
    fn notify_device_removed(&self, device_info: DeviceInfo) {
        for observer in self.live_observers() {
            observer.device_removed(device_info.clone());
        }
    }
}

impl AdapterSync for FakeAdapter {
    fn add_observer(&self, observer: Weak<dyn AdapterObserver>) -> bool {
        self.state.borrow_mut().observers.push(observer);
        true
    }

    fn start_discovery_session(
        &self,
        _client_name: &str,
    ) -> Option<Box<dyn DiscoverySessionRemote>> {
        let mut state = self.state.borrow_mut();
        if !state.should_discovery_succeed {
            return None;
        }
        state.discovery_session_active = true;
        Some(Box::new(FakeDiscoverySession {
            state: self.state.clone(),
            disconnect_handler: RefCell::new(None),
        }))
    }

    fn connect_to_service_insecurely(
        &self,
        address: &str,
        service_uuid: &BluetoothUuid,
    ) -> Option<ConnectToServiceResult> {
        let allowed =
            self.state
                .borrow()
                .allowed_connections
                .iter()
                .any(|(allowed_address, uuid)| {
                    allowed_address.as_str() == address && uuid == service_uuid
                });
        if !allowed {
            return None;
        }

        let (receive_producer, receive_consumer) = data_pipe(PIPE_CAPACITY);
        let (send_producer, send_consumer) = data_pipe(PIPE_CAPACITY);
        Some(ConnectToServiceResult {
            socket: Box::new(FakeSocket {
                state: self.state.clone(),
                _receive_stream: receive_producer,
                _send_stream: send_consumer,
            }),
            receive_stream: receive_consumer,
            send_stream: send_producer,
        })
    }

    fn create_rfcomm_service_insecurely(
        &self,
        service_name: &str,
        service_uuid: &BluetoothUuid,
    ) -> Option<Rc<dyn ServerSocketRemote>> {
        let allowed = self
            .state
            .borrow()
            .allowed_incoming
            .iter()
            .any(|(allowed_name, uuid)| {
                allowed_name.as_str() == service_name && uuid == service_uuid
            });
        if allowed {
            Some(Rc::new(FakeServerSocket))
        } else {
            None
        }
    }
}

/// `FakeDiscoverySession`. Its destruction is reported to the adapter, as the C++
/// `OnDiscoverySessionDestroyed` does.
struct FakeDiscoverySession {
    state: Rc<RefCell<FakeState>>,
    /// The handler that the medium set. The fake never drops its session on its
    /// own, as the C++ fake does not, so the handler does not run.
    disconnect_handler: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl DiscoverySessionRemote for FakeDiscoverySession {
    fn stop(&self) -> (bool, bool) {
        (true, true)
    }

    fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>) {
        *self.disconnect_handler.borrow_mut() = Some(handler);
    }
}

impl Drop for FakeDiscoverySession {
    fn drop(&mut self) {
        let callback = {
            let mut state = self.state.borrow_mut();
            state.discovery_session_active = false;
            state.on_discovery_session_destroyed.take()
        };
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// `FakeSocket`. Its destruction runs the socket callback, as in C++.
struct FakeSocket {
    state: Rc<RefCell<FakeState>>,
    _receive_stream: DataPipeProducer,
    _send_stream: DataPipeConsumer,
}

impl BluetoothSocketRemote for FakeSocket {
    fn disconnect(&self) {}
}

impl Drop for FakeSocket {
    fn drop(&mut self) {
        let callback = self.state.borrow_mut().on_socket_destroyed.take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// `FakeServerSocket`: accepts nothing.
struct FakeServerSocket;

impl ServerSocketRemote for FakeServerSocket {
    fn accept(&self) -> (bool, Option<AcceptConnectionResult>) {
        (true, None)
    }

    fn disconnect(&self) -> bool {
        true
    }
}

/// What the discovery callbacks of a test saw, and the actions that the test
/// wants after each one.
#[derive(Default)]
struct Recorded {
    last_device_discovered: Option<Rc<BluetoothDevice>>,
    last_device_name_changed: Option<Rc<BluetoothDevice>>,
    expected_last_device_lost: Option<Rc<BluetoothDevice>>,
    on_device_discovered: Option<Box<dyn FnOnce()>>,
    on_device_name_changed: Option<Box<dyn FnOnce()>>,
    on_device_lost: Option<Box<dyn FnOnce()>>,
}

/// Runs the action that a callback of the test is waiting for, if the test set
/// one.
fn run_action(action: Option<Box<dyn FnOnce()>>) {
    if let Some(action) = action {
        action();
    }
}

/// The fixture of `BluetoothClassicMediumTest`.
struct Fixture {
    queue: TaskQueue,
    features: Rc<RefCell<FeatureList>>,
    adapter: FakeAdapter,
    medium: Rc<BluetoothClassicMedium>,
    rec: Rc<RefCell<Recorded>>,
    nearby_sharing_service_uuid: &'static str,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let features = Rc::new(RefCell::new(FeatureList::default()));
        let adapter = FakeAdapter::new();
        let medium = Rc::new(BluetoothClassicMedium::new(
            Rc::new(adapter.clone()),
            features.clone(),
            queue.clone(),
            Histograms::default(),
        ));
        Self {
            queue,
            features,
            adapter,
            medium,
            rec: Rc::new(RefCell::new(Recorded::default())),
            nearby_sharing_service_uuid: "a82efa21-ae5c-3dde-9bbc-f16da7b16c5a",
        }
    }

    /// `CreateDiscoveryCallback()`.
    fn discovery_callback(&self) -> DiscoveryCallback {
        let rec = self.rec.clone();
        let discovered = rec.clone();
        let name_changed = rec.clone();
        let lost = rec.clone();
        DiscoveryCallback {
            device_discovered_cb: Rc::new(move |device: &Rc<BluetoothDevice>| {
                let action = {
                    let mut rec = discovered.borrow_mut();
                    rec.last_device_discovered = Some(device.clone());
                    rec.on_device_discovered.take()
                };
                run_action(action);
            }),
            device_name_changed_cb: Rc::new(move |device: &Rc<BluetoothDevice>| {
                let action = {
                    let mut rec = name_changed.borrow_mut();
                    rec.last_device_name_changed = Some(device.clone());
                    rec.on_device_name_changed.take()
                };
                run_action(action);
            }),
            device_lost_cb: Rc::new(move |device: &Rc<BluetoothDevice>| {
                let action = {
                    let mut rec = lost.borrow_mut();
                    assert!(rec
                        .expected_last_device_lost
                        .as_ref()
                        .is_some_and(|expected| Rc::ptr_eq(expected, device)));
                    rec.on_device_lost.take()
                };
                run_action(action);
            }),
        }
    }

    /// `StartDiscovery()`.
    fn start_discovery(&self) {
        assert!(!self.adapter.is_discovery_session_active());
        assert!(self.medium.start_discovery(self.discovery_callback()));
        assert!(self.adapter.is_discovery_session_active());
    }

    /// `StopDiscovery()`.
    fn stop_discovery(&self) {
        let destroyed = Rc::new(Cell::new(false));
        let flag = destroyed.clone();
        self.adapter
            .set_discovery_session_destroyed_callback(move || flag.set(true));
        assert!(self.medium.stop_discovery());
        assert!(destroyed.get());
        assert!(!self.adapter.is_discovery_session_active());
    }

    fn last_device_discovered(&self) -> Option<Rc<BluetoothDevice>> {
        self.rec.borrow().last_device_discovered.clone()
    }

    fn set_last_device_discovered(&self, device: Option<Rc<BluetoothDevice>>) {
        self.rec.borrow_mut().last_device_discovered = device;
    }

    fn set_expected_last_device_lost(&self, device: Option<Rc<BluetoothDevice>>) {
        self.rec.borrow_mut().expected_last_device_lost = device;
    }

    /// Sets the action that runs when the device is lost, and returns a flag that
    /// it sets.
    fn expect_device_lost(&self) -> Rc<Cell<bool>> {
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        self.rec.borrow_mut().on_device_lost = Some(Box::new(move || flag.set(true)));
        called
    }

    fn notify_device_added(&self, address: &str, name: &str) {
        self.adapter
            .notify_device_added(create_device_info(address, name));
    }

    fn notify_device_changed(&self, address: &str, name: &str) {
        self.adapter
            .notify_device_changed(create_device_info(address, name));
    }

    fn notify_device_removed(&self, address: &str, name: &str) {
        self.adapter
            .notify_device_removed(create_device_info(address, name));
    }

    fn fast_forward_by(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }

    fn nearby_sharing_service_uuid(&self) -> &'static str {
        self.nearby_sharing_service_uuid
    }
}

/// `device.GetName()`.
fn name_of(device: &BluetoothDevice) -> String {
    device.get_name()
}

#[test]
fn test_discovery_start_discovery_error() {
    let fx = Fixture::new();
    fx.adapter.set_should_discovery_succeed(false);
    assert!(!fx.adapter.is_discovery_session_active());
    assert!(!fx.medium.start_discovery(fx.discovery_callback()));
    assert!(!fx.adapter.is_discovery_session_active());
}

#[test]
fn test_discovery_bluetooth_classic_scanning_flag_disabled() {
    let fx = Fixture::new();
    fx.features
        .borrow_mut()
        .set_enabled(&ENABLE_NEARBY_BLUETOOTH_CLASSIC_SCANNING, false);

    // When classic scanning flag is disabled, Discovery will fail.
    fx.adapter.set_should_discovery_succeed(true);
    assert!(!fx.adapter.is_discovery_session_active());
    assert!(!fx.medium.start_discovery(fx.discovery_callback()));
    assert!(!fx.adapter.is_discovery_session_active());
}

#[test]
fn test_discovery_bluetooth_classic_scanning_flag_enabled() {
    let fx = Fixture::new();
    fx.features
        .borrow_mut()
        .set_enabled(&ENABLE_NEARBY_BLUETOOTH_CLASSIC_SCANNING, true);

    // When classic scanning flag is enabled, normal Discovery operation is not
    // impacted.
    fx.adapter.set_should_discovery_succeed(false);
    assert!(!fx.adapter.is_discovery_session_active());
    assert!(!fx.medium.start_discovery(fx.discovery_callback()));
    assert!(!fx.adapter.is_discovery_session_active());

    fx.adapter.set_should_discovery_succeed(true);
    assert!(fx.medium.start_discovery(fx.discovery_callback()));
    assert!(fx.adapter.is_discovery_session_active());
}

#[test]
fn test_discovery_get_remote_device_get_undiscovered() {
    let fx = Fixture::new();
    fx.start_discovery();

    let _device = fx.medium.get_remote_device(DEVICE_ADDRESS_1);

    fx.stop_discovery();
}

#[test]
fn test_discovery_device_discovered_bluetooth_classic_device() {
    let fx = Fixture::new();
    fx.start_discovery();

    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    let first = fx.medium.get_remote_device(DEVICE_ADDRESS_1);
    let last = fx.last_device_discovered().expect("discovered");
    assert!(Rc::ptr_eq(&first, &last));
    assert_eq!(DEVICE_NAME_1, name_of(&last));

    let first_device_discovered = last.clone();

    fx.notify_device_added(DEVICE_ADDRESS_2, DEVICE_NAME_2);
    let second = fx.medium.get_remote_device(DEVICE_ADDRESS_2);
    let last = fx.last_device_discovered().expect("discovered");
    assert!(Rc::ptr_eq(&second, &last));
    assert_eq!(DEVICE_NAME_2, name_of(&last));

    assert!(!Rc::ptr_eq(&first_device_discovered, &last));

    fx.stop_discovery();
}

#[test]
fn test_discovery_stale_device_removed() {
    let fx = Fixture::new();
    fx.start_discovery();

    let device_lost_called = fx.expect_device_lost();

    fx.fast_forward_by(TimeDelta::from_secs(15));
    assert!(!device_lost_called.get());

    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    let last = fx.last_device_discovered().expect("discovered");
    assert!(Rc::ptr_eq(
        &fx.medium.get_remote_device(DEVICE_ADDRESS_1),
        &last
    ));
    assert_eq!(DEVICE_NAME_1, name_of(&last));
    fx.set_expected_last_device_lost(Some(last.clone()));

    // Trigger an adapter event before the device times out. Verify that the
    // device's time is renewed.
    fx.fast_forward_by(TimeDelta::from_secs(15));
    assert!(!device_lost_called.get());
    fx.notify_device_changed(DEVICE_ADDRESS_1, DEVICE_NAME_2);
    fx.fast_forward_by(TimeDelta::from_secs(15));
    assert!(!device_lost_called.get());

    // Wait for the device to time out. Verify that it is reported lost.
    fx.fast_forward_by(TimeDelta::from_secs(30));
    assert!(device_lost_called.get());

    fx.stop_discovery();
}

#[test]
fn test_discovery_device_discovered_ble_advertisement() {
    let fx = Fixture::new();
    fx.start_discovery();

    fx.rec.borrow_mut().on_device_discovered = Some(Box::new(|| panic!("discovered")));

    // Do not set |name|. This reflects Chrome's usual representation of a BLE
    // advertisement.
    let device_info = DeviceInfo {
        address: DEVICE_ADDRESS_1.to_owned(),
        name_for_display: DEVICE_ADDRESS_1.to_owned(),
        ..DeviceInfo::default()
    };
    fx.adapter.notify_device_added(device_info);

    assert!(fx.last_device_discovered().is_none());

    fx.stop_discovery();
}

#[test]
fn test_discovery_device_name_changed() {
    let fx = Fixture::new();
    fx.start_discovery();

    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    let discovered = fx.last_device_discovered().expect("discovered");
    assert_eq!(DEVICE_NAME_1, name_of(&discovered));

    fx.notify_device_changed(DEVICE_ADDRESS_1, DEVICE_NAME_2);
    let changed = fx
        .rec
        .borrow()
        .last_device_name_changed
        .clone()
        .expect("name changed");
    assert_eq!(DEVICE_NAME_2, name_of(&changed));

    assert!(Rc::ptr_eq(&changed, &discovered));

    // It is possible for DeviceChanged to trigger without a name change. This
    // previously caused a name change event. Here we verify if the name
    // does not change then we do not see the name change event.
    fx.rec.borrow_mut().last_device_name_changed = None;
    fx.adapter
        .notify_device_changed(create_device_info(DEVICE_ADDRESS_1, DEVICE_NAME_2));
    assert!(fx.rec.borrow().last_device_name_changed.is_none());

    fx.stop_discovery();
}

#[test]
fn test_discovery_device_lost() {
    let fx = Fixture::new();
    fx.start_discovery();

    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    let discovered = fx.last_device_discovered().expect("discovered");
    assert_eq!(DEVICE_NAME_1, name_of(&discovered));

    fx.set_expected_last_device_lost(Some(discovered));
    let lost = fx.expect_device_lost();
    fx.notify_device_removed(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    assert!(lost.get());

    fx.stop_discovery();
}

#[test]
fn test_connect_to_service_success() {
    let fx = Fixture::new();
    fx.start_discovery();
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    fx.stop_discovery();

    fx.adapter.allow_connection_for_address_and_uuid_pair(
        DEVICE_ADDRESS_1,
        fx.nearby_sharing_service_uuid(),
    );

    let cancellation_flag = CancellationFlag::new();
    let device = fx.last_device_discovered().expect("discovered");
    let bluetooth_socket = fx
        .medium
        .connect_to_service(
            &device,
            fx.nearby_sharing_service_uuid(),
            Some(&cancellation_flag),
        )
        .expect("connected");
    assert!(std::ptr::eq(
        bluetooth_socket.get_remote_device(),
        Rc::as_ptr(&device)
    ));

    assert!(matches!(bluetooth_socket.close(), Exception::Success));
}

#[test]
fn test_connect_to_service_cancelled_by_cancellation_flag() {
    let fx = Fixture::new();
    fx.start_discovery();
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    fx.stop_discovery();

    fx.adapter.allow_connection_for_address_and_uuid_pair(
        DEVICE_ADDRESS_1,
        fx.nearby_sharing_service_uuid(),
    );

    let cancellation_flag = CancellationFlag::new();
    cancellation_flag.cancel();

    let device = fx.last_device_discovered().expect("discovered");
    assert!(fx
        .medium
        .connect_to_service(
            &device,
            fx.nearby_sharing_service_uuid(),
            Some(&cancellation_flag)
        )
        .is_none());
}

#[test]
fn test_connect_to_service_failure() {
    let fx = Fixture::new();
    fx.start_discovery();
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    fx.notify_device_added(DEVICE_ADDRESS_2, DEVICE_NAME_2);
    fx.stop_discovery();

    // Do not allow "Device 2".
    fx.adapter.allow_connection_for_address_and_uuid_pair(
        DEVICE_ADDRESS_1,
        fx.nearby_sharing_service_uuid(),
    );

    let device = fx.last_device_discovered().expect("discovered");
    assert!(fx
        .medium
        .connect_to_service(&device, fx.nearby_sharing_service_uuid(), None)
        .is_none());
}

#[test]
fn test_listen_for_service_success() {
    let fx = Fixture::new();
    fx.adapter
        .allow_incoming_connection_for_service_name_and_uuid_pair(
            NEARBY_SHARING_SERVICE_NAME,
            fx.nearby_sharing_service_uuid(),
        );

    assert!(fx
        .medium
        .listen_for_service(
            NEARBY_SHARING_SERVICE_NAME,
            fx.nearby_sharing_service_uuid()
        )
        .is_some());
}

#[test]
fn test_discovery_get_remote_device_survives_stale_device_removal() {
    let fx = Fixture::new();
    fx.start_discovery();

    // Obtain a placeholder via GetRemoteDevice() (e.g., from a BLE advertisement
    // embedding a BT Classic MAC address).
    let remote_device = fx.medium.get_remote_device(DEVICE_ADDRESS_1);
    assert_eq!(DEVICE_ADDRESS_1, remote_device.get_mac_address());

    // When the device is later observed over BT Classic, device_discovered_cb
    // should fire with the same stable pointer.
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    let discovered = fx.last_device_discovered().expect("discovered");
    assert!(Rc::ptr_eq(&remote_device, &discovered));
    assert_eq!(DEVICE_NAME_1, name_of(&remote_device));

    fx.set_expected_last_device_lost(Some(remote_device.clone()));
    let device_lost_called = fx.expect_device_lost();

    // Advance past the stale timeout so RemoveStaleBluetoothDevices() fires
    // device_lost_cb without freeing the BluetoothDevice.
    fx.fast_forward_by(TimeDelta::from_secs(30));
    assert!(device_lost_called.get());

    // Dereferencing the previously vended pointer must remain safe.
    assert_eq!(DEVICE_ADDRESS_1, remote_device.get_mac_address());
    assert_eq!(DEVICE_NAME_1, name_of(&remote_device));

    // Re-discovering the device fires device_discovered_cb again with the same
    // stable pointer.
    fx.set_last_device_discovered(None);
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_2);
    let discovered = fx.last_device_discovered().expect("discovered");
    assert!(Rc::ptr_eq(&remote_device, &discovered));
    assert_eq!(DEVICE_NAME_2, name_of(&remote_device));

    fx.stop_discovery();
}

#[test]
fn test_discovery_get_remote_device_survives_device_removed() {
    let fx = Fixture::new();
    fx.start_discovery();

    let remote_device = fx.medium.get_remote_device(DEVICE_ADDRESS_1);

    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    let discovered = fx.last_device_discovered().expect("discovered");
    assert!(Rc::ptr_eq(&remote_device, &discovered));

    fx.set_expected_last_device_lost(Some(remote_device.clone()));
    let lost = fx.expect_device_lost();
    fx.notify_device_removed(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    assert!(lost.get());

    // Dereferencing the previously vended pointer must remain safe.
    assert_eq!(DEVICE_ADDRESS_1, remote_device.get_mac_address());
    assert_eq!(DEVICE_NAME_1, name_of(&remote_device));

    // A duplicate DeviceRemoved without re-discovery must not fire
    // device_lost_cb again.
    fx.rec.borrow_mut().on_device_lost = Some(Box::new(|| panic!("lost twice")));
    fx.adapter
        .notify_device_removed(create_device_info(DEVICE_ADDRESS_1, DEVICE_NAME_1));

    // Re-discovering the device fires device_discovered_cb again with the same
    // stable pointer.
    fx.set_last_device_discovered(None);
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_2);
    let discovered = fx.last_device_discovered().expect("discovered");
    assert!(Rc::ptr_eq(&remote_device, &discovered));
    assert_eq!(DEVICE_NAME_2, name_of(&remote_device));

    fx.stop_discovery();
}

#[test]
fn test_discovery_get_remote_device_placeholder_not_lost_on_device_removed() {
    let fx = Fixture::new();
    fx.start_discovery();

    let remote_device = fx.medium.get_remote_device(DEVICE_ADDRESS_1);

    fx.rec.borrow_mut().on_device_lost = Some(Box::new(|| panic!("lost a placeholder")));
    fx.adapter
        .notify_device_removed(create_device_info(DEVICE_ADDRESS_1, DEVICE_NAME_1));

    // A device that is discovered afterwards, so that the removal above has been
    // handled.
    fx.notify_device_added(DEVICE_ADDRESS_2, DEVICE_NAME_2);

    assert_eq!(DEVICE_ADDRESS_1, remote_device.get_mac_address());

    fx.stop_discovery();
}

#[test]
fn test_discovery_restart_discovery_preserves_device_pointers() {
    let fx = Fixture::new();
    fx.start_discovery();
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    let first_session_device = fx.last_device_discovered().expect("discovered");
    fx.stop_discovery();

    // Restarting discovery must not free previously vended BluetoothDevice
    // instances, and re-observing the device must fire device_discovered_cb with
    // the same stable pointer.
    fx.start_discovery();
    assert_eq!(DEVICE_ADDRESS_1, first_session_device.get_mac_address());
    assert_eq!(DEVICE_NAME_1, name_of(&first_session_device));

    fx.set_last_device_discovered(None);
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_2);
    let discovered = fx.last_device_discovered().expect("discovered");
    assert!(Rc::ptr_eq(&first_session_device, &discovered));
    assert_eq!(DEVICE_NAME_2, name_of(&first_session_device));

    fx.stop_discovery();
}

#[test]
fn test_connect_to_service_remote_device_survives_restart_discovery() {
    let fx = Fixture::new();
    fx.start_discovery();
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    fx.stop_discovery();

    fx.adapter.allow_connection_for_address_and_uuid_pair(
        DEVICE_ADDRESS_1,
        fx.nearby_sharing_service_uuid(),
    );

    let cancellation_flag = CancellationFlag::new();
    let device = fx.last_device_discovered().expect("discovered");
    let bluetooth_socket = fx
        .medium
        .connect_to_service(
            &device,
            fx.nearby_sharing_service_uuid(),
            Some(&cancellation_flag),
        )
        .expect("connected");

    // Restarting discovery while a socket is connected must not invalidate the
    // socket's remote device reference.
    fx.start_discovery();
    assert_eq!(
        DEVICE_ADDRESS_1,
        bluetooth_socket.get_remote_device().get_mac_address()
    );
    assert_eq!(DEVICE_NAME_1, name_of(bluetooth_socket.get_remote_device()));

    let socket_destroyed = Rc::new(Cell::new(false));
    let flag = socket_destroyed.clone();
    fx.adapter
        .set_socket_destroyed_callback(move || flag.set(true));
    assert!(matches!(bluetooth_socket.close(), Exception::Success));
    drop(bluetooth_socket);
    assert!(socket_destroyed.get());
    fx.stop_discovery();
}

#[test]
fn test_listen_for_service_failure() {
    let fx = Fixture::new();
    fx.adapter
        .allow_incoming_connection_for_service_name_and_uuid_pair(
            "DifferentServiceName",
            fx.nearby_sharing_service_uuid(),
        );
    fx.adapter
        .allow_incoming_connection_for_service_name_and_uuid_pair(
            NEARBY_SHARING_SERVICE_NAME,
            "DifferentServiceId",
        );

    assert!(fx
        .medium
        .listen_for_service(
            NEARBY_SHARING_SERVICE_NAME,
            fx.nearby_sharing_service_uuid()
        )
        .is_none());
}

/// `BluetoothClassicMediumTest.TestBluetoothDevice_ConcurrentReadsAndUpdates`.
///
/// The C++ test reads the device from two threads while the test thread updates
/// it. This port has one thread, so each update is followed by one read on each
/// of the two readers. The reads check the same values as the C++ readers.
#[test]
fn test_bluetooth_device_concurrent_reads_and_updates() {
    let queue = TaskQueue::default();
    let time1 = queue.now_ticks();
    let time2 = time1 + TimeDelta::from_secs(5);
    let device = BluetoothDevice::new(
        create_device_info(DEVICE_ADDRESS_1, LONG_DEVICE_NAME_1),
        Some(time1),
    );

    let read = |device: &BluetoothDevice| {
        assert_eq!(DEVICE_ADDRESS_1, device.get_mac_address());
        let name = device.get_name();
        assert!(name == LONG_DEVICE_NAME_1 || name == LONG_DEVICE_NAME_2);
        let last_seen: Option<TimeTicks> = device.get_last_discovered_time();
        assert!(last_seen.is_none() || last_seen == Some(time1) || last_seen == Some(time2));
    };

    const NUM_READERS: usize = 2;
    const ITERATIONS: usize = 2000;
    for i in 0..ITERATIONS {
        match i % 3 {
            0 => device.update_device(
                create_device_info(DEVICE_ADDRESS_1, LONG_DEVICE_NAME_2),
                Some(time2),
            ),
            1 => device.update_device(
                create_device_info(DEVICE_ADDRESS_1, LONG_DEVICE_NAME_1),
                Some(time1),
            ),
            _ => device.clear_last_discovered_time(),
        }
        for _ in 0..NUM_READERS {
            read(&device);
        }
    }
}

#[test]
fn test_discovery_callbacks_can_reentrantly_call_get_remote_device() {
    let fx = Fixture::new();
    let lost_count = Rc::new(Cell::new(0));

    let medium = Rc::downgrade(&fx.medium);
    let discovered_rec = fx.rec.clone();
    let changed_rec = fx.rec.clone();
    let lost_rec = fx.rec.clone();
    let discovered_medium = medium.clone();
    let changed_medium = medium.clone();
    let lost_medium = medium.clone();
    let lost_count_for_callback = lost_count.clone();
    let callback = DiscoveryCallback {
        device_discovered_cb: Rc::new(move |device: &Rc<BluetoothDevice>| {
            let medium = discovered_medium.upgrade().expect("medium");
            assert!(Rc::ptr_eq(
                device,
                &medium.get_remote_device(&device.get_mac_address())
            ));
            let _ = medium.get_remote_device("ReentrantDiscoveredAddress");
            let action = {
                let mut rec = discovered_rec.borrow_mut();
                rec.last_device_discovered = Some(device.clone());
                rec.on_device_discovered.take()
            };
            run_action(action);
        }),
        device_name_changed_cb: Rc::new(move |device: &Rc<BluetoothDevice>| {
            let medium = changed_medium.upgrade().expect("medium");
            assert!(Rc::ptr_eq(
                device,
                &medium.get_remote_device(&device.get_mac_address())
            ));
            let _ = medium.get_remote_device("ReentrantChangedAddress");
            let action = {
                let mut rec = changed_rec.borrow_mut();
                rec.last_device_name_changed = Some(device.clone());
                rec.on_device_name_changed.take()
            };
            run_action(action);
        }),
        device_lost_cb: Rc::new(move |device: &Rc<BluetoothDevice>| {
            let medium = lost_medium.upgrade().expect("medium");
            assert!(Rc::ptr_eq(
                device,
                &medium.get_remote_device(&device.get_mac_address())
            ));
            let n = lost_count_for_callback.get();
            lost_count_for_callback.set(n + 1);
            let _ = medium.get_remote_device(&format!("ReentrantLostAddress_{n}"));
            let action = lost_rec.borrow_mut().on_device_lost.take();
            run_action(action);
        }),
    };

    assert!(fx.medium.start_discovery(callback));

    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    fx.notify_device_changed(DEVICE_ADDRESS_1, DEVICE_NAME_2);
    let lost = fx.expect_device_lost();
    fx.notify_device_removed(DEVICE_ADDRESS_1, DEVICE_NAME_2);
    assert!(lost.get());
    assert_eq!(1, lost_count.get());

    // Also verify re-entrant GetRemoteDevice() from RemoveStaleBluetoothDevices().
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    let stale_lost_called = fx.expect_device_lost();
    fx.fast_forward_by(TimeDelta::from_secs(30));
    assert!(stale_lost_called.get());
    assert_eq!(2, lost_count.get());

    fx.stop_discovery();
}

#[test]
fn test_discovery_stop_discovery_inside_stale_device_lost_callback() {
    let fx = Fixture::new();
    let lost_count = Rc::new(Cell::new(0));

    let medium = Rc::downgrade(&fx.medium);
    let discovered_rec = fx.rec.clone();
    let lost_count_for_callback = lost_count.clone();
    let callback = DiscoveryCallback {
        device_discovered_cb: Rc::new(move |_device: &Rc<BluetoothDevice>| {
            let action = discovered_rec.borrow_mut().on_device_discovered.take();
            run_action(action);
        }),
        device_name_changed_cb: Rc::new(|_device: &Rc<BluetoothDevice>| {}),
        device_lost_cb: Rc::new(move |_device: &Rc<BluetoothDevice>| {
            lost_count_for_callback.set(lost_count_for_callback.get() + 1);
            // StopDiscovery() clears the callbacks, so the closure must not touch
            // its captures after this call.
            let medium = medium.upgrade().expect("medium");
            assert!(medium.stop_discovery());
        }),
    };

    assert!(fx.medium.start_discovery(callback));
    fx.notify_device_added(DEVICE_ADDRESS_1, DEVICE_NAME_1);
    fx.notify_device_added(DEVICE_ADDRESS_2, DEVICE_NAME_2);

    let session_destroyed = Rc::new(Cell::new(false));
    let flag = session_destroyed.clone();
    fx.adapter
        .set_discovery_session_destroyed_callback(move || flag.set(true));
    fx.fast_forward_by(TimeDelta::from_secs(30));
    assert!(session_destroyed.get());

    assert_eq!(1, lost_count.get());
    assert!(!fx.adapter.is_discovery_session_active());
}

/// `BluetoothClassicMediumTest.TestDiscovery_ConcurrentGetRemoteDeviceAndConnectWithAdapterEvents`.
///
/// The C++ test runs the connect and reader workers on other threads, while the
/// adapter events are posted to the main sequence. This port has one thread: each
/// step of the connect worker is followed by one step of the reader worker and
/// one batch of adapter events, and the discovery is restarted in the same way.
#[test]
fn test_discovery_concurrent_get_remote_device_and_connect_with_adapter_events() {
    let fx = Fixture::new();
    let create_callback = || DiscoveryCallback {
        device_discovered_cb: Rc::new(|device: &Rc<BluetoothDevice>| {
            assert!(!device.get_mac_address().is_empty());
            let _ = device.get_name();
        }),
        device_name_changed_cb: Rc::new(|device: &Rc<BluetoothDevice>| {
            assert!(!device.get_mac_address().is_empty());
            let _ = device.get_name();
        }),
        device_lost_cb: Rc::new(|device: &Rc<BluetoothDevice>| {
            assert!(!device.get_mac_address().is_empty());
            let _ = device.get_name();
        }),
    };
    assert!(fx.medium.start_discovery(create_callback()));

    let mut event_step: usize = 0;
    let adapter_events = |event_step: usize| {
        match event_step % 4 {
            0 => fx
                .adapter
                .notify_device_added(create_device_info(DEVICE_ADDRESS_1, LONG_DEVICE_NAME_1)),
            1 => fx
                .adapter
                .notify_device_changed(create_device_info(DEVICE_ADDRESS_1, LONG_DEVICE_NAME_2)),
            2 => fx
                .adapter
                .notify_device_changed(create_device_info(DEVICE_ADDRESS_1, LONG_DEVICE_NAME_1)),
            _ => fx
                .adapter
                .notify_device_removed(create_device_info(DEVICE_ADDRESS_1, LONG_DEVICE_NAME_1)),
        }
        fx.adapter.notify_device_added(create_device_info(
            &format!("ObserverAddr_{}", event_step % 64),
            LONG_DEVICE_NAME_1,
        ));
        let shared_name = if event_step.is_multiple_of(2) {
            LONG_DEVICE_NAME_1
        } else {
            LONG_DEVICE_NAME_2
        };
        fx.adapter.notify_device_added(create_device_info(
            &format!("SharedAddr_{}", event_step % 16),
            shared_name,
        ));
    };

    // The reader worker: queries the map from another thread in the C++ test.
    let reader_step = |slot: usize, round: usize| {
        let device = fx.medium.get_remote_device(DEVICE_ADDRESS_1);
        assert_eq!(DEVICE_ADDRESS_1, device.get_mac_address());
        let name = device.get_name();
        assert!(name.is_empty() || name == LONG_DEVICE_NAME_1 || name == LONG_DEVICE_NAME_2);
        let _ = device.get_last_discovered_time();

        let shared_addr = format!("SharedAddr_{slot}");
        let shared = fx.medium.get_remote_device(&shared_addr);
        assert_eq!(shared_addr, shared.get_mac_address());

        let reader_addr = format!("ReaderAddr_{round}_{slot}");
        let reader_device = fx.medium.get_remote_device(&reader_addr);
        assert_eq!(reader_addr, reader_device.get_mac_address());
    };

    // The connect worker, with its steps interleaved with the other two.
    const CONNECT_ITERATIONS: usize = 100;
    for i in 0..CONNECT_ITERATIONS {
        adapter_events(event_step);
        event_step += 1;

        let device = fx.medium.get_remote_device(DEVICE_ADDRESS_1);
        assert_eq!(DEVICE_ADDRESS_1, device.get_mac_address());
        let name = device.get_name();
        assert!(name.is_empty() || name == LONG_DEVICE_NAME_1 || name == LONG_DEVICE_NAME_2);
        // Connection is intentionally disallowed on the fake adapter, so
        // ConnectToService() exercises the sync call without a socket.
        assert!(fx
            .medium
            .connect_to_service(&device, fx.nearby_sharing_service_uuid(), None)
            .is_none());

        let worker_addr = format!("WorkerAddr_{i}");
        let worker_device = fx.medium.get_remote_device(&worker_addr);
        assert_eq!(worker_addr, worker_device.get_mac_address());

        reader_step(i % 16, 0);
    }
    assert!(event_step > 0);

    // Restarting discovery, while the reader runs with the map in use.
    for round in 1..=5 {
        fx.stop_discovery();
        assert!(fx.medium.start_discovery(create_callback()));
        reader_step(round % 16, round);
    }

    fx.stop_discovery();
}
