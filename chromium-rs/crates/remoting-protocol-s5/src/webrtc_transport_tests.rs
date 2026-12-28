// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_transport_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::event::TextEvent;
use components_sync_s6::signaling::jingle_data_structures::{
    JingleTransportInfo, NamedCandidate, SessionDescription,
};
use crypto_s1::reference::ReferencePrimitives;
use remoting_base_s2::protocol::errors::ErrorCode;
use remoting_base_s2::protocol::message_pipe::{MessagePipe, MessagePipeEventHandler};
use remoting_base_s2::protocol::network_settings::NetworkSettings;
use remoting_base_s2::protocol::transport::{TransportRole, TransportRoute};
use remoting_base_s2::source_location::SourceLocation;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_host_s12::transport_context::TransportContext;
use remoting_protocol_s4::message_serialization::parse_message;

use crate::fake_webrtc::{
    FakeLibrary, FakePortAllocator, FakePortAllocatorFactory, FakeVideoEncoderFactory,
};
use crate::webrtc_api::{self as api, MediaType};
use crate::webrtc_transport::{
    EventHandler, WebrtcTransport, WebrtcTransportContext, WebrtcTransportEnvironment,
};

const CHANNEL_NAME: &str = "test_channel";
const AUTH_KEY: &str = "Test auth key";

type Slot = Rc<RefCell<Option<Rc<WebrtcTransport>>>>;

/// Receives the transport-info messages of one side.
type TransportInfoHook = Rc<dyn Fn(Box<JingleTransportInfo<api::Candidate>>)>;

/// A channel that the host opened, with the pipe on the client.
type IncomingPipe = (String, Box<dyn MessagePipe<CompoundBuffer>>);

/// Routes the transport-info messages between the host and the client.
struct Routing {
    host: Slot,
    client: Slot,
    /// When set, the messages from the host go to this hook, not the client.
    host_hook: RefCell<Option<TransportInfoHook>>,
    /// The last session description that the client sent.
    last_client_description: RefCell<Option<SessionDescription>>,
}

/// Records the events of one transport.
struct TestEventHandler {
    slot: Slot,
    destroy_on_error: Rc<Cell<bool>>,
    connecting: Cell<u32>,
    connected: Cell<u32>,
    error: RefCell<Option<ErrorCode>>,
    incoming: RefCell<Vec<IncomingPipe>>,
}

impl TestEventHandler {
    fn new(slot: Slot, destroy_on_error: Rc<Cell<bool>>) -> Self {
        Self {
            slot,
            destroy_on_error,
            connecting: Cell::new(0),
            connected: Cell::new(0),
            error: RefCell::new(None),
            incoming: RefCell::new(Vec::new()),
        }
    }
}

impl EventHandler for TestEventHandler {
    fn on_webrtc_transport_connecting(&self) {
        self.connecting.set(self.connecting.get() + 1);
    }

    fn on_webrtc_transport_connected(&self) {
        self.connected.set(self.connected.get() + 1);
    }

    fn on_webrtc_transport_error(
        &self,
        error: ErrorCode,
        _error_details: &str,
        _error_location: &SourceLocation,
    ) {
        *self.error.borrow_mut() = Some(error);
        if self.destroy_on_error.get() {
            // The transport is destroyed, as the C++ test resets it.
            let transport = self.slot.borrow_mut().take();
            drop(transport);
        }
    }

    fn on_webrtc_transport_protocol_changed(&self) {}

    fn on_webrtc_transport_incoming_data_channel(
        &self,
        name: &str,
        pipe: Box<dyn MessagePipe<CompoundBuffer>>,
    ) {
        self.incoming.borrow_mut().push((name.to_string(), pipe));
    }

    fn on_webrtc_transport_media_stream_added(&self, _stream: Rc<dyn api::MediaStreamInterface>) {}

    fn on_webrtc_transport_media_stream_removed(&self, _stream: Rc<dyn api::MediaStreamInterface>) {
    }

    fn on_webrtc_transport_route_changed(&self, _route: &TransportRoute) {}
}

/// Records the events of a message pipe.
#[derive(Default)]
struct TestPipeHandler {
    open: Cell<bool>,
    closed: Cell<bool>,
    messages: RefCell<Vec<CompoundBuffer>>,
}

impl MessagePipeEventHandler<CompoundBuffer> for TestPipeHandler {
    fn on_message_pipe_open(&self) {
        self.open.set(true);
    }

    fn on_message_received(&self, message: Box<CompoundBuffer>) {
        self.messages.borrow_mut().push(*message);
    }

    fn on_message_pipe_closed(&self) {
        self.closed.set(true);
    }
}

struct Fixture {
    queue: TaskQueue,
    library: Rc<FakeLibrary>,
    primitives: Rc<ReferencePrimitives>,
    routing: Rc<Routing>,
    host_handler: Rc<TestEventHandler>,
    client_handler: Rc<TestEventHandler>,
    destroy_on_error: Rc<Cell<bool>>,
    /// Whether the client uses a wrong key.
    client_key: &'static str,
    host_pipe: Option<Box<dyn MessagePipe<CompoundBuffer>>>,
    host_pipe_handler: Rc<TestPipeHandler>,
    client_pipe: Option<Box<dyn MessagePipe<CompoundBuffer>>>,
    client_pipe_handler: Rc<TestPipeHandler>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        WebrtcTransport::set_data_channel_polling_interval_for_tests(TimeDelta::from_micros(0));
        let host: Slot = Rc::new(RefCell::new(None));
        let client: Slot = Rc::new(RefCell::new(None));
        let destroy_on_error = Rc::new(Cell::new(false));
        Self {
            library: Rc::new(FakeLibrary::new(queue.clone())),
            primitives: Rc::new(ReferencePrimitives),
            routing: Rc::new(Routing {
                host: host.clone(),
                client: client.clone(),
                host_hook: RefCell::new(None),
                last_client_description: RefCell::new(None),
            }),
            host_handler: Rc::new(TestEventHandler::new(host, destroy_on_error.clone())),
            client_handler: Rc::new(TestEventHandler::new(client, destroy_on_error.clone())),
            destroy_on_error,
            client_key: AUTH_KEY,
            host_pipe: None,
            host_pipe_handler: Rc::new(TestPipeHandler::default()),
            client_pipe: None,
            client_pipe_handler: Rc::new(TestPipeHandler::default()),
            queue,
        }
    }

    fn make_transport(
        &self,
        role: TransportRole,
        handler: &Rc<TestEventHandler>,
        slot: &Slot,
        video_encoder: Option<Box<dyn api::VideoEncoderFactory>>,
    ) -> Rc<WebrtcTransport> {
        let context: Rc<TransportContext<(), FakePortAllocator>> = TransportContext::new(
            Box::new(FakePortAllocatorFactory),
            (),
            None,
            role,
            Rc::new(self.queue.clone()),
        );
        let context: Rc<dyn WebrtcTransportContext> = context;
        let environment = WebrtcTransportEnvironment {
            library: self.library.clone(),
            primitives: self.primitives.clone(),
            task_queue: self.queue.clone(),
            disable_authentication: false,
        };
        let handler_dyn: Rc<dyn EventHandler> = handler.clone();
        let event_handler: Weak<dyn EventHandler> = Rc::downgrade(&handler_dyn);
        let transport = Rc::new(WebrtcTransport::new(
            environment,
            context,
            video_encoder,
            event_handler,
            None,
        ));
        *slot.borrow_mut() = Some(transport.clone());
        transport
    }

    fn initialize_connection(&self) {
        let host = self.make_transport(
            TransportRole::Server,
            &self.host_handler,
            &self.routing.host,
            Some(Box::new(FakeVideoEncoderFactory)),
        );
        // A stream must be present for the offer to be valid if neither
        // offer_to_receive option is set, so the host adds a video transceiver.
        host.peer_connection()
            .expect("host peer connection")
            .add_transceiver(MediaType::Video)
            .expect("add transceiver");

        self.make_transport(
            TransportRole::Client,
            &self.client_handler,
            &self.routing.client,
            None,
        );
    }

    fn start_connection(&mut self) {
        let host = self.routing.host.borrow().clone().expect("host transport");
        let client = self
            .routing
            .client
            .borrow()
            .clone()
            .expect("client transport");

        let host_routing = self.routing.clone();
        let host_callback: Rc<dyn Fn(Box<JingleTransportInfo<api::Candidate>>)> =
            Rc::new(move |info| {
                let hook = host_routing.host_hook.borrow().clone();
                if let Some(hook) = hook {
                    hook(info);
                    return;
                }
                let client = host_routing.client.borrow().clone();
                if let Some(client) = client {
                    assert!(client.process_transport_info(&info));
                }
            });
        host.start(AUTH_KEY, host_callback);

        let client_routing = self.routing.clone();
        let client_callback: Rc<dyn Fn(Box<JingleTransportInfo<api::Candidate>>)> =
            Rc::new(move |info| {
                if info.session_description.is_some() {
                    *client_routing.last_client_description.borrow_mut() =
                        info.session_description.clone();
                }
                let host = client_routing.host.borrow().clone();
                if let Some(host) = host {
                    assert!(host.process_transport_info(&info));
                }
            });
        client.start(self.client_key, client_callback);

        let settings = NetworkSettings::with_flags(NetworkSettings::NAT_TRAVERSAL_OUTGOING);
        host.apply_network_settings(&settings);
        client.apply_network_settings(&settings);
    }

    /// Runs the queue until `done` holds, or gives up. Returns `done()`.
    fn run_until(&self, done: impl Fn() -> bool) -> bool {
        for _ in 0..1000 {
            self.queue.run_until_idle();
            if done() {
                return true;
            }
            self.queue.fast_forward_by(TimeDelta::from_millis(20));
        }
        done()
    }

    fn both_connected(&self) -> bool {
        self.host_handler.connected.get() == 1 && self.client_handler.connected.get() == 1
    }

    fn wait_until_connected(&self) {
        assert!(self.run_until(|| self.both_connected()));
        assert!(self.client_handler.error.borrow().is_none());
        assert!(self.host_handler.error.borrow().is_none());
    }

    /// Waits for the client to get the channel, and starts its pipe.
    fn expect_client_data_stream(&mut self) {
        let incoming_ready = || !self.client_handler.incoming.borrow().is_empty();
        assert!(self.run_until(incoming_ready));
        let (name, mut pipe) = self.client_handler.incoming.borrow_mut().remove(0);
        assert_eq!(name, CHANNEL_NAME);
        pipe.start(Rc::downgrade(&self.client_pipe_handler)
            as Weak<dyn MessagePipeEventHandler<CompoundBuffer>>);
        self.client_pipe = Some(pipe);
    }

    fn create_host_data_stream(&mut self) {
        let host = self.routing.host.borrow().clone().expect("host transport");
        let mut pipe = host
            .create_outgoing_channel(CHANNEL_NAME)
            .expect("outgoing channel");
        pipe.start(Rc::downgrade(&self.host_pipe_handler)
            as Weak<dyn MessagePipeEventHandler<CompoundBuffer>>);
        self.host_pipe = Some(pipe);
    }
}

fn parse_text(message: &CompoundBuffer) -> Option<Box<TextEvent>> {
    parse_message::<TextEvent>(message)
}

#[test]
fn connects() {
    let mut fixture = Fixture::new();
    fixture.initialize_connection();
    fixture.start_connection();
    fixture.wait_until_connected();
}

#[test]
fn invalid_auth_key() {
    let mut fixture = Fixture::new();
    fixture.client_key = "Incorrect Key";
    fixture.initialize_connection();
    fixture.start_connection();

    assert!(fixture.run_until(|| fixture.client_handler.error.borrow().is_some()));
    assert_eq!(
        *fixture.client_handler.error.borrow(),
        Some(ErrorCode::AuthenticationFailed)
    );
}

#[test]
fn data_stream() {
    let mut fixture = Fixture::new();
    fixture.initialize_connection();
    fixture.start_connection();

    // The host creates the channel right after the connection starts, before
    // the handshake runs. The C++ test does this in its connecting callback.
    fixture.create_host_data_stream();
    fixture.expect_client_data_stream();
    assert!(fixture.run_until(|| fixture.host_pipe_handler.open.get()));
    assert!(fixture.client_pipe_handler.open.get());
    assert!(fixture.host_pipe.is_some());

    let message = TextEvent {
        text: Some("Hello".to_string()),
        ..TextEvent::default()
    };
    fixture
        .host_pipe
        .as_mut()
        .expect("host pipe")
        .send(&message, Box::new(|| {}));
    assert!(fixture.run_until(|| !fixture.client_pipe_handler.messages.borrow().is_empty()));

    let messages = fixture.client_pipe_handler.messages.borrow();
    assert_eq!(messages.len(), 1);
    let received = parse_text(messages.first().expect("one message")).expect("text event");
    assert_eq!(received.text(), "Hello");
}

#[test]
fn data_stream_late() {
    let mut fixture = Fixture::new();
    fixture.initialize_connection();
    fixture.start_connection();
    fixture.wait_until_connected();

    fixture.create_host_data_stream();
    fixture.expect_client_data_stream();
    assert!(fixture.run_until(|| fixture.host_pipe_handler.open.get()));
    assert!(fixture.client_pipe_handler.open.get());
    assert!(fixture.host_pipe.is_some());
}

#[test]
fn terminate_data_channel() {
    let mut fixture = Fixture::new();
    fixture.initialize_connection();
    fixture.start_connection();
    fixture.wait_until_connected();

    fixture.create_host_data_stream();
    fixture.expect_client_data_stream();
    assert!(fixture.run_until(|| fixture.host_pipe_handler.open.get()));

    fixture.destroy_on_error.set(true);

    // Destroy the pipe on the client side. It must be closed on the host side.
    fixture.client_pipe = None;
    assert!(fixture.run_until(|| fixture.host_pipe_handler.closed.get()));
    assert_eq!(*fixture.host_handler.error.borrow(), None);
}

#[test]
fn destroy_on_failed_pending_candidate_in_on_local_description_set() {
    let mut fixture = Fixture::new();
    fixture.initialize_connection();
    fixture.start_connection();
    fixture.wait_until_connected();
    assert!(fixture.routing.last_client_description.borrow().is_some());

    fixture.destroy_on_error.set(true);

    // After the host's SetLocalDescription() reaches kHaveLocalOffer, queue a
    // candidate with an invalid mid, then replay the client's answer so that
    // the state returns to kStable before OnLocalDescriptionSet() runs.
    let routing = fixture.routing.clone();
    let queue = fixture.queue.clone();
    let hook: Rc<dyn Fn(Box<JingleTransportInfo<api::Candidate>>)> = Rc::new(move |info| {
        if info.session_description.is_none() {
            return;
        }
        let routing = routing.clone();
        let queue_task = move || {
            let host = routing.host.borrow().clone();
            let Some(host) = host else {
                return;
            };
            let bad_candidate = JingleTransportInfo {
                candidates: vec![NamedCandidate::new(
                    "invalid_mid",
                    api::Candidate::default(),
                    Some(0),
                )],
                session_description: None,
            };
            assert!(host.process_transport_info(&bad_candidate));
            let answer = JingleTransportInfo {
                candidates: Vec::new(),
                session_description: routing.last_client_description.borrow().clone(),
            };
            assert!(host.process_transport_info(&answer));
        };
        // The task runs after SetLocalDescription() and before the
        // posted OnLocalDescriptionSet() callback.
        queue.post(queue_task);
    });
    *fixture.routing.host_hook.borrow_mut() = Some(hook);

    let host = fixture
        .routing
        .host
        .borrow()
        .clone()
        .expect("host transport");
    host.request_sdp_restart();

    assert!(fixture.run_until(|| fixture.host_handler.error.borrow().is_some()));
    assert_eq!(
        *fixture.host_handler.error.borrow(),
        Some(ErrorCode::ChannelConnectionError)
    );
    assert!(fixture.routing.host.borrow().is_none());
}
