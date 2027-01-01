// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/streaming_client/streaming_websocket_client.h` and `.cc`: a
//! reusable WebSocket client that keeps one connection to a service and
//! streams binary messages over it.
//!
//! The Mojo parts that the C++ class uses are traits in this module, which the
//! caller implements:
//!
//! - [`WebSocketNetworkContext`] is the part of `NetworkContext` that the client
//!   calls, `CreateWebSocket`. The client gives it the handshake target and the
//!   client target, which the network calls back through.
//! - [`WebSocketSocket`] is the `WebSocket` that the network returns.
//! - [`WebSocketHandshakeClient`] and [`WebSocketClientSink`] are the calls that
//!   the network makes on the client. The client implements them with its own
//!   targets, which hold a `Weak` to the client.
//! - [`PipeWatcher`] and [`PipeWatcherFactory`] are `mojo::SimpleWatcher`. A
//!   watcher calls its callback when the data pipe it watches is ready, and
//!   only when it is armed.
//!
//! The network calls are synchronous. A callback of the network runs in the
//! call that the network makes, as the C++ does in its Mojo message handlers.
//! The client does not hold a `RefCell` borrow while it calls the network, a
//! watcher or the delegate.
//!
//! The process command line is read once, when the client is created. The C++
//! reads it on each connection.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::command_line::CommandLine;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::bindings::{DataPipeConsumer, DataPipeError, DataPipeProducer};
use chromium_mojom::services::network::public::mojom::network_context::{
    kWebSocketOptionBlockAllCookies, kWebSocketOptionNone,
};
use chromium_mojom::services::network::public::mojom::websocket::WebSocketMessageType;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use url_s2::gurl::GURL;

/// `kMaxIncomingMessageSize`: the largest message that the client accepts.
pub const MAX_INCOMING_MESSAGE_SIZE: usize = 1 << 20;

/// `MOJO_RESULT_FAILED_PRECONDITION`.
const MOJO_RESULT_FAILED_PRECONDITION: i32 = 9;

/// The command line switch that makes the connection keep its cookies. The
/// string is the C++ `"optimization-guide-service-model-execution-url"`.
const MODEL_EXECUTION_URL_SWITCH: &str = "optimization-guide-service-model-execution-url";

/// A header of the handshake request: the name and the value.
pub type HttpHeader = (String, String);

/// `StreamingWebSocketClient::Delegate`. The callbacks run synchronously, from
/// the Mojo message handlers. An implementation that calls into a callback
/// that may destroy the client must post a task first.
pub trait Delegate {
    /// `OnMessage`: a full binary message was received from the server.
    fn on_message(&self, message: Vec<u8>);

    /// `OnConnectionError`: the handshake failed.
    fn on_connection_error(&self, message: &str, net_error: i32, response_code: i32);

    /// `OnDropChannel`: the server dropped the channel. `elapsed` is set if the
    /// connection was open, and holds how long it was open.
    fn on_drop_channel(&self, was_clean: bool, code: u16, reason: &str, elapsed: Option<TimeDelta>);

    /// `OnError`: reading, writing or frame validation failed.
    fn on_error(&self, message: &str);

    /// `OnClose`: the Mojo pipe disconnected.
    fn on_close(&self);

    /// `OnConnected`: the connection is established. Does nothing by default.
    fn on_connected(&self) {}

    /// `GetAdditionalHeaders`: headers for the handshake request. None by
    /// default.
    fn get_additional_headers(&self) -> Vec<HttpHeader> {
        Vec::new()
    }
}

/// The arguments of `NetworkContext::CreateWebSocket` that the client chooses.
/// The other arguments are fixed by the C++ code: no storage access, the
/// isolation info of an internal request for the origin of the service URL,
/// the browser as the originating process, the origin of the service URL, the
/// default client security state, no Mojo observers or header client, no
/// throttling profile, the no-op network restrictions id, and an unknown target
/// address space and network. The caller of [`WebSocketNetworkContext`] supplies
/// them.
#[derive(Clone, Debug)]
pub struct WebSocketRequest {
    /// The service URL, for the handshake.
    pub url: GURL,
    /// `requested_protocols`: always empty.
    pub requested_protocols: Vec<String>,
    /// The headers that the delegate gives, followed by
    /// `X-WebChannel-Content-Type: application/x-protobuf`.
    pub additional_headers: Vec<HttpHeader>,
    /// `kWebSocketOptionBlockAllCookies`, or `kWebSocketOptionNone` if the
    /// command line has the model execution URL switch.
    pub options: u32,
    /// The traffic annotation of the connection.
    pub traffic_annotation: NetworkTrafficAnnotationTag,
}

/// The part of `network::mojom::NetworkContext` that the client calls.
pub trait WebSocketNetworkContext {
    /// `CreateWebSocket(...)`. `handshake_client` receives the handshake
    /// results. `client` is the target of the `WebSocketClient` calls, and is
    /// bound when the connection is established.
    fn create_web_socket(
        &self,
        request: WebSocketRequest,
        handshake_client: Rc<dyn WebSocketHandshakeClient>,
        client: Rc<dyn WebSocketClientSink>,
    );
}

/// Returns the network context, or `None` where the C++ getter returns null.
pub type NetworkContextGetter = Rc<dyn Fn() -> Option<Rc<dyn WebSocketNetworkContext>>>;

/// The part of `network::mojom::WebSocket` that the client calls.
pub trait WebSocketSocket {
    /// `SendMessage(type, data_length)`: announces a frame of `data_length`
    /// bytes. The bytes follow in the data pipe.
    fn send_message(&self, message_type: WebSocketMessageType, data_length: u64);

    /// `StartReceiving()`.
    fn start_receiving(&self);
}

/// The calls of `network::mojom::WebSocketHandshakeClient`, which the network
/// makes on the client. The client implements them with [`HandshakeTarget`].
pub trait WebSocketHandshakeClient {
    /// `OnOpeningHandshakeStarted`.
    fn on_opening_handshake_started(&self);

    /// `OnFailure`: the handshake failed.
    fn on_failure(&self, message: &str, net_error: i32, response_code: i32);

    /// `OnConnectionEstablished`. The response is not used by the client. The
    /// network gives the client the socket and the two ends of the data pipes.
    fn on_connection_established(
        &self,
        socket: Rc<dyn WebSocketSocket>,
        readable: DataPipeConsumer,
        writable: DataPipeProducer,
    );

    /// The disconnect of the handshake pipe.
    fn on_pipe_disconnected(&self);
}

/// The calls of `network::mojom::WebSocketClient`, which the network makes on
/// the client. The client implements them with [`ClientTarget`].
pub trait WebSocketClientSink {
    /// `OnDataFrame`.
    fn on_data_frame(&self, finish: bool, message_type: WebSocketMessageType, data_len: u64);

    /// `OnDropChannel`.
    fn on_drop_channel(&self, was_clean: bool, code: u16, reason: &str);

    /// `OnClosingHandshake`.
    fn on_closing_handshake(&self);

    /// The disconnect of the client pipe.
    fn on_pipe_disconnected(&self);
}

/// `mojo::SimpleWatcher` with `ArmingPolicy::MANUAL`. Dropping it cancels the
/// watch.
pub trait PipeWatcher {
    /// `ArmOrNotify()`: arranges for the callback to be called once, when the
    /// pipe is ready. If the pipe is ready already, the callback may be called
    /// later, not inside this call.
    fn arm_or_notify(&self);
}

/// Creates the watchers of the two pipes of a connection.
pub trait PipeWatcherFactory {
    /// Watches the readable signal of `pipe`.
    fn watch_readable(
        &self,
        pipe: &DataPipeConsumer,
        on_ready: Rc<dyn Fn()>,
    ) -> Rc<dyn PipeWatcher>;

    /// Watches the writable signal of `pipe`.
    fn watch_writable(
        &self,
        pipe: &DataPipeProducer,
        on_ready: Rc<dyn Fn()>,
    ) -> Rc<dyn PipeWatcher>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Initialized,
    Connecting,
    Open,
    Disconnected,
}

/// A client message that arrived while the client receiver was paused.
enum DeferredMessage {
    DataFrame {
        finish: bool,
        message_type: WebSocketMessageType,
        data_len: u64,
    },
    DropChannel {
        was_clean: bool,
        code: u16,
        reason: String,
    },
}

/// The state of the client, kept in a `RefCell`. No borrow is held while a
/// callback, a watcher or the network is called.
struct Inner {
    state: State,
    connection_open_time: TimeTicks,
    /// `pending_read_data_`: a message that is being reassembled. Its length is
    /// the size that the frames announced.
    pending_read_data: Vec<u8>,
    /// `pending_read_data_index_`: the number of valid bytes of
    /// `pending_read_data`.
    pending_read_data_index: usize,
    pending_read_finished: bool,
    /// `pending_write_data_`: messages not yet completely written. The front
    /// one may be partly written.
    pending_write_data: VecDeque<Vec<u8>>,
    /// Bytes of the front message that are already in the pipe.
    current_write_offset: usize,
    /// Whether `send_message` has been called for the front message.
    head_message_announced: bool,
    /// Whether the handshake receiver is bound.
    handshake_bound: bool,
    /// Whether the handshake receiver still reports its disconnect. C++ clears
    /// the handler once the connection is established.
    handshake_disconnect_active: bool,
    /// Whether the client receiver is bound. It is bound when the connection
    /// is established.
    client_bound: bool,
    /// Whether the client receiver is paused. The C++ pauses it while a frame
    /// is read.
    client_paused: bool,
    /// Messages that arrived while the client receiver was paused. Mojo
    /// delivers them after the receiver is resumed, in order.
    deferred: VecDeque<DeferredMessage>,
    websocket: Option<Rc<dyn WebSocketSocket>>,
    readable: Option<DataPipeConsumer>,
    readable_watcher: Option<Rc<dyn PipeWatcher>>,
    writable: Option<DataPipeProducer>,
    writable_watcher: Option<Rc<dyn PipeWatcher>>,
}

impl Inner {
    fn new() -> Self {
        Self {
            state: State::Initialized,
            connection_open_time: TimeTicks::default(),
            pending_read_data: Vec::new(),
            pending_read_data_index: 0,
            pending_read_finished: false,
            pending_write_data: VecDeque::new(),
            current_write_offset: 0,
            head_message_announced: false,
            handshake_bound: false,
            handshake_disconnect_active: false,
            client_bound: false,
            client_paused: false,
            deferred: VecDeque::new(),
            websocket: None,
            readable: None,
            readable_watcher: None,
            writable: None,
            writable_watcher: None,
        }
    }
}

/// What a write into the client pipe left to do.
enum WriteStep {
    /// The pipe is full or the message is partly written. Arm the watcher.
    Arm(Option<Rc<dyn PipeWatcher>>),
    /// The whole front message is written. Write the next one.
    Next,
    /// The pipe is closed.
    Failed,
}

/// `StreamingWebSocketClient`.
pub struct StreamingWebSocketClient {
    weak: Weak<Self>,
    service_url: GURL,
    network_context_getter: NetworkContextGetter,
    traffic_annotation: NetworkTrafficAnnotationTag,
    delegate: Rc<dyn Delegate>,
    watchers: Rc<dyn PipeWatcherFactory>,
    command_line: CommandLine,
    inner: RefCell<Inner>,
}

/// The target of the handshake calls. It holds a `Weak` to the client, so the
/// network, which holds the target, does not keep the client alive.
pub struct HandshakeTarget {
    client: Weak<StreamingWebSocketClient>,
}

/// The target of the `WebSocketClient` calls. It holds a `Weak` to the client.
pub struct ClientTarget {
    client: Weak<StreamingWebSocketClient>,
}

impl StreamingWebSocketClient {
    /// Creates a client for `service_url`. `command_line` is the process
    /// command line, which is read for the model execution URL switch.
    pub fn new(
        service_url: GURL,
        network_context_getter: NetworkContextGetter,
        traffic_annotation: NetworkTrafficAnnotationTag,
        delegate: Rc<dyn Delegate>,
        watchers: Rc<dyn PipeWatcherFactory>,
        command_line: CommandLine,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak: weak.clone(),
            service_url,
            network_context_getter,
            traffic_annotation,
            delegate,
            watchers,
            command_line,
            inner: RefCell::new(Inner::new()),
        })
    }

    /// `service_url()`.
    pub fn service_url(&self) -> &GURL {
        &self.service_url
    }

    /// `Connect()`: starts the handshake if the client is neither connecting
    /// nor open.
    pub fn connect(&self) {
        {
            let s = self.inner.borrow();
            if matches!(s.state, State::Connecting | State::Open) {
                return;
            }
        }
        self.inner.borrow_mut().state = State::Connecting;

        let Some(network) = (self.network_context_getter)() else {
            self.on_error("Failed to get NetworkContext.");
            return;
        };

        {
            let mut s = self.inner.borrow_mut();
            s.handshake_bound = true;
            s.handshake_disconnect_active = true;
        }
        let handshake = Rc::new(HandshakeTarget {
            client: self.weak.clone(),
        });
        let client = Rc::new(ClientTarget {
            client: self.weak.clone(),
        });

        let mut additional_headers = self.delegate.get_additional_headers();
        additional_headers.push((
            "X-WebChannel-Content-Type".to_owned(),
            "application/x-protobuf".to_owned(),
        ));
        // When using a manual URL we usually need to send cookies for auth (to
        // hit internal servers).
        let options = if self.command_line.has_switch(MODEL_EXECUTION_URL_SWITCH) {
            kWebSocketOptionNone
        } else {
            kWebSocketOptionBlockAllCookies
        };
        network.create_web_socket(
            WebSocketRequest {
                url: self.service_url.clone(),
                requested_protocols: Vec::new(),
                additional_headers,
                options,
                traffic_annotation: self.traffic_annotation,
            },
            handshake,
            client,
        );
    }

    /// `Send()`: sends a binary message. If the client is not connected, it
    /// connects and queues the message.
    pub fn send(&self, request: Vec<u8>) {
        if u32::try_from(request.len()).is_err() || self.state() == State::Disconnected {
            self.on_error("");
            return;
        }

        // Always queue: a previous message may still be partly written, in
        // which case this one waits its turn to keep the framing intact.
        let (initialized, drain_now) = {
            let mut s = self.inner.borrow_mut();
            s.pending_write_data.push_back(request);
            (
                s.state == State::Initialized,
                s.state == State::Open && s.pending_write_data.len() == 1,
            )
        };
        if initialized {
            self.connect();
            return;
        }

        // Only start a drain if nothing was queued. Otherwise the front message
        // is partly written and its watcher is armed, so the drain continues
        // with this message once the pipe has room.
        if drain_now {
            self.write_to_data_pipe();
        }
    }

    /// `Close()`: closes the connection and resets the state.
    pub fn close(&self) {
        self.close_pipe();
    }

    fn state(&self) -> State {
        self.inner.borrow().state
    }

    /// `WriteToDataPipe`, without a result: the watcher reports readiness only.
    fn write_to_data_pipe(&self) {
        loop {
            // Announce the front message once. The network reads exactly
            // `message.len()` bytes for this frame, and the rest of the message
            // may come in pieces as the pipe drains.
            let announce = {
                let s = self.inner.borrow();
                assert!(s.state == State::Open, "CHECK(state_ == kOpen)");
                let Some(message) = s.pending_write_data.front() else {
                    return;
                };
                if s.head_message_announced {
                    None
                } else {
                    Some((s.websocket.clone(), message.len()))
                }
            };
            if let Some((websocket, message_len)) = announce {
                if let Some(websocket) = websocket {
                    // The BINARY type: the message is a binary protobuf. TEXT is
                    // for JSON.
                    websocket.send_message(
                        WebSocketMessageType::BINARY,
                        u64::try_from(message_len).unwrap_or(u64::MAX),
                    );
                }
                self.inner.borrow_mut().head_message_announced = true;
            }

            let step = {
                let mut guard = self.inner.borrow_mut();
                let s = &mut *guard;
                let (Some(writable), Some(message)) =
                    (s.writable.as_ref(), s.pending_write_data.front())
                else {
                    return;
                };
                let message_len = message.len();
                let offset = s.current_write_offset;
                match writable.write(message.get(offset..).unwrap_or_default()) {
                    Ok(written) => {
                        s.current_write_offset = offset + written;
                        if s.current_write_offset < message_len {
                            WriteStep::Arm(s.writable_watcher.clone())
                        } else {
                            s.pending_write_data.pop_front();
                            s.current_write_offset = 0;
                            s.head_message_announced = false;
                            WriteStep::Next
                        }
                    }
                    Err(DataPipeError::ShouldWait) => WriteStep::Arm(s.writable_watcher.clone()),
                    Err(DataPipeError::Closed) => WriteStep::Failed,
                }
            };
            match step {
                WriteStep::Arm(watcher) => {
                    if let Some(watcher) = watcher {
                        watcher.arm_or_notify();
                    }
                    return;
                }
                WriteStep::Failed => {
                    self.on_error("Failed to write to WebSocket.");
                    return;
                }
                WriteStep::Next => {}
            }
        }
    }

    /// The readable watcher's callback, and the first read of a frame.
    /// `ReadFromDataPipe`.
    fn read_from_data_pipe(&self) {
        let step = {
            let mut guard = self.inner.borrow_mut();
            let s = &mut *guard;
            if s.state != State::Open {
                // The watchers are cancelled when the pipe closes, so a late
                // callback does nothing.
                return;
            }
            assert!(
                s.pending_read_data_index < s.pending_read_data.len(),
                "CHECK_LT(pending_read_data_index_, pending_read_data_.size())"
            );
            let want = s.pending_read_data.len() - s.pending_read_data_index;
            let Some(readable) = s.readable.as_ref() else {
                return;
            };
            match readable.read(want) {
                Ok(bytes) => {
                    let index = s.pending_read_data_index;
                    for (dst, src) in s.pending_read_data.iter_mut().skip(index).zip(&bytes) {
                        *dst = *src;
                    }
                    s.pending_read_data_index = index + bytes.len();
                    if s.pending_read_data_index < s.pending_read_data.len() {
                        ReadStep::Arm(s.readable_watcher.clone())
                    } else {
                        // The frame is complete: resume the receiver.
                        s.client_paused = false;
                        if s.pending_read_finished {
                            ReadStep::Complete
                        } else {
                            ReadStep::Resumed
                        }
                    }
                }
                Err(DataPipeError::ShouldWait) => ReadStep::Arm(s.readable_watcher.clone()),
                Err(DataPipeError::Closed) => ReadStep::Failed,
            }
        };
        match step {
            ReadStep::Arm(watcher) => {
                if let Some(watcher) = watcher {
                    watcher.arm_or_notify();
                }
            }
            ReadStep::Resumed => self.drain_deferred(),
            ReadStep::Complete => {
                self.process_completed_response();
                self.drain_deferred();
            }
            ReadStep::Failed => self.on_error(&format!(
                "Reading WebSocket frame failed: {MOJO_RESULT_FAILED_PRECONDITION}"
            )),
        }
    }

    /// `ProcessCompletedResponse`.
    fn process_completed_response(&self) {
        let message = {
            let mut s = self.inner.borrow_mut();
            s.pending_read_data_index = 0;
            s.pending_read_finished = false;
            std::mem::take(&mut s.pending_read_data)
        };
        self.delegate.on_message(message);
    }

    /// `ClosePipe()`: resets the connection. Does nothing if it is already
    /// closed.
    fn close_pipe(&self) {
        let released = {
            let mut guard = self.inner.borrow_mut();
            let s = &mut *guard;
            if s.state == State::Disconnected {
                return;
            }
            s.state = State::Disconnected;
            s.handshake_bound = false;
            s.handshake_disconnect_active = false;
            s.client_bound = false;
            s.client_paused = false;
            s.deferred.clear();
            s.pending_write_data.clear();
            s.current_write_offset = 0;
            s.head_message_announced = false;
            s.pending_read_data_index = 0;
            s.pending_read_finished = false;
            s.pending_read_data.clear();
            (
                s.websocket.take(),
                s.readable_watcher.take(),
                s.readable.take(),
                s.writable_watcher.take(),
                s.writable.take(),
            )
        };
        // Dropping the handles and watchers may run code, so it is done
        // without the borrow.
        drop(released);
    }

    /// `OnError()`.
    fn on_error(&self, message: &str) {
        self.close_pipe();
        self.delegate.on_error(message);
    }

    /// `OnMojoPipeDisconnect()`.
    fn on_mojo_pipe_disconnect(&self) {
        self.close_pipe();
        self.delegate.on_close();
    }

    // Handshake calls. The network calls these through HandshakeTarget.

    fn handshake_on_failure(&self, message: &str, net_error: i32, response_code: i32) {
        if !self.inner.borrow().handshake_bound {
            return;
        }
        self.close_pipe();
        self.delegate
            .on_connection_error(message, net_error, response_code);
    }

    fn handshake_on_connection_established(
        &self,
        socket: Rc<dyn WebSocketSocket>,
        readable: DataPipeConsumer,
        writable: DataPipeProducer,
    ) {
        if !self.inner.borrow().handshake_bound {
            return;
        }
        {
            let s = self.inner.borrow();
            assert!(s.websocket.is_none(), "CHECK(!websocket_.is_bound())");
            assert!(s.state == State::Connecting, "CHECK(state_ == kConnecting)");
        }

        let readable_watcher = self
            .watchers
            .watch_readable(&readable, self.readable_callback());
        let writable_watcher = self
            .watchers
            .watch_writable(&writable, self.writable_callback());
        {
            let mut s = self.inner.borrow_mut();
            s.websocket = Some(Rc::clone(&socket));
            s.readable = Some(readable);
            s.readable_watcher = Some(readable_watcher);
            s.writable = Some(writable);
            s.writable_watcher = Some(writable_watcher);
            // The handshake receiver will disconnect soon. The client receiver
            // takes over the disconnect notification.
            s.handshake_disconnect_active = false;
            s.client_bound = true;
        }

        // In order to catch network process crashes, the client watches the
        // client receiver, as the C++ does.
        socket.start_receiving();

        {
            let mut s = self.inner.borrow_mut();
            s.state = State::Open;
            s.connection_open_time = ticks_now();
        }

        // Flush the messages that were queued before the connection opened.
        // Writing may fail, which closes the socket.
        self.write_to_data_pipe_if_open();

        if self.state() == State::Open {
            self.delegate.on_connected();
        }
    }

    /// The flush after establishing the connection. The connection may be
    /// closed already by the time the flush runs.
    fn write_to_data_pipe_if_open(&self) {
        if self.state() == State::Open {
            self.write_to_data_pipe();
        }
    }

    fn handshake_on_pipe_disconnected(&self) {
        let (bound, active) = {
            let s = self.inner.borrow();
            (s.handshake_bound, s.handshake_disconnect_active)
        };
        if bound && active {
            self.on_mojo_pipe_disconnect();
        }
    }

    // Client calls. The network calls these through ClientTarget.

    /// Dispatches a client message, or defers it while the receiver is paused.
    fn receive_client_message(&self, message: DeferredMessage) {
        {
            let mut s = self.inner.borrow_mut();
            if !s.client_bound {
                return;
            }
            if s.client_paused {
                s.deferred.push_back(message);
                return;
            }
        }
        self.dispatch_client_message(message);
        self.drain_deferred();
    }

    /// Dispatches the deferred messages in order, for as long as the receiver
    /// is resumed.
    fn drain_deferred(&self) {
        loop {
            let next = {
                let mut s = self.inner.borrow_mut();
                if !s.client_bound || s.client_paused {
                    return;
                }
                s.deferred.pop_front()
            };
            match next {
                Some(message) => self.dispatch_client_message(message),
                None => return,
            }
        }
    }

    fn dispatch_client_message(&self, message: DeferredMessage) {
        match message {
            DeferredMessage::DataFrame {
                finish,
                message_type,
                data_len,
            } => self.on_data_frame(finish, message_type, data_len),
            DeferredMessage::DropChannel {
                was_clean,
                code,
                reason,
            } => self.on_drop_channel(was_clean, code, &reason),
        }
    }

    /// `OnDataFrame`.
    fn on_data_frame(&self, finish: bool, message_type: WebSocketMessageType, data_len: u64) {
        enum Frame {
            Empty,
            Invalid(String),
            Read,
        }
        let frame = {
            let mut guard = self.inner.borrow_mut();
            let s = &mut *guard;
            assert!(s.state == State::Open, "CHECK_EQ(state_, kOpen)");
            assert!(
                s.pending_read_data_index == s.pending_read_data.len(),
                "CHECK_EQ(pending_read_data_index_, pending_read_data_.size())"
            );
            assert!(!s.pending_read_finished, "CHECK(!pending_read_finished_)");
            if data_len == 0 {
                Frame::Empty
            } else {
                let old_size = s.pending_read_data_index;
                let new_size = usize::try_from(data_len)
                    .ok()
                    .and_then(|len| old_size.checked_add(len));
                let type_ok = matches!(
                    message_type,
                    WebSocketMessageType::BINARY | WebSocketMessageType::CONTINUATION
                );
                match new_size {
                    Some(new_size)
                        if type_ok
                            && data_len <= u64::from(u32::MAX)
                            && new_size <= MAX_INCOMING_MESSAGE_SIZE =>
                    {
                        s.pending_read_data.resize(new_size, 0);
                        s.pending_read_finished = finish;
                        s.client_paused = true;
                        Frame::Read
                    }
                    _ => Frame::Invalid(format!(
                        "Invalid WebSocket frame (type: {}, len: {data_len})",
                        message_type as i32
                    )),
                }
            }
        };
        match frame {
            Frame::Empty => {
                if finish {
                    self.process_completed_response();
                }
            }
            Frame::Invalid(message) => self.on_error(&message),
            Frame::Read => self.read_from_data_pipe(),
        }
    }

    /// `OnDropChannel`.
    fn on_drop_channel(&self, was_clean: bool, code: u16, reason: &str) {
        let elapsed = {
            let s = self.inner.borrow();
            assert!(
                s.state == State::Open || s.state == State::Connecting,
                "CHECK(state_ == kOpen || state_ == kConnecting)"
            );
            (s.state == State::Open).then(|| ticks_now() - s.connection_open_time)
        };
        self.close_pipe();
        self.delegate
            .on_drop_channel(was_clean, code, reason, elapsed);
    }

    fn client_pipe_disconnected(&self) {
        if self.inner.borrow().client_bound {
            self.on_mojo_pipe_disconnect();
        }
    }

    fn readable_callback(&self) -> Rc<dyn Fn()> {
        let weak = self.weak.clone();
        Rc::new(move || {
            if let Some(client) = weak.upgrade() {
                client.read_from_data_pipe();
            }
        })
    }

    fn writable_callback(&self) -> Rc<dyn Fn()> {
        let weak = self.weak.clone();
        Rc::new(move || {
            if let Some(client) = weak.upgrade() {
                // Nothing is written after the connection closes, as the C++
                // watcher is cancelled then.
                client.write_to_data_pipe_if_open();
            }
        })
    }
}

/// The result of reading the client pipe.
enum ReadStep {
    Arm(Option<Rc<dyn PipeWatcher>>),
    Resumed,
    Complete,
    Failed,
}

impl WebSocketHandshakeClient for HandshakeTarget {
    fn on_opening_handshake_started(&self) {}

    fn on_failure(&self, message: &str, net_error: i32, response_code: i32) {
        if let Some(client) = self.client.upgrade() {
            client.handshake_on_failure(message, net_error, response_code);
        }
    }

    fn on_connection_established(
        &self,
        socket: Rc<dyn WebSocketSocket>,
        readable: DataPipeConsumer,
        writable: DataPipeProducer,
    ) {
        if let Some(client) = self.client.upgrade() {
            client.handshake_on_connection_established(socket, readable, writable);
        }
    }

    fn on_pipe_disconnected(&self) {
        if let Some(client) = self.client.upgrade() {
            client.handshake_on_pipe_disconnected();
        }
    }
}

impl WebSocketClientSink for ClientTarget {
    fn on_data_frame(&self, finish: bool, message_type: WebSocketMessageType, data_len: u64) {
        if let Some(client) = self.client.upgrade() {
            client.receive_client_message(DeferredMessage::DataFrame {
                finish,
                message_type,
                data_len,
            });
        }
    }

    fn on_drop_channel(&self, was_clean: bool, code: u16, reason: &str) {
        if let Some(client) = self.client.upgrade() {
            client.receive_client_message(DeferredMessage::DropChannel {
                was_clean,
                code,
                reason: reason.to_owned(),
            });
        }
    }

    fn on_closing_handshake(&self) {}

    fn on_pipe_disconnected(&self) {
        if let Some(client) = self.client.upgrade() {
            client.client_pipe_disconnected();
        }
    }
}

/// `base::TimeTicks::Now()`: the time since the first call in this process,
/// measured with the monotonic clock.
fn ticks_now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

#[cfg(test)]
mod tests;
