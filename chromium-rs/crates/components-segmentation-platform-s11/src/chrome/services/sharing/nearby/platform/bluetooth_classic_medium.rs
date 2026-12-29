// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/bluetooth_classic_medium.{h,cc}`.
//!
//! The `bluetooth::mojom::Adapter` calls that the medium makes are the
//! [`AdapterSync`] trait, and the `DiscoverySession` and `ServerSocket` remotes
//! are [`DiscoverySessionRemote`] and `ServerSocketRemote`. The medium runs on
//! one [`TaskQueue`]: the adapter events are delivered to it as they are
//! notified, and its stale-device timer is a delayed task of that queue.
//!
//! The `api::BluetoothClassicMedium::Observer` interface is not in the source
//! tree, so [`BluetoothClassicMedium::add_observer`] and `remove_observer`
//! are empty, as the C++ bodies are.

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::rc::{Rc, Weak};

use chrome_services_s2::sharing::nearby::platform::bluetooth_device::BluetoothDevice;
use chrome_services_s2::sharing::nearby::platform::bluetooth_socket::{
    BluetoothSocket, BluetoothSocketRemote,
};
use chrome_services_s3::sharing::nearby::platform::bluetooth_server_socket::{
    BluetoothServerSocket, ServerSocketRemote,
};
use chrome_services_s6::wifi_lan_medium::CancellationFlag;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta};
use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
use chromium_mojom::device::bluetooth::public::mojom::adapter::AdapterObserver;
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
use components_autofill_s13::nearby_features::is_nearby_bluetooth_classic_scanning_enabled;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// `kScanClientName`: the client name for logging in BLE scanning.
const SCAN_CLIENT_NAME: &str = "Nearby Connections";

/// `kStaleBluetoothDeviceTimeout`: how long an inactive device may go without
/// an event before it is marked lost.
const STALE_BLUETOOTH_DEVICE_TIMEOUT: TimeDelta = TimeDelta::from_secs(20);

/// `kStaleBluetoothDeviceTimeout / 4`: how often the stale devices are checked.
const STALE_BLUETOOTH_DEVICE_CHECK_INTERVAL: TimeDelta =
    TimeDelta::from_micros(STALE_BLUETOOTH_DEVICE_TIMEOUT.in_micros() / 4);

const START_DISCOVERY_RESULT: &str =
    "Nearby.Connections.Bluetooth.ClassicMedium.StartDiscovery.Result";
const STOP_DISCOVERY_RESULT: &str =
    "Nearby.Connections.Bluetooth.ClassicMedium.StopDiscovery.Result";
const CONNECT_TO_SERVICE_RESULT: &str =
    "Nearby.Connections.Bluetooth.ClassicMedium.ConnectToService.Result";
const CONNECT_TO_SERVICE_DURATION: &str =
    "Nearby.Connections.Bluetooth.ClassicMedium.ConnectToService.Duration";
const LISTEN_FOR_SERVICE_RESULT: &str =
    "Nearby.Connections.Bluetooth.ClassicMedium.ListenForService.Result";

/// `api::BluetoothClassicMedium::DeviceCallback`: a callback that gets a device
/// of the medium. The device is the same object on every call, so a caller may
/// keep it.
pub type DeviceCallback = Rc<dyn Fn(&Rc<BluetoothDevice>)>;

/// `api::BluetoothClassicMedium::DiscoveryCallback`.
#[derive(Clone)]
pub struct DiscoveryCallback {
    /// `device_discovered_cb`.
    pub device_discovered_cb: DeviceCallback,
    /// `device_name_changed_cb`.
    pub device_name_changed_cb: DeviceCallback,
    /// `device_lost_cb`.
    pub device_lost_cb: DeviceCallback,
}

/// `api::BluetoothClassicMedium::Observer`. Its header is not in the source
/// tree, so it is a marker trait here.
pub trait Observer {}

/// The `bluetooth::mojom::ConnectToServiceResult` parts that the medium uses.
pub struct ConnectToServiceResult {
    /// `socket`: the `bluetooth::mojom::Socket` remote.
    pub socket: Box<dyn BluetoothSocketRemote>,
    /// `receive_stream`.
    pub receive_stream: DataPipeConsumer,
    /// `send_stream`.
    pub send_stream: DataPipeProducer,
}

/// The `bluetooth::mojom::DiscoverySession` remote, for the calls that the
/// medium makes on it.
pub trait DiscoverySessionRemote {
    /// `Stop(&success)`. Returns the result of the message, and then the value
    /// that `success` was set to.
    fn stop(&self) -> (bool, bool);

    /// `set_disconnect_handler(handler)`. The handler runs once, if the
    /// adapter drops the session.
    fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>);
}

/// The `bluetooth::mojom::Adapter` calls of the medium, in their synchronous
/// form. Each `None` means that the call failed.
pub trait AdapterSync {
    /// `AddObserver(observer)`. The adapter keeps the observer only while the
    /// medium keeps it alive.
    fn add_observer(&self, observer: Weak<dyn AdapterObserver>) -> bool;

    /// `StartDiscoverySession(client_name, &session)`. `None` if the session is
    /// not valid.
    fn start_discovery_session(&self, client_name: &str)
        -> Option<Box<dyn DiscoverySessionRemote>>;

    /// `ConnectToServiceInsecurely(address, uuid, &result)`.
    fn connect_to_service_insecurely(
        &self,
        address: &str,
        service_uuid: &BluetoothUuid,
    ) -> Option<ConnectToServiceResult>;

    /// `CreateRfcommServiceInsecurely(name, uuid, &server_socket)`.
    fn create_rfcomm_service_insecurely(
        &self,
        service_name: &str,
        service_uuid: &BluetoothUuid,
    ) -> Option<Rc<dyn ServerSocketRemote>>;
}

/// `nearby::chrome::BluetoothClassicMedium`.
///
/// Callers keep references to the devices that the medium returns. The
/// devices are never freed while the medium is alive, so they are `Rc` here.
pub struct BluetoothClassicMedium {
    inner: Rc<Inner>,
}

/// The state of [`BluetoothClassicMedium`], which the adapter observer and the
/// timer reach through a `Weak`.
struct Inner {
    /// `this`, for the observer and the timer.
    this: Weak<Inner>,
    /// `adapter_`.
    adapter: Rc<dyn AdapterSync>,
    /// `features::IsNearbyBluetoothClassicScanningEnabled()` reads this list.
    features: Rc<RefCell<FeatureList>>,
    /// The queue of the medium, which also tells the time.
    task_queue: TaskQueue,
    /// The UMA histograms that this file records to.
    histograms: Histograms,
    /// `adapter_observer_`: set only during active discovery. Dropping it stops
    /// the adapter from sending events to the medium.
    adapter_observer: RefCell<Option<Rc<ObserverReceiver>>>,
    /// `discovery_callback_`: set only during active discovery.
    discovery_callback: RefCell<Option<DiscoveryCallback>>,
    /// `discovery_session_`: set only during active discovery.
    discovery_session: RefCell<Option<Box<dyn DiscoverySessionRemote>>>,
    /// `discovered_bluetooth_devices_map_`, keyed by MAC address. Entries are
    /// never removed, so the devices that callers hold stay valid.
    discovered_bluetooth_devices: RefCell<BTreeMap<String, Rc<BluetoothDevice>>>,
    /// `stale_bluetooth_device_timer_` is running. `Reset()` starts it, and
    /// `Stop()` clears it.
    stale_timer_running: Cell<bool>,
    /// The task of the next run of the stale timer, if one is pending.
    stale_timer_task: Cell<Option<TaskId>>,
}

/// Which callback a device event runs, decided under the device lock in C++ and
/// run after it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CallbackType {
    None,
    Discovered,
    NameChanged,
}

/// The `AdapterObserver` of the medium. It holds the medium weakly, so that the
/// adapter's references do not keep it alive.
struct ObserverReceiver {
    medium: Weak<Inner>,
}

impl AdapterObserver for ObserverReceiver {
    fn present_changed(&self, present: bool) {
        if let Some(medium) = self.medium.upgrade() {
            medium.present_changed(present);
        }
    }

    fn powered_changed(&self, powered: bool) {
        if let Some(medium) = self.medium.upgrade() {
            medium.powered_changed(powered);
        }
    }

    fn discoverable_changed(&self, discoverable: bool) {
        if let Some(medium) = self.medium.upgrade() {
            medium.discoverable_changed(discoverable);
        }
    }

    fn discovering_changed(&self, discovering: bool) {
        if let Some(medium) = self.medium.upgrade() {
            medium.discovering_changed(discovering);
        }
    }

    fn device_added(&self, device: DeviceInfo) {
        if let Some(medium) = self.medium.upgrade() {
            medium.device_added(device);
        }
    }

    fn device_changed(&self, device: DeviceInfo) {
        if let Some(medium) = self.medium.upgrade() {
            medium.device_changed(device);
        }
    }

    fn device_removed(&self, device: DeviceInfo) {
        if let Some(medium) = self.medium.upgrade() {
            medium.device_removed(device);
        }
    }
}

/// A `DeviceInfo` with the default fields, as `DeviceInfo::New()` makes it.
fn default_device_info(address: &str) -> DeviceInfo {
    DeviceInfo {
        address: address.to_owned(),
        ..DeviceInfo::default()
    }
}

impl BluetoothClassicMedium {
    /// `BluetoothClassicMedium(adapter)`. The C++ check that the adapter is
    /// bound is not needed, since the adapter is always given here.
    pub fn new(
        adapter: Rc<dyn AdapterSync>,
        features: Rc<RefCell<FeatureList>>,
        task_queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self {
            inner: Rc::new_cyclic(|this| Inner {
                this: this.clone(),
                adapter,
                features,
                task_queue,
                histograms,
                adapter_observer: RefCell::new(None),
                discovery_callback: RefCell::new(None),
                discovery_session: RefCell::new(None),
                discovered_bluetooth_devices: RefCell::new(BTreeMap::new()),
                stale_timer_running: Cell::new(false),
                stale_timer_task: Cell::new(None),
            }),
        }
    }

    /// `StartDiscovery(discovery_callback)`.
    pub fn start_discovery(&self, discovery_callback: DiscoveryCallback) -> bool {
        self.inner.start_discovery(discovery_callback)
    }

    /// `StopDiscovery()`.
    pub fn stop_discovery(&self) -> bool {
        self.inner.stop_discovery()
    }

    /// `ConnectToService(remote_device, service_uuid, cancellation_flag)`.
    pub fn connect_to_service(
        &self,
        remote_device: &Rc<BluetoothDevice>,
        service_uuid: &str,
        cancellation_flag: Option<&CancellationFlag>,
    ) -> Option<BluetoothSocket> {
        let inner = &self.inner;
        if cancellation_flag.is_some_and(CancellationFlag::cancelled) {
            return None;
        }

        let address = remote_device.get_mac_address();

        let start_time = inner.task_queue.now_ticks();
        let result = inner
            .adapter
            .connect_to_service_insecurely(&address, &BluetoothUuid::new(service_uuid));

        match result {
            Some(result) => {
                inner.log_connect_to_service_duration(inner.task_queue.now_ticks() - start_time);
                inner.record_bool(CONNECT_TO_SERVICE_RESULT, true);
                Some(BluetoothSocket::new_with_remote_device(
                    remote_device.clone(),
                    result.socket,
                    result.receive_stream,
                    result.send_stream,
                    inner.task_queue.clone(),
                    inner.histograms.clone(),
                ))
            }
            None => {
                inner.record_bool(CONNECT_TO_SERVICE_RESULT, false);
                None
            }
        }
    }

    /// `ListenForService(service_name, service_uuid)`.
    pub fn listen_for_service(
        &self,
        service_name: &str,
        service_uuid: &str,
    ) -> Option<BluetoothServerSocket> {
        let inner = &self.inner;
        let server_socket = inner
            .adapter
            .create_rfcomm_service_insecurely(service_name, &BluetoothUuid::new(service_uuid));

        match server_socket {
            Some(server_socket) => {
                inner.record_bool(LISTEN_FOR_SERVICE_RESULT, true);
                Some(BluetoothServerSocket::new(
                    server_socket,
                    inner.task_queue.clone(),
                    inner.histograms.clone(),
                ))
            }
            None => {
                inner.record_bool(LISTEN_FOR_SERVICE_RESULT, false);
                None
            }
        }
    }

    /// `CreatePairing(remote_device)`. The C++ returns `nullptr` after a
    /// `NOTIMPLEMENTED()`, and no `api::BluetoothPairing` is in the tree, so no
    /// pairing is ever returned.
    pub fn create_pairing(&self, _remote_device: &Rc<BluetoothDevice>) -> Option<Infallible> {
        None
    }

    /// `GetRemoteDevice(mac_address)`. Never fails: a device that was not
    /// discovered is added as a placeholder, which later discovery events fill
    /// in.
    pub fn get_remote_device(&self, mac_address: &str) -> Rc<BluetoothDevice> {
        let mut devices = self.inner.discovered_bluetooth_devices.borrow_mut();
        if let Some(device) = devices.get(mac_address) {
            return device.clone();
        }
        // Nearby Connections is connecting to a device that is not discoverable,
        // so its BluetoothDevice is a placeholder for ConnectToService().
        let device = Rc::new(BluetoothDevice::new(default_device_info(mac_address), None));
        devices.insert(mac_address.to_owned(), device.clone());
        device
    }

    /// `AddObserver(observer)`. Empty, as the C++ body is.
    pub fn add_observer(&self, _observer: &dyn Observer) {}

    /// `RemoveObserver(observer)`. Empty, as the C++ body is.
    pub fn remove_observer(&self, _observer: &dyn Observer) {}
}

impl Inner {
    /// `base::UmaHistogramBoolean()`: records 1 for success, else 0.
    fn record_bool(&self, name: &str, success: bool) {
        self.histograms.record(name, i64::from(success));
    }

    /// `LogConnectToServiceDuration()`: `base::UmaHistogramTimes()` records
    /// milliseconds.
    fn log_connect_to_service_duration(&self, duration: TimeDelta) {
        self.histograms
            .record(CONNECT_TO_SERVICE_DURATION, duration.in_millis());
    }

    /// `StartDiscovery()`.
    fn start_discovery(&self, discovery_callback: DiscoveryCallback) -> bool {
        if !is_nearby_bluetooth_classic_scanning_enabled(&self.features.borrow()) {
            return false;
        }

        if self.adapter_observer.borrow().is_some()
            && self.discovery_callback.borrow().is_some()
            && self.discovery_session.borrow().is_some()
        {
            self.record_bool(START_DISCOVERY_RESULT, true);
            return true;
        }

        let receiver = Rc::new(ObserverReceiver {
            medium: self.this.clone(),
        });
        let observer_weak = Rc::downgrade(&receiver);
        let old_receiver = self.adapter_observer.replace(Some(receiver));
        drop(old_receiver);
        if !self.adapter.add_observer(observer_weak) {
            // The receiver is dropped after the RefCell is released.
            let dropped = self.adapter_observer.replace(None);
            drop(dropped);
            self.record_bool(START_DISCOVERY_RESULT, false);
            return false;
        }

        let Some(session) = self.adapter.start_discovery_session(SCAN_CLIENT_NAME) else {
            let dropped = self.adapter_observer.replace(None);
            drop(dropped);
            self.record_bool(START_DISCOVERY_RESULT, false);
            return false;
        };

        // Do not clear the devices, because callers keep pointers to them across
        // discovery sessions. Clear their discovery times instead, so that the
        // devices that the new session sees fire device_discovered_cb.
        for device in self.discovered_bluetooth_devices.borrow().values() {
            device.clear_last_discovered_time();
        }

        let medium = self.this.clone();
        session.set_disconnect_handler(Box::new(move || {
            if let Some(medium) = medium.upgrade() {
                medium.discovering_changed(false);
            }
        }));

        let old_session = self.discovery_session.replace(Some(session));
        let old_callback = self.discovery_callback.replace(Some(discovery_callback));
        drop(old_session);
        drop(old_callback);
        self.reset_stale_timer();
        self.record_bool(START_DISCOVERY_RESULT, true);
        true
    }

    /// `StopDiscovery()`. Keeps the devices, so their pointers stay valid.
    fn stop_discovery(&self) -> bool {
        let session = self.discovery_session.take();
        let mut stop_discovery_success = true;
        if let Some(session) = &session {
            let (message_success, success) = session.stop();
            stop_discovery_success = success && message_success;
        }

        // The observer and the callback are dropped in the order of the C++ code.
        // Each is taken out of its cell before it is dropped, because dropping
        // can run code of the caller.
        let observer = self.adapter_observer.take();
        drop(observer);
        let callback = self.discovery_callback.take();
        drop(callback);
        drop(session);
        self.stop_stale_timer();

        self.record_bool(STOP_DISCOVERY_RESULT, stop_discovery_success);
        stop_discovery_success
    }

    /// `PresentChanged(present)`: stops discovery when the adapter is not present.
    fn present_changed(&self, present: bool) {
        if !present {
            self.stop_discovery();
        }
    }

    /// `PoweredChanged(powered)`: stops discovery when the adapter is not powered.
    fn powered_changed(&self, powered: bool) {
        if !powered {
            self.stop_discovery();
        }
    }

    /// `DiscoverableChanged(discoverable)`. Does nothing, since the medium does
    /// not manage the discoverable state. The C++ logs `NOTIMPLEMENTED()` here.
    fn discoverable_changed(&self, _discoverable: bool) {}

    /// `DiscoveringChanged(discovering)`: stops discovery when the adapter stops
    /// discovering.
    fn discovering_changed(&self, discovering: bool) {
        if !discovering {
            self.stop_discovery();
        }
    }

    /// Whether the observer events are handled: discovery is active.
    fn is_discovering(&self) -> bool {
        self.adapter_observer.borrow().is_some()
            && self.discovery_callback.borrow().is_some()
            && self.discovery_session.borrow().is_some()
    }

    /// `DeviceAdded(device)`. A device with no name is a BLE advertisement, which
    /// this medium does not report.
    fn device_added(&self, device: DeviceInfo) {
        if !self.is_discovering() {
            return;
        }

        // A BT Classic device always has a name. BLE advertisements may not,
        // since they are reported by BleMedium.
        let Some(name) = device.name.clone() else {
            return;
        };

        let mut callback_type = CallbackType::None;
        let address = device.address.clone();
        let now = self.task_queue.now_ticks();
        let target = {
            let mut devices = self.discovered_bluetooth_devices.borrow_mut();
            match devices.get(&address).cloned() {
                Some(target) => {
                    if target.get_last_discovered_time().is_some() {
                        let name_changed = name != target.get_name();
                        target.update_device(device, Some(now));
                        if name_changed {
                            callback_type = CallbackType::NameChanged;
                        }
                    } else {
                        // The entry is a GetRemoteDevice() placeholder, or it was
                        // lost in an earlier session. Report it as discovered, so
                        // that the caller registers it.
                        target.update_device(device, Some(now));
                        callback_type = CallbackType::Discovered;
                    }
                    target
                }
                None => {
                    let target = Rc::new(BluetoothDevice::new(device, Some(now)));
                    devices.insert(address, target.clone());
                    callback_type = CallbackType::Discovered;
                    target
                }
            }
        };

        // The callbacks run without the device map borrowed, since they may call
        // GetRemoteDevice().
        let callbacks = self.discovery_callback.borrow().clone();
        let Some(callbacks) = callbacks else {
            return;
        };
        match callback_type {
            CallbackType::Discovered => (callbacks.device_discovered_cb)(&target),
            CallbackType::NameChanged => (callbacks.device_name_changed_cb)(&target),
            CallbackType::None => {}
        }
    }

    /// `DeviceChanged(device)`: the same as `DeviceAdded`.
    fn device_changed(&self, device: DeviceInfo) {
        self.device_added(device);
    }

    /// `DeviceRemoved(device)`. Clears the discovery time of the device, instead of
    /// removing it, so that the pointers that callers hold stay valid.
    fn device_removed(&self, device: DeviceInfo) {
        if !self.is_discovering() {
            return;
        }

        let removed = {
            let devices = self.discovered_bluetooth_devices.borrow();
            let Some(target) = devices.get(&device.address) else {
                return;
            };
            if target.get_last_discovered_time().is_none() {
                return;
            }
            target.clear_last_discovered_time();
            target.clone()
        };

        let callbacks = self.discovery_callback.borrow().clone();
        if let Some(callbacks) = callbacks {
            (callbacks.device_lost_cb)(&removed);
        }
    }

    /// `RemoveStaleBluetoothDevices()`: marks the devices lost that have had no
    /// event for [`STALE_BLUETOOTH_DEVICE_TIMEOUT`].
    fn remove_stale_bluetooth_devices(&self) {
        let earliest_acceptable_discovery_time =
            self.task_queue.now_ticks() - STALE_BLUETOOTH_DEVICE_TIMEOUT;
        let mut stale_devices = Vec::new();
        {
            let devices = self.discovered_bluetooth_devices.borrow();
            for device in devices.values() {
                let Some(last_discovered_time) = device.get_last_discovered_time() else {
                    continue;
                };
                if last_discovered_time < earliest_acceptable_discovery_time {
                    device.clear_last_discovered_time();
                    stale_devices.push(device.clone());
                }
            }
        }

        for device in stale_devices {
            // A callback may stop discovery, which clears the callbacks.
            let callbacks = self.discovery_callback.borrow().clone();
            let Some(callbacks) = callbacks else {
                break;
            };
            (callbacks.device_lost_cb)(&device);
        }
    }

    /// `stale_bluetooth_device_timer_.Reset()`: starts the timer.
    fn reset_stale_timer(&self) {
        self.stale_timer_running.set(true);
        self.arm_stale_timer();
    }

    /// `stale_bluetooth_device_timer_.Stop()`.
    fn stop_stale_timer(&self) {
        self.stale_timer_running.set(false);
        if let Some(task) = self.stale_timer_task.take() {
            self.task_queue.cancel(task);
        }
    }

    /// Posts the next run of the stale timer, replacing any pending run.
    fn arm_stale_timer(&self) {
        if let Some(task) = self.stale_timer_task.take() {
            self.task_queue.cancel(task);
        }
        let medium = self.this.clone();
        let task = self
            .task_queue
            .post_delayed(STALE_BLUETOOTH_DEVICE_CHECK_INTERVAL, move || {
                let Some(medium) = medium.upgrade() else {
                    return;
                };
                medium.stale_timer_task.set(None);
                medium.remove_stale_bluetooth_devices();
                // The callbacks may have stopped the timer. A stopped timer does not
                // run again.
                if medium.stale_timer_running.get() {
                    medium.arm_stale_timer();
                }
            });
        self.stale_timer_task.set(Some(task));
    }
}
