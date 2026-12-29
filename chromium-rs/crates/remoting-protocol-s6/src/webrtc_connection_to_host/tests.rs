// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`WebrtcConnectionToHost`]. The C++ file has no unit test, so these
//! tests are written for its states, its two channels, a failed channel, the
//! media streams and the session. The WebRTC transport is a fake that the tests
//! drive through the event handler that the connection gave it, as the real
//! transport would.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_proto::remoting::proto::audio::AudioPacket;
use chromium_proto::remoting::proto::control::{
    ActiveDisplay, Capabilities, ClientResolution, CursorShapeInfo, ExtensionMessage,
    HostCursorPosition, KeyboardLayout, MicrophoneControl, PairingResponse, TransportInfo,
    VideoLayout,
};
use chromium_proto::remoting::proto::event::{ClipboardEvent, KeyEvent};
use components_lens_s1::thread_wrapper::SingleThreadTaskRunner;
use components_sync_s6::signaling::jingle_data_structures::JingleTransportInfo;
use crypto_s1::primitives::Primitives;
use crypto_s1::reference::ReferencePrimitives;
use remoting_base_s1::constants::{CONTROL_CHANNEL_NAME, EVENT_CHANNEL_NAME};
use remoting_base_s2::protocol::client_stub::ClientStub;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;
use remoting_base_s2::protocol::cursor_shape_stub::CursorShapeStub;
use remoting_base_s2::protocol::errors::ErrorCode;
use remoting_base_s2::protocol::keyboard_layout_stub::KeyboardLayoutStub;
use remoting_base_s2::protocol::message_pipe::{MessagePipe, MessagePipeEventHandler};
use remoting_base_s2::protocol::microphone_stub::MicrophoneStub;
use remoting_base_s2::protocol::network_settings::NetworkSettings;
use remoting_base_s2::protocol::session::{Session, SessionEventHandler, State as SessionState};
use remoting_base_s2::protocol::transport::{TransportRole, TransportRoute};
use remoting_base_s2::source_location::SourceLocation;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_codec_s1::desktop_frame::DesktopFrame;
use remoting_codec_s1::libyuv::{I420Mut, Libyuv, Nv12Mut, PlaneMut, PlaneRef, YuvRef};
use remoting_protocol_s1::frame_consumer::{FrameConsumer, PixelFormat};
use remoting_protocol_s1::port_allocator_factory::CreatePortAllocatorResult;
use remoting_protocol_s1::session_options_provider::SessionOptionsProvider;
use remoting_protocol_s2::audio_stub::AudioStub;
use remoting_protocol_s2::connection_to_host::{ConnectionToHost, HostEventCallback, State};
use remoting_protocol_s2::frame_stats::{FrameStats, FrameStatsConsumer};
use remoting_protocol_s2::sdp_message::SdpVideoFormat;
use remoting_protocol_s2::video_renderer::VideoRenderer;
use remoting_protocol_s3::webrtc_audio_fifo_sink_adapter::{AudioTrack, AudioTrackSink};
use remoting_protocol_s3::webrtc_video_track_source::VideoSinkInterface;
use remoting_protocol_s5::webrtc_api::{
    self as api, Candidate, RtcConfiguration, RtcError, SdpParseError, SdpType,
};
use remoting_protocol_s5::webrtc_transport::{
    EventHandler, WebrtcTransportContext, WebrtcTransportEnvironment,
};
use remoting_protocol_s5::webrtc_video_api::{VideoFrame, VideoTrack as VideoTrackApi};

use super::{SessionTransport, TransportMaker, WebrtcConnectionToHost, WebrtcTransportHandle};
use crate::test_support::{open_pipe, FakeMessagePipe, FakePipeState};

/// What the fake transport has seen, and the handler that the tests drive.
#[derive(Default)]
struct TransportShared {
    handler: Option<Weak<dyn EventHandler>>,
    /// The outgoing channels that were created, with their names, in order.
    channels: Vec<(String, Rc<RefCell<FakePipeState>>)>,
    network_settings_applied: usize,
    audio_task_runners_set: usize,
    decoder_factory_given: bool,
}

/// A WebRTC transport that records the calls of the connection.
struct FakeTransport {
    shared: Rc<RefCell<TransportShared>>,
}

impl WebrtcTransportHandle for FakeTransport {
    fn create_outgoing_channel(&self, name: &str) -> Option<Box<dyn MessagePipe<CompoundBuffer>>> {
        let (pipe, state) = FakeMessagePipe::new();
        self.shared
            .borrow_mut()
            .channels
            .push((name.to_string(), state));
        Some(Box::new(pipe))
    }

    fn apply_network_settings(&self, _network_settings: &NetworkSettings) {
        self.shared.borrow_mut().network_settings_applied += 1;
    }

    fn set_audio_task_runner(&self, _audio_task_runner: Rc<dyn SingleThreadTaskRunner>) {
        self.shared.borrow_mut().audio_task_runners_set += 1;
    }

    fn start(
        &self,
        _auth_key: &str,
        _send_transport_info_callback: Rc<dyn Fn(Box<JingleTransportInfo<Candidate>>)>,
    ) {
    }

    fn process_transport_info(&self, _transport_info: &JingleTransportInfo<Candidate>) -> bool {
        true
    }
}

/// What the fake session has seen, and the handler that the tests drive.
struct SessionShared {
    handler: Option<Weak<dyn SessionEventHandler>>,
    /// The error that the session reports.
    error: ErrorCode,
    /// The errors that `close()` was given, in order.
    closes: Vec<ErrorCode>,
}

impl Default for SessionShared {
    fn default() -> Self {
        Self {
            handler: None,
            error: ErrorCode::Ok,
            closes: Vec::new(),
        }
    }
}

/// A session that reports its state changes to the handler it was given.
struct FakeSession {
    shared: Rc<RefCell<SessionShared>>,
}

impl Session for FakeSession {
    type Authenticator = ();
    type SessionPlugin = ();
    type Transport = SessionTransport;

    fn set_event_handler(&mut self, event_handler: Weak<dyn SessionEventHandler>) {
        self.shared.borrow_mut().handler = Some(event_handler);
    }

    fn error(&self) -> ErrorCode {
        self.shared.borrow().error
    }

    fn jid(&self) -> &str {
        ""
    }

    fn authenticator(&self) -> &() {
        &()
    }

    fn set_transport(&mut self, _transport: Weak<std::cell::RefCell<SessionTransport>>) {}

    fn close(&mut self, error: ErrorCode, _error_details: &str, _error_location: &SourceLocation) {
        let handler = {
            let mut shared = self.shared.borrow_mut();
            shared.closes.push(error);
            shared.handler.clone()
        };
        let state = if error == ErrorCode::Ok {
            SessionState::Closed
        } else {
            self.shared.borrow_mut().error = error;
            SessionState::Failed
        };
        // The handler runs with no borrow of the session's state held.
        if let Some(handler) = handler.and_then(|weak| weak.upgrade()) {
            handler.on_session_state_change(state);
        }
    }

    fn add_plugin(&mut self, _plugin: Weak<RefCell<()>>) {}
}

/// The host event callback, which records the states it is told.
#[derive(Default)]
struct FakeHostEventCallback {
    states: Vec<(State, ErrorCode)>,
}

impl HostEventCallback for FakeHostEventCallback {
    fn on_connection_state(&mut self, state: State, error: ErrorCode) {
        self.states.push((state, error));
    }

    fn on_connection_ready(&mut self, _ready: bool) {}

    fn on_route_changed(&mut self, _channel_name: &str, _route: &TransportRoute) {}
}

/// A client stub whose calls do nothing.
struct FakeClientStub;

impl ClipboardStub for FakeClientStub {
    fn inject_clipboard_event(&mut self, _event: &ClipboardEvent) {}
}

impl CursorShapeStub for FakeClientStub {
    fn set_cursor_shape(&mut self, _cursor_shape: &CursorShapeInfo) {}

    fn set_host_cursor_position(&mut self, _position: &HostCursorPosition) {}
}

impl KeyboardLayoutStub for FakeClientStub {
    fn set_keyboard_layout(&mut self, _keyboard_layout: &KeyboardLayout) {}
}

impl MicrophoneStub for FakeClientStub {
    fn control_microphone(&mut self, _control: &MicrophoneControl) {}
}

impl ClientStub for FakeClientStub {
    fn set_capabilities(&mut self, _capabilities: &Capabilities) {}

    fn set_pairing_response(&mut self, _pairing_response: &PairingResponse) {}

    fn deliver_host_message(&mut self, _message: &ExtensionMessage) {}

    fn set_video_layout(&mut self, _video_layout: &VideoLayout) {}

    fn set_transport_info(&mut self, _transport_info: &TransportInfo) {}

    fn set_active_display(&mut self, _active_display: &ActiveDisplay) {}
}

/// A clipboard stub that counts the events it is given.
#[derive(Default)]
struct CountingClipboardStub {
    injected: usize,
}

impl ClipboardStub for CountingClipboardStub {
    fn inject_clipboard_event(&mut self, _event: &ClipboardEvent) {
        self.injected += 1;
    }
}

/// An audio stub that ignores the packets.
struct FakeAudioStub;

impl AudioStub for FakeAudioStub {
    fn process_audio_packet(&mut self, _audio_packet: Box<AudioPacket>, done: Box<dyn FnOnce()>) {
        done();
    }
}

/// A task runner for the audio. The tests post no task to it.
struct FakeTaskRunner;

impl SingleThreadTaskRunner for FakeTaskRunner {
    fn post_task(&self, _task: Box<dyn FnOnce()>) {}

    fn post_delayed_task(&self, _delay: TimeDelta, _task: Box<dyn FnOnce()>) {}

    fn post_delayed_task_at(&self, _target_time: TimeTicks, _task: Box<dyn FnOnce()>) {}

    fn belongs_to_current_thread(&self) -> bool {
        true
    }
}

/// A video track that counts the sinks that are added and removed.
#[derive(Default)]
struct FakeVideoTrack {
    adds: RefCell<usize>,
    removes: RefCell<usize>,
}

impl VideoTrackApi for FakeVideoTrack {
    fn add_or_update_sink(&self, _sink: Weak<dyn VideoSinkInterface<VideoFrame>>) {
        *self.adds.borrow_mut() += 1;
    }

    fn remove_sink(&self, _sink: &Weak<dyn VideoSinkInterface<VideoFrame>>) {
        *self.removes.borrow_mut() += 1;
    }
}

/// An audio track that counts the sinks that are added and removed.
#[derive(Default)]
struct FakeAudioTrack {
    adds: RefCell<usize>,
    removes: RefCell<usize>,
}

impl AudioTrack for FakeAudioTrack {
    fn add_sink(&self, _sink: Weak<dyn AudioTrackSink>) {
        *self.adds.borrow_mut() += 1;
    }

    fn remove_sink(&self, _sink: &Weak<dyn AudioTrackSink>) {
        *self.removes.borrow_mut() += 1;
    }
}

/// A media stream with the given tracks.
struct FakeMediaStream {
    id: String,
    video: Vec<Rc<FakeVideoTrack>>,
    audio: Vec<Rc<FakeAudioTrack>>,
}

impl api::MediaStreamInterface for FakeMediaStream {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn get_video_tracks(&self) -> Vec<Rc<dyn VideoTrackApi>> {
        self.video
            .iter()
            .cloned()
            .map(|track| -> Rc<dyn VideoTrackApi> { track })
            .collect()
    }

    fn get_audio_tracks(&self) -> Vec<Rc<dyn AudioTrack>> {
        self.audio
            .iter()
            .cloned()
            .map(|track| -> Rc<dyn AudioTrack> { track })
            .collect()
    }
}

/// The frame consumer of the fake renderer. The tests draw no frame, so
/// allocating one is an error.
struct FakeFrameConsumer;

impl FrameConsumer for FakeFrameConsumer {
    type Frame = Box<dyn DesktopFrame + Send>;

    fn allocate_frame(&mut self, _size: (i32, i32)) -> Self::Frame {
        panic!("the connection tests draw no frame");
    }

    fn draw_frame(&mut self, _frame: Self::Frame, done: Box<dyn FnOnce()>) {
        done();
    }

    fn get_pixel_format(&mut self) -> PixelFormat {
        PixelFormat::Bgra
    }
}

/// The statistics consumer of the fake renderer, which ignores the statistics.
struct FakeFrameStatsConsumer;

impl FrameStatsConsumer for FakeFrameStatsConsumer {
    fn on_video_frame_stats(&mut self, _stats: &FrameStats) {}
}

/// The renderer that the connection gives its video adapter.
struct FakeVideoRenderer {
    video_stub: (),
    frame_consumer: FakeFrameConsumer,
    stats_consumer: FakeFrameStatsConsumer,
}

impl VideoRenderer for FakeVideoRenderer {
    type ClientContext = ();
    type VideoStub = ();
    type FrameConsumer = FakeFrameConsumer;

    fn initialize(
        &mut self,
        _client_context: &(),
        _stats_consumer: Weak<RefCell<dyn FrameStatsConsumer>>,
    ) -> bool {
        true
    }

    fn get_video_stub(&mut self) -> &mut () {
        &mut self.video_stub
    }

    fn get_frame_consumer(&mut self) -> &mut FakeFrameConsumer {
        &mut self.frame_consumer
    }

    fn get_frame_stats_consumer(&mut self) -> &mut dyn FrameStatsConsumer {
        &mut self.stats_consumer
    }
}

/// A libyuv that does no conversion. The tests send no frame, so none is
/// converted.
struct NoConversionYuv;

impl Libyuv for NoConversionYuv {
    fn argb_to_i420(&self, _src: PlaneRef<'_>, _dst: I420Mut<'_>, _width: usize, _height: usize) {}

    fn argb_to_i444(&self, _src: PlaneRef<'_>, _dst: I420Mut<'_>, _width: usize, _height: usize) {}

    fn argb_to_nv12(&self, _src: PlaneRef<'_>, _dst: Nv12Mut<'_>, _width: usize, _height: usize) {}

    fn i420_to_argb(&self, _src: YuvRef<'_>, _dst: PlaneMut<'_>, _width: usize, _height: usize) {}

    fn i420_to_abgr(&self, _src: YuvRef<'_>, _dst: PlaneMut<'_>, _width: usize, _height: usize) {}

    fn i444_to_argb(&self, _src: YuvRef<'_>, _dst: PlaneMut<'_>, _width: usize, _height: usize) {}

    fn i444_to_abgr(&self, _src: YuvRef<'_>, _dst: PlaneMut<'_>, _width: usize, _height: usize) {}
}

/// The WebRTC library. The transport is made by the fake maker, so the library
/// is never asked for a peer connection.
struct FakeLibrary;

impl api::WebrtcLibrary for FakeLibrary {
    fn prepare_current_thread(&self) {}

    fn create_peer_connection_factory(
        &self,
        _dependencies: api::PeerConnectionFactoryDependencies,
    ) -> Rc<dyn api::PeerConnectionFactory> {
        Rc::new(FakeFactory)
    }

    fn create_builtin_video_decoder_factory(&self) -> Box<dyn api::VideoDecoderFactory> {
        Box::new(FakeDecoderFactory)
    }

    fn create_session_description(
        &self,
        _sdp_type: SdpType,
        sdp: &str,
    ) -> Result<Box<api::SessionDescriptionInterface>, SdpParseError> {
        Err(SdpParseError {
            description: "the connection tests parse no description".to_string(),
            line: sdp.to_string(),
        })
    }
}

/// A peer connection factory that fails to make a connection.
struct FakeFactory;

impl api::PeerConnectionFactory for FakeFactory {
    fn create_peer_connection_or_error(
        &self,
        _configuration: RtcConfiguration,
        _observer: Rc<dyn api::PeerConnectionObserver>,
        _allocator: Option<Box<dyn api::PortAllocator>>,
    ) -> Result<Rc<dyn api::PeerConnection>, RtcError> {
        Err(RtcError::new(
            "the connection tests make no peer connection",
        ))
    }
}

struct FakeDecoderFactory;

impl api::VideoDecoderFactory for FakeDecoderFactory {}

/// The transport context. The fake maker does not read it.
struct FakeTransportContext;

impl WebrtcTransportContext for FakeTransportContext {
    fn role(&self) -> TransportRole {
        TransportRole::Client
    }

    fn preferred_video_format(&self) -> Option<SdpVideoFormat> {
        None
    }

    fn get_turn_max_rate_kbps(&self) -> i32 {
        0
    }

    fn create_port_allocator(
        self: Rc<Self>,
        _session_options_provider: Weak<dyn SessionOptionsProvider>,
    ) -> CreatePortAllocatorResult<dyn api::PortAllocator> {
        CreatePortAllocatorResult::default()
    }
}

/// A key press with a USB keycode, which the C++ dispatcher requires.
fn key_event() -> KeyEvent {
    KeyEvent {
        usb_keycode: Some(4),
        pressed: Some(true),
        ..KeyEvent::default()
    }
}

/// A test fixture: a connection over the fake transport and session, with the
/// stubs and the renderer set as a caller sets them.
struct Fixture {
    connection: WebrtcConnectionToHost<FakeSession, FakeVideoRenderer>,
    transport: Rc<RefCell<TransportShared>>,
    session: Rc<RefCell<SessionShared>>,
    callback: Rc<RefCell<FakeHostEventCallback>>,
    _client_stub: Rc<RefCell<FakeClientStub>>,
    _clipboard_stub: Rc<RefCell<CountingClipboardStub>>,
    _renderer: Rc<RefCell<FakeVideoRenderer>>,
}

impl Fixture {
    fn new() -> Self {
        let transport = Rc::new(RefCell::new(TransportShared::default()));
        let maker_shared = transport.clone();
        let maker: TransportMaker = Rc::new(
            move |_environment: WebrtcTransportEnvironment,
                  _context: Rc<dyn WebrtcTransportContext>,
                  handler: Weak<dyn EventHandler>,
                  decoder_factory: Option<Box<dyn api::VideoDecoderFactory>>| {
                {
                    let mut shared = maker_shared.borrow_mut();
                    shared.handler = Some(handler);
                    shared.decoder_factory_given = decoder_factory.is_some();
                }
                Rc::new(FakeTransport {
                    shared: maker_shared.clone(),
                }) as Rc<dyn WebrtcTransportHandle>
            },
        );
        let library: Rc<dyn api::WebrtcLibrary> = Rc::new(FakeLibrary);
        let primitives: Rc<dyn Primitives> = Rc::new(ReferencePrimitives);
        let libyuv: Arc<dyn Libyuv + Send + Sync> = Arc::new(NoConversionYuv);
        let mut connection = WebrtcConnectionToHost::with_transport_maker(
            library,
            primitives,
            TaskQueue::default(),
            libyuv,
            false,
            maker,
        );

        let client_stub = Rc::new(RefCell::new(FakeClientStub));
        let client_dyn: Rc<RefCell<dyn ClientStub>> = client_stub.clone();
        connection.set_client_stub(Rc::downgrade(&client_dyn));
        let clipboard_stub = Rc::new(RefCell::new(CountingClipboardStub::default()));
        let clipboard_dyn: Rc<RefCell<dyn ClipboardStub>> = clipboard_stub.clone();
        connection.set_clipboard_stub(Rc::downgrade(&clipboard_dyn));
        let renderer = Rc::new(RefCell::new(FakeVideoRenderer {
            video_stub: (),
            frame_consumer: FakeFrameConsumer,
            stats_consumer: FakeFrameStatsConsumer,
        }));
        connection.set_video_renderer(Rc::downgrade(&renderer));

        Self {
            connection,
            transport,
            session: Rc::new(RefCell::new(SessionShared::default())),
            callback: Rc::new(RefCell::new(FakeHostEventCallback::default())),
            _client_stub: client_stub,
            _clipboard_stub: clipboard_stub,
            _renderer: renderer,
        }
    }

    /// Connects with the fake session, and tells the connection about it.
    fn connect(&mut self) {
        let session = FakeSession {
            shared: self.session.clone(),
        };
        let callback: Rc<RefCell<dyn HostEventCallback>> = self.callback.clone();
        self.connection.connect(
            Box::new(session),
            Rc::new(FakeTransportContext),
            Rc::downgrade(&callback),
        );
    }

    /// The transport's event handler, as the transport would hold it.
    fn transport_events(&self) -> Rc<dyn EventHandler> {
        let handler = self.transport.borrow().handler.clone();
        handler
            .and_then(|weak| weak.upgrade())
            .expect("the connection gave the transport a handler")
    }

    /// The session's state handler.
    fn session_events(&self) -> Rc<dyn SessionEventHandler> {
        let handler = self.session.borrow().handler.clone();
        handler
            .and_then(|weak| weak.upgrade())
            .expect("the connection gave the session a handler")
    }

    /// The pipe of the outgoing channel that was created with `name`.
    fn outgoing(&self, name: &str) -> Rc<RefCell<FakePipeState>> {
        self.transport
            .borrow()
            .channels
            .iter()
            .rev()
            .find(|(channel, _)| channel == name)
            .map(|(_, state)| state.clone())
            .expect("the transport created the channel")
    }

    /// Delivers an incoming data channel `name` and returns the state of its pipe.
    fn incoming(&self, name: &str) -> Rc<RefCell<FakePipeState>> {
        let (pipe, state) = FakeMessagePipe::new();
        self.transport_events()
            .on_webrtc_transport_incoming_data_channel(name, Box::new(pipe));
        state
    }

    /// Opens the event and the control channels, which makes the connection `CONNECTED`.
    fn connect_channels(&mut self) -> (Rc<RefCell<FakePipeState>>, Rc<RefCell<FakePipeState>>) {
        self.connect();
        self.transport_events().on_webrtc_transport_connecting();
        let event = self.outgoing(EVENT_CHANNEL_NAME);
        open_pipe(&event);
        let control = self.incoming(CONTROL_CHANNEL_NAME);
        open_pipe(&control);
        (event, control)
    }

    fn host_states(&self) -> Vec<(State, ErrorCode)> {
        self.callback.borrow().states.clone()
    }
}

/// Whether the control dispatcher exists and its channel is connected.
fn control_connected(fixture: &Fixture) -> bool {
    let core = fixture.connection.core.borrow();
    core.control_dispatcher
        .as_ref()
        .is_some_and(|control| control.borrow().base().is_connected())
}

/// Closes the pipe of `state`, as the peer would.
fn close_pipe(state: &Rc<RefCell<FakePipeState>>) {
    let handler = state.borrow().handler.clone();
    let handler: Option<Rc<dyn MessagePipeEventHandler<CompoundBuffer>>> =
        handler.and_then(|weak| weak.upgrade());
    if let Some(handler) = handler {
        handler.on_message_pipe_closed();
    }
}

#[test]
fn starts_in_the_initializing_state() {
    let fixture = Fixture::new();

    assert_eq!(fixture.connection.state(), State::Initializing);
    assert!(fixture.host_states().is_empty());
}

#[test]
fn connect_reports_connecting() {
    let mut fixture = Fixture::new();

    fixture.connect();

    assert_eq!(fixture.connection.state(), State::Connecting);
    assert_eq!(
        fixture.host_states(),
        vec![(State::Connecting, ErrorCode::Ok)]
    );
}

#[test]
fn transport_connecting_creates_the_event_channel() {
    let mut fixture = Fixture::new();
    fixture.connect();

    fixture.transport_events().on_webrtc_transport_connecting();

    let names: Vec<String> = fixture
        .transport
        .borrow()
        .channels
        .iter()
        .map(|(name, _)| name.clone())
        .collect();
    assert_eq!(names, vec![EVENT_CHANNEL_NAME.to_string()]);
}

#[test]
fn connected_once_both_channels_are_open() {
    let mut fixture = Fixture::new();
    fixture.connect();
    fixture.transport_events().on_webrtc_transport_connecting();
    let event = fixture.outgoing(EVENT_CHANNEL_NAME);
    open_pipe(&event);
    assert_eq!(fixture.connection.state(), State::Connecting);

    let control = fixture.incoming(CONTROL_CHANNEL_NAME);
    open_pipe(&control);

    assert_eq!(fixture.connection.state(), State::Connected);
    assert_eq!(
        fixture.host_states(),
        vec![
            (State::Connecting, ErrorCode::Ok),
            (State::Connected, ErrorCode::Ok)
        ]
    );
}

#[test]
fn control_channel_alone_does_not_connect() {
    let mut fixture = Fixture::new();
    fixture.connect();
    fixture.transport_events().on_webrtc_transport_connecting();
    let control = fixture.incoming(CONTROL_CHANNEL_NAME);
    open_pipe(&control);

    assert_eq!(fixture.connection.state(), State::Connecting);
    assert_eq!(fixture.host_states().len(), 1);
}

#[test]
fn host_stub_sends_only_when_the_control_channel_exists() {
    let mut fixture = Fixture::new();
    fixture.connect();
    // Before the control channel exists, the host stub does nothing.
    fixture
        .connection
        .host_stub()
        .notify_client_resolution(&ClientResolution::default());

    let control = fixture.incoming(CONTROL_CHANNEL_NAME);
    open_pipe(&control);
    assert!(control.borrow().sent.is_empty());

    fixture
        .connection
        .host_stub()
        .notify_client_resolution(&ClientResolution::default());

    assert_eq!(control.borrow().sent.len(), 1);
}

#[test]
fn input_and_clipboard_are_forwarded_only_when_connected() {
    let mut fixture = Fixture::new();
    fixture.connect();
    fixture.transport_events().on_webrtc_transport_connecting();
    let event = fixture.outgoing(EVENT_CHANNEL_NAME);
    open_pipe(&event);
    let control = fixture.incoming(CONTROL_CHANNEL_NAME);
    open_pipe(&control);
    assert_eq!(fixture.connection.state(), State::Connected);

    fixture
        .connection
        .input_stub()
        .inject_key_event(&key_event());
    fixture
        .connection
        .clipboard_forwarder()
        .inject_clipboard_event(&ClipboardEvent::default());

    assert_eq!(event.borrow().sent.len(), 1);
    assert_eq!(control.borrow().sent.len(), 1);
}

#[test]
fn input_is_not_forwarded_before_connected() {
    let mut fixture = Fixture::new();
    fixture.connect();
    fixture.transport_events().on_webrtc_transport_connecting();
    let event = fixture.outgoing(EVENT_CHANNEL_NAME);
    open_pipe(&event);

    fixture
        .connection
        .input_stub()
        .inject_key_event(&key_event());

    assert!(event.borrow().sent.is_empty());
}

#[test]
fn closed_event_channel_fails_without_closing_the_control_channel() {
    let mut fixture = Fixture::new();
    let (event, control) = fixture.connect_channels();

    close_pipe(&event);

    assert_eq!(fixture.connection.state(), State::Failed);
    assert_eq!(
        fixture.host_states().last(),
        Some(&(State::Failed, ErrorCode::ChannelConnectionError))
    );
    // The C++ `OnChannelClosed` only sets the state, so the control channel
    // still sends.
    fixture
        .connection
        .host_stub()
        .notify_client_resolution(&ClientResolution::default());
    assert_eq!(control.borrow().sent.len(), 1);
}

#[test]
fn transport_error_fails_and_closes_the_channels() {
    let mut fixture = Fixture::new();
    let (event, _control) = fixture.connect_channels();

    fixture.transport_events().on_webrtc_transport_error(
        ErrorCode::SessionRejected,
        "",
        &remoting_base_s2::source_location_here!(),
    );

    assert_eq!(fixture.connection.state(), State::Failed);
    assert_eq!(
        fixture.host_states().last(),
        Some(&(State::Failed, ErrorCode::SessionRejected))
    );
    // The channels are closed, so input is no longer forwarded.
    fixture
        .connection
        .input_stub()
        .inject_key_event(&key_event());
    assert!(event.borrow().sent.is_empty());
}

#[test]
fn session_states_map_to_connection_states() {
    let mut fixture = Fixture::new();
    fixture.connect();

    fixture
        .session_events()
        .on_session_state_change(SessionState::Authenticated);
    fixture
        .session_events()
        .on_session_state_change(SessionState::Authenticated);
    fixture
        .session_events()
        .on_session_state_change(SessionState::Accepted);
    fixture
        .session_events()
        .on_session_state_change(SessionState::Closed);

    assert_eq!(
        fixture.host_states(),
        vec![
            (State::Connecting, ErrorCode::Ok),
            (State::Authenticated, ErrorCode::Ok),
            (State::Closed, ErrorCode::Ok),
        ]
    );
}

#[test]
fn session_failure_reports_the_session_error() {
    let mut fixture = Fixture::new();
    fixture.connect();
    fixture.session.borrow_mut().error = ErrorCode::SessionRejected;

    fixture
        .session_events()
        .on_session_state_change(SessionState::Failed);

    assert_eq!(fixture.connection.state(), State::Failed);
    assert_eq!(
        fixture.host_states().last(),
        Some(&(State::Failed, ErrorCode::SessionRejected))
    );
}

#[test]
fn disconnect_with_an_error_fails_with_that_error() {
    let mut fixture = Fixture::new();
    fixture.connect();

    fixture.connection.disconnect(ErrorCode::SessionRejected);

    // The session is taken out while it closes, so the error comes from the
    // disconnect call.
    assert_eq!(
        fixture.session.borrow().closes,
        vec![ErrorCode::SessionRejected]
    );
    assert_eq!(
        fixture.host_states().last(),
        Some(&(State::Failed, ErrorCode::SessionRejected))
    );
    assert_eq!(fixture.connection.state(), State::Failed);
}

#[test]
fn disconnect_without_an_error_closes() {
    let mut fixture = Fixture::new();
    fixture.connect();

    fixture.connection.disconnect(ErrorCode::Ok);

    assert_eq!(fixture.connection.state(), State::Closed);
    assert_eq!(
        fixture.host_states().last(),
        Some(&(State::Closed, ErrorCode::Ok))
    );
}

#[test]
fn disconnect_before_connect_does_nothing() {
    let mut fixture = Fixture::new();

    fixture.connection.disconnect(ErrorCode::SessionRejected);

    assert_eq!(fixture.connection.state(), State::Initializing);
    assert!(fixture.host_states().is_empty());
}

#[test]
fn video_stream_creates_an_adapter_until_its_stream_is_removed() {
    let mut fixture = Fixture::new();
    fixture.connect();
    let track = Rc::new(FakeVideoTrack::default());
    let stream: Rc<dyn api::MediaStreamInterface> = Rc::new(FakeMediaStream {
        id: "video-stream".to_string(),
        video: vec![track.clone()],
        audio: Vec::new(),
    });

    fixture
        .transport_events()
        .on_webrtc_transport_media_stream_added(stream.clone());

    assert!(fixture.connection.core.borrow().video_adapter.is_some());
    assert_eq!(*track.adds.borrow(), 1);

    fixture
        .transport_events()
        .on_webrtc_transport_media_stream_removed(Rc::new(FakeMediaStream {
            id: "another-stream".to_string(),
            video: Vec::new(),
            audio: Vec::new(),
        }));
    assert!(fixture.connection.core.borrow().video_adapter.is_some());

    fixture
        .transport_events()
        .on_webrtc_transport_media_stream_removed(stream);
    assert!(fixture.connection.core.borrow().video_adapter.is_none());
}

#[test]
fn audio_stream_creates_an_audio_adapter() {
    let mut fixture = Fixture::new();
    fixture.connect();
    let track = Rc::new(FakeAudioTrack::default());
    let stream: Rc<dyn api::MediaStreamInterface> = Rc::new(FakeMediaStream {
        id: "audio-stream".to_string(),
        video: Vec::new(),
        audio: vec![track.clone()],
    });

    fixture
        .transport_events()
        .on_webrtc_transport_media_stream_added(stream);

    assert!(fixture.connection.core.borrow().audio_adapter.is_some());
    assert!(fixture.connection.core.borrow().video_adapter.is_none());
    assert_eq!(*track.adds.borrow(), 1);
}

#[test]
fn stream_without_tracks_creates_no_adapter() {
    let mut fixture = Fixture::new();
    fixture.connect();
    let stream: Rc<dyn api::MediaStreamInterface> = Rc::new(FakeMediaStream {
        id: "empty-stream".to_string(),
        video: Vec::new(),
        audio: Vec::new(),
    });

    fixture
        .transport_events()
        .on_webrtc_transport_media_stream_added(stream);

    assert!(fixture.connection.core.borrow().video_adapter.is_none());
    assert!(fixture.connection.core.borrow().audio_adapter.is_none());
}

#[test]
fn video_stats_channel_creates_the_video_adapter() {
    let mut fixture = Fixture::new();
    fixture.connect();

    let _stats = fixture.incoming("video_stats:stream-1");

    assert!(fixture.connection.core.borrow().video_adapter.is_some());
    // As in the C++, the first incoming channel creates the control dispatcher,
    // whatever its name, and it is not connected until its own channel opens.
    assert!(!control_connected(&fixture));
}

#[test]
fn unknown_channel_is_ignored() {
    let mut fixture = Fixture::new();
    fixture.connect();

    let _unknown = fixture.incoming("not-a-channel");

    assert!(fixture.connection.core.borrow().video_adapter.is_none());
    assert!(!control_connected(&fixture));
    assert_eq!(fixture.connection.state(), State::Connecting);
}

#[test]
fn initialize_audio_gives_the_audio_task_runner_to_the_transport() {
    let mut fixture = Fixture::new();
    let runner: Rc<dyn SingleThreadTaskRunner> = Rc::new(FakeTaskRunner);
    let audio: Rc<RefCell<dyn AudioStub>> = Rc::new(RefCell::new(FakeAudioStub));
    fixture
        .connection
        .initialize_audio(runner, Rc::downgrade(&audio));

    fixture.connect();

    assert_eq!(fixture.transport.borrow().audio_task_runners_set, 1);
}

#[test]
fn connect_without_initialize_audio_sets_no_audio_task_runner() {
    let mut fixture = Fixture::new();

    fixture.connect();

    assert_eq!(fixture.transport.borrow().audio_task_runners_set, 0);
}

#[test]
fn apply_network_settings_reaches_the_transport() {
    let mut fixture = Fixture::new();
    fixture.connect();

    fixture
        .connection
        .apply_network_settings(&NetworkSettings::default());

    assert_eq!(fixture.transport.borrow().network_settings_applied, 1);
}

#[test]
fn decoder_factory_for_testing_reaches_the_transport() {
    let mut fixture = Fixture::new();
    fixture
        .connection
        .set_video_decoder_factory_for_testing(Box::new(FakeDecoderFactory));

    fixture.connect();

    assert!(fixture.transport.borrow().decoder_factory_given);
}

#[test]
#[should_panic(expected = "before connect()")]
fn decoder_factory_after_connect_panics() {
    let mut fixture = Fixture::new();
    fixture.connect();

    fixture
        .connection
        .set_video_decoder_factory_for_testing(Box::new(FakeDecoderFactory));
}
