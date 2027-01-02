// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`super`], ported from `nearby_connection_broker_impl_unittest.cc`.
//!
//! The C++ mocks become fakes: a fake `NearbyConnections` that queues each call
//! with its callbacks, a timer that the test fires, and a fake endpoint finder.
//! Calls cross the pipes as they do in the broker, so each step runs the task
//! queue until it is idle, as the C++ run loops do. A file is a handle value,
//! since the tests never read its contents.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chrome_browser_s14::nearby_connection_broker::NearbyConnectionBrokerPipes;
use chrome_browser_s23::nearby_endpoint_finder::{NearbyEndpointFinder, NearbyEndpointFinderState};
use chromeos_ash_s41::util_histogram_util::{FileAction, FileTransferResult, NearbyDisconnectionReason};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::Random;
use chromium_mojom::bindings::{pipe, Handle, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections::{
    ConnectionLifecycleListener, EndpointDiscoveryListener, NearbyConnections, PayloadListener,
};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::{
    AdvertisingOptions, BytesPayload, ConnectionInfo, ConnectionOptions, DiscoveredEndpointInfo,
    DiscoveryOptions, FilePayload, Payload, PayloadContent, PayloadStatus, PayloadTransferUpdate,
    Status,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    kServiceId, NearbyConnectionStateListener, NearbyConnectionStep, NearbyConnectionStepResult,
    NearbyFilePayloadHandler, NearbyMessageReceiver, NearbyMessageSender,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FilePayloadListener, FileTransferStatus, FileTransferUpdate, PayloadFiles,
};
use chromium_mojom::mojo::public::mojom::base::file::{File, ReadOnlyFile};

use super::*;
use crate::in_memory_memory_bank::Now;

const ENDPOINT_ID: &str = "endpointId";

// The histogram names that the tests read.
const REGISTER_PAYLOAD_FILES_HISTOGRAM: &str =
    "MultiDevice.SecureChannel.Nearby.OperationResult.RegisterPayloadFiles";
const FILE_ACTION_HISTOGRAM: &str = "MultiDevice.SecureChannel.Nearby.FileAction";
const FILE_TRANSFER_RESULT_HISTOGRAM: &str = "MultiDevice.SecureChannel.Nearby.FileTransferResult";
const DISCONNECTION_REASON_HISTOGRAM: &str = "MultiDevice.SecureChannel.Nearby.DisconnectionReason";

/// `GetEid()`.
fn get_eid() -> Vec<u8> {
    vec![0, 1]
}

/// `GetBluetoothAddress()`.
fn get_bluetooth_address() -> Vec<u8> {
    vec![0, 1, 2, 3, 4, 5]
}

/// `GetEndpointInfo()`.
fn get_endpoint_info() -> Vec<u8> {
    vec![6, 7, 8, 9, 10]
}

/// `ConnectionInfo::New("auth_token", {1, 2, 3, 4}, GetEndpointInfo(), incoming)`.
fn connection_info(incoming: bool) -> ConnectionInfo {
    ConnectionInfo {
        authentication_token: "auth_token".to_string(),
        raw_authentication_token: vec![1, 2, 3, 4],
        endpoint_info: get_endpoint_info(),
        is_incoming_connection: incoming,
    }
}

/// A file that the tests pass around as a handle value.
fn file(handle: u64) -> File {
    File {
        fd: Handle(handle),
        r#async: false,
    }
}

/// A payload of bytes, as the peer sends it.
fn bytes_payload(id: i64, bytes: Vec<u8>) -> Payload {
    Payload {
        id,
        content: PayloadContent::Bytes(BytesPayload { bytes }),
    }
}

/// The 1 MiB + 1 byte payload that is over the limit.
fn oversized_bytes() -> Vec<u8> {
    vec![0x41; (1024 * 1024) + 1]
}

/// `base::Time::Now()` of the tests: it moves only when told to.
#[derive(Clone, Default)]
struct TestNow(Rc<Cell<Time>>);

impl Now for TestNow {
    fn now(&self) -> Time {
        self.0.get()
    }
}

/// A `Random` that gives one value.
struct FixedRandom(u64);

impl Random for FixedRandom {
    fn next_u64(&self) -> u64 {
        self.0
    }
}

/// The state of a fake one-shot timer. The test fires it.
#[derive(Default)]
struct TimerState {
    callback: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl TimerState {
    /// `Fire()`: runs the callback, if the timer is running.
    fn fire(&self) {
        // The callback may start or stop the timer, so no borrow is held.
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    fn is_running(&self) -> bool {
        self.callback.borrow().is_some()
    }
}

/// The `OneShotTimer` of the broker, which shares its state with the test.
struct SharedTimer(Rc<TimerState>);

impl OneShotTimer for SharedTimer {
    fn start(&self, _delay: TimeDelta, callback: Box<dyn FnOnce()>) {
        *self.0.callback.borrow_mut() = Some(callback);
    }

    fn stop(&self) {
        let callback = self.0.callback.borrow_mut().take();
        drop(callback);
    }

    fn is_running(&self) -> bool {
        self.0.is_running()
    }
}

/// `FakeNearbyEndpointFinder`: the test reports the endpoint.
#[derive(Default)]
struct FakeEndpointFinder {
    state: NearbyEndpointFinderState,
}

impl NearbyEndpointFinder for FakeEndpointFinder {
    fn state(&self) -> &NearbyEndpointFinderState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut NearbyEndpointFinderState {
        &mut self.state
    }

    fn perform_find_endpoint(&mut self) {}
}

/// A `RequestConnection` call that the test answers.
struct RequestConnectionCall {
    listener: PendingRemote<dyn ConnectionLifecycleListener>,
    callback: Box<dyn FnOnce(Status)>,
}

/// An `AcceptConnection` call that the test answers.
struct AcceptConnectionCall {
    listener: PendingRemote<dyn PayloadListener>,
    callback: Box<dyn FnOnce(Status)>,
}

/// A call that takes an endpoint and a callback: `RejectConnection` and
/// `DisconnectFromEndpoint`.
struct EndpointCall {
    endpoint_id: String,
    callback: Box<dyn FnOnce(Status)>,
}

/// A `SendPayload` call that the test answers.
struct SendPayloadCall {
    endpoint_ids: Vec<String>,
    payload: Payload,
    callback: Box<dyn FnOnce(Status)>,
}

/// A `RegisterPayloadFile` call that the test answers.
struct RegisterPayloadFileCall {
    payload_id: i64,
    input_file: ReadOnlyFile,
    output_file: File,
    callback: Box<dyn FnOnce(Status)>,
}

/// The Nearby Connections service. It queues each call, and the test answers
/// it. A call that the tests do not expect fails the test.
#[derive(Default)]
struct FakeNearbyConnections {
    request_connections: RefCell<VecDeque<RequestConnectionCall>>,
    accept_connections: RefCell<VecDeque<AcceptConnectionCall>>,
    reject_connections: RefCell<VecDeque<EndpointCall>>,
    disconnects: RefCell<VecDeque<EndpointCall>>,
    send_payloads: RefCell<VecDeque<SendPayloadCall>>,
    register_payload_files: RefCell<VecDeque<RegisterPayloadFileCall>>,
}

impl NearbyConnections for FakeNearbyConnections {
    fn start_advertising(
        &self,
        _service_id: String,
        _endpoint_info: Vec<u8>,
        _options: AdvertisingOptions,
        _listener: PendingRemote<dyn ConnectionLifecycleListener>,
        _callback: Box<dyn FnOnce(Status)>,
    ) {
        panic!("unexpected StartAdvertising");
    }

    fn stop_advertising(&self, _service_id: String, _callback: Box<dyn FnOnce(Status)>) {
        panic!("unexpected StopAdvertising");
    }

    fn start_discovery(
        &self,
        _service_id: String,
        _options: DiscoveryOptions,
        _listener: PendingRemote<dyn EndpointDiscoveryListener>,
        _callback: Box<dyn FnOnce(Status)>,
    ) {
        panic!("unexpected StartDiscovery");
    }

    fn stop_discovery(&self, _service_id: String, _callback: Box<dyn FnOnce(Status)>) {
        panic!("unexpected StopDiscovery");
    }

    fn inject_bluetooth_endpoint(
        &self,
        _service_id: String,
        _endpoint_id: String,
        _endpoint_info: Vec<u8>,
        _remote_bluetooth_mac_address: [u8; 6],
        _callback: Box<dyn FnOnce(Status)>,
    ) {
        panic!("unexpected InjectBluetoothEndpoint");
    }

    fn request_connection(
        &self,
        service_id: String,
        endpoint_info: Vec<u8>,
        endpoint_id: String,
        _options: ConnectionOptions,
        listener: PendingRemote<dyn ConnectionLifecycleListener>,
        callback: Box<dyn FnOnce(Status)>,
    ) {
        assert_eq!(service_id, kServiceId);
        assert_eq!(endpoint_info, get_endpoint_info());
        assert_eq!(endpoint_id, ENDPOINT_ID);
        self.request_connections
            .borrow_mut()
            .push_back(RequestConnectionCall { listener, callback });
    }

    fn accept_connection(
        &self,
        service_id: String,
        endpoint_id: String,
        listener: PendingRemote<dyn PayloadListener>,
        callback: Box<dyn FnOnce(Status)>,
    ) {
        assert_eq!(service_id, kServiceId);
        assert_eq!(endpoint_id, ENDPOINT_ID);
        self.accept_connections
            .borrow_mut()
            .push_back(AcceptConnectionCall { listener, callback });
    }

    fn reject_connection(
        &self,
        service_id: String,
        endpoint_id: String,
        callback: Box<dyn FnOnce(Status)>,
    ) {
        assert_eq!(service_id, kServiceId);
        self.reject_connections
            .borrow_mut()
            .push_back(EndpointCall {
                endpoint_id,
                callback,
            });
    }

    fn disconnect_from_endpoint(
        &self,
        service_id: String,
        endpoint_id: String,
        callback: Box<dyn FnOnce(Status)>,
    ) {
        assert_eq!(service_id, kServiceId);
        self.disconnects.borrow_mut().push_back(EndpointCall {
            endpoint_id,
            callback,
        });
    }

    fn send_payload(
        &self,
        service_id: String,
        endpoint_ids: Vec<String>,
        payload: Payload,
        callback: Box<dyn FnOnce(Status)>,
    ) {
        assert_eq!(service_id, kServiceId);
        self.send_payloads.borrow_mut().push_back(SendPayloadCall {
            endpoint_ids,
            payload,
            callback,
        });
    }

    fn cancel_payload(
        &self,
        _service_id: String,
        _payload_id: i64,
        _callback: Box<dyn FnOnce(Status)>,
    ) {
        panic!("unexpected CancelPayload");
    }

    fn stop_all_endpoints(&self, _service_id: String, _callback: Box<dyn FnOnce(Status)>) {
        panic!("unexpected StopAllEndpoints");
    }

    fn initiate_bandwidth_upgrade(
        &self,
        _service_id: String,
        _endpoint_id: String,
        _callback: Box<dyn FnOnce(Status)>,
    ) {
        panic!("unexpected InitiateBandwidthUpgrade");
    }

    fn register_payload_file(
        &self,
        service_id: String,
        payload_id: i64,
        input_file: ReadOnlyFile,
        output_file: File,
        callback: Box<dyn FnOnce(Status)>,
    ) {
        assert_eq!(service_id, kServiceId);
        self.register_payload_files
            .borrow_mut()
            .push_back(RegisterPayloadFileCall {
                payload_id,
                input_file,
                output_file,
                callback,
            });
    }
}

/// The message receiver of the test: it records the messages.
#[derive(Default)]
struct MessageReceiverRecorder {
    messages: RefCell<Vec<String>>,
}

impl NearbyMessageReceiver for MessageReceiverRecorder {
    fn on_message_received(&self, message: String) {
        self.messages.borrow_mut().push(message);
    }
}

/// The connection state listener of the test: it records the steps.
#[derive(Default)]
struct StateListenerRecorder {
    steps: RefCell<Vec<(NearbyConnectionStep, NearbyConnectionStepResult)>>,
}

impl NearbyConnectionStateListener for StateListenerRecorder {
    fn on_nearby_connection_state_changed(
        &self,
        step: NearbyConnectionStep,
        result: NearbyConnectionStepResult,
    ) {
        self.steps.borrow_mut().push((step, result));
    }
}

/// The listener of the file payloads: it records the updates.
#[derive(Default)]
struct FileListenerRecorder {
    updates: RefCell<Vec<FileTransferUpdate>>,
}

impl FilePayloadListener for FileListenerRecorder {
    fn on_file_transfer_update(&self, update: FileTransferUpdate) {
        self.updates.borrow_mut().push(update);
    }
}

/// The fixture: the broker, its pipes and the fakes.
struct Fixture {
    queue: TaskQueue,
    histograms: Histograms,
    on_connected: Rc<Cell<u32>>,
    on_disconnected: Rc<Cell<u32>>,
    nearby: Rc<FakeNearbyConnections>,
    /// The broker, which the C++ fixture keeps as `broker_`.
    _broker: Rc<NearbyConnectionBrokerImpl>,
    /// Keeps the service end of its pipe open.
    _nearby_receiver: Receiver<dyn NearbyConnections>,
    timer: Rc<TimerState>,
    endpoint_finder: Option<FakeEndpointFinder>,
    message_sender: Option<Remote<dyn NearbyMessageSender>>,
    file_payload_handler: Option<Remote<dyn NearbyFilePayloadHandler>>,
    message_receiver: Rc<MessageReceiverRecorder>,
    /// Keeps the receiver end of the message pipe open.
    _message_receiver_end: Receiver<dyn NearbyMessageReceiver>,
    /// Keeps the receiver end of the state pipe open.
    _state_listener_end: Receiver<dyn NearbyConnectionStateListener>,
    file_listener: Rc<FileListenerRecorder>,
    /// Keeps the receiver end of the file pipe open, once a file is registered.
    file_listener_end: Option<Receiver<dyn FilePayloadListener>>,
    connection_lifecycle_listener: Option<Remote<dyn ConnectionLifecycleListener>>,
    payload_listener: Option<Remote<dyn PayloadListener>>,
    request_connection_callback: Option<Box<dyn FnOnce(Status)>>,
    accept_connection_callback: Option<Box<dyn FnOnce(Status)>>,
    disconnect_from_endpoint_callback: Option<Box<dyn FnOnce(Status)>>,
    next_payload_id: i64,
}

impl Fixture {
    /// The `SetUp()` of the C++ fixture: the broker is made and its discovery is
    /// started.
    fn new() -> Self {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let on_connected = Rc::new(Cell::new(0));
        let on_disconnected = Rc::new(Cell::new(0));

        let nearby = Rc::new(FakeNearbyConnections::default());
        let (nearby_pending, nearby_pending_receiver) = pipe::<dyn NearbyConnections>(&queue);
        let nearby_receiver = nearby_pending_receiver.bind(nearby.clone());
        let nearby_remote = Rc::new(nearby_pending.bind());

        let (sender_pending, sender_pending_receiver) = pipe::<dyn NearbyMessageSender>(&queue);
        let (handler_pending, handler_pending_receiver) =
            pipe::<dyn NearbyFilePayloadHandler>(&queue);
        let (receiver_pending, receiver_pending_end) = pipe::<dyn NearbyMessageReceiver>(&queue);
        let (state_pending, state_pending_end) = pipe::<dyn NearbyConnectionStateListener>(&queue);

        let message_receiver = Rc::new(MessageReceiverRecorder::default());
        let message_receiver_end = receiver_pending_end.bind(message_receiver.clone());
        let state_listener_end = state_pending_end.bind(Rc::new(StateListenerRecorder::default()));

        let timer = Rc::new(TimerState::default());
        let args = NearbyConnectionBrokerArgs {
            bluetooth_public_address: get_bluetooth_address(),
            eid: get_eid(),
            pipes: NearbyConnectionBrokerPipes {
                message_sender_receiver: sender_pending_receiver,
                file_payload_handler_receiver: handler_pending_receiver,
                message_receiver_remote: receiver_pending,
                nearby_connection_state_listener_remote: state_pending,
            },
            nearby_connections: nearby_remote,
            on_connected_callback: {
                let on_connected = on_connected.clone();
                Box::new(move || on_connected.set(on_connected.get() + 1))
            },
            on_disconnected_callback: {
                let on_disconnected = on_disconnected.clone();
                Box::new(move || on_disconnected.set(on_disconnected.get() + 1))
            },
            timer: Box::new(SharedTimer(timer.clone())),
            queue: queue.clone(),
            clock: Box::new(TestNow::default()),
            random: Box::new(FixedRandom(0x0102_0304_0506_0708)),
            histograms: histograms.clone(),
        };

        let mut endpoint_finder = FakeEndpointFinder::default();
        let broker = create(&mut endpoint_finder, args);
        // The finder was asked for the device's address, as the C++ SetUp checks.
        assert_eq!(
            endpoint_finder.state().remote_device_bluetooth_address(),
            get_bluetooth_address()
        );

        let fixture = Self {
            queue,
            histograms,
            on_connected,
            on_disconnected,
            nearby,
            _broker: broker,
            _nearby_receiver: nearby_receiver,
            timer,
            endpoint_finder: Some(endpoint_finder),
            message_sender: Some(sender_pending.bind()),
            file_payload_handler: Some(handler_pending.bind()),
            message_receiver,
            _message_receiver_end: message_receiver_end,
            _state_listener_end: state_listener_end,
            file_listener: Rc::new(FileListenerRecorder::default()),
            file_listener_end: None,
            connection_lifecycle_listener: None,
            payload_listener: None,
            request_connection_callback: None,
            accept_connection_callback: None,
            disconnect_from_endpoint_callback: None,
            next_payload_id: 0,
        };
        fixture.pump();
        fixture
    }

    /// Runs the queue until it is idle: each C++ `RunLoop::RunUntilIdle()`.
    fn pump(&self) {
        self.queue.run_until_idle();
    }

    /// The `RunLoop` of the C++ tests: a step that must arrive at the service.
    fn take_request_connection(&mut self) {
        self.pump();
        let call = self
            .nearby
            .request_connections
            .borrow_mut()
            .pop_front()
            .expect("RequestConnection was expected");
        self.connection_lifecycle_listener = Some(call.listener.bind());
        self.request_connection_callback = Some(call.callback);
    }

    fn take_accept_connection(&mut self) {
        self.pump();
        let call = self
            .nearby
            .accept_connections
            .borrow_mut()
            .pop_front()
            .expect("AcceptConnection was expected");
        self.payload_listener = Some(call.listener.bind());
        self.accept_connection_callback = Some(call.callback);
    }

    /// `ExpectDisconnectFromEndpoint()`: waits for the disconnection call.
    fn expect_disconnect_from_endpoint(&mut self) {
        self.pump();
        let call = self
            .nearby
            .disconnects
            .borrow_mut()
            .pop_front()
            .expect("DisconnectFromEndpoint was expected");
        assert_eq!(call.endpoint_id, ENDPOINT_ID);
        self.disconnect_from_endpoint_callback = Some(call.callback);
    }

    fn assert_no_disconnect_from_endpoint(&self) {
        assert!(self.nearby.disconnects.borrow().is_empty());
    }

    fn discover_endpoint(&mut self) {
        let info = DiscoveredEndpointInfo {
            endpoint_info: get_endpoint_info(),
            service_id: kServiceId.to_string(),
        };
        self.endpoint_finder
            .as_mut()
            .expect("the endpoint finder is alive")
            .notify_endpoint_found(ENDPOINT_ID, Some(info));
        self.take_request_connection();
    }

    fn fail_discovery(&mut self) {
        self.endpoint_finder
            .as_mut()
            .expect("the endpoint finder is alive")
            .notify_endpoint_discovery_failure(Status::kAlreadyDiscovering);
        self.pump();
        assert_eq!(self.on_disconnected.get(), 1);
    }

    /// `InvokeRequestConnectionCallback()`.
    fn invoke_request_connection_callback(&mut self, status: Status) {
        let callback = self
            .request_connection_callback
            .take()
            .expect("RequestConnection is pending");
        if status != Status::kSuccess {
            callback(status);
            self.pump();
            assert_eq!(self.on_disconnected.get(), 1);
            return;
        }
        callback(status);
        self.pump();
    }

    /// `NotifyConnectionInitiated()` with the given info.
    fn notify_connection_initiated_with(&mut self, info: ConnectionInfo) {
        self.connection_lifecycle_listener
            .as_ref()
            .expect("the lifecycle listener is bound")
            .call(move |listener| listener.on_connection_initiated(ENDPOINT_ID.to_string(), info));
        self.take_accept_connection();
    }

    fn notify_connection_initiated(&mut self) {
        self.notify_connection_initiated_with(connection_info(false));
    }

    /// `InvokeAcceptConnectionCallback()`.
    fn invoke_accept_connection_callback(&mut self, status: Status) {
        let callback = self
            .accept_connection_callback
            .take()
            .expect("AcceptConnection is pending");
        if status != Status::kSuccess {
            callback(status);
            self.expect_disconnect_from_endpoint();
            return;
        }
        callback(status);
        self.pump();
    }

    /// `NotifyConnectionAccepted()`.
    fn notify_connection_accepted(&mut self) {
        let before = self.on_connected.get();
        self.connection_lifecycle_listener
            .as_ref()
            .expect("the lifecycle listener is bound")
            .call(|listener| listener.on_connection_accepted(ENDPOINT_ID.to_string()));
        self.pump();
        assert_eq!(self.on_connected.get(), before + 1);
    }

    /// `SetUpFullConnection()`.
    fn set_up_full_connection(&mut self) {
        self.discover_endpoint();
        self.invoke_request_connection_callback(Status::kSuccess);
        self.notify_connection_initiated();
        self.invoke_accept_connection_callback(Status::kSuccess);
        self.notify_connection_accepted();
    }

    /// `InvokeDisconnectedCallback()`: the peer disconnects.
    fn invoke_disconnected_callback(&mut self) {
        let before = self.on_disconnected.get();
        self.connection_lifecycle_listener
            .as_ref()
            .expect("the lifecycle listener is bound")
            .call(|listener| listener.on_disconnected(ENDPOINT_ID.to_string()));
        self.pump();
        assert_eq!(self.on_disconnected.get(), before + 1);
    }

    /// `SendMessage()`: sends `message` and checks the reply.
    fn send_message(&mut self, message: &str, success: bool) {
        let reply = Rc::new(Cell::new(None));
        let reply_in_callback = reply.clone();
        self.message_sender
            .as_ref()
            .expect("the message sender is bound")
            .call({
                let message = message.to_string();
                move |sender| {
                    sender.send_message(
                        message,
                        Box::new(move |did_send| reply_in_callback.set(Some(did_send))),
                    );
                }
            });
        self.pump();

        let call = self
            .nearby
            .send_payloads
            .borrow_mut()
            .pop_front()
            .expect("SendPayload was expected");
        assert_eq!(call.endpoint_ids, vec![ENDPOINT_ID.to_string()]);
        let PayloadContent::Bytes(BytesPayload { bytes }) = call.payload.content else {
            panic!("the message is sent as bytes");
        };
        assert_eq!(bytes, message.as_bytes());

        if success {
            (call.callback)(Status::kSuccess);
            self.pump();
            assert_eq!(reply.get(), Some(true));
            return;
        }

        // A failure to send disconnects the connection.
        (call.callback)(Status::kError);
        self.expect_disconnect_from_endpoint();
        assert_eq!(reply.get(), Some(false));
    }

    /// `ReceiveMessage()`: the peer sends `message`.
    fn receive_message(&mut self, message: &str) {
        let id = self.next_payload_id;
        self.next_payload_id += 1;
        let payload = bytes_payload(id, message.as_bytes().to_vec());
        self.payload_listener
            .as_ref()
            .expect("the payload listener is bound")
            .call(move |listener| listener.on_payload_received(ENDPOINT_ID.to_string(), payload));
        self.pump();
        assert_eq!(
            self.message_receiver
                .messages
                .borrow()
                .last()
                .map(String::as_str),
            Some(message)
        );
    }

    /// `ReceiveFilePayload()`: the peer sends the file of `payload_id`.
    fn receive_file_payload(&mut self, payload_id: i64) {
        let payload = Payload {
            id: payload_id,
            content: PayloadContent::File(FilePayload {
                file: file(1000 + payload_id as u64),
            }),
        };
        self.payload_listener
            .as_ref()
            .expect("the payload listener is bound")
            .call(move |listener| listener.on_payload_received(ENDPOINT_ID.to_string(), payload));
        self.pump();
    }

    /// `RegisterPayloadFile()`: registers a file, and checks the result.
    fn register_payload_file(&mut self, payload_id: i64, expect_success: bool) {
        let (listener_pending, listener_receiver) = pipe::<dyn FilePayloadListener>(&self.queue);
        self.file_listener_end = Some(listener_receiver.bind(self.file_listener.clone()));

        let reply = Rc::new(Cell::new(None));
        let reply_in_callback = reply.clone();
        let payload_files = PayloadFiles {
            input_file: ReadOnlyFile {
                fd: Handle(2000 + payload_id as u64),
                r#async: false,
            },
            output_file: file(3000 + payload_id as u64),
        };
        self.file_payload_handler
            .as_ref()
            .expect("the file payload handler is bound")
            .call(move |handler| {
                handler.register_payload_file(
                    payload_id,
                    payload_files,
                    listener_pending,
                    Box::new(move |success| reply_in_callback.set(Some(success))),
                );
            });
        self.pump();

        let call = self
            .nearby
            .register_payload_files
            .borrow_mut()
            .pop_front()
            .expect("RegisterPayloadFile was expected");
        assert_eq!(call.payload_id, payload_id);
        assert_eq!(call.input_file.fd, Handle(2000 + payload_id as u64));
        assert_eq!(call.output_file.fd, Handle(3000 + payload_id as u64));
        (call.callback)(if expect_success {
            Status::kSuccess
        } else {
            Status::kError
        });
        self.pump();
        assert_eq!(reply.get(), Some(expect_success));
    }

    /// `ReceiveFileTransferUpdate()`.
    fn receive_file_transfer_update(&mut self, update: PayloadTransferUpdate) {
        self.payload_listener
            .as_ref()
            .expect("the payload listener is bound")
            .call(move |listener| {
                listener.on_payload_transfer_update(ENDPOINT_ID.to_string(), update)
            });
        self.pump();
    }

    /// `DisconnectMojoBindings()`: the peer's Mojo ends go away.
    fn disconnect_mojo_bindings(&mut self, expected_to_disconnect: bool) {
        if !expected_to_disconnect {
            let before = self.on_disconnected.get();
            self.message_sender = None;
            self.file_payload_handler = None;
            self.pump();
            self.assert_no_disconnect_from_endpoint();
            assert_eq!(self.on_disconnected.get(), before + 1);
            return;
        }

        self.message_sender = None;
        self.file_payload_handler = None;
        self.expect_disconnect_from_endpoint();
    }

    /// `InvokeDisconnectedFromEndpointCallback()`.
    fn invoke_disconnected_from_endpoint_callback(&mut self, success: bool) {
        let callback = self
            .disconnect_from_endpoint_callback
            .take()
            .expect("DisconnectFromEndpoint is pending");
        if success {
            callback(Status::kSuccess);
            self.pump();
            return;
        }

        let before = self.on_disconnected.get();
        callback(Status::kError);
        self.pump();
        assert_eq!(self.on_disconnected.get(), before + 1);
    }

    /// `SimulateTimeout()`: the status change timer fires.
    fn simulate_timeout(&mut self, expected_to_disconnect: bool) {
        if !expected_to_disconnect {
            let before = self.on_disconnected.get();
            self.timer.fire();
            self.pump();
            self.assert_no_disconnect_from_endpoint();
            assert_eq!(self.on_disconnected.get(), before + 1);
            return;
        }

        self.timer.fire();
        self.expect_disconnect_from_endpoint();
    }

    /// Runs the pending `RequestConnection` reply with `status`.
    fn run_request_connection_reply(&mut self, status: Status) {
        let callback = self
            .request_connection_callback
            .take()
            .expect("RequestConnection is pending");
        callback(status);
        self.pump();
    }

    /// Runs the pending `AcceptConnection` reply with `status`.
    fn run_accept_connection_reply(&mut self, status: Status) {
        let callback = self
            .accept_connection_callback
            .take()
            .expect("AcceptConnection is pending");
        callback(status);
        self.pump();
    }

    /// Checks the histogram bucket of `name` for `sample`.
    fn expect_bucket_count(&self, name: &str, sample: i64, expected: usize) {
        assert_eq!(self.histograms.count(name, sample), expected);
    }

    fn file_transfer_updates(&self) -> Vec<FileTransferUpdate> {
        self.file_listener.updates.borrow().clone()
    }

    fn update(
        payload_id: i64,
        status: FileTransferStatus,
        total_bytes: u64,
        transferred: u64,
    ) -> FileTransferUpdate {
        FileTransferUpdate {
            payload_id,
            status,
            total_bytes,
            bytes_transferred: transferred,
        }
    }

    /// `TEST_F(..., RejectsIncomingConnectionInfo)` and its variants: the peer
    /// initiates with a bad `ConnectionInfo`, and the connection is rejected.
    fn reject_connection_info(&mut self, info: ConnectionInfo) {
        self.connection_lifecycle_listener
            .as_ref()
            .expect("the lifecycle listener is bound")
            .call(move |listener| listener.on_connection_initiated(ENDPOINT_ID.to_string(), info));
        self.pump();
        assert!(self.nearby.accept_connections.borrow().is_empty());
        let reject = self
            .nearby
            .reject_connections
            .borrow_mut()
            .pop_front()
            .expect("RejectConnection was expected");
        assert_eq!(reject.endpoint_id, ENDPOINT_ID);
        (reject.callback)(Status::kSuccess);
        assert_eq!(self.on_disconnected.get(), 1);
    }

    /// Sends a payload of `bytes` with `id` from the peer.
    fn receive_bytes_payload(&mut self, id: i64, bytes: Vec<u8>) {
        let payload = bytes_payload(id, bytes);
        self.payload_listener
            .as_ref()
            .expect("the payload listener is bound")
            .call(move |listener| listener.on_payload_received(ENDPOINT_ID.to_string(), payload));
        self.pump();
    }
}

#[test]
fn send_and_receive() {
    let mut f = Fixture::new();
    f.set_up_full_connection();
    f.send_message("test1", true);
    f.send_message("test2", true);
    f.receive_message("test3");
    f.receive_message("test4");
    f.disconnect_mojo_bindings(true);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn fail_to_disconnect() {
    let mut f = Fixture::new();
    f.set_up_full_connection();
    f.disconnect_mojo_bindings(true);
    f.invoke_disconnected_from_endpoint_callback(false);
}

#[test]
fn fail_to_disconnect_timeout() {
    let mut f = Fixture::new();
    f.set_up_full_connection();
    f.disconnect_mojo_bindings(true);
    f.simulate_timeout(false);
}

#[test]
fn disconnects_unexpectedly() {
    let mut f = Fixture::new();
    f.set_up_full_connection();
    f.invoke_disconnected_callback();
}

#[test]
fn disconnect_after_receiving_unregistered_file_payload() {
    let mut f = Fixture::new();
    f.set_up_full_connection();
    f.register_payload_file(1234, false);
    f.receive_file_payload(1234);
    f.expect_disconnect_from_endpoint();

    f.expect_bucket_count(REGISTER_PAYLOAD_FILES_HISTOGRAM, Status::kError as i64, 1);
    f.expect_bucket_count(
        FILE_ACTION_HISTOGRAM,
        FileAction::UnexpectedFileReceived as i64,
        1,
    );

    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn file_transfer_update_for_registered_payload() {
    let mut f = Fixture::new();
    f.set_up_full_connection();

    let payload_id = 1234;
    f.register_payload_file(payload_id, true);
    f.receive_file_payload(payload_id);
    f.receive_file_transfer_update(PayloadTransferUpdate {
        payload_id,
        status: PayloadStatus::kInProgress,
        total_bytes: 1000,
        bytes_transferred: 100,
    });
    f.receive_file_transfer_update(PayloadTransferUpdate {
        payload_id,
        status: PayloadStatus::kSuccess,
        total_bytes: 1000,
        bytes_transferred: 1000,
    });

    let updates = f.file_transfer_updates();
    assert_eq!(updates.len(), 2);
    assert_eq!(
        updates[0],
        Fixture::update(payload_id, FileTransferStatus::kInProgress, 1000, 100)
    );
    assert_eq!(
        updates[1],
        Fixture::update(payload_id, FileTransferStatus::kSuccess, 1000, 1000)
    );
    f.expect_bucket_count(REGISTER_PAYLOAD_FILES_HISTOGRAM, Status::kSuccess as i64, 1);
    f.expect_bucket_count(
        FILE_ACTION_HISTOGRAM,
        FileAction::RegisteredFileReceived as i64,
        1,
    );
    f.expect_bucket_count(
        FILE_TRANSFER_RESULT_HISTOGRAM,
        FileTransferResult::FileTransferSuccess as i64,
        1,
    );

    f.disconnect_mojo_bindings(true);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn file_transfer_update_for_completed_payload() {
    let mut f = Fixture::new();
    f.set_up_full_connection();

    let payload_id = 1234;
    f.register_payload_file(payload_id, true);
    f.receive_file_payload(payload_id);
    f.receive_file_transfer_update(PayloadTransferUpdate {
        payload_id,
        status: PayloadStatus::kFailure,
        total_bytes: 1000,
        bytes_transferred: 100,
    });
    // The payload is complete and untracked, so this triggers no update.
    f.receive_file_transfer_update(PayloadTransferUpdate {
        payload_id,
        status: PayloadStatus::kInProgress,
        total_bytes: 1000,
        bytes_transferred: 200,
    });

    let updates = f.file_transfer_updates();
    assert_eq!(updates.len(), 1);
    assert_eq!(
        updates[0],
        Fixture::update(payload_id, FileTransferStatus::kFailure, 1000, 100)
    );
    f.expect_bucket_count(
        FILE_TRANSFER_RESULT_HISTOGRAM,
        FileTransferResult::FileTransferFailure as i64,
        1,
    );

    f.disconnect_mojo_bindings(true);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn file_transfer_update_for_unregistered_payload() {
    let mut f = Fixture::new();
    f.set_up_full_connection();

    f.register_payload_file(1234, true);
    f.receive_file_transfer_update(PayloadTransferUpdate {
        payload_id: 5678,
        status: PayloadStatus::kInProgress,
        total_bytes: 1000,
        bytes_transferred: 100,
    });

    assert!(f.file_transfer_updates().is_empty());

    f.disconnect_mojo_bindings(true);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn file_transfer_canceled_on_disconnect() {
    let mut f = Fixture::new();
    f.set_up_full_connection();

    let payload_id = 1234;
    f.register_payload_file(payload_id, true);
    f.receive_file_payload(payload_id);
    f.receive_file_transfer_update(PayloadTransferUpdate {
        payload_id,
        status: PayloadStatus::kInProgress,
        total_bytes: 1000,
        bytes_transferred: 100,
    });
    // Disconnect before the transfer is complete.
    f.invoke_disconnected_callback();

    let updates = f.file_transfer_updates();
    assert_eq!(updates.len(), 2);
    assert_eq!(
        updates[0],
        Fixture::update(payload_id, FileTransferStatus::kInProgress, 1000, 100)
    );
    assert_eq!(
        updates[1],
        Fixture::update(payload_id, FileTransferStatus::kCanceled, 0, 0)
    );
    f.expect_bucket_count(
        FILE_TRANSFER_RESULT_HISTOGRAM,
        FileTransferResult::FileTransferCanceled as i64,
        1,
    );
}

#[test]
fn file_transfer_canceled_on_mojo_disconnect() {
    let mut f = Fixture::new();
    f.set_up_full_connection();

    let payload_id = 1234;
    f.register_payload_file(payload_id, true);
    f.receive_file_payload(payload_id);
    f.receive_file_transfer_update(PayloadTransferUpdate {
        payload_id,
        status: PayloadStatus::kInProgress,
        total_bytes: 1000,
        bytes_transferred: 100,
    });
    // Disconnect before the transfer is complete.
    f.disconnect_mojo_bindings(true);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();

    let updates = f.file_transfer_updates();
    assert_eq!(updates.len(), 2);
    assert_eq!(
        updates[0],
        Fixture::update(payload_id, FileTransferStatus::kInProgress, 1000, 100)
    );
    assert_eq!(
        updates[1],
        Fixture::update(payload_id, FileTransferStatus::kCanceled, 0, 0)
    );
    f.expect_bucket_count(
        FILE_TRANSFER_RESULT_HISTOGRAM,
        FileTransferResult::FileTransferCanceled as i64,
        1,
    );
}

#[test]
fn fail_to_send() {
    let mut f = Fixture::new();
    f.set_up_full_connection();
    f.send_message("test", false);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn fail_discovery() {
    let mut f = Fixture::new();
    f.fail_discovery();
}

#[test]
fn fail_discovery_timeout() {
    let mut f = Fixture::new();
    f.simulate_timeout(false);
}

#[test]
fn mojo_disconnection_before_discovery() {
    let mut f = Fixture::new();
    f.disconnect_mojo_bindings(false);
}

#[test]
fn mojo_disconnection_after_discovery() {
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.disconnect_mojo_bindings(true);

    // Run the callback, as the C++ does, so that every Mojo callback is invoked.
    f.run_request_connection_reply(Status::kError);
}

/// `FailRequestingConnection_*`: the request fails with `status`.
fn fail_requesting_connection(status: Status) {
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.invoke_request_connection_callback(status);
}

#[test]
fn fail_requesting_connection_already_connected_to_endpoint() {
    fail_requesting_connection(Status::kAlreadyConnectedToEndpoint);
}

#[test]
fn fail_requesting_connection_payload_unknown() {
    fail_requesting_connection(Status::kPayloadUnknown);
}

#[test]
fn fail_requesting_connection_not_connected_to_endpoint() {
    fail_requesting_connection(Status::kNotConnectedToEndpoint);
}

#[test]
fn fail_requesting_connection_already_advertising() {
    fail_requesting_connection(Status::kAlreadyAdvertising);
}

#[test]
fn fail_requesting_connection_already_have_active_strategy() {
    fail_requesting_connection(Status::kAlreadyHaveActiveStrategy);
}

#[test]
fn fail_requesting_connection_already_listening() {
    fail_requesting_connection(Status::kAlreadyListening);
}

#[test]
fn fail_requesting_connection_unknown() {
    fail_requesting_connection(Status::kUnknown);
}

#[test]
fn fail_requesting_connection_endpoint_io_error() {
    fail_requesting_connection(Status::kEndpointIOError);
}

#[test]
fn fail_requesting_connection_endpoint_unknown() {
    fail_requesting_connection(Status::kEndpointUnknown);
}

#[test]
fn fail_requesting_connection_ble_error() {
    fail_requesting_connection(Status::kBleError);
}

#[test]
fn fail_requesting_connection_bluetooth_error() {
    fail_requesting_connection(Status::kBluetoothError);
}

#[test]
fn fail_requesting_connection_out_of_order_api_call() {
    fail_requesting_connection(Status::kOutOfOrderApiCall);
}

#[test]
fn fail_requesting_connection_wifi_lan_error() {
    fail_requesting_connection(Status::kWifiLanError);
}

#[test]
fn fail_requesting_connection_reset() {
    fail_requesting_connection(Status::kReset);
}

#[test]
fn fail_requesting_connection_nearby_connection_timeout() {
    fail_requesting_connection(Status::kTimeout);
}

#[test]
fn fail_requesting_connection_timeout() {
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.simulate_timeout(true);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn mojo_disconnection_after_request_connection() {
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.invoke_request_connection_callback(Status::kSuccess);
    f.notify_connection_initiated();
    f.disconnect_mojo_bindings(true);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();

    // Run the callback, as the C++ does, so that every Mojo callback is invoked.
    f.run_accept_connection_reply(Status::kError);
}

#[test]
fn fail_accepting_connection() {
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.invoke_request_connection_callback(Status::kSuccess);
    f.notify_connection_initiated();
    f.invoke_accept_connection_callback(Status::kConnectionRejected);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

/// Regression test for https://crbug.com/40747380.
#[test]
fn on_accepted_before_accept_callback() {
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.invoke_request_connection_callback(Status::kSuccess);
    f.notify_connection_initiated();

    // The connection is accepted before the AcceptConnection() reply arrives.
    f.notify_connection_accepted();
    f.invoke_accept_connection_callback(Status::kSuccess);

    // The connection is complete, so no further timeout is running.
    assert!(!f.timer.is_running());
}

#[test]
fn fail_accepting_connection_timeout() {
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.invoke_request_connection_callback(Status::kSuccess);
    f.notify_connection_initiated();
    f.simulate_timeout(true);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn rejects_incoming_connection_info() {
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.invoke_request_connection_callback(Status::kSuccess);
    f.reject_connection_info(connection_info(true));
}

#[test]
fn rejects_empty_auth_token_connection_info() {
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.invoke_request_connection_callback(Status::kSuccess);
    f.reject_connection_info(ConnectionInfo {
        authentication_token: String::new(),
        ..connection_info(false)
    });
}

#[test]
fn rejects_empty_raw_auth_token_connection_info() {
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.invoke_request_connection_callback(Status::kSuccess);
    f.reject_connection_info(ConnectionInfo {
        raw_authentication_token: Vec::new(),
        ..connection_info(false)
    });
}

// RejectsNullConnectionInfo is not ported. It calls the listener with a null
// ConnectionInfo, and the generated ConnectionLifecycleListener takes the info
// by value, so no null value can reach the broker.

#[test]
fn accepts_empty_endpoint_info_connection_info() {
    // Android GMSCore advertises with an empty endpoint_info byte array.
    let mut f = Fixture::new();
    f.discover_endpoint();
    f.invoke_request_connection_callback(Status::kSuccess);
    f.notify_connection_initiated_with(ConnectionInfo {
        endpoint_info: Vec::new(),
        ..connection_info(false)
    });
    f.invoke_accept_connection_callback(Status::kSuccess);
    f.notify_connection_accepted();
}

#[test]
fn disconnects_on_oversized_bytes_payload() {
    let mut f = Fixture::new();
    f.set_up_full_connection();

    f.receive_bytes_payload(103, oversized_bytes());
    f.expect_disconnect_from_endpoint();
    assert!(f.message_receiver.messages.borrow().is_empty());

    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn bytes_payload_that_is_not_utf8_is_not_passed_on() {
    // The message receiver takes a String, so a payload that is not UTF-8 is not
    // passed on. The connection stays up: no disconnection is started.
    let mut f = Fixture::new();
    f.set_up_full_connection();

    f.receive_bytes_payload(500, vec![0xff, 0xfe, 0x41]);
    assert!(f.message_receiver.messages.borrow().is_empty());
    f.assert_no_disconnect_from_endpoint();

    f.disconnect_mojo_bindings(true);
    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn send_message_returns_false_while_disconnecting() {
    let mut f = Fixture::new();
    f.set_up_full_connection();

    // An oversized incoming payload starts the disconnection.
    f.receive_bytes_payload(300, oversized_bytes());
    f.expect_disconnect_from_endpoint();

    // A SendMessage() that arrives while disconnecting returns false without
    // sending anything to Nearby Connections.
    let reply = Rc::new(Cell::new(None));
    let reply_in_callback = reply.clone();
    f.message_sender
        .as_ref()
        .expect("the message sender is bound")
        .call(move |sender| {
            sender.send_message(
                "late_message".to_string(),
                Box::new(move |success| reply_in_callback.set(Some(success))),
            );
        });
    f.pump();
    assert_eq!(reply.get(), Some(false));
    assert!(f.nearby.send_payloads.borrow().is_empty());

    // The payloads that arrive while disconnecting are ignored too.
    f.receive_bytes_payload(301, vec![0x01]);
    assert!(f.message_receiver.messages.borrow().is_empty());

    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn endpoint_finder_destroyed_after_connect_does_not_dangle() {
    let mut f = Fixture::new();
    f.set_up_full_connection();

    // NearbyConnectorImpl resets the attempt, and its finder, once connected.
    f.endpoint_finder = None;

    f.invoke_disconnected_callback();
}

#[test]
fn ignores_file_payload_while_disconnecting_without_blocking() {
    // The C++ test asserts that no blocking call runs on this thread, with
    // `base::ScopedDisallowBlocking`. Rust has no such check, so only the rest of
    // the test is checked. The file is closed on a background thread.
    let mut f = Fixture::new();
    f.set_up_full_connection();

    f.receive_bytes_payload(302, oversized_bytes());
    f.expect_disconnect_from_endpoint();

    f.receive_file_payload(303);
    assert_eq!(f.histograms.total(FILE_ACTION_HISTOGRAM), 0);

    f.invoke_disconnected_from_endpoint_callback(true);
    f.invoke_disconnected_callback();
}

#[test]
fn ignores_unexpected_on_connection_initiated_while_connected() {
    let mut f = Fixture::new();
    f.set_up_full_connection();

    f.connection_lifecycle_listener
        .as_ref()
        .expect("the lifecycle listener is bound")
        .call(|listener| {
            listener.on_connection_initiated(ENDPOINT_ID.to_string(), connection_info(true));
        });
    f.pump();
    assert!(f.nearby.accept_connections.borrow().is_empty());
    assert!(f.nearby.reject_connections.borrow().is_empty());

    f.invoke_disconnected_callback();
    f.expect_bucket_count(
        DISCONNECTION_REASON_HISTOGRAM,
        NearbyDisconnectionReason::ConnectionLost as i64,
        1,
    );
}
