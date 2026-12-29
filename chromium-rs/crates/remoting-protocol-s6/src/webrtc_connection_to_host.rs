// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_connection_to_host.{h,cc}`.
//!
//! The connection owns its session, its WebRTC transport, the channel
//! dispatchers, the video and audio adapters, and the state. The C++ members
//! that other objects hold as raw pointers are `Rc<RefCell<..>>` handles here:
//! the two dispatchers, the two filters and the host stub slot. The forwarders
//! that [`ConnectionToHost`] returns as `&mut dyn` stubs hold the same handles.
//!
//! The session, the transport and the channels report to one [`Router`] per
//! connection. The router holds the connection state only weakly, and no
//! borrow of that state is held while a user callback or a dispatcher runs, so
//! such a callback may call back into the connection.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromeos_ash_s31::client_control_dispatcher::ClientControlDispatcher;
use chromeos_ash_s31::webrtc_audio_sink_adapter::{
    MediaStream as AudioMediaStream, WebrtcAudioSinkAdapter,
};
use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::audio::AudioPacket;
use chromium_proto::remoting::proto::control::{
    ActiveDisplay, AudioControl, Capabilities, ClientResolution, CursorShapeInfo, ExtensionMessage,
    HostCursorPosition, KeyboardLayout, MicrophoneControl, PairingRequest, PairingResponse,
    PeerConnectionParameters, SelectDesktopDisplayRequest, TransportInfo, VideoControl,
    VideoLayout,
};
use chromium_proto::remoting::proto::event::{
    ClipboardEvent, KeyEvent, MouseEvent, TextEvent, TouchEvent,
};
use components_lens_s1::thread_wrapper::SingleThreadTaskRunner;
use components_sync_s6::signaling::jingle_data_structures::JingleTransportInfo;
use crypto_s1::primitives::Primitives;
use remoting_base_s1::constants::{CONTROL_CHANNEL_NAME, VIDEO_STATS_CHANNEL_NAME_PREFIX};
use remoting_base_s2::protocol::client_stub::ClientStub;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;
use remoting_base_s2::protocol::cursor_shape_stub::CursorShapeStub;
use remoting_base_s2::protocol::errors::ErrorCode;
use remoting_base_s2::protocol::host_stub::HostStub;
use remoting_base_s2::protocol::input_stub::InputStub;
use remoting_base_s2::protocol::keyboard_layout_stub::KeyboardLayoutStub;
use remoting_base_s2::protocol::message_pipe::MessagePipe;
use remoting_base_s2::protocol::microphone_stub::MicrophoneStub;
use remoting_base_s2::protocol::network_settings::NetworkSettings;
use remoting_base_s2::protocol::session::{Session, SessionEventHandler, State as SessionState};
use remoting_base_s2::protocol::transport::{Transport, TransportRoute};
use remoting_base_s2::source_location::SourceLocation;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_codec_s1::libyuv::Libyuv;
use remoting_protocol_s1::clipboard_filter::ClipboardFilter;
use remoting_protocol_s1::input_filter::InputFilter;
use remoting_protocol_s2::audio_stub::AudioStub;
use remoting_protocol_s2::connection_to_host::{ConnectionToHost, HostEventCallback, State};
use remoting_protocol_s3::webrtc_audio_fifo_sink_adapter::AudioTrack;
use remoting_protocol_s4::channel_dispatcher_base::{
    ChannelDispatcherBase, ChannelDispatcherEventHandler,
};
use remoting_protocol_s5::webrtc_api::{self as api, Candidate};
use remoting_protocol_s5::webrtc_transport::{
    EventHandler, WebrtcTransport, WebrtcTransportContext, WebrtcTransportEnvironment,
};

use crate::client_event_dispatcher::ClientEventDispatcher;
use crate::webrtc_video_renderer_adapter::{AdapterRenderer, WebrtcVideoRendererAdapter};

/// A session whose transport is a [`SessionTransport`], which is the only kind
/// of session that this connection takes.
pub trait ConnectionSession: Session<Transport = SessionTransport> + 'static {}

impl<T: Session<Transport = SessionTransport> + 'static> ConnectionSession for T {}

/// The calls that the connection makes on the WebRTC transport.
pub trait WebrtcTransportHandle {
    /// `CreateOutgoingChannel()`: the pipe of a new data channel named `name`.
    fn create_outgoing_channel(&self, name: &str) -> Option<Box<dyn MessagePipe<CompoundBuffer>>>;

    /// `ApplyNetworkSettings()`.
    fn apply_network_settings(&self, network_settings: &NetworkSettings);

    /// `audio_module()->SetAudioTaskRunner()`.
    fn set_audio_task_runner(&self, audio_task_runner: Rc<dyn SingleThreadTaskRunner>);

    /// `Start()` of the transport, which the session calls.
    fn start(
        &self,
        auth_key: &str,
        send_transport_info_callback: Rc<dyn Fn(Box<JingleTransportInfo<Candidate>>)>,
    );

    /// `ProcessTransportInfo()` of the transport, which the session calls.
    fn process_transport_info(&self, transport_info: &JingleTransportInfo<Candidate>) -> bool;
}

impl WebrtcTransportHandle for WebrtcTransport {
    fn create_outgoing_channel(&self, name: &str) -> Option<Box<dyn MessagePipe<CompoundBuffer>>> {
        WebrtcTransport::create_outgoing_channel(self, name)
    }

    fn apply_network_settings(&self, network_settings: &NetworkSettings) {
        WebrtcTransport::apply_network_settings(self, network_settings)
    }

    fn set_audio_task_runner(&self, audio_task_runner: Rc<dyn SingleThreadTaskRunner>) {
        if let Some(audio_module) = WebrtcTransport::audio_module(self) {
            audio_module.set_audio_task_runner(audio_task_runner);
        }
    }

    fn start(
        &self,
        auth_key: &str,
        send_transport_info_callback: Rc<dyn Fn(Box<JingleTransportInfo<Candidate>>)>,
    ) {
        WebrtcTransport::start(self, auth_key, send_transport_info_callback)
    }

    fn process_transport_info(&self, transport_info: &JingleTransportInfo<Candidate>) -> bool {
        WebrtcTransport::process_transport_info(self, transport_info)
    }
}

/// Makes the WebRTC transport of a connection. It gets the environment, the
/// transport context, the handler of the transport's events, and the decoder
/// factory that `SetVideoDecoderFactoryForTesting` gave, if any.
pub type TransportMaker = Rc<
    dyn Fn(
        WebrtcTransportEnvironment,
        Rc<dyn WebrtcTransportContext>,
        Weak<dyn EventHandler>,
        Option<Box<dyn api::VideoDecoderFactory>>,
    ) -> Rc<dyn WebrtcTransportHandle>,
>;

fn default_transport_maker() -> TransportMaker {
    Rc::new(
        |environment, transport_context, event_handler, decoder_factory| {
            Rc::new(WebrtcTransport::new(
                environment,
                transport_context,
                None,
                event_handler,
                decoder_factory,
            )) as Rc<dyn WebrtcTransportHandle>
        },
    )
}

/// The `Transport` of a session: the WebRTC transport, seen through the
/// `Transport` interface that a session uses.
pub struct SessionTransport {
    transport: Rc<dyn WebrtcTransportHandle>,
}

impl Transport for SessionTransport {
    type TransportInfo = JingleTransportInfo<Candidate>;

    fn start(
        &mut self,
        auth_key: &str,
        send_transport_info_callback: Rc<dyn Fn(Box<Self::TransportInfo>)>,
    ) {
        self.transport.start(auth_key, send_transport_info_callback);
    }

    fn process_transport_info(&mut self, transport_info: &Self::TransportInfo) -> bool {
        self.transport.process_transport_info(transport_info)
    }
}

/// `ClipboardFilter` as the connection's clipboard forwarder.
struct ClipboardForwarder(Rc<RefCell<ClipboardFilter>>);

impl ClipboardStub for ClipboardForwarder {
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        self.0.borrow_mut().inject_clipboard_event(event);
    }
}

/// `InputFilter` as the connection's input stub.
struct InputForwarder(Rc<RefCell<InputFilter>>);

impl InputStub for InputForwarder {
    fn inject_key_event(&mut self, event: &KeyEvent) {
        self.0.borrow_mut().inject_key_event(event);
    }

    fn inject_text_event(&mut self, event: &TextEvent) {
        self.0.borrow_mut().inject_text_event(event);
    }

    fn inject_mouse_event(&mut self, event: &MouseEvent) {
        self.0.borrow_mut().inject_mouse_event(event);
    }

    fn inject_touch_event(&mut self, event: &TouchEvent) {
        self.0.borrow_mut().inject_touch_event(event);
    }
}

/// The host stub of the connection. It sends to the control dispatcher while
/// there is one, and does nothing before the control channel exists, as the
/// C++ `host_stub()` gives no stub before then.
struct HostForwarder(Rc<RefCell<Weak<RefCell<ClientControlDispatcher>>>>);

impl HostForwarder {
    fn with_control(&self, send: impl FnOnce(&mut ClientControlDispatcher)) {
        let control = self.0.borrow().upgrade();
        if let Some(control) = control {
            // A dispatcher is a handle to shared state, so a clone sends to the same channel.
            let mut dispatcher = control.borrow().clone();
            send(&mut dispatcher);
        }
    }
}

impl HostStub for HostForwarder {
    fn notify_client_resolution(&mut self, resolution: &ClientResolution) {
        self.with_control(|d| d.notify_client_resolution(resolution));
    }

    fn control_video(&mut self, video_control: &VideoControl) {
        self.with_control(|d| d.control_video(video_control));
    }

    fn control_audio(&mut self, audio_control: &AudioControl) {
        self.with_control(|d| d.control_audio(audio_control));
    }

    fn control_peer_connection(&mut self, parameters: &PeerConnectionParameters) {
        self.with_control(|d| d.control_peer_connection(parameters));
    }

    fn set_capabilities(&mut self, capabilities: &Capabilities) {
        self.with_control(|d| d.set_capabilities(capabilities));
    }

    fn request_pairing(&mut self, pairing_request: &PairingRequest) {
        self.with_control(|d| d.request_pairing(pairing_request));
    }

    fn deliver_client_message(&mut self, message: &ExtensionMessage) {
        self.with_control(|d| d.deliver_client_message(message));
    }

    fn select_desktop_display(&mut self, select_display: &SelectDesktopDisplayRequest) {
        self.with_control(|d| d.select_desktop_display(select_display));
    }

    fn set_video_layout(&mut self, video_layout: &VideoLayout) {
        self.with_control(|d| d.set_video_layout(video_layout));
    }
}

/// A client stub that the control dispatcher holds. It forwards to the stub
/// that the connection was given, which the connection holds only weakly, and
/// does nothing once that stub is gone or was never set.
struct WeakClientStub(Option<Weak<RefCell<dyn ClientStub>>>);

impl WeakClientStub {
    fn with(&self, forward: impl FnOnce(&mut dyn ClientStub)) {
        let stub = self.0.as_ref().and_then(|weak| weak.upgrade());
        if let Some(stub) = stub {
            forward(&mut *stub.borrow_mut());
        }
    }
}

impl ClipboardStub for WeakClientStub {
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        self.with(|stub| stub.inject_clipboard_event(event));
    }
}

impl CursorShapeStub for WeakClientStub {
    fn set_cursor_shape(&mut self, cursor_shape: &CursorShapeInfo) {
        self.with(|stub| stub.set_cursor_shape(cursor_shape));
    }

    fn set_host_cursor_position(&mut self, position: &HostCursorPosition) {
        self.with(|stub| stub.set_host_cursor_position(position));
    }
}

impl KeyboardLayoutStub for WeakClientStub {
    fn set_keyboard_layout(&mut self, keyboard_layout: &KeyboardLayout) {
        self.with(|stub| stub.set_keyboard_layout(keyboard_layout));
    }
}

impl MicrophoneStub for WeakClientStub {
    fn control_microphone(&mut self, control: &MicrophoneControl) {
        self.with(|stub| stub.control_microphone(control));
    }
}

impl ClientStub for WeakClientStub {
    fn set_capabilities(&mut self, capabilities: &Capabilities) {
        self.with(|stub| stub.set_capabilities(capabilities));
    }

    fn set_pairing_response(&mut self, pairing_response: &PairingResponse) {
        self.with(|stub| stub.set_pairing_response(pairing_response));
    }

    fn deliver_host_message(&mut self, message: &ExtensionMessage) {
        self.with(|stub| stub.deliver_host_message(message));
    }

    fn set_video_layout(&mut self, video_layout: &VideoLayout) {
        self.with(|stub| stub.set_video_layout(video_layout));
    }

    fn set_transport_info(&mut self, transport_info: &TransportInfo) {
        self.with(|stub| stub.set_transport_info(transport_info));
    }

    fn set_active_display(&mut self, active_display: &ActiveDisplay) {
        self.with(|stub| stub.set_active_display(active_display));
    }
}

/// A clipboard stub that the control dispatcher holds, forwarding to the stub
/// that the connection was given, as [`WeakClientStub`] does.
struct WeakClipboardStub(Option<Weak<RefCell<dyn ClipboardStub>>>);

impl ClipboardStub for WeakClipboardStub {
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        let stub = self.0.as_ref().and_then(|weak| weak.upgrade());
        if let Some(stub) = stub {
            stub.borrow_mut().inject_clipboard_event(event);
        }
    }
}

/// The part of `webrtc::MediaStreamInterface` that the audio sink adapter
/// uses, for a stream that the transport gave.
struct StreamAudioView(Rc<dyn api::MediaStreamInterface>);

impl AudioMediaStream for StreamAudioView {
    fn get_audio_tracks(&self) -> Vec<Rc<dyn AudioTrack>> {
        self.0.get_audio_tracks()
    }
}

/// An audio stub that is never called: the audio consumer until
/// `InitializeAudio()` gives one.
struct NoAudioStub;

impl AudioStub for NoAudioStub {
    fn process_audio_packet(&mut self, _audio_packet: Box<AudioPacket>, _done: Box<dyn FnOnce()>) {}
}

/// A weak pointer to no object. The C++ `base::WeakPtr` is null until
/// `InitializeAudio()` is called.
fn unbound_audio_consumer() -> Weak<RefCell<dyn AudioStub>> {
    let stub: Rc<RefCell<dyn AudioStub>> = Rc::new(RefCell::new(NoAudioStub));
    Rc::downgrade(&stub)
}

/// The state of a connection. The fields are those of the C++ class. The
/// session comes before the transport, which it holds only weakly, so that the
/// session is destroyed first, as in the C++ class.
struct Core<S, R: AdapterRenderer> {
    library: Rc<dyn api::WebrtcLibrary>,
    primitives: Rc<dyn Primitives>,
    task_queue: TaskQueue,
    libyuv: Arc<dyn Libyuv + Send + Sync>,
    disable_authentication: bool,
    transport_maker: TransportMaker,
    router: Weak<Router<S, R>>,

    event_callback: Option<Weak<RefCell<dyn HostEventCallback>>>,
    audio_decode_task_runner: Option<Rc<dyn SingleThreadTaskRunner>>,
    client_stub: Option<Weak<RefCell<dyn ClientStub>>>,
    clipboard_stub: Option<Weak<RefCell<dyn ClipboardStub>>>,
    video_renderer: Weak<RefCell<R>>,
    audio_consumer: Weak<RefCell<dyn AudioStub>>,
    video_decoder_factory_for_testing: Option<Box<dyn api::VideoDecoderFactory>>,
    /// The error that `Disconnect()` gives the session while the session is
    /// being closed. The session is taken out of `session` for that call, so
    /// its state change can read the error from here.
    session_error_on_close: Option<ErrorCode>,

    session: Option<Box<S>>,
    session_transport: Option<Rc<RefCell<SessionTransport>>>,
    transport: Option<Rc<dyn WebrtcTransportHandle>>,

    control_dispatcher: Option<Rc<RefCell<ClientControlDispatcher>>>,
    event_dispatcher: Option<Rc<RefCell<ClientEventDispatcher>>>,
    clipboard_filter: Rc<RefCell<ClipboardFilter>>,
    event_filter: Rc<RefCell<InputFilter>>,
    host_control: Rc<RefCell<Weak<RefCell<ClientControlDispatcher>>>>,

    video_adapter: Option<Rc<WebrtcVideoRendererAdapter<R>>>,
    audio_adapter: Option<Rc<WebrtcAudioSinkAdapter>>,

    state: State,
}

/// Receives the events of the session, of the transport and of the channels
/// of one connection, and passes them to the connection's state.
struct Router<S, R: AdapterRenderer> {
    core: Weak<RefCell<Core<S, R>>>,
}

impl<S: ConnectionSession, R: AdapterRenderer> Router<S, R> {
    fn core(&self) -> Option<Rc<RefCell<Core<S, R>>>> {
        self.core.upgrade()
    }
}

/// `WebrtcConnectionToHost`: a connection to a host over WebRTC.
pub struct WebrtcConnectionToHost<S, R: AdapterRenderer> {
    clipboard_forwarder: ClipboardForwarder,
    input_forwarder: InputForwarder,
    host_forwarder: HostForwarder,
    core: Rc<RefCell<Core<S, R>>>,
    /// Keeps the router alive: the core holds the router only weakly.
    _router: Rc<Router<S, R>>,
}

impl<S: ConnectionSession, R: AdapterRenderer> WebrtcConnectionToHost<S, R> {
    /// Creates a connection that makes its WebRTC transport from `library` and
    /// `primitives` on each `connect()`. `libyuv` converts the video frames, on
    /// one worker thread per video adapter. `disable_authentication` is the
    /// `disable-authentication` switch, which the caller reads.
    pub fn new(
        library: Rc<dyn api::WebrtcLibrary>,
        primitives: Rc<dyn Primitives>,
        task_queue: TaskQueue,
        libyuv: Arc<dyn Libyuv + Send + Sync>,
        disable_authentication: bool,
    ) -> Self {
        Self::with_transport_maker(
            library,
            primitives,
            task_queue,
            libyuv,
            disable_authentication,
            default_transport_maker(),
        )
    }

    fn with_transport_maker(
        library: Rc<dyn api::WebrtcLibrary>,
        primitives: Rc<dyn Primitives>,
        task_queue: TaskQueue,
        libyuv: Arc<dyn Libyuv + Send + Sync>,
        disable_authentication: bool,
        transport_maker: TransportMaker,
    ) -> Self {
        let clipboard_filter = Rc::new(RefCell::new(ClipboardFilter::default()));
        let event_filter = Rc::new(RefCell::new(InputFilter::default()));
        let host_control = Rc::new(RefCell::new(Weak::new()));
        let core = Rc::new(RefCell::new(Core {
            library,
            primitives,
            task_queue,
            libyuv,
            disable_authentication,
            transport_maker,
            router: Weak::new(),
            event_callback: None,
            audio_decode_task_runner: None,
            client_stub: None,
            clipboard_stub: None,
            video_renderer: Weak::new(),
            audio_consumer: unbound_audio_consumer(),
            video_decoder_factory_for_testing: None,
            session_error_on_close: None,
            session: None,
            session_transport: None,
            transport: None,
            control_dispatcher: None,
            event_dispatcher: None,
            clipboard_filter: clipboard_filter.clone(),
            event_filter: event_filter.clone(),
            host_control: host_control.clone(),
            video_adapter: None,
            audio_adapter: None,
            state: State::Initializing,
        }));
        let router = Rc::new(Router {
            core: Rc::downgrade(&core),
        });
        core.borrow_mut().router = Rc::downgrade(&router);
        Self {
            clipboard_forwarder: ClipboardForwarder(clipboard_filter),
            input_forwarder: InputForwarder(event_filter),
            host_forwarder: HostForwarder(host_control),
            core,
            _router: router,
        }
    }

    /// `SetVideoDecoderFactoryForTesting()`. The factory is given to the
    /// transport that the next `connect()` creates.
    ///
    /// # Panics
    ///
    /// Panics if a transport already exists, as the C++ `CHECK(!transport_)`
    /// does.
    pub fn set_video_decoder_factory_for_testing(
        &mut self,
        video_decoder_factory: Box<dyn api::VideoDecoderFactory>,
    ) {
        let mut core = self.core.borrow_mut();
        assert!(
            core.transport.is_none(),
            "set_video_decoder_factory_for_testing() must be called before connect()"
        );
        core.video_decoder_factory_for_testing = Some(video_decoder_factory);
    }
}

impl<S: ConnectionSession, R: AdapterRenderer> ConnectionToHost for WebrtcConnectionToHost<S, R> {
    type Session = S;
    type TransportContext = dyn WebrtcTransportContext;
    type VideoRenderer = R;

    fn set_client_stub(&mut self, client_stub: Weak<RefCell<dyn ClientStub>>) {
        self.core.borrow_mut().client_stub = Some(client_stub);
    }

    fn set_clipboard_stub(&mut self, clipboard_stub: Weak<RefCell<dyn ClipboardStub>>) {
        self.core.borrow_mut().clipboard_stub = Some(clipboard_stub);
    }

    fn set_video_renderer(&mut self, video_renderer: Weak<RefCell<R>>) {
        self.core.borrow_mut().video_renderer = video_renderer;
    }

    fn initialize_audio(
        &mut self,
        audio_decode_task_runner: Rc<dyn SingleThreadTaskRunner>,
        audio_stub: Weak<RefCell<dyn AudioStub>>,
    ) {
        let mut core = self.core.borrow_mut();
        core.audio_decode_task_runner = Some(audio_decode_task_runner);
        core.audio_consumer = audio_stub;
    }

    fn connect(
        &mut self,
        session: Box<S>,
        transport_context: Rc<dyn WebrtcTransportContext>,
        event_callback: Weak<RefCell<dyn HostEventCallback>>,
    ) {
        let (
            transport_maker,
            library,
            primitives,
            task_queue,
            disable_authentication,
            decoder_factory,
            audio_task_runner,
            router,
        ) = {
            let mut core = self.core.borrow_mut();
            debug_assert!(core.client_stub.is_some());
            debug_assert!(core.clipboard_stub.is_some());
            (
                core.transport_maker.clone(),
                core.library.clone(),
                core.primitives.clone(),
                core.task_queue.clone(),
                core.disable_authentication,
                core.video_decoder_factory_for_testing.take(),
                core.audio_decode_task_runner.clone(),
                core.router.clone(),
            )
        };

        let transport_handler: Weak<dyn EventHandler> = router.clone();
        let environment = WebrtcTransportEnvironment {
            library,
            primitives,
            task_queue,
            disable_authentication,
        };
        let transport = transport_maker(
            environment,
            transport_context,
            transport_handler,
            decoder_factory,
        );
        if let Some(audio_task_runner) = audio_task_runner {
            transport.set_audio_task_runner(audio_task_runner);
        }

        let session_transport = Rc::new(RefCell::new(SessionTransport {
            transport: transport.clone(),
        }));
        let mut session = session;
        let session_handler: Weak<dyn SessionEventHandler> = router;
        session.set_event_handler(session_handler);
        session.set_transport(Rc::downgrade(&session_transport));

        let replaced = {
            let mut core = self.core.borrow_mut();
            core.event_callback = Some(event_callback);
            (
                core.session.replace(session),
                core.session_transport.replace(session_transport),
                core.transport.replace(transport),
            )
        };
        drop(replaced);

        set_state(&self.core, State::Connecting);
    }

    fn disconnect(&mut self, error: ErrorCode) {
        // The session is taken out while it is closed, so that its state
        // change can run without a borrow of the connection's state.
        let session = {
            let mut core = self.core.borrow_mut();
            let session = core.session.take();
            if session.is_some() {
                core.session_error_on_close = Some(error);
            }
            session
        };
        let Some(mut session) = session else {
            return;
        };
        session.close(error, "", &remoting_base_s2::source_location_here!());

        let not_stored = {
            let mut core = self.core.borrow_mut();
            core.session_error_on_close = None;
            if core.session.is_none() {
                core.session = Some(session);
                None
            } else {
                Some(session)
            }
        };
        drop(not_stored);
    }

    fn apply_network_settings(&mut self, settings: &NetworkSettings) {
        let transport = self.core.borrow().transport.clone();
        if let Some(transport) = transport {
            transport.apply_network_settings(settings);
        }
    }

    fn clipboard_forwarder(&mut self) -> &mut dyn ClipboardStub {
        &mut self.clipboard_forwarder
    }

    fn host_stub(&mut self) -> &mut dyn HostStub {
        &mut self.host_forwarder
    }

    fn input_stub(&mut self) -> &mut dyn InputStub {
        &mut self.input_forwarder
    }

    fn state(&self) -> State {
        self.core.borrow().state
    }
}

/// `SetState()`: sets the state, and tells the callback if the state changed.
/// The callback runs after the borrow of the state has ended.
fn set_state<S: ConnectionSession, R: AdapterRenderer>(
    core: &Rc<RefCell<Core<S, R>>>,
    state: State,
) {
    let callback = {
        let mut core = core.borrow_mut();
        if state == core.state {
            return;
        }
        core.state = state;
        core.event_callback.clone()
    };
    if let Some(callback) = callback.and_then(|weak| weak.upgrade()) {
        callback
            .borrow_mut()
            .on_connection_state(state, ErrorCode::Ok);
    }
}

/// `SetState(FAILED, error)`, as the C++ code calls it with an error.
fn set_failed<S: ConnectionSession, R: AdapterRenderer>(
    core: &Rc<RefCell<Core<S, R>>>,
    error: ErrorCode,
) {
    let callback = {
        let mut core = core.borrow_mut();
        if State::Failed == core.state {
            return;
        }
        core.state = State::Failed;
        core.event_callback.clone()
    };
    if let Some(callback) = callback.and_then(|weak| weak.upgrade()) {
        callback
            .borrow_mut()
            .on_connection_state(State::Failed, error);
    }
}

/// `CloseChannels()`: drops the dispatchers and stops forwarding to them.
fn close_channels<S: ConnectionSession, R: AdapterRenderer>(core: &Rc<RefCell<Core<S, R>>>) {
    let (clipboard, host, input, control, event) = {
        let mut core = core.borrow_mut();
        (
            core.clipboard_filter.clone(),
            core.host_control.clone(),
            core.event_filter.clone(),
            core.control_dispatcher.take(),
            core.event_dispatcher.take(),
        )
    };
    clipboard.borrow_mut().set_clipboard_stub(None);
    *host.borrow_mut() = Weak::new();
    drop(control);
    input.borrow_mut().set_input_stub(None);
    drop(event);
}

/// `NotifyIfChannelsReady()`: starts forwarding clipboard and input events once
/// both channels are connected, and sets the state to `CONNECTED`.
fn notify_if_channels_ready<S: ConnectionSession, R: AdapterRenderer>(
    core: &Rc<RefCell<Core<S, R>>>,
) {
    let (control, event, clipboard, input) = {
        let core = core.borrow();
        let (Some(control), Some(event)) = (
            core.control_dispatcher.clone(),
            core.event_dispatcher.clone(),
        ) else {
            return;
        };
        (
            control,
            event,
            core.clipboard_filter.clone(),
            core.event_filter.clone(),
        )
    };
    if !control.borrow().base().is_connected() || !event.borrow().base().is_connected() {
        return;
    }
    let control_dyn: Rc<RefCell<dyn ClipboardStub>> = control.clone();
    let control_stub = Rc::downgrade(&control_dyn);
    clipboard
        .borrow_mut()
        .set_clipboard_stub(Some(control_stub));
    let event_dyn: Rc<RefCell<dyn InputStub>> = event.clone();
    let event_stub = Rc::downgrade(&event_dyn);
    input.borrow_mut().set_input_stub(Some(event_stub));
    set_state(core, State::Connected);
}

/// `GetOrCreateVideoAdapter()`.
fn video_adapter<S: ConnectionSession, R: AdapterRenderer>(
    core: &Rc<RefCell<Core<S, R>>>,
) -> Rc<WebrtcVideoRendererAdapter<R>> {
    let mut core = core.borrow_mut();
    if let Some(adapter) = &core.video_adapter {
        return adapter.clone();
    }
    let adapter = WebrtcVideoRendererAdapter::new(
        "",
        core.video_renderer.clone(),
        core.task_queue.clone(),
        core.libyuv.clone(),
    );
    core.video_adapter = Some(adapter.clone());
    adapter
}

/// The handler that the channel dispatchers of the connection report to.
fn channel_handler<S: ConnectionSession, R: AdapterRenderer>(
    core: &Rc<RefCell<Core<S, R>>>,
) -> Weak<dyn ChannelDispatcherEventHandler> {
    let router: Weak<Router<S, R>> = core.borrow().router.clone();
    router
}

/// `WebrtcConnectionToHost::OnSessionStateChange()`.
fn on_session_state_change<S: ConnectionSession, R: AdapterRenderer>(
    core: &Rc<RefCell<Core<S, R>>>,
    state: SessionState,
) {
    match state {
        SessionState::Initializing
        | SessionState::Connecting
        | SessionState::Accepting
        | SessionState::Accepted
        | SessionState::Authenticating => {
            // Don't care about these events.
        }
        SessionState::Authenticated => set_state(core, State::Authenticated),
        SessionState::Closed => {
            close_channels(core);
            set_state(core, State::Closed);
        }
        SessionState::Failed => {
            close_channels(core);
            let error = {
                let core = core.borrow();
                match &core.session {
                    Some(session) => session.error(),
                    None => core.session_error_on_close.unwrap_or(ErrorCode::Ok),
                }
            };
            set_failed(core, error);
        }
    }
}

/// `WebrtcConnectionToHost::OnWebrtcTransportConnecting()`.
fn on_transport_connecting<S: ConnectionSession, R: AdapterRenderer>(
    core: &Rc<RefCell<Core<S, R>>>,
) {
    let event = Rc::new(RefCell::new(ClientEventDispatcher::new()));
    let (transport, replaced) = {
        let mut core = core.borrow_mut();
        let replaced = core.event_dispatcher.replace(event.clone());
        (core.transport.clone(), replaced)
    };
    drop(replaced);
    let name = event.borrow().base().channel_name().to_string();
    let pipe = transport.and_then(|transport| transport.create_outgoing_channel(&name));
    if let Some(pipe) = pipe {
        event.borrow().init(pipe, channel_handler(core));
    }
}

/// `WebrtcConnectionToHost::OnWebrtcTransportIncomingDataChannel()`.
fn on_incoming_data_channel<S: ConnectionSession, R: AdapterRenderer>(
    core: &Rc<RefCell<Core<S, R>>>,
    name: &str,
    pipe: Box<dyn MessagePipe<CompoundBuffer>>,
) {
    let control = {
        let mut core = core.borrow_mut();
        let existing = core.control_dispatcher.clone();
        match existing {
            Some(control) => control,
            None => {
                let control = Rc::new(RefCell::new(ClientControlDispatcher::new()));
                *core.host_control.borrow_mut() = Rc::downgrade(&control);
                core.control_dispatcher = Some(control.clone());
                control
            }
        }
    };

    if name == CONTROL_CHANNEL_NAME && !control.borrow().base().is_connected() {
        let (client_stub, clipboard_stub) = {
            let core = core.borrow();
            (core.client_stub.clone(), core.clipboard_stub.clone())
        };
        let client: Rc<RefCell<dyn ClientStub>> =
            Rc::new(RefCell::new(WeakClientStub(client_stub)));
        control.borrow().set_client_stub(client);
        let clipboard: Rc<RefCell<dyn ClipboardStub>> =
            Rc::new(RefCell::new(WeakClipboardStub(clipboard_stub)));
        control.borrow().set_clipboard_stub(clipboard);
        control.borrow().base().init(pipe, channel_handler(core));
    } else if let Some(label) = name.strip_prefix(VIDEO_STATS_CHANNEL_NAME_PREFIX) {
        video_adapter(core).set_video_stats_channel(label, pipe);
    } else {
        eprintln!("Received unknown incoming data channel {name}");
    }
}

/// `WebrtcConnectionToHost::OnWebrtcTransportMediaStreamAdded()`.
fn on_media_stream_added<S: ConnectionSession, R: AdapterRenderer>(
    core: &Rc<RefCell<Core<S, R>>>,
    stream: Rc<dyn api::MediaStreamInterface>,
) {
    if !stream.get_video_tracks().is_empty() {
        let existing = core.borrow().video_adapter.clone();
        if let Some(existing) = existing {
            let label = existing.label();
            if !label.is_empty() && label != stream.id() {
                eprintln!("Received multiple media streams. Ignoring all except the last one.");
            }
        }
        video_adapter(core).set_media_stream(stream);
    } else if !stream.get_audio_tracks().is_empty() {
        let (audio_consumer, task_queue) = {
            let core = core.borrow();
            (core.audio_consumer.clone(), core.task_queue.clone())
        };
        let view = StreamAudioView(stream);
        let adapter = WebrtcAudioSinkAdapter::new(&view, audio_consumer, task_queue);
        let replaced = std::mem::replace(&mut core.borrow_mut().audio_adapter, adapter);
        drop(replaced);
    } else {
        eprintln!("Received MediaStream with no video or audio tracks.");
    }
}

/// `WebrtcConnectionToHost::OnWebrtcTransportMediaStreamRemoved()`.
fn on_media_stream_removed<S: ConnectionSession, R: AdapterRenderer>(
    core: &Rc<RefCell<Core<S, R>>>,
    stream: &Rc<dyn api::MediaStreamInterface>,
) {
    let removed = {
        let mut core = core.borrow_mut();
        let same_stream = core
            .video_adapter
            .as_ref()
            .is_some_and(|adapter| adapter.label() == stream.id());
        if same_stream {
            core.video_adapter.take()
        } else {
            None
        }
    };
    drop(removed);
}

impl<S: ConnectionSession, R: AdapterRenderer> SessionEventHandler for Router<S, R> {
    fn on_session_state_change(&self, state: SessionState) {
        if let Some(core) = self.core() {
            on_session_state_change(&core, state);
        }
    }
}

impl<S: ConnectionSession, R: AdapterRenderer> EventHandler for Router<S, R> {
    fn on_webrtc_transport_connecting(&self) {
        if let Some(core) = self.core() {
            on_transport_connecting(&core);
        }
    }

    fn on_webrtc_transport_connected(&self) {}

    fn on_webrtc_transport_error(
        &self,
        error: ErrorCode,
        _error_details: &str,
        _error_location: &SourceLocation,
    ) {
        if let Some(core) = self.core() {
            close_channels(&core);
            set_failed(&core, error);
        }
    }

    fn on_webrtc_transport_protocol_changed(&self) {}

    fn on_webrtc_transport_incoming_data_channel(
        &self,
        name: &str,
        pipe: Box<dyn MessagePipe<CompoundBuffer>>,
    ) {
        if let Some(core) = self.core() {
            on_incoming_data_channel(&core, name, pipe);
        }
    }

    fn on_webrtc_transport_media_stream_added(&self, stream: Rc<dyn api::MediaStreamInterface>) {
        if let Some(core) = self.core() {
            on_media_stream_added(&core, stream);
        }
    }

    fn on_webrtc_transport_media_stream_removed(&self, stream: Rc<dyn api::MediaStreamInterface>) {
        if let Some(core) = self.core() {
            on_media_stream_removed(&core, &stream);
        }
    }

    fn on_webrtc_transport_route_changed(&self, _route: &TransportRoute) {}
}

impl<S: ConnectionSession, R: AdapterRenderer> ChannelDispatcherEventHandler for Router<S, R> {
    fn on_channel_initialized(&self, _channel_dispatcher: &ChannelDispatcherBase) {
        if let Some(core) = self.core() {
            notify_if_channels_ready(&core);
        }
    }

    fn on_channel_closed(&self, channel_dispatcher: &ChannelDispatcherBase) {
        eprintln!(
            "Channel {} was closed unexpectedly.",
            channel_dispatcher.channel_name()
        );
        if let Some(core) = self.core() {
            set_failed(&core, ErrorCode::ChannelConnectionError);
        }
    }
}

#[cfg(test)]
mod tests;
