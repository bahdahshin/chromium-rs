// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/streaming_client/streaming_websocket_client_unittest.cc`.
//! The network, the WebSocket, the handshake and the data pipe watchers are
//! fakes. The watchers run when the test calls [`FakeWatchers::pump`], where
//! the C++ test waits on the task runner.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{data_pipe, DataPipeConsumer, DataPipeError, DataPipeProducer};
use chromium_mojom::services::network::public::mojom::network_context::kWebSocketOptionBlockAllCookies;
use chromium_mojom::services::network::public::mojom::websocket::WebSocketMessageType;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::*;

/// `net::ERR_FAILED`.
const ERR_FAILED: i32 = -2;

/// The capacity of the pipes that the C++ tests create with
/// `mojo::CreateDataPipe(nullptr, ...)`. This value is chosen here, not read
/// from Mojo. The tests send small messages, so any capacity that holds them
/// will do.
const DEFAULT_PIPE_CAPACITY: usize = 4096;

const MODEL_EXECUTION_URL_SWITCH_VALUE: &str = "wss://example.com/websocket";

fn test_url() -> GURL {
    gurl("wss://example.com/websocket")
}

fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    // TRAFFIC_ANNOTATION_FOR_TESTS. The tests do not read the annotation.
    NetworkTrafficAnnotationTag {
        unique_id_hash_code: 0,
    }
}

#[derive(Default)]
struct MockNetworkContext {
    create_called: Cell<bool>,
    pending_handshake_client: RefCell<Option<Rc<dyn WebSocketHandshakeClient>>>,
    pending_client: RefCell<Option<Rc<dyn WebSocketClientSink>>>,
    request: RefCell<Option<WebSocketRequest>>,
}

impl MockNetworkContext {
    /// `GetHeader`: the value of the first header with this name.
    fn header(&self, name: &str) -> Option<String> {
        let request = self.request.borrow();
        request
            .as_ref()?
            .additional_headers
            .iter()
            .find(|(header_name, _)| header_name.as_str() == name)
            .map(|(_, value)| value.clone())
    }

    fn options(&self) -> Option<u32> {
        self.request
            .borrow()
            .as_ref()
            .map(|request| request.options)
    }
}

impl WebSocketNetworkContext for MockNetworkContext {
    fn create_web_socket(
        &self,
        request: WebSocketRequest,
        handshake_client: Rc<dyn WebSocketHandshakeClient>,
        client: Rc<dyn WebSocketClientSink>,
    ) {
        self.create_called.set(true);
        *self.request.borrow_mut() = Some(request);
        *self.pending_handshake_client.borrow_mut() = Some(handshake_client);
        *self.pending_client.borrow_mut() = Some(client);
    }
}

#[derive(Debug, PartialEq, Eq)]
struct SentMessage {
    message_type: WebSocketMessageType,
    data_length: u64,
}

#[derive(Default)]
struct FakeWebSocket {
    is_receiving: Cell<bool>,
    sent_messages: RefCell<Vec<SentMessage>>,
}

impl WebSocketSocket for FakeWebSocket {
    fn send_message(&self, message_type: WebSocketMessageType, data_length: u64) {
        self.sent_messages.borrow_mut().push(SentMessage {
            message_type,
            data_length,
        });
    }

    fn start_receiving(&self) {
        self.is_receiving.set(true);
    }
}

#[derive(Debug)]
struct ConnectionError {
    message: String,
    net_error: i32,
    response_code: i32,
}

#[derive(Debug)]
struct DropChannel {
    was_clean: bool,
    code: u16,
    reason: String,
    elapsed: Option<TimeDelta>,
}

#[derive(Default)]
struct MockDelegate {
    messages: RefCell<Vec<Vec<u8>>>,
    connection_error: RefCell<Option<ConnectionError>>,
    drop_channel: RefCell<Option<DropChannel>>,
    error_message: RefCell<Option<String>>,
    closed: Cell<bool>,
    additional_headers: RefCell<Vec<HttpHeader>>,
}

impl Delegate for MockDelegate {
    fn on_message(&self, message: Vec<u8>) {
        self.messages.borrow_mut().push(message);
    }

    fn on_connection_error(&self, message: &str, net_error: i32, response_code: i32) {
        *self.connection_error.borrow_mut() = Some(ConnectionError {
            message: message.to_owned(),
            net_error,
            response_code,
        });
    }

    fn on_drop_channel(
        &self,
        was_clean: bool,
        code: u16,
        reason: &str,
        elapsed: Option<TimeDelta>,
    ) {
        *self.drop_channel.borrow_mut() = Some(DropChannel {
            was_clean,
            code,
            reason: reason.to_owned(),
            elapsed,
        });
    }

    fn on_error(&self, message: &str) {
        *self.error_message.borrow_mut() = Some(message.to_owned());
    }

    fn on_close(&self) {
        self.closed.set(true);
    }

    fn get_additional_headers(&self) -> Vec<HttpHeader> {
        self.additional_headers.borrow().clone()
    }
}

/// One watch of the fake watchers.
struct WatchSlot {
    on_ready: Rc<dyn Fn()>,
    armed: Cell<bool>,
    live: Cell<bool>,
}

/// The watcher that the client holds. Dropping it cancels the watch.
struct FakeWatcher(Rc<WatchSlot>);

impl PipeWatcher for FakeWatcher {
    fn arm_or_notify(&self) {
        self.0.armed.set(true);
    }
}

impl Drop for FakeWatcher {
    fn drop(&mut self) {
        self.0.live.set(false);
    }
}

#[derive(Default)]
struct FakeWatchers {
    slots: RefCell<Vec<Rc<WatchSlot>>>,
}

impl FakeWatchers {
    fn watch(&self, on_ready: Rc<dyn Fn()>) -> Rc<dyn PipeWatcher> {
        let slot = Rc::new(WatchSlot {
            on_ready,
            armed: Cell::new(false),
            live: Cell::new(true),
        });
        self.slots.borrow_mut().push(Rc::clone(&slot));
        Rc::new(FakeWatcher(slot))
    }

    /// Calls the callback of every armed watcher once. Returns whether any was
    /// armed. A callback that arms again is called by the next pump.
    fn pump(&self) -> bool {
        let ready: Vec<Rc<WatchSlot>> = {
            let mut slots = self.slots.borrow_mut();
            slots.retain(|slot| slot.live.get());
            slots
                .iter()
                .filter(|slot| slot.armed.get())
                .cloned()
                .collect()
        };
        for slot in &ready {
            slot.armed.set(false);
            (slot.on_ready)();
        }
        !ready.is_empty()
    }
}

impl PipeWatcherFactory for FakeWatchers {
    fn watch_readable(
        &self,
        _pipe: &DataPipeConsumer,
        on_ready: Rc<dyn Fn()>,
    ) -> Rc<dyn PipeWatcher> {
        self.watch(on_ready)
    }

    fn watch_writable(
        &self,
        _pipe: &DataPipeProducer,
        on_ready: Rc<dyn Fn()>,
    ) -> Rc<dyn PipeWatcher> {
        self.watch(on_ready)
    }
}

/// Pumps the watchers until `done` holds, as `base::test::RunUntil` does.
fn run_until(watchers: &FakeWatchers, done: impl Fn() -> bool) -> bool {
    for _ in 0..1000 {
        if done() {
            return true;
        }
        if !watchers.pump() {
            return done();
        }
    }
    done()
}

/// Reads from `consumer` until `expected_size` bytes have been received,
/// pumping the watchers in between so that the client refills the pipe.
fn drain_pipe(
    watchers: &FakeWatchers,
    consumer: &DataPipeConsumer,
    expected_size: usize,
) -> Vec<u8> {
    let mut received = Vec::new();
    for _ in 0..1000 {
        if received.len() == expected_size {
            break;
        }
        match consumer.read(expected_size - received.len()) {
            Ok(chunk) => received.extend(chunk),
            Err(DataPipeError::ShouldWait) => {}
            Err(error) => panic!("Unexpected read result: {error:?}"),
        }
        if received.len() == expected_size {
            break;
        }
        if !watchers.pump() {
            break;
        }
    }
    received
}

struct TestConnection {
    client_remote: Rc<dyn WebSocketClientSink>,
    fake_websocket: Rc<FakeWebSocket>,
    server_to_client_producer: DataPipeProducer,
    client_to_server_consumer: DataPipeConsumer,
}

fn network_getter(network: &Rc<MockNetworkContext>) -> NetworkContextGetter {
    let network = Rc::clone(network);
    Rc::new(move || {
        let context: Rc<dyn WebSocketNetworkContext> = network.clone();
        Some(context)
    })
}

fn make_client(
    network_context_getter: NetworkContextGetter,
    delegate: &Rc<MockDelegate>,
    watchers: &Rc<FakeWatchers>,
    command_line: CommandLine,
) -> Rc<StreamingWebSocketClient> {
    StreamingWebSocketClient::new(
        test_url(),
        network_context_getter,
        traffic_annotation(),
        Rc::clone(delegate) as Rc<dyn Delegate>,
        Rc::clone(watchers) as Rc<dyn PipeWatcherFactory>,
        command_line,
    )
}

struct Fixture {
    network: Rc<MockNetworkContext>,
    delegate: Rc<MockDelegate>,
    watchers: Rc<FakeWatchers>,
    client: Rc<StreamingWebSocketClient>,
}

impl Fixture {
    fn new() -> Self {
        let network = Rc::new(MockNetworkContext::default());
        let delegate = Rc::new(MockDelegate::default());
        let watchers = Rc::new(FakeWatchers::default());
        let client = make_client(
            network_getter(&network),
            &delegate,
            &watchers,
            CommandLine::from_argv(["test"]),
        );
        Self {
            network,
            delegate,
            watchers,
            client,
        }
    }

    /// Completes the handshake of the pending connection. If
    /// `client_to_server_capacity` is non-zero, the pipe that the client writes
    /// into has that capacity in bytes, which makes the client write large
    /// messages in several pieces.
    fn complete_handshake(&self, client_to_server_capacity: usize) -> TestConnection {
        assert!(self.network.create_called.get());
        let handshake = self
            .network
            .pending_handshake_client
            .borrow_mut()
            .take()
            .expect("a pending handshake client");
        let client_remote = self
            .network
            .pending_client
            .borrow_mut()
            .take()
            .expect("a pending client target");

        let (server_to_client_producer, readable_consumer) = data_pipe(DEFAULT_PIPE_CAPACITY);
        let capacity = if client_to_server_capacity == 0 {
            DEFAULT_PIPE_CAPACITY
        } else {
            client_to_server_capacity
        };
        let (client_to_server_producer, client_to_server_consumer) = data_pipe(capacity);

        let fake_websocket = Rc::new(FakeWebSocket::default());
        handshake.on_connection_established(
            Rc::clone(&fake_websocket) as Rc<dyn WebSocketSocket>,
            readable_consumer,
            client_to_server_producer,
        );
        TestConnection {
            client_remote,
            fake_websocket,
            server_to_client_producer,
            client_to_server_consumer,
        }
    }

    fn establish_connection(&self, initial_data: Vec<u8>) -> TestConnection {
        self.client.send(initial_data);
        self.complete_handshake(0)
    }
}

#[test]
fn connection_failure() {
    let f = Fixture::new();

    f.client.send(vec![1, 2, 3]);

    assert!(f.network.create_called.get());
    let handshake = f
        .network
        .pending_handshake_client
        .borrow_mut()
        .take()
        .expect("a pending handshake client");

    handshake.on_failure("Connection failed", ERR_FAILED, 500);

    let error = f.delegate.connection_error.borrow();
    let error = error.as_ref().expect("a connection error");
    assert_eq!(error.message, "Connection failed");
    assert_eq!(error.net_error, ERR_FAILED);
    assert_eq!(error.response_code, 500);
}

#[test]
fn channel_dropped() {
    let f = Fixture::new();

    let conn = f.establish_connection(vec![1, 2, 3]);

    conn.client_remote
        .on_drop_channel(true, 1000, "Normal closure");

    {
        let drop = f.delegate.drop_channel.borrow();
        let drop = drop.as_ref().expect("a dropped channel");
        assert!(drop.was_clean);
        assert_eq!(drop.code, 1000);
        assert_eq!(drop.reason, "Normal closure");
        assert!(drop.elapsed.is_some());
    }

    // Sending after disconnection should trigger an error with an empty message.
    f.client.send(vec![2]);
    let error = f.delegate.error_message.borrow();
    assert_eq!(error.as_deref(), Some(""));
}

#[test]
fn message_fragmentation() {
    let f = Fixture::new();

    let conn = f.establish_connection(vec![1, 2, 3]);

    let full_data = "hello world";
    let bytes_written = conn
        .server_to_client_producer
        .write(full_data.as_bytes())
        .expect("a write into the pipe");
    assert_eq!(bytes_written, full_data.len());

    let half_size = full_data.len() / 2;
    conn.client_remote.on_data_frame(
        false,
        WebSocketMessageType::BINARY,
        u64::try_from(half_size).expect("a small size"),
    );

    conn.client_remote.on_data_frame(
        true,
        WebSocketMessageType::CONTINUATION,
        u64::try_from(full_data.len() - half_size).expect("a small size"),
    );

    let messages = f.delegate.messages.borrow();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0], b"hello world");
}

#[test]
fn no_x_client_data_header() {
    let f = Fixture::new();

    f.client.send(vec![1]);

    assert!(f.network.create_called.get());
    assert_eq!(
        f.network.header("X-WebChannel-Content-Type").as_deref(),
        Some("application/x-protobuf")
    );
    assert_eq!(f.network.header("X-Client-Data"), None);
    assert_eq!(f.network.header("x-client-data"), None);
}

#[test]
fn additional_headers() {
    let f = Fixture::new();
    f.delegate
        .additional_headers
        .borrow_mut()
        .push(("Custom-Header".to_owned(), "custom-value".to_owned()));

    f.client.send(vec![1]);

    assert!(f.network.create_called.get());
    assert_eq!(
        f.network.header("X-WebChannel-Content-Type").as_deref(),
        Some("application/x-protobuf")
    );
    assert_eq!(
        f.network.header("Custom-Header").as_deref(),
        Some("custom-value")
    );
}

#[test]
fn web_socket_options_default() {
    let f = Fixture::new();

    f.client.connect();

    assert!(f.network.create_called.get());
    assert_eq!(f.network.options(), Some(kWebSocketOptionBlockAllCookies));
}

#[test]
fn web_socket_options_with_model_execution_url_switch() {
    let f = Fixture::new();
    let mut command_line = CommandLine::from_argv(["test"]);
    command_line.append_switch(
        "optimization-guide-service-model-execution-url",
        MODEL_EXECUTION_URL_SWITCH_VALUE,
    );
    let client = make_client(
        network_getter(&f.network),
        &f.delegate,
        &f.watchers,
        command_line,
    );

    client.connect();

    assert!(f.network.create_called.get());
    assert_eq!(f.network.options(), Some(kWebSocketOptionNone));
}

#[test]
fn invalid_frame_type() {
    let f = Fixture::new();

    let conn = f.establish_connection(vec![1, 2, 3]);

    // Sending a TEXT frame instead of BINARY should trigger an error.
    conn.client_remote
        .on_data_frame(true, WebSocketMessageType::TEXT, 10);

    let error = f.delegate.error_message.borrow();
    let error = error.as_deref().expect("an error message");
    assert!(error.contains("Invalid WebSocket frame"), "{error}");
}

#[test]
fn message_too_large() {
    let f = Fixture::new();

    let conn = f.establish_connection(vec![1, 2, 3]);

    // A frame larger than 1 MB should trigger an error.
    conn.client_remote
        .on_data_frame(true, WebSocketMessageType::BINARY, (1 << 20) + 1);

    let error = f.delegate.error_message.borrow();
    let error = error.as_deref().expect("an error message");
    assert!(error.contains("Invalid WebSocket frame"), "{error}");
}

#[test]
fn explicit_close() {
    let f = Fixture::new();

    f.client.send(vec![1]);
    f.client.close();

    f.client.send(vec![2]);
    let error = f.delegate.error_message.borrow();
    assert_eq!(error.as_deref(), Some(""));
}

#[test]
fn outbound_data_verification() {
    let f = Fixture::new();
    let initial_payload = vec![10, 20, 30, 40];
    let conn = f.establish_connection(initial_payload.clone());

    assert!(run_until(&f.watchers, || {
        conn.fake_websocket.is_receiving.get()
            && conn.fake_websocket.sent_messages.borrow().len() == 1
    }));

    {
        let sent = conn.fake_websocket.sent_messages.borrow();
        assert_eq!(sent[0].message_type, WebSocketMessageType::BINARY);
        assert_eq!(
            sent[0].data_length,
            u64::try_from(initial_payload.len()).expect("a small size")
        );
    }

    let read_buffer = conn
        .client_to_server_consumer
        .read(initial_payload.len())
        .expect("the frame bytes");
    assert_eq!(read_buffer, initial_payload);

    // Send additional data while the connection is active.
    let next_payload = vec![50, 60];
    f.client.send(next_payload.clone());

    assert!(run_until(&f.watchers, || {
        conn.fake_websocket.sent_messages.borrow().len() == 2
    }));

    {
        let sent = conn.fake_websocket.sent_messages.borrow();
        assert_eq!(sent[1].message_type, WebSocketMessageType::BINARY);
        assert_eq!(
            sent[1].data_length,
            u64::try_from(next_payload.len()).expect("a small size")
        );
    }

    let next_read_buffer = conn
        .client_to_server_consumer
        .read(next_payload.len())
        .expect("the frame bytes");
    assert_eq!(next_read_buffer, next_payload);
}

#[test]
fn pre_connection_queueing() {
    let f = Fixture::new();
    let msg1 = vec![1, 2, 3];
    let msg2 = vec![4, 5];
    let msg3 = vec![6, 7, 8, 9];

    // Buffer multiple messages before the connection is established.
    f.client.send(msg1.clone());
    f.client.send(msg2.clone());
    f.client.send(msg3.clone());

    let conn = f.complete_handshake(0);

    assert!(run_until(&f.watchers, || {
        conn.fake_websocket.sent_messages.borrow().len() == 3
    }));

    {
        let sent = conn.fake_websocket.sent_messages.borrow();
        assert_eq!(sent[0].data_length, msg1.len() as u64);
        assert_eq!(sent[1].data_length, msg2.len() as u64);
        assert_eq!(sent[2].data_length, msg3.len() as u64);
    }

    let expected_combined = vec![1, 2, 3, 4, 5, 6, 7, 8, 9];
    let read_buffer = conn
        .client_to_server_consumer
        .read(expected_combined.len())
        .expect("the frame bytes");
    assert_eq!(read_buffer, expected_combined);
}

#[test]
fn message_larger_than_pipe_is_written_in_pieces() {
    const PIPE_CAPACITY: usize = 16;
    let f = Fixture::new();
    let payload: Vec<u8> = (0..PIPE_CAPACITY * 5)
        .map(|i| u8::try_from(i % 256).expect("a byte"))
        .collect();

    f.client.send(payload.clone());
    let conn = f.complete_handshake(PIPE_CAPACITY);

    // One frame is announced for the whole message, even though the bytes are
    // written in several pieces.
    assert!(run_until(&f.watchers, || {
        conn.fake_websocket.sent_messages.borrow().len() == 1
    }));
    assert_eq!(
        conn.fake_websocket.sent_messages.borrow()[0].data_length,
        payload.len() as u64
    );

    assert_eq!(
        drain_pipe(&f.watchers, &conn.client_to_server_consumer, payload.len()),
        payload
    );
    assert!(f.delegate.error_message.borrow().is_none());
}

#[test]
fn messages_queued_behind_partial_write_keep_order() {
    const PIPE_CAPACITY: usize = 8;
    let f = Fixture::new();
    let first = vec![0xAA; PIPE_CAPACITY * 3];
    let second = vec![1, 2, 3];
    let third = vec![0xBB; PIPE_CAPACITY * 2];

    // `first` is flushed when the handshake completes, but only partly fits in
    // the pipe. Wait until the frame is announced, which means the client is
    // open and `first` is stuck in the pipe.
    f.client.send(first.clone());
    let conn = f.complete_handshake(PIPE_CAPACITY);
    assert!(run_until(&f.watchers, || {
        conn.fake_websocket.sent_messages.borrow().len() == 1
    }));

    // Sent while `first` is still stuck in the pipe. They must not interleave.
    f.client.send(second.clone());
    f.client.send(third.clone());

    let mut expected = Vec::new();
    expected.extend_from_slice(&first);
    expected.extend_from_slice(&second);
    expected.extend_from_slice(&third);
    assert_eq!(
        drain_pipe(&f.watchers, &conn.client_to_server_consumer, expected.len()),
        expected
    );

    let sent = conn.fake_websocket.sent_messages.borrow();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[0].data_length, first.len() as u64);
    assert_eq!(sent[1].data_length, second.len() as u64);
    assert_eq!(sent[2].data_length, third.len() as u64);
    assert!(f.delegate.error_message.borrow().is_none());
}

#[test]
fn mojo_pipe_disconnect() {
    let f = Fixture::new();

    let conn = f.establish_connection(vec![1, 2, 3]);

    // Dropping the client remote simulates a network service crash or a
    // disconnect.
    conn.client_remote.on_pipe_disconnected();

    assert!(f.delegate.closed.get());

    // Sending after the disconnect fails immediately.
    f.client.send(vec![1]);
    let error = f.delegate.error_message.borrow();
    assert_eq!(error.as_deref(), Some(""));
}

#[test]
fn data_pipe_write_failure() {
    let f = Fixture::new();

    let conn = f.establish_connection(vec![1, 2, 3]);

    // Drop the consumer, so that writing into the producer fails.
    drop(conn.client_to_server_consumer);

    f.client.send(vec![1, 2, 3]);

    let error = f.delegate.error_message.borrow();
    assert_eq!(error.as_deref(), Some("Failed to write to WebSocket."));
}

#[test]
fn service_url() {
    let f = Fixture::new();

    assert_eq!(f.client.service_url(), &test_url());
}

#[test]
fn null_network_context() {
    let f = Fixture::new();
    let null_getter: NetworkContextGetter = Rc::new(|| None);
    let client = make_client(
        null_getter,
        &f.delegate,
        &f.watchers,
        CommandLine::from_argv(["test"]),
    );

    client.send(vec![1, 2, 3]);

    let error = f.delegate.error_message.borrow();
    assert_eq!(error.as_deref(), Some("Failed to get NetworkContext."));
}
