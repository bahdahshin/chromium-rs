// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The Mojo `bluetooth::Adapter`, ported from `device/bluetooth/adapter.{h,cc}`,
//! in part.
//!
//! The class forwards the requests of a Mojo client to the platform adapter
//! ([`BluetoothAdapter`]) and sends the adapter's changes to the client's
//! observers. It is shared as an `Rc`. The platform adapter reaches it through a
//! forwarder that holds only a weak pointer, so the platform does not keep the
//! Mojo adapter alive.
//!
//! Replies that the platform gives during a call are posted to the task queue.
//! In C++ a Mojo reply is a message, so it arrives after the call returns, and
//! the platform adapter is not borrowed while the client runs.
//!
//! The requests that create a device connection, a service socket or a local
//! GATT service are not here yet, see `lib.rs`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_mojom::bindings::{self, PendingRemote, RemoteSet};
use chromium_mojom::device::bluetooth::public::mojom::adapter::{
    AdapterInfo, AdapterObserver, Advertisement as MojomAdvertisement, ConnectToServiceResult,
    DiscoverySession as MojomDiscoverySession,
};
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use crate::adapter::{BluetoothAdapter, SharedAdapter, WeakAdapter};
use crate::advertisement::Advertisement;
use crate::discovery::{SessionId, SessionRecord};
use crate::platform::{AdapterDevice, BluetoothRole, Observer, Platform};

/// The device calls that the Mojo adapter makes, besides [`AdapterDevice`].
pub trait MojoDevice: AdapterDevice {
    /// `Device::ConstructDeviceInfoStruct()`: the Mojo description of the device.
    fn device_info(&self) -> DeviceInfo;
    /// `GetInquiryRSSI()`: the RSSI of the last inquiry, if the device has one.
    fn inquiry_rssi(&self) -> Option<i16>;
    /// `IsGattServicesDiscoveryComplete()`: whether all services of the device,
    /// including SDP, are resolved.
    fn is_gatt_services_discovery_complete(&self) -> bool;
    /// `BluetoothDevice::ConnectToServiceInsecurely()`. `on_socket` gets the
    /// socket of the connection, and `on_error` the message of the failure. The
    /// device calls exactly one of them, or neither if the request is dropped.
    fn connect_to_service_insecurely(
        &self,
        service_uuid: &BluetoothUuid,
        on_socket: Box<dyn FnOnce(Rc<dyn BluetoothSocketOps>)>,
        on_error: Box<dyn FnOnce(String)>,
    );
}

/// The calls that the Mojo adapter makes on a `BluetoothSocket`. The platform
/// implements it for its socket type.
pub trait BluetoothSocketOps {
    /// `BluetoothSocket::Disconnect()`: closes the socket, then calls `callback`.
    fn disconnect(&self, callback: Box<dyn FnOnce()>);
}

/// The advertisement data that the Mojo adapter fills in before it registers an
/// advertisement. The platform implements it for its own data type.
pub trait AdvertisementDataBuilder: Sized {
    /// `Data(type)`: `ADVERTISEMENT_TYPE_PERIPHERAL` when `connectable`, and
    /// `ADVERTISEMENT_TYPE_BROADCAST` otherwise.
    fn new_for_type(connectable: bool) -> Self;
    /// `set_service_uuids()`: the canonical UUIDs.
    fn set_service_uuids(&mut self, uuids: Vec<String>);
    /// `set_service_data()`: the data of each canonical UUID.
    fn set_service_data(&mut self, data: BTreeMap<String, Vec<u8>>);
    /// `set_scan_response_data()`: the data of each AD type.
    fn set_scan_response_data(&mut self, data: BTreeMap<u8, Vec<u8>>);
}

/// The reply to `RegisterAdvertisement()`: the advertisement, or nothing.
type AdvertisementReply = Box<dyn FnOnce(Option<PendingRemote<dyn MojomAdvertisement>>)>;

/// The reply to `StartDiscoverySession()`: the session, or nothing.
type DiscoverySessionReply = Box<dyn FnOnce(Option<PendingRemote<dyn MojomDiscoverySession>>)>;

/// One of the two closures of a split reply, see [`split_reply`].
type ReplyFn<A> = Box<dyn Fn(A)>;

/// The AD type of "Service Data", which the scan response uses for a 16-bit
/// service id.
const SERVICE_DATA_AD_TYPE: u8 = 0x16;

/// Whether the build is for ChromeOS. This crate is built for Linux, so the
/// ChromeOS branch of `IsLeScatternetDualRoleSupported()` is not taken.
const IS_CHROMEOS: bool = false;

/// `bluetooth::Adapter`. It is shared as an `Rc`, see [`Adapter::new`].
pub struct Adapter<P: Platform + 'static>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    /// `adapter_`: the current Bluetooth adapter.
    pub(crate) adapter: SharedAdapter<P>,
    /// `observers_`: the adapter observers that listen to this service.
    pub(crate) observers: RemoteSet<dyn AdapterObserver>,
    /// `allowed_uuids_`: the UUIDs that untrusted clients may use, in canonical
    /// form. Set by [`Adapter::allow_connections_for_uuid`].
    pub(crate) allowed_uuids: RefCell<BTreeSet<String>>,
    /// The messages of `mojo::ReportBadMessage()`, in the order they were made.
    /// See [`Adapter::report_bad_message`].
    bad_messages: RefCell<Vec<String>>,
    /// The forwarder that the platform adapter notifies. It is kept so that the
    /// same `Rc` can be removed in `Drop`.
    pub(crate) forwarder: Rc<dyn Observer<P::Device>>,
    /// Used for the pipes of the objects that the adapter hands out, and for the
    /// replies.
    pub(crate) queue: TaskQueue,
    /// The adapter itself, for the callbacks that the platform calls later.
    pub(crate) weak_self: Weak<Self>,
    /// `connect_to_service_request_map_`: the pending `ConnectToServiceInsecurely`
    /// requests, by request id. See `mojo_service`.
    pub(crate) connect_requests: RefCell<BTreeMap<i32, ConnectRequest>>,
    /// `connect_to_service_requests_pending_discovery_`: the ids of the requests
    /// that wait for the service discovery of their device, oldest first.
    pub(crate) pending_discovery: RefCell<Vec<i32>>,
    /// `next_request_id_`.
    pub(crate) next_request_id: Cell<i32>,
    /// `uuid_to_local_gatt_service_map_`: the local GATT services that
    /// `CreateLocalGattService()` made, by canonical UUID. See `mojo_gatt`.
    pub(crate) local_gatt_services:
        RefCell<BTreeMap<String, Rc<crate::mojo_gatt::LocalService<P>>>>,
    /// The clock of the platform adapter. `time_requested` and the shutdown
    /// metrics read it, as C++ reads `base::Time::Now()`.
    pub(crate) clock: Rc<dyn Clock>,
}

/// A pending `ConnectToServiceInsecurely` request: `ConnectToServiceRequestDetails`.
/// The reply is posted when it is taken out of the map, see `mojo_service`.
pub(crate) struct ConnectRequest {
    /// `address`: the address that the client asked for, as given.
    pub(crate) address: String,
    /// `service_uuid`.
    pub(crate) service_uuid: BluetoothUuid,
    /// `time_requested`: when the client made the request. The shutdown metric
    /// measures the time since then.
    pub(crate) time_requested: Time,
    /// `callback`: the reply of the request.
    pub(crate) callback: Box<dyn FnOnce(Option<ConnectToServiceResult>)>,
}

/// Forwards the platform adapter's notifications to the Mojo adapter. It holds a
/// weak pointer, so the platform adapter does not keep the Mojo adapter alive.
struct Forwarder<P: Platform + 'static>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    target: Weak<Adapter<P>>,
}

impl<P: Platform + 'static> Observer<P::Device> for Forwarder<P>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    fn adapter_present_changed(&self, present: bool) {
        if let Some(adapter) = self.target.upgrade() {
            adapter
                .observers
                .call_all(move |o| o.present_changed(present));
        }
    }

    fn adapter_powered_changed(&self, powered: bool) {
        if let Some(adapter) = self.target.upgrade() {
            adapter
                .observers
                .call_all(move |o| o.powered_changed(powered));
        }
    }

    fn adapter_discoverable_changed(&self, discoverable: bool) {
        if let Some(adapter) = self.target.upgrade() {
            adapter
                .observers
                .call_all(move |o| o.discoverable_changed(discoverable));
        }
    }

    fn adapter_discovering_changed(&self, discovering: bool) {
        if let Some(adapter) = self.target.upgrade() {
            adapter
                .observers
                .call_all(move |o| o.discovering_changed(discovering));
        }
    }

    fn device_added(&self, device: &P::Device) {
        if let Some(adapter) = self.target.upgrade() {
            let info = device.device_info();
            adapter
                .observers
                .call_all(move |o| o.device_added(info.clone()));
        }
    }

    fn device_changed(&self, device: &P::Device) {
        if let Some(adapter) = self.target.upgrade() {
            adapter.on_device_changed_for_connect(device);
            let info = device.device_info();
            adapter
                .observers
                .call_all(move |o| o.device_changed(info.clone()));
        }
    }

    fn device_removed(&self, device: &P::Device) {
        if let Some(adapter) = self.target.upgrade() {
            adapter.on_device_removed_for_connect(device);
            let info = device.device_info();
            adapter
                .observers
                .call_all(move |o| o.device_removed(info.clone()));
        }
    }

    fn gatt_services_discovered(&self, device: &P::Device) {
        if let Some(adapter) = self.target.upgrade() {
            adapter.on_gatt_services_discovered_for_connect(device);
        }
    }
}

impl<P: Platform + 'static> Drop for Adapter<P>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    /// `Adapter::~Adapter()`: records the pending connects, then removes the
    /// forwarder. If the platform adapter is busy, the forwarder stays. It then
    /// holds a weak pointer that no longer upgrades, so it does nothing.
    fn drop(&mut self) {
        let now = self.clock.now();
        for request in self.connect_requests.borrow().values() {
            let waited = now - request.time_requested;
            uma_histogram_medium_times(
                "Bluetooth.Mojo.PendingConnectAtShutdown.DurationWaiting",
                waited,
            );
        }
        uma_histogram_counts100(
            "Bluetooth.Mojo.PendingConnectAtShutdown.NumberOfServiceDiscoveriesInProgress",
            self.pending_discovery.borrow().len(),
        );
        if let Ok(mut adapter) = self.adapter.try_borrow_mut() {
            adapter.remove_observer(&self.forwarder);
        }
    }
}

/// `base::UmaHistogramMediumTimes(name, latency)`. The latency is recorded in
/// milliseconds. The C++ buckets (1 ms to 3 minutes, 50 buckets) are not kept by
/// the stand-in histograms, which keep the raw sample.
fn uma_histogram_medium_times(name: &str, latency: TimeDelta) {
    chromeos_ash_s8::uma::uma_histogram_enumeration(name, latency.in_millis());
}

/// `base::UmaHistogramCounts100(name, sample)`. The C++ buckets (1 to 100, 50
/// buckets) are not kept by the stand-in histograms, which keep the raw sample.
fn uma_histogram_counts100(name: &str, sample: usize) {
    chromeos_ash_s8::uma::uma_histogram_enumeration(
        name,
        i64::try_from(sample).unwrap_or(i64::MAX),
    );
}

/// Makes a pipe whose receiver is owned by the pipe itself, as
/// `mojo::MakeSelfOwnedReceiver()` does: the receiver, and the object it
/// serves, live until the remote is dropped.
pub(crate) fn self_owned<T: ?Sized + 'static>(
    queue: &TaskQueue,
    target: Rc<T>,
) -> PendingRemote<T> {
    let (remote, receiver) = bindings::pipe::<T>(queue);
    let slot = Rc::new(RefCell::new(Some(receiver.bind(target))));
    let owner = slot.clone();
    if let Some(bound) = slot.borrow().as_ref() {
        // The handler runs once, when the remote is dropped. It takes the
        // receiver out, which ends the pipe.
        bound.set_disconnect_handler(move || {
            owner.borrow_mut().take();
        });
    }
    remote
}

impl<P: Platform + 'static> Adapter<P>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    /// `Adapter::Adapter()`. Adds the forwarder to the platform adapter.
    pub fn new(adapter: SharedAdapter<P>, queue: TaskQueue) -> Rc<Self> {
        let clock = adapter.borrow().clock.clone();
        let this = Rc::new_cyclic(|weak: &Weak<Self>| {
            let forwarder: Rc<dyn Observer<P::Device>> = Rc::new(Forwarder::<P> {
                target: weak.clone(),
            });
            Self {
                adapter: adapter.clone(),
                observers: RemoteSet::default(),
                allowed_uuids: RefCell::new(BTreeSet::new()),
                bad_messages: RefCell::new(Vec::new()),
                forwarder,
                queue,
                weak_self: weak.clone(),
                connect_requests: RefCell::new(BTreeMap::new()),
                pending_discovery: RefCell::new(Vec::new()),
                next_request_id: Cell::new(0),
                local_gatt_services: RefCell::new(BTreeMap::new()),
                clock,
            }
        });
        this.adapter
            .borrow_mut()
            .add_observer(this.forwarder.clone());
        this
    }

    /// `GetDevices()`: the description of each device of the platform adapter.
    pub fn get_devices(&self, callback: Box<dyn FnOnce(Vec<DeviceInfo>)>) {
        let devices: Vec<DeviceInfo> = self
            .adapter
            .borrow()
            .get_devices()
            .into_iter()
            .map(MojoDevice::device_info)
            .collect();
        callback(devices);
    }

    /// `GetInfo()`. The ChromeOS-only fields `floss` and
    /// `extended_advertisement_support` are left unset, as they are on Linux.
    pub fn get_info(&self, callback: Box<dyn FnOnce(AdapterInfo)>) {
        let adapter = self.adapter.borrow();
        let platform = adapter.platform();
        let info = AdapterInfo {
            address: platform.get_address(),
            name: platform.get_name(),
            system_name: adapter.get_system_name(),
            initialized: adapter.is_initialized(),
            present: platform.is_present(),
            powered: platform.is_powered(),
            discoverable: platform.is_discoverable(),
            discovering: platform.is_discovering(),
            ..AdapterInfo::default()
        };
        drop(adapter);
        callback(info);
    }

    /// `AddObserver()`.
    pub fn add_observer(
        &self,
        observer: PendingRemote<dyn AdapterObserver>,
        callback: Box<dyn FnOnce()>,
    ) {
        self.observers.add(observer);
        callback();
    }

    /// `AllowConnectionsForUuid()`: lets untrusted clients use `service_uuid`.
    pub fn allow_connections_for_uuid(&self, service_uuid: &BluetoothUuid) {
        self.allowed_uuids
            .borrow_mut()
            .insert(service_uuid.canonical_value().to_string());
    }

    /// `mojo::ReportBadMessage()`: records `reason`. The C++ also closes the
    /// client's pipe, which is not done here, see `lib.rs`.
    pub fn report_bad_message(&self, reason: &str) {
        self.bad_messages.borrow_mut().push(reason.to_string());
    }

    /// The reasons of the bad message reports so far, oldest first.
    pub fn bad_messages(&self) -> Vec<String> {
        self.bad_messages.borrow().clone()
    }

    /// `RegisterAdvertisement()`. A UUID that was not allowed is reported as a
    /// bad message, and the callback gets no advertisement.
    pub fn register_advertisement(
        &self,
        service_uuid: &UUID,
        service_data: Vec<u8>,
        use_scan_response: bool,
        connectable: bool,
        callback: AdvertisementReply,
    ) {
        let uuid = BluetoothUuid::new(service_uuid.uuid.as_bytes());
        if !self.allowed_uuids.borrow().contains(uuid.canonical_value()) {
            self.report_bad_message("RegisterAdvertisement called with unauthorized UUID.");
            callback(None);
            return;
        }

        let mut data = P::AdvertisementData::new_for_type(connectable);
        data.set_service_uuids(vec![uuid.value().to_string()]);
        if !use_scan_response {
            let mut service_data_map = BTreeMap::new();
            service_data_map.insert(uuid.value().to_string(), service_data);
            data.set_service_data(service_data_map);
        } else {
            // The platform API only takes a 16-bit service id. Its two bytes
            // come first, in little-endian order: bytes 2 and 3 of the 128-bit
            // UUID, reversed.
            let mut scan_response_data = Vec::with_capacity(service_data.len() + 2);
            if let Some(id_bytes) = uuid.get_bytes().get(2..4) {
                scan_response_data.extend(id_bytes.iter().rev());
            }
            scan_response_data.extend(service_data);
            let mut scan_response_map = BTreeMap::new();
            scan_response_map.insert(SERVICE_DATA_AD_TYPE, scan_response_data);
            data.set_scan_response_data(scan_response_map);
        }

        // The two closures share the callback; exactly one of them runs.
        let shared = Rc::new(RefCell::new(Some(callback)));
        let on_success = shared.clone();
        let on_error = shared;
        let queue = self.queue.clone();
        let success_queue = queue.clone();
        self.adapter
            .borrow_mut()
            .platform_mut()
            .register_advertisement(
                data,
                Box::new(move |advertisement: Rc<P::Advertisement>| {
                    let target: Rc<dyn MojomAdvertisement> =
                        Rc::new(Advertisement::new(advertisement));
                    let remote = self_owned(&success_queue, target);
                    if let Some(callback) = on_success.borrow_mut().take() {
                        success_queue.post(move || callback(Some(remote)));
                    }
                }),
                Box::new(move |error_code| {
                    // The C++ logs the error code here. Logging is not ported.
                    let _ = error_code;
                    if let Some(callback) = on_error.borrow_mut().take() {
                        queue.post(move || callback(None));
                    }
                }),
            );
    }

    /// `SetDiscoverable()`. The reply is true when the platform succeeds.
    pub fn set_discoverable(&self, discoverable: bool, callback: Box<dyn FnOnce(bool)>) {
        let (on_success, on_error) = split_reply(callback, self.queue.clone());
        self.adapter.borrow_mut().platform_mut().set_discoverable(
            discoverable,
            Box::new(move || on_success(true)),
            Box::new(move || on_error(false)),
        );
    }

    /// `SetName()`. The reply is true when the platform succeeds.
    pub fn set_name(&self, name: &str, callback: Box<dyn FnOnce(bool)>) {
        let (on_success, on_error) = split_reply(callback, self.queue.clone());
        self.adapter.borrow_mut().platform_mut().set_name(
            name,
            Box::new(move || on_success(true)),
            Box::new(move || on_error(false)),
        );
    }

    /// `StartDiscoverySession()`. The reply is the session, or nothing when the
    /// session cannot start.
    pub fn start_discovery_session(&self, client_name: &str, callback: DiscoverySessionReply) {
        let (on_success, on_error) = split_reply(callback, self.queue.clone());
        let weak = BluetoothAdapter::get_weak_ptr(&self.adapter);
        let queue = self.queue.clone();
        self.adapter.borrow_mut().start_discovery_session(
            client_name,
            Box::new(move |session: SessionId| {
                let target: Rc<dyn MojomDiscoverySession> = Rc::new(DiscoverySession::<P> {
                    adapter: weak,
                    session,
                    queue: queue.clone(),
                });
                on_success(Some(self_owned(&queue, target)));
            }),
            Box::new(move || on_error(None)),
        );
    }
}

impl<P: Platform + 'static> Adapter<P>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    /// `IsLeScatternetDualRoleSupported()`. The C++ answers `true` only when the
    /// build is for ChromeOS and the platform's roles include the central and
    /// peripheral role. Every other build answers `false`.
    pub fn is_le_scatternet_dual_role_supported(&self, callback: Box<dyn FnOnce(bool)>) {
        callback(self.le_scatternet_dual_role_supported(IS_CHROMEOS));
    }

    /// The answer of `IsLeScatternetDualRoleSupported()` for a build that is
    /// ChromeOS when `chromeos` is true. The platform's roles are read only then.
    fn le_scatternet_dual_role_supported(&self, chromeos: bool) -> bool {
        if !chromeos {
            return false;
        }
        self.adapter
            .borrow_mut()
            .platform_mut()
            .get_supported_roles()
            .iter()
            .any(|role| matches!(role, BluetoothRole::CentralPeripheral))
    }
}

/// Splits a reply so that exactly one of the two closures delivers it, and posts
/// the reply to the queue.
fn split_reply<A: 'static>(
    callback: Box<dyn FnOnce(A)>,
    queue: TaskQueue,
) -> (ReplyFn<A>, ReplyFn<A>) {
    let shared = Rc::new(RefCell::new(Some(callback)));
    let second = shared.clone();
    let post_first = queue.clone();
    let on_success: ReplyFn<A> = Box::new(move |value: A| {
        if let Some(callback) = shared.borrow_mut().take() {
            post_first.post(move || callback(value));
        }
    });
    let on_error: ReplyFn<A> = Box::new(move |value: A| {
        if let Some(callback) = second.borrow_mut().take() {
            queue.post(move || callback(value));
        }
    });
    (on_success, on_error)
}

/// `bluetooth::DiscoverySession`: the session of a `StartDiscoverySession()`
/// request. Dropping it stops the session, as the C++ session object does.
struct DiscoverySession<P: Platform + 'static>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    adapter: WeakAdapter<P>,
    session: SessionId,
    queue: TaskQueue,
}

impl<P: Platform + 'static> MojomDiscoverySession for DiscoverySession<P>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    fn is_active(&self, callback: Box<dyn FnOnce(bool)>) {
        let active = self.adapter.upgrade().is_some_and(|adapter| {
            adapter
                .borrow()
                .sessions
                .get(&self.session)
                .is_some_and(SessionRecord::is_active)
        });
        callback(active);
    }

    fn stop(&self, callback: Box<dyn FnOnce(bool)>) {
        let Some(adapter) = self.adapter.upgrade() else {
            callback(false);
            return;
        };
        let (on_success, on_error) = split_reply(callback, self.queue.clone());
        adapter.borrow_mut().stop_discovery_session(
            self.session,
            Box::new(move || on_success(true)),
            Box::new(move || on_error(false)),
        );
    }
}

impl<P: Platform + 'static> Drop for DiscoverySession<P>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    fn drop(&mut self) {
        let Some(adapter) = self.adapter.upgrade() else {
            return;
        };
        // A session that is still active is stopped. If the adapter is busy,
        // the session is left as it is.
        let Ok(mut adapter) = adapter.try_borrow_mut() else {
            return;
        };
        let active = adapter
            .sessions
            .get(&self.session)
            .is_some_and(SessionRecord::is_active);
        if active {
            adapter.stop_discovery_session(self.session, Box::new(|| {}), Box::new(|| {}));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Clock, TestClock};
    use chromium_mojom::bindings::{self, PendingRemote};
    use chromium_mojom::device::bluetooth::public::mojom::adapter::{
        AdapterObserver, DiscoverySession as MojomDiscoverySession,
    };
    use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
    use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;
    use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

    use super::Adapter;
    use crate::adapter::{BluetoothAdapter, SharedAdapter};
    use crate::platform::BluetoothRole;
    use crate::testing::{complete_next, FakeAdvertisementData, FakeDevice, FakePlatform, Request};

    /// `kKnownDeviceAddress`.
    const KNOWN_DEVICE_ADDRESS: &str = "00:00:00:00:01";
    /// `kServiceId`.
    const SERVICE_ID: &str = "0000abcd-0000-0000-0000-000000000001";
    /// `kDeviceServiceDataStr`.
    const SERVICE_DATA: &[u8] = b"ServiceData";

    struct Fixture {
        adapter: SharedAdapter<FakePlatform>,
        mojo: Rc<Adapter<FakePlatform>>,
        queue: TaskQueue,
    }

    /// The Mojo adapter over a fake platform. The replies are posted, so the
    /// tests run the queue before they look at them.
    fn fixture(platform: FakePlatform) -> Fixture {
        let queue = TaskQueue::default();
        let clock = TestClock::default();
        let adapter = Rc::new(RefCell::new(BluetoothAdapter::new(
            platform,
            Rc::new(clock) as Rc<dyn Clock>,
            queue.clone(),
        )));
        let mojo = Adapter::new(adapter.clone(), queue.clone());
        Fixture {
            adapter,
            mojo,
            queue,
        }
    }

    fn uuid(value: &str) -> UUID {
        UUID {
            uuid: value.to_string(),
        }
    }

    /// Calls `register_advertisement` for `SERVICE_ID` after allowing it, and
    /// returns whether the reply carried an advertisement.
    fn register(fixture: &Fixture, use_scan_response: bool, connectable: bool) -> Option<bool> {
        fixture
            .mojo
            .allow_connections_for_uuid(&BluetoothUuid::new(SERVICE_ID));
        let reply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        fixture.mojo.register_advertisement(
            &uuid(SERVICE_ID),
            SERVICE_DATA.to_vec(),
            use_scan_response,
            connectable,
            Box::new(move |advertisement| {
                *sink.borrow_mut() = Some(advertisement.is_some());
            }),
        );
        fixture.queue.run_until_idle();
        let result = *reply.borrow();
        result
    }

    fn registrations(fixture: &Fixture) -> Vec<FakeAdvertisementData> {
        fixture
            .adapter
            .borrow()
            .platform()
            .advertisement_registrations
            .borrow()
            .clone()
    }

    fn accepting_platform() -> FakePlatform {
        FakePlatform {
            present: true,
            advertisement_accepts: true,
            ..FakePlatform::default()
        }
    }

    /// `TestRegisterAdvertisement_Success`.
    #[test]
    fn test_register_advertisement_success() {
        let fixture = fixture(accepting_platform());
        assert_eq!(register(&fixture, false, false), Some(true));
        let data = registrations(&fixture);
        assert_eq!(data.len(), 1);
        assert_eq!(data[0].service_uuids, vec![SERVICE_ID.to_string()]);
        assert!(!data[0].connectable);
        assert_eq!(
            data[0].service_data.get(SERVICE_ID),
            Some(&SERVICE_DATA.to_vec())
        );
        assert!(data[0].scan_response_data.is_empty());
    }

    /// `TestRegisterAdvertisement_Error`. The platform refuses the registration,
    /// and the reply has no advertisement. The data that was passed is still
    /// checked, as in C++.
    #[test]
    fn test_register_advertisement_error() {
        let fixture = fixture(FakePlatform {
            present: true,
            ..FakePlatform::default()
        });
        assert_eq!(register(&fixture, false, false), Some(false));
        let data = registrations(&fixture);
        assert_eq!(data.len(), 1);
        assert_eq!(data[0].service_uuids, vec![SERVICE_ID.to_string()]);
        assert!(!data[0].connectable);
        assert_eq!(
            data[0].service_data.get(SERVICE_ID),
            Some(&SERVICE_DATA.to_vec())
        );
        assert!(data[0].scan_response_data.is_empty());
    }

    /// `TestRegisterAdvertisement_ScanResponseData`.
    #[test]
    fn test_register_advertisement_scan_response_data() {
        let fixture = fixture(accepting_platform());
        assert_eq!(register(&fixture, true, false), Some(true));
        let data = registrations(&fixture);
        assert_eq!(data[0].service_uuids, vec![SERVICE_ID.to_string()]);
        assert!(data[0].service_data.is_empty());
        let raw = data[0]
            .scan_response_data
            .get(&0x16)
            .cloned()
            .unwrap_or_default();
        // The first two bytes are the 16-bit id of the UUID, in little-endian
        // order.
        assert_eq!(raw.get(..2), Some(&[0xCD, 0xAB][..]));
        assert_eq!(raw.get(2..), Some(SERVICE_DATA));
    }

    /// `TestRegisterAdvertisement_NotConnectable`.
    #[test]
    fn test_register_advertisement_not_connectable() {
        let fixture = fixture(accepting_platform());
        assert_eq!(register(&fixture, false, false), Some(true));
        assert!(!registrations(&fixture)[0].connectable);
    }

    /// `TestRegisterAdvertisement_Connectable`.
    #[test]
    fn test_register_advertisement_connectable() {
        let fixture = fixture(accepting_platform());
        assert_eq!(register(&fixture, false, true), Some(true));
        assert!(registrations(&fixture)[0].connectable);
    }

    /// `TestRegisterAdvertisement_DisallowedUuid`: the reply is empty, the bad
    /// message is reported, and nothing is registered.
    #[test]
    fn test_register_advertisement_disallowed_uuid() {
        let fixture = fixture(accepting_platform());
        let reply = Rc::new(Cell::new(None));
        let sink = reply.clone();
        fixture.mojo.register_advertisement(
            &uuid(SERVICE_ID),
            SERVICE_DATA.to_vec(),
            false,
            false,
            Box::new(move |advertisement| sink.set(Some(advertisement.is_some()))),
        );
        fixture.queue.run_until_idle();
        assert_eq!(reply.get(), Some(false));
        assert_eq!(
            fixture.mojo.bad_messages(),
            vec!["RegisterAdvertisement called with unauthorized UUID.".to_string()]
        );
        assert!(registrations(&fixture).is_empty());
    }

    /// `TestIsLeScatternetDualRoleSupported_Suppported`, ChromeOS only in C++.
    /// The ChromeOS branch is run with `chromeos` set to true.
    #[test]
    fn test_is_le_scatternet_dual_role_supported_supported() {
        let fixture = fixture(FakePlatform {
            supported_roles: Some(vec![BluetoothRole::CentralPeripheral]),
            ..FakePlatform::default()
        });
        assert!(fixture.mojo.le_scatternet_dual_role_supported(true));
    }

    /// `TestIsLeScatternetDualRoleSupported_NotSupported`, ChromeOS only in C++.
    /// The ChromeOS branch is run with `chromeos` set to true.
    #[test]
    fn test_is_le_scatternet_dual_role_supported_not_supported() {
        let fixture = fixture(FakePlatform {
            supported_roles: Some(vec![BluetoothRole::Central, BluetoothRole::Peripheral]),
            ..FakePlatform::default()
        });
        assert!(!fixture.mojo.le_scatternet_dual_role_supported(true));
    }

    /// The build for Linux answers `false` without reading the roles, as the
    /// C++ does outside ChromeOS, even when the platform supports both roles.
    #[test]
    fn is_le_scatternet_dual_role_supported_is_false_off_chromeos() {
        let fixture = fixture(FakePlatform {
            supported_roles: Some(vec![BluetoothRole::CentralPeripheral]),
            ..FakePlatform::default()
        });
        let reply = Rc::new(Cell::new(None));
        let sink = reply.clone();
        fixture
            .mojo
            .is_le_scatternet_dual_role_supported(Box::new(move |supported| {
                sink.set(Some(supported))
            }));
        assert_eq!(reply.get(), Some(false));
    }

    /// `GetInfo()`, derived from adapter.cc: the fields come from the platform.
    #[test]
    fn get_info_reports_the_platform_state() {
        let fixture = fixture(FakePlatform {
            present: true,
            address: String::from("AA:BB:CC:DD:EE:FF"),
            name: String::from("Name"),
            discoverable: true,
            ..FakePlatform::default()
        });
        let info = Rc::new(RefCell::new(None));
        let sink = info.clone();
        fixture.mojo.get_info(Box::new(move |adapter_info| {
            *sink.borrow_mut() = Some(adapter_info);
        }));
        let info = info.borrow().clone().expect("GetInfo replies at once");
        assert_eq!(info.address, "AA:BB:CC:DD:EE:FF");
        assert_eq!(info.name, "Name");
        assert!(info.present);
        assert!(info.initialized);
        assert!(info.discoverable);
        assert!(!info.powered);
        assert!(!info.discovering);
        assert!(!info.floss);
        assert!(!info.extended_advertisement_support);
    }

    /// `GetDevices()`, derived from adapter.cc: one entry per device.
    #[test]
    fn get_devices_describes_each_device() {
        let fixture = fixture(FakePlatform {
            present: true,
            ..FakePlatform::default()
        });
        let now = chromium_base::time::Time::default();
        fixture.adapter.borrow_mut().devices.insert(
            KNOWN_DEVICE_ADDRESS.to_string(),
            FakeDevice::new(KNOWN_DEVICE_ADDRESS, now),
        );
        let devices: Rc<RefCell<Vec<DeviceInfo>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = devices.clone();
        fixture.mojo.get_devices(Box::new(move |list| {
            *sink.borrow_mut() = list;
        }));
        let devices = devices.borrow();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].address, KNOWN_DEVICE_ADDRESS);
    }

    /// An observer that records the calls it gets.
    struct Recorder {
        calls: Rc<RefCell<Vec<String>>>,
    }

    impl AdapterObserver for Recorder {
        fn present_changed(&self, present: bool) {
            self.calls.borrow_mut().push(format!("present:{present}"));
        }
        fn powered_changed(&self, powered: bool) {
            self.calls.borrow_mut().push(format!("powered:{powered}"));
        }
        fn discoverable_changed(&self, discoverable: bool) {
            self.calls
                .borrow_mut()
                .push(format!("discoverable:{discoverable}"));
        }
        fn discovering_changed(&self, discovering: bool) {
            self.calls
                .borrow_mut()
                .push(format!("discovering:{discovering}"));
        }
        fn device_added(&self, device: DeviceInfo) {
            self.calls
                .borrow_mut()
                .push(format!("added:{}", device.address));
        }
        fn device_changed(&self, device: DeviceInfo) {
            self.calls
                .borrow_mut()
                .push(format!("changed:{}", device.address));
        }
        fn device_removed(&self, device: DeviceInfo) {
            self.calls
                .borrow_mut()
                .push(format!("removed:{}", device.address));
        }
    }

    /// `AddObserver()` and the forwarding of the platform's changes, derived
    /// from adapter.cc.
    #[test]
    fn observers_receive_the_adapter_changes() {
        let fixture = fixture(FakePlatform {
            present: true,
            ..FakePlatform::default()
        });
        let calls = Rc::new(RefCell::new(Vec::new()));
        let target: Rc<dyn AdapterObserver> = Rc::new(Recorder {
            calls: calls.clone(),
        });
        let (remote, receiver): (PendingRemote<dyn AdapterObserver>, _) =
            bindings::pipe::<dyn AdapterObserver>(&fixture.queue);
        let _receiver = receiver.bind(target);
        fixture.mojo.add_observer(remote, Box::new(|| {}));
        fixture
            .adapter
            .borrow()
            .notify_adapter_powered_changed(true);
        fixture.queue.run_until_idle();
        assert_eq!(calls.borrow().as_slice(), ["powered:true"]);
    }

    /// `StartDiscoverySession()`, derived from adapter.cc: the reply is a
    /// session that is active until it is stopped.
    #[test]
    fn start_discovery_session_replies_with_an_active_session() {
        let fixture = fixture(FakePlatform {
            present: true,
            ..FakePlatform::default()
        });
        let session: Rc<RefCell<Option<PendingRemote<dyn MojomDiscoverySession>>>> =
            Rc::new(RefCell::new(None));
        let sink = session.clone();
        fixture.mojo.start_discovery_session(
            "client",
            Box::new(move |pending| *sink.borrow_mut() = pending),
        );
        complete_next(&mut fixture.adapter.borrow_mut());
        fixture.queue.run_until_idle();
        let remote = session
            .borrow_mut()
            .take()
            .expect("the session is replied once the scan starts")
            .bind();

        let active = Rc::new(Cell::new(None));
        let sink = active.clone();
        remote.call(move |s| s.is_active(Box::new(move |a| sink.set(Some(a)))));
        fixture.queue.run_until_idle();
        assert_eq!(active.get(), Some(true));

        let stopped = Rc::new(Cell::new(None));
        let sink = stopped.clone();
        remote.call(move |s| s.stop(Box::new(move |ok| sink.set(Some(ok)))));
        fixture.queue.run_until_idle();
        // Removing the session stops the scan, which the platform reports.
        assert_eq!(
            complete_next(&mut fixture.adapter.borrow_mut()),
            Some(Request::Stop)
        );
        fixture.queue.run_until_idle();
        assert_eq!(stopped.get(), Some(true));

        let active_after = Rc::new(Cell::new(None));
        let sink = active_after.clone();
        remote.call(move |s| s.is_active(Box::new(move |a| sink.set(Some(a)))));
        fixture.queue.run_until_idle();
        assert_eq!(active_after.get(), Some(false));
    }
}
