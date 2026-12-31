// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The service requests of the Mojo `bluetooth::Adapter`, ported from
//! `device/bluetooth/adapter.cc`: `ConnectToServiceInsecurely`,
//! `CreateRfcommServiceInsecurely`, their replies, and the device notifications
//! that finish or fail the pending requests.
//!
//! A request waits in [`Adapter::connect_requests`] until its reply is taken out.
//! It waits in [`Adapter::pending_discovery`] while the service discovery of its
//! device runs. The reply is posted to the task queue, as the other replies of
//! the Mojo adapter are.
//!
//! The metric `Bluetooth.Linux.ConnectToServiceInsecurelyResult` is recorded
//! through `device-fido-s2`, which ports the result enum. The local GATT service
//! of `CreateLocalGattService()` and the device connection of `ConnectToDevice()`
//! are not here, see `lib.rs`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::{self, PendingRemote};
use chromium_mojom::device::bluetooth::public::mojom::adapter::{
    AcceptConnectionResult, ConnectToServiceResult, ServerSocket as MojomServerSocket,
    Socket as MojomSocket,
};
use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use device_fido_s2::bluez_metrics_recorder::{
    extract_result_from_error_string, record_connect_to_service_insecurely_result,
    ConnectToServiceInsecurelyResult,
};

use crate::adapter::ServiceOptions;
use crate::mojo_adapter::{
    self_owned, Adapter, AdvertisementDataBuilder, BluetoothSocketOps, ConnectRequest, MojoDevice,
};
use crate::platform::{AdapterDevice, Platform};

/// `kMojoReceivingPipeError`.
const MOJO_RECEIVING_PIPE_ERROR: &str = "Failed to create receiving DataPipe.";
/// `kMojoSendingPipeError`.
const MOJO_SENDING_PIPE_ERROR: &str = "Failed to create sending DataPipe.";
/// `kCannotConnectToDeviceError`.
const CANNOT_CONNECT_TO_DEVICE_ERROR: &str = "Cannot connect to device.";

/// The reply of `CreateRfcommServiceInsecurely()`: the server socket, or nothing.
type ServerSocketReply = Box<dyn FnOnce(Option<PendingRemote<dyn MojomServerSocket>>)>;

/// The capacity of each data pipe of a connection, in bytes. Mojo Core uses 64 kB
/// when the options of `mojo::CreateDataPipe()` are null, as the adapter passes.
const DATA_PIPE_CAPACITY: usize = 64 * 1024;

/// `bluetooth::Socket`: the Mojo socket of a connection. It keeps the two ends of
/// the data pipes that the client does not get.
struct SocketObject {
    socket: Rc<dyn BluetoothSocketOps>,
    /// The producer of the receive pipe. The adapter writes what the socket
    /// reads into it, once the platform does that.
    _receive_producer: bindings::DataPipeProducer,
    /// The consumer of the send pipe.
    _send_consumer: bindings::DataPipeConsumer,
}

impl MojomSocket for SocketObject {
    fn disconnect(&self, callback: Box<dyn FnOnce()>) {
        self.socket.disconnect(callback);
    }
}

/// `bluetooth::ServerSocket`: the Mojo listening socket of a
/// `CreateRfcommServiceInsecurely()` request.
///
/// `ServerSocket::Accept()` is in `device/bluetooth/server_socket.cc`, which is
/// not in this slice. This object replies with no connection to `accept`, and it
/// does not wait for one. See `lib.rs`.
struct ServerSocketObject {
    socket: Rc<dyn BluetoothSocketOps>,
}

impl MojomServerSocket for ServerSocketObject {
    fn accept(&self, callback: Box<dyn FnOnce(Option<AcceptConnectionResult>)>) {
        callback(None);
    }

    fn disconnect(&self, callback: Box<dyn FnOnce()>) {
        self.socket.disconnect(callback);
    }
}

impl<P: Platform + 'static> Adapter<P>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    /// `Adapter::ConnectToServiceInsecurely()`. A UUID that the client may not use
    /// is reported as a bad message, and the reply has no connection.
    ///
    /// A known device connects at once. An unknown device is connected first with
    /// the platform's `connect_device()`. The reply is posted to the task queue.
    pub fn connect_to_service_insecurely(
        &self,
        address: &str,
        service_uuid: &UUID,
        callback: Box<dyn FnOnce(Option<ConnectToServiceResult>)>,
    ) {
        let uuid = BluetoothUuid::new(service_uuid.uuid.as_bytes());
        if !self.allowed_uuids.borrow().contains(uuid.canonical_value()) {
            self.report_bad_message("ConnectToServiceInsecurely called with unauthorized UUID.");
            callback(None);
            return;
        }

        let request_id = self.next_request_id.get();
        self.next_request_id.set(request_id.wrapping_add(1));
        self.connect_requests.borrow_mut().insert(
            request_id,
            ConnectRequest {
                address: address.to_string(),
                service_uuid: uuid,
                time_requested: self.clock.now(),
                callback,
            },
        );

        {
            let adapter = self.adapter.borrow();
            if let Some(device) = adapter.get_device(address) {
                self.process_device_for_insecure_service_connection(request_id, device, false);
                return;
            }
        }

        // The device is neither discovered nor paired. Connect to it first.
        let on_device = self.weak_self.clone();
        let on_error = self.weak_self.clone();
        self.adapter.borrow_mut().platform_mut().connect_device(
            address,
            None,
            Box::new(move |device: &P::Device| {
                if let Some(this) = on_device.upgrade() {
                    this.on_device_fetched_for_insecure_service_connection(request_id, device);
                }
            }),
            Box::new(move |message: &str| {
                if let Some(this) = on_error.upgrade() {
                    this.on_connect_to_service_error(request_id, message);
                }
            }),
        );
    }

    /// `Adapter::OnDeviceFetchedForInsecureServiceConnection()`.
    fn on_device_fetched_for_insecure_service_connection(
        &self,
        request_id: i32,
        device: &P::Device,
    ) {
        self.process_device_for_insecure_service_connection(request_id, device, false);
    }

    /// `Adapter::ProcessDeviceForInsecureServiceConnection()`. A device that
    /// disconnected fails the request. A paired device, or one that is not
    /// connected, or one whose services are resolved, connects at once. Any other
    /// device waits in `pending_discovery` for its service discovery.
    ///
    /// # Panics
    ///
    /// Panics if `request_id` is not a pending request. This is the C++ `CHECK`.
    fn process_device_for_insecure_service_connection(
        &self,
        request_id: i32,
        device: &P::Device,
        disconnected: bool,
    ) {
        let service_uuid = match self.connect_requests.borrow().get(&request_id) {
            Some(request) => request.service_uuid.clone(),
            None => panic!("CHECK failed: the request {request_id} is not pending"),
        };

        if disconnected {
            self.execute_connect_to_service_callback(request_id, None);
            return;
        }

        if !device.is_paired()
            && device.is_connected()
            && !device.is_gatt_services_discovery_complete()
        {
            // The device was connected by `connect_device()`, but its services
            // are still being probed. Connecting now would fail with "in
            // progress", so the request waits for `GattServicesDiscovered()`.
            self.pending_discovery.borrow_mut().push(request_id);
            return;
        }

        let on_socket = self.weak_self.clone();
        let on_error = self.weak_self.clone();
        device.connect_to_service_insecurely(
            &service_uuid,
            Box::new(move |socket: Rc<dyn BluetoothSocketOps>| {
                if let Some(this) = on_socket.upgrade() {
                    this.on_connect_to_service(request_id, socket);
                }
            }),
            Box::new(move |message: String| {
                if let Some(this) = on_error.upgrade() {
                    this.on_connect_to_service_insecurely_error(request_id, &message);
                }
            }),
        );
    }

    /// `Adapter::ProcessPendingInsecureServiceConnectionRequest()`: processes each
    /// pending request of `device`, in order. The others keep their order.
    fn process_pending_insecure_service_connection_request(
        &self,
        device: &P::Device,
        disconnected: bool,
    ) {
        let address = device.address().to_string();
        // The list is taken out, so that no borrow is held while a request is
        // processed. Requests that are added meanwhile are kept after the others.
        let pending = std::mem::take(&mut *self.pending_discovery.borrow_mut());
        let mut kept = Vec::new();
        for request_id in pending {
            let same_address = match self.connect_requests.borrow().get(&request_id) {
                Some(request) => request.address == address,
                None => panic!("CHECK failed: the request {request_id} is not pending"),
            };
            if same_address {
                self.process_device_for_insecure_service_connection(
                    request_id,
                    device,
                    disconnected,
                );
            } else {
                kept.push(request_id);
            }
        }
        let mut pending = self.pending_discovery.borrow_mut();
        let added = std::mem::take(&mut *pending);
        pending.extend(kept);
        pending.extend(added);
    }

    /// The `DeviceChanged()` part of `Adapter::DeviceChanged()`. A device with no
    /// inquiry RSSI is no longer in range, so its pending requests fail. Paired
    /// devices never report a removal, so this is the signal for them.
    pub(crate) fn on_device_changed_for_connect(&self, device: &P::Device) {
        if device.inquiry_rssi().is_none() {
            self.process_pending_insecure_service_connection_request(device, true);
        }
    }

    /// The `DeviceRemoved()` part of `Adapter::DeviceRemoved()`. It fails the
    /// pending requests of the device first, then every other request for its
    /// address.
    pub(crate) fn on_device_removed_for_connect(&self, device: &P::Device) {
        self.process_pending_insecure_service_connection_request(device, true);

        let address = device.address().to_string();
        let request_ids: Vec<i32> = self
            .connect_requests
            .borrow()
            .iter()
            .filter(|(_, request)| request.address == address)
            .map(|(request_id, _)| *request_id)
            .collect();
        for request_id in request_ids {
            self.process_device_for_insecure_service_connection(request_id, device, true);
        }
    }

    /// The `GattServicesDiscovered()` part of `Adapter::GattServicesDiscovered()`.
    /// Once all the services of the device are resolved, its pending requests
    /// connect.
    pub(crate) fn on_gatt_services_discovered_for_connect(&self, device: &P::Device) {
        if device.is_gatt_services_discovery_complete() {
            self.process_pending_insecure_service_connection_request(device, false);
        }
    }

    /// `Adapter::OnConnectToService()`: makes the Mojo socket and the two data
    /// pipes of the connection, and replies with them.
    fn on_connect_to_service(&self, request_id: i32, socket: Rc<dyn BluetoothSocketOps>) {
        let (receive_producer, receive_consumer) = bindings::data_pipe(DATA_PIPE_CAPACITY);
        let (send_producer, send_consumer) = bindings::data_pipe(DATA_PIPE_CAPACITY);
        let target: Rc<dyn MojomSocket> = Rc::new(SocketObject {
            socket,
            _receive_producer: receive_producer,
            _send_consumer: send_consumer,
        });
        let pending_socket = self_owned(&self.queue, target);
        self.execute_connect_to_service_callback(
            request_id,
            Some(ConnectToServiceResult {
                socket: pending_socket,
                receive_stream: receive_consumer,
                send_stream: send_producer,
            }),
        );
        record_connect_to_service_insecurely_result(ConnectToServiceInsecurelyResult::Success);
    }

    /// `Adapter::OnConnectToServiceError()`: replies with no connection, then
    /// records the result of the failure. The C++ logs the message, which is not
    /// ported.
    fn on_connect_to_service_error(&self, request_id: i32, message: &str) {
        self.execute_connect_to_service_callback(request_id, None);

        let result = if let Some(result) = extract_result_from_error_string(message.as_bytes()) {
            result
        } else if message == MOJO_SENDING_PIPE_ERROR {
            ConnectToServiceInsecurelyResult::MojoSendingPipeError
        } else if message == MOJO_RECEIVING_PIPE_ERROR {
            ConnectToServiceInsecurelyResult::MojoReceivingPipeError
        } else if message == CANNOT_CONNECT_TO_DEVICE_ERROR {
            ConnectToServiceInsecurelyResult::CouldNotConnectError
        } else {
            ConnectToServiceInsecurelyResult::UnknownError
        };
        record_connect_to_service_insecurely_result(result);
    }

    /// `Adapter::OnConnectToServiceInsecurelyError()`. A request that is no longer
    /// pending is ignored, and recorded as `kDoesNotExistError`.
    fn on_connect_to_service_insecurely_error(&self, request_id: i32, message: &str) {
        if !self.connect_requests.borrow().contains_key(&request_id) {
            record_connect_to_service_insecurely_result(
                ConnectToServiceInsecurelyResult::DoesNotExistError,
            );
            return;
        }
        self.on_connect_to_service_error(request_id, message);
    }

    /// `Adapter::ExecuteConnectToServiceCallback()`. The request is taken out of
    /// the map first, and its reply is posted. A request that is no longer pending
    /// gets nothing, and the result is dropped.
    fn execute_connect_to_service_callback(
        &self,
        request_id: i32,
        result: Option<ConnectToServiceResult>,
    ) {
        let request = self.connect_requests.borrow_mut().remove(&request_id);
        if let Some(request) = request {
            let callback = request.callback;
            self.queue.post(move || callback(result));
        }
    }
}

impl<P: Platform + 'static> Adapter<P>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
    P::Socket: BluetoothSocketOps + 'static,
{
    /// `Adapter::CreateRfcommServiceInsecurely()`. A UUID that the client may not
    /// use is reported as a bad message, and the reply has no server socket.
    pub fn create_rfcomm_service_insecurely(
        &self,
        service_name: &str,
        service_uuid: &UUID,
        callback: ServerSocketReply,
    ) {
        let uuid = BluetoothUuid::new(service_uuid.uuid.as_bytes());
        if !self.allowed_uuids.borrow().contains(uuid.canonical_value()) {
            self.report_bad_message("CreateRfcommServiceInsecurely called with unauthorized UUID.");
            callback(None);
            return;
        }

        let options = ServiceOptions {
            channel: None,
            psm: None,
            name: Some(service_name.to_string()),
            require_authentication: Some(false),
        };
        // The two closures share the callback, and exactly one of them runs.
        let shared = Rc::new(RefCell::new(Some(callback)));
        let on_error = shared.clone();
        let on_success_queue = self.queue.clone();
        let on_error_queue = self.queue.clone();
        self.adapter
            .borrow_mut()
            .platform_mut()
            .create_rfcomm_service(
                uuid.canonical_value(),
                &options,
                Box::new(move |socket: Rc<P::Socket>| {
                    let socket: Rc<dyn BluetoothSocketOps> = socket;
                    let target: Rc<dyn MojomServerSocket> = Rc::new(ServerSocketObject { socket });
                    let remote = self_owned(&on_success_queue, target);
                    if let Some(callback) = shared.borrow_mut().take() {
                        on_success_queue.post(move || callback(Some(remote)));
                    }
                }),
                Box::new(move |_message: &str| {
                    // The C++ logs the message, which is not ported.
                    if let Some(callback) = on_error.borrow_mut().take() {
                        on_error_queue.post(move || callback(None));
                    }
                }),
            );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Clock, TestClock};
    use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;
    use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

    use super::*;
    use crate::adapter::{BluetoothAdapter, SharedAdapter};
    use crate::mojo_adapter::Adapter;
    use crate::testing::{FakeDevice, FakePlatform, FakeSocket, SocketAnswers};

    // The C++ addresses are `00:00:00:00:01` and `00:00:00:00:02`. A device lookup
    // takes a canonical six-octet address, which those are not, so the tests use
    // the same addresses with six octets.
    /// `kKnownDeviceAddress`.
    const KNOWN_DEVICE_ADDRESS: &str = "00:00:00:00:00:01";
    /// `kUnknownDeviceAddress`.
    const UNKNOWN_DEVICE_ADDRESS: &str = "00:00:00:00:00:02";
    /// `kServiceId`.
    const SERVICE_ID: &str = "0000abcd-0000-0000-0000-000000000001";
    /// `kServiceName`.
    const SERVICE_NAME: &str = "ServiceName";

    struct Fixture {
        adapter: SharedAdapter<FakePlatform>,
        mojo: Rc<Adapter<FakePlatform>>,
        queue: TaskQueue,
    }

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

    /// `AdapterTest::AllowConnectionsForUuid` for the service of the tests.
    fn allow(fixture: &Fixture) {
        fixture
            .mojo
            .allow_connections_for_uuid(&BluetoothUuid::new(SERVICE_ID));
    }

    /// A device of the test that has no inquiry RSSI yet.
    fn device(address: &str, connected: bool) -> Rc<FakeDevice> {
        let mut device = FakeDevice::new(address, chromium_base::time::Time::default());
        device.connected = connected;
        Rc::new(device)
    }

    /// Runs `ConnectToServiceInsecurely` for `address`, then runs the queue. The
    /// reply tells whether a connection came back.
    fn connect(fixture: &Fixture, address: &str) -> Option<bool> {
        let reply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        fixture.mojo.connect_to_service_insecurely(
            address,
            &uuid(SERVICE_ID),
            Box::new(move |result| {
                *sink.borrow_mut() = Some(result.is_some());
            }),
        );
        fixture.queue.run_until_idle();
        let result = *reply.borrow();
        result
    }

    /// A fixture whose adapter knows `KNOWN_DEVICE_ADDRESS`, and whose device
    /// answers `ConnectToServiceInsecurely()` with `answers`.
    fn known_device_fixture(answers: SocketAnswers) -> Fixture {
        let fixture = fixture(FakePlatform::default());
        let known = FakeDevice::new(KNOWN_DEVICE_ADDRESS, chromium_base::time::Time::default());
        known.connect_answers.replace(answers);
        fixture
            .adapter
            .borrow_mut()
            .devices
            .insert(KNOWN_DEVICE_ADDRESS.to_string(), known);
        allow(&fixture);
        fixture
    }

    /// The connection requests that the known device has received.
    fn known_device_requests(fixture: &Fixture) -> Vec<String> {
        fixture
            .adapter
            .borrow()
            .get_device(KNOWN_DEVICE_ADDRESS)
            .map(|device| device.connect_requests.borrow().clone())
            .unwrap_or_default()
    }

    /// Makes a fixture with an unknown device answered by `connect_device()`.
    fn unknown_device_platform(device: &Rc<FakeDevice>) -> FakePlatform {
        let platform = FakePlatform {
            present: true,
            ..FakePlatform::default()
        };
        platform
            .connect_device_answers
            .borrow_mut()
            .push_back(Ok(device.clone()));
        platform
    }

    /// `TestConnectToServiceInsecurely_DisallowedUuid`. The reply has no
    /// connection, and the bad message is recorded.
    #[test]
    fn test_connect_to_service_insecurely_disallowed_uuid() {
        let fixture = fixture(FakePlatform::default());
        let reply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        fixture.mojo.connect_to_service_insecurely(
            KNOWN_DEVICE_ADDRESS,
            &uuid(SERVICE_ID),
            Box::new(move |result| {
                *sink.borrow_mut() = Some(result.is_some());
            }),
        );
        assert_eq!(*reply.borrow(), Some(false));
        assert_eq!(
            fixture.mojo.bad_messages(),
            vec!["ConnectToServiceInsecurely called with unauthorized UUID.".to_string()]
        );
    }

    /// `TestConnectToServiceInsecurely_KnownDevice_Success`.
    #[test]
    fn test_connect_to_service_insecurely_known_device_success() {
        let fixture =
            known_device_fixture([Ok(Rc::new(FakeSocket::default()))].into_iter().collect());

        assert_eq!(connect(&fixture, KNOWN_DEVICE_ADDRESS), Some(true));
        assert_eq!(
            known_device_requests(&fixture),
            vec![SERVICE_ID.to_string()]
        );
    }

    /// `TestConnectToServiceInsecurely_KnownDevice_Error`.
    #[test]
    fn test_connect_to_service_insecurely_known_device_error() {
        let fixture = known_device_fixture([Err("Error".to_string())].into_iter().collect());

        assert_eq!(connect(&fixture, KNOWN_DEVICE_ADDRESS), Some(false));
    }

    /// `TestConnectToServiceInsecurely_UnknownDevice_Success_ServicesAlreadyResolved`.
    /// The device is connected by `connect_device()`, and its services are
    /// resolved, so the request connects at once.
    #[test]
    fn test_connect_to_service_insecurely_unknown_device_services_resolved() {
        let unknown = device(UNKNOWN_DEVICE_ADDRESS, true);
        unknown.discovery_answers.borrow_mut().push_back(true);
        unknown
            .connect_answers
            .borrow_mut()
            .push_back(Ok(Rc::new(FakeSocket::default())));
        let fixture = fixture(unknown_device_platform(&unknown));
        allow(&fixture);

        assert_eq!(connect(&fixture, UNKNOWN_DEVICE_ADDRESS), Some(true));
        assert_eq!(
            fixture
                .adapter
                .borrow()
                .platform()
                .connect_device_requests
                .borrow()
                .clone(),
            vec![UNKNOWN_DEVICE_ADDRESS.to_string()]
        );
        assert_eq!(
            *unknown.connect_requests.borrow(),
            vec![SERVICE_ID.to_string()]
        );
    }

    /// `TestConnectToServiceInsecurely_UnknownDevice_Success_WaitForServicesToResolve`.
    /// The first check finds the services unresolved, so the request waits. A
    /// later notification that they are resolved makes it connect.
    #[test]
    fn test_connect_to_service_insecurely_unknown_device_wait_for_services() {
        let unknown = device(UNKNOWN_DEVICE_ADDRESS, true);
        unknown.discovery_answers.borrow_mut().push_back(false);
        unknown.discovery_default.set(true);
        unknown
            .connect_answers
            .borrow_mut()
            .push_back(Ok(Rc::new(FakeSocket::default())));
        let fixture = fixture(unknown_device_platform(&unknown));
        allow(&fixture);

        let reply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        fixture.mojo.connect_to_service_insecurely(
            UNKNOWN_DEVICE_ADDRESS,
            &uuid(SERVICE_ID),
            Box::new(move |result| {
                *sink.borrow_mut() = Some(result.is_some());
            }),
        );
        fixture.queue.run_until_idle();
        assert_eq!(*reply.borrow(), None);
        assert!(unknown.connect_requests.borrow().is_empty());

        // The notification is posted, as the C++ test does.
        let forwarder = fixture.mojo.forwarder.clone();
        let notified = unknown.clone();
        fixture
            .queue
            .post(move || forwarder.gatt_services_discovered(&notified));
        fixture.queue.run_until_idle();
        assert_eq!(*reply.borrow(), Some(true));
        assert_eq!(
            *unknown.connect_requests.borrow(),
            vec![SERVICE_ID.to_string()]
        );
    }

    /// `TestConnectToServiceInsecurely_UnknownDevice_Failure_WaitForServicesToResolve_DeviceRemoved`.
    #[test]
    fn test_connect_to_service_insecurely_unknown_device_removed_while_waiting() {
        let unknown = device(UNKNOWN_DEVICE_ADDRESS, true);
        let fixture = fixture(unknown_device_platform(&unknown));
        allow(&fixture);

        let reply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        fixture.mojo.connect_to_service_insecurely(
            UNKNOWN_DEVICE_ADDRESS,
            &uuid(SERVICE_ID),
            Box::new(move |result| {
                *sink.borrow_mut() = Some(result.is_some());
            }),
        );
        // The services are not resolved, so the request waits.
        fixture.queue.run_until_idle();
        assert_eq!(*reply.borrow(), None);

        fixture.mojo.forwarder.device_removed(&unknown);
        fixture.queue.run_until_idle();
        assert_eq!(*reply.borrow(), Some(false));
    }

    /// `TestConnectToServiceInsecurely_UnknownDevice_Failure_WaitForServicesToResolve_DeviceChangedWithNoRssi`.
    #[test]
    fn test_connect_to_service_insecurely_unknown_device_changed_without_rssi() {
        let unknown = device(UNKNOWN_DEVICE_ADDRESS, true);
        let fixture = fixture(unknown_device_platform(&unknown));
        allow(&fixture);

        let reply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        fixture.mojo.connect_to_service_insecurely(
            UNKNOWN_DEVICE_ADDRESS,
            &uuid(SERVICE_ID),
            Box::new(move |result| {
                *sink.borrow_mut() = Some(result.is_some());
            }),
        );
        fixture.queue.run_until_idle();
        assert_eq!(*reply.borrow(), None);

        // The device has no inquiry RSSI, which fails the waiting request.
        assert_eq!(unknown.inquiry_rssi(), None);
        fixture.mojo.forwarder.device_changed(&unknown);
        fixture.queue.run_until_idle();
        assert_eq!(*reply.borrow(), Some(false));
    }

    /// `TestConnectToServiceInsecurely_UnknownDevice_Error`.
    #[test]
    fn test_connect_to_service_insecurely_unknown_device_error() {
        let platform = FakePlatform::default();
        platform
            .connect_device_answers
            .borrow_mut()
            .push_back(Err(String::new()));
        let fixture = fixture(platform);
        allow(&fixture);

        assert_eq!(connect(&fixture, UNKNOWN_DEVICE_ADDRESS), Some(false));
    }

    /// The metric `Bluetooth.Linux.ConnectToServiceInsecurelyResult` of a failed
    /// connection to an unknown device. An empty message is no known error, so it
    /// is `kUnknownError` (18). "Cannot connect to device." is
    /// `kCouldNotConnectError` (17), as `OnConnectToServiceError` maps them.
    #[test]
    fn test_connect_result_metric_for_connect_device_errors() {
        let histograms = chromium_base::metrics::Histograms::default();
        let _previous = chromeos_ash_s8::uma::set_histograms(histograms.clone());
        let platform = FakePlatform::default();
        {
            let mut answers = platform.connect_device_answers.borrow_mut();
            answers.push_back(Err(String::new()));
            answers.push_back(Err("Cannot connect to device.".to_string()));
        }
        let fixture = fixture(platform);
        allow(&fixture);

        assert_eq!(connect(&fixture, UNKNOWN_DEVICE_ADDRESS), Some(false));
        assert_eq!(connect(&fixture, UNKNOWN_DEVICE_ADDRESS), Some(false));
        assert_eq!(
            histograms.samples("Bluetooth.Linux.ConnectToServiceInsecurelyResult"),
            vec![18, 17]
        );
    }

    /// `TestConnectToServiceInsecurely_HalfPaired`. The device fails the
    /// connection, and the reply has no connection.
    #[test]
    fn test_connect_to_service_insecurely_half_paired() {
        let fixture = known_device_fixture(
            [Err("br-connection-canceled".to_string())]
                .into_iter()
                .collect(),
        );

        assert_eq!(connect(&fixture, KNOWN_DEVICE_ADDRESS), Some(false));
        assert_eq!(
            known_device_requests(&fixture),
            vec![SERVICE_ID.to_string()]
        );
    }

    /// `TestConnectToServiceInsecurely_UnknownDevice_Error_DeviceRemoved`. The
    /// device is removed while `connect_device()` is failing. The removal fails
    /// the request, and the later error finds it gone.
    #[test]
    fn test_connect_to_service_insecurely_unknown_device_error_device_removed() {
        let fixture = fixture(FakePlatform::default());
        allow(&fixture);
        let unknown = device(UNKNOWN_DEVICE_ADDRESS, false);
        {
            let adapter = fixture.adapter.borrow();
            let platform = adapter.platform();
            platform
                .connect_device_answers
                .borrow_mut()
                .push_back(Err("error_message".to_string()));
            let forwarder = fixture.mojo.forwarder.clone();
            let removed = unknown.clone();
            *platform.connect_device_hook.borrow_mut() = Some(Box::new(move || {
                forwarder.device_removed(&removed);
            }));
        }

        assert_eq!(connect(&fixture, UNKNOWN_DEVICE_ADDRESS), Some(false));
    }

    /// `TestCreateRfcommServiceInsecurely_DisallowedUuid`.
    #[test]
    fn test_create_rfcomm_service_insecurely_disallowed_uuid() {
        let fixture = fixture(FakePlatform::default());
        let reply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        fixture.mojo.create_rfcomm_service_insecurely(
            SERVICE_NAME,
            &uuid(SERVICE_ID),
            Box::new(move |remote| {
                *sink.borrow_mut() = Some(remote.is_some());
            }),
        );
        assert_eq!(*reply.borrow(), Some(false));
        assert_eq!(
            fixture.mojo.bad_messages(),
            vec!["CreateRfcommServiceInsecurely called with unauthorized UUID.".to_string()]
        );
        assert!(fixture
            .adapter
            .borrow()
            .platform()
            .rfcomm_requests
            .borrow()
            .is_empty());
    }

    /// `TestCreateRfcommServiceInsecurely_Error`.
    #[test]
    fn test_create_rfcomm_service_insecurely_error() {
        let platform = FakePlatform::default();
        platform
            .rfcomm_answers
            .borrow_mut()
            .push_back(Err("Error".to_string()));
        let fixture = fixture(platform);
        allow(&fixture);

        let reply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        fixture.mojo.create_rfcomm_service_insecurely(
            SERVICE_NAME,
            &uuid(SERVICE_ID),
            Box::new(move |remote| {
                *sink.borrow_mut() = Some(remote.is_some());
            }),
        );
        fixture.queue.run_until_idle();
        assert_eq!(*reply.borrow(), Some(false));
    }

    /// `TestCreateRfcommServiceInsecurely_Success`. The platform gets the
    /// canonical UUID, the name and `require_authentication` false, as C++ does.
    #[test]
    fn test_create_rfcomm_service_insecurely_success() {
        let platform = FakePlatform::default();
        platform
            .rfcomm_answers
            .borrow_mut()
            .push_back(Ok(Rc::new(FakeSocket::default())));
        let fixture = fixture(platform);
        allow(&fixture);

        let reply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        fixture.mojo.create_rfcomm_service_insecurely(
            SERVICE_NAME,
            &uuid(SERVICE_ID),
            Box::new(move |remote| {
                *sink.borrow_mut() = Some(remote.is_some());
            }),
        );
        fixture.queue.run_until_idle();
        assert_eq!(*reply.borrow(), Some(true));

        let requests = fixture
            .adapter
            .borrow()
            .platform()
            .rfcomm_requests
            .borrow()
            .clone();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].0, SERVICE_ID);
        assert_eq!(requests[0].1.name.as_deref(), Some(SERVICE_NAME));
        assert_eq!(requests[0].1.require_authentication, Some(false));
        assert_eq!(requests[0].1.channel, None);
        assert_eq!(requests[0].1.psm, None);
    }

    /// `TestMetricsOnShutdown_NoPendingConnects`. Destroying the adapter with no
    /// pending request records no wait, and records 0 discovery in progress.
    #[test]
    fn test_metrics_on_shutdown_no_pending_connects() {
        let histograms = chromium_base::metrics::Histograms::default();
        let _previous = chromeos_ash_s8::uma::set_histograms(histograms.clone());
        let fixture = fixture(FakePlatform::default());
        drop(fixture.mojo);

        assert!(histograms
            .samples("Bluetooth.Mojo.PendingConnectAtShutdown.DurationWaiting")
            .is_empty());
        assert_eq!(
            histograms.samples(
                "Bluetooth.Mojo.PendingConnectAtShutdown.NumberOfServiceDiscoveriesInProgress"
            ),
            vec![0]
        );
    }

    /// `TestMetricsOnShutdown_PendingConnects`. A request whose device is still
    /// resolving its services is pending when the adapter is destroyed, so one
    /// discovery is in progress and one wait is recorded.
    #[test]
    fn test_metrics_on_shutdown_pending_connects() {
        let histograms = chromium_base::metrics::Histograms::default();
        let _previous = chromeos_ash_s8::uma::set_histograms(histograms.clone());
        let unknown = device(UNKNOWN_DEVICE_ADDRESS, true);
        let fixture = fixture(unknown_device_platform(&unknown));
        allow(&fixture);

        fixture.mojo.connect_to_service_insecurely(
            UNKNOWN_DEVICE_ADDRESS,
            &uuid(SERVICE_ID),
            Box::new(|_result| {}),
        );
        fixture.queue.run_until_idle();
        drop(fixture.mojo);

        assert_eq!(
            histograms.samples(
                "Bluetooth.Mojo.PendingConnectAtShutdown.NumberOfServiceDiscoveriesInProgress"
            ),
            vec![1]
        );
        assert_eq!(
            histograms.total("Bluetooth.Mojo.PendingConnectAtShutdown.DurationWaiting"),
            1
        );
    }
}
