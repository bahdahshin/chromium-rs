// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_transport.{h,cc}`.
//!
//! [`WebrtcTransport`] connects a host and a client over WebRTC. It owns one
//! WebRTC peer connection, passes its events on to an [`EventHandler`], and
//! signs and checks the session descriptions with HMAC-SHA256.
//!
//! The C++ object is shared with its peer connection through `WeakPtr`s. Here
//! the state is in a private `Core` that the handle owns: the peer connection
//! observer and the posted tasks keep a `Weak` to it. `Close()` and the end of
//! the handle make those `Weak`s stop working, as `InvalidateWeakPtrs()` does.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::OnceLock;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};
use components_autofill_s13::net_address_utils::socket_address_to_ip_endpoint;
use components_sync_s6::signaling::jingle_data_structures::{
    JingleTransportInfo, NamedCandidate, SessionDescription, SessionDescriptionType,
};
use crypto_s1::hash::HashKind;
use crypto_s1::hmac::{HmacSigner, HmacVerifier};
use crypto_s1::primitives::Primitives;
use remoting_base_s1::constants::{CONTROL_CHANNEL_NAME, EVENT_CHANNEL_NAME, TARGET_FRAME_RATE};
use remoting_base_s2::protocol::errors::ErrorCode;
use remoting_base_s2::protocol::message_pipe::MessagePipe;
use remoting_base_s2::protocol::network_settings::NetworkSettings;
use remoting_base_s2::protocol::peer_connection_controls::PeerConnectionControls;
use remoting_base_s2::protocol::transport::{RouteType, Transport, TransportRole, TransportRoute};
use remoting_base_s2::session_options::SessionOptions;
use remoting_base_s2::source_location::SourceLocation;
use remoting_base_s2::source_location_here;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_host_s11::protocol::webrtc_data_stream_adapter::{
    DataChannelInterface, DataState, WebrtcDataStreamAdapter,
};
use remoting_host_s12::transport_context::TransportContext;
use remoting_protocol_s1::port_allocator_factory::{
    ApplyNetworkSettingsCallback, CreatePortAllocatorResult,
};
use remoting_protocol_s1::session_options_provider::SessionOptionsProvider;
use remoting_protocol_s2::sdp_message::{SdpMessage, SdpVideoFormat};
use remoting_protocol_s2::webrtc_audio_module::WebrtcAudioModule;
use remoting_protocol_s2::webrtc_event_log_data::WebrtcEventLogData;

use crate::webrtc_api as api;

/// Delay after candidate creation before sending transport-info message to
/// accumulate multiple candidates.
const TRANSPORT_INFO_SEND_DELAY: TimeDelta = TimeDelta::from_millis(20);

/// Global maximum bitrate set for the PeerConnection, 100 Mbps.
const MAX_BITRATE_BPS: i32 = 100_000_000;

/// Frequency of polling the event and control data channels for their current
/// state while waiting for them to close.
const DEFAULT_DATA_CHANNEL_STATE_POLLING_INTERVAL: TimeDelta = TimeDelta::from_millis(50);

/// The maximum amount of time to wait for the data channels to close before
/// closing the PeerConnection.
const WAIT_FOR_DATA_CHANNELS_CLOSED_TIMEOUT: TimeDelta = TimeDelta::from_secs(5);

/// The time to wait after receiving a disconnected state change before
/// assuming that the connection is failed.
const CLOSE_AFTER_DISCONNECT_TIMEOUT: TimeDelta = TimeDelta::from_secs(10);

thread_local! {
    // C++ keeps this in a global atomic. Each thread has its own value here, so
    // tests on different threads do not change each other's polling interval.
    static DATA_CHANNEL_STATE_POLLING_INTERVAL_US: Cell<i64> =
        const { Cell::new(DEFAULT_DATA_CHANNEL_STATE_POLLING_INTERVAL.in_micros()) };
}

/// The transport-info message that the transport sends to the peer.
type TransportInfo = JingleTransportInfo<api::Candidate>;

/// Sends one transport-info message to the peer (`SendTransportInfoCallback`).
type SendTransportInfoCallback = Rc<dyn Fn(Box<TransportInfo>)>;

/// Called with a session description, or with an error (`ResultCallback` of
/// `CreateSessionDescriptionObserver`).
type CreateResultCallback = Box<dyn FnOnce(Option<Box<api::SessionDescriptionInterface>>, String)>;

/// Called with the success and the error of setting a description
/// (`ResultCallback` of `SetSessionDescriptionObserver`).
type SetResultCallback = Box<dyn FnOnce(bool, String)>;

/// Receives the events of a [`WebrtcTransport`] (`WebrtcTransport::EventHandler`).
///
/// The handler must outlive the transport. The transport keeps only a `Weak`
/// to it, and drops events once the handler is gone. The C++ keeps a raw
/// pointer, which must be valid for the same time.
pub trait EventHandler {
    /// Called after the peer connection has been created but before the
    /// handshake. The handler should create data channels and media streams.
    /// Renegotiation is needed after this returns in two cases: when the first
    /// data channel is created, if this handler did not create it, and whenever
    /// a media stream is added or removed.
    fn on_webrtc_transport_connecting(&self);
    /// Called when the transport is connected.
    fn on_webrtc_transport_connected(&self);
    /// Called when there is an error connecting the session.
    fn on_webrtc_transport_error(
        &self,
        error: ErrorCode,
        error_details: &str,
        error_location: &SourceLocation,
    );
    /// Called when the transport protocol has been changed. This might be called
    /// before the channels become ready.
    fn on_webrtc_transport_protocol_changed(&self);
    /// Called when a new data channel is created by the peer.
    fn on_webrtc_transport_incoming_data_channel(
        &self,
        name: &str,
        pipe: Box<dyn MessagePipe<CompoundBuffer>>,
    );
    /// Called when an incoming media stream is added.
    fn on_webrtc_transport_media_stream_added(&self, stream: Rc<dyn api::MediaStreamInterface>);
    /// Called when an incoming media stream is removed.
    fn on_webrtc_transport_media_stream_removed(&self, stream: Rc<dyn api::MediaStreamInterface>);
    /// Called when the transport route changes, for example from relayed to
    /// direct. Also called on the initial connection.
    fn on_webrtc_transport_route_changed(&self, route: &TransportRoute);
}

/// The part of the transport context that the WebRTC transport uses.
///
/// [`TransportContext`] implements it. The transport holds the context as this
/// trait, so that it is not generic over the socket factory and the allocator.
pub trait WebrtcTransportContext {
    /// `role()`.
    fn role(&self) -> TransportRole;
    /// `preferred_video_format()`.
    fn preferred_video_format(&self) -> Option<SdpVideoFormat>;
    /// `GetTurnMaxRateKbps()`.
    fn get_turn_max_rate_kbps(&self) -> i32;
    /// `port_allocator_factory()->CreatePortAllocator(transport_context_, ...)`.
    fn create_port_allocator(
        self: Rc<Self>,
        session_options_provider: Weak<dyn SessionOptionsProvider>,
    ) -> CreatePortAllocatorResult<dyn api::PortAllocator>;
}

impl<F: 'static, A: api::PortAllocator + 'static> WebrtcTransportContext
    for TransportContext<F, A>
{
    fn role(&self) -> TransportRole {
        TransportContext::role(self)
    }

    fn preferred_video_format(&self) -> Option<SdpVideoFormat> {
        TransportContext::preferred_video_format(self)
    }

    fn get_turn_max_rate_kbps(&self) -> i32 {
        TransportContext::get_turn_max_rate_kbps(self)
    }

    fn create_port_allocator(
        self: Rc<Self>,
        session_options_provider: Weak<dyn SessionOptionsProvider>,
    ) -> CreatePortAllocatorResult<dyn api::PortAllocator> {
        let result = {
            let mut factory = self.port_allocator_factory();
            factory.create_port_allocator(self.clone(), session_options_provider)
        };
        CreatePortAllocatorResult {
            allocator: result
                .allocator
                .map(|allocator| allocator as Box<dyn api::PortAllocator>),
            apply_network_settings: result.apply_network_settings,
        }
    }
}

/// What the transport needs from its environment. The library is the WebRTC
/// library; the primitives supply HMAC; the task queue runs the posted tasks
/// and gives the time.
pub struct WebrtcTransportEnvironment {
    pub library: Rc<dyn api::WebrtcLibrary>,
    pub primitives: Rc<dyn Primitives>,
    pub task_queue: TaskQueue,
    /// Whether the `disable-authentication` switch is set. The C++ reads it
    /// from the process command line, which chromium-base does not have, so
    /// the caller gives it. It is used only in debug builds.
    pub disable_authentication: bool,
}

/// `CreateSessionDescriptionObserver`: passes the result of creating a
/// description to a callback. The callback runs once.
struct CreateSessionDescriptionObserver {
    result_callback: RefCell<Option<CreateResultCallback>>,
}

impl CreateSessionDescriptionObserver {
    /// `Create()`.
    fn create(result_callback: CreateResultCallback) -> Rc<Self> {
        Rc::new(Self::new(result_callback))
    }

    /// The constructor.
    fn new(result_callback: CreateResultCallback) -> Self {
        Self {
            result_callback: RefCell::new(Some(result_callback)),
        }
    }

    fn take_callback(&self) -> Option<CreateResultCallback> {
        self.result_callback.borrow_mut().take()
    }
}

impl api::CreateSessionDescriptionObserver for CreateSessionDescriptionObserver {
    fn on_success(&self, description: Box<api::SessionDescriptionInterface>) {
        if let Some(callback) = self.take_callback() {
            callback(Some(description), String::new());
        }
    }

    fn on_failure(&self, error: api::RtcError) {
        if let Some(callback) = self.take_callback() {
            callback(None, error.message().to_string());
        }
    }
}

/// `SetSessionDescriptionObserver`: passes the result of setting a description
/// to a callback. The callback runs once.
struct SetSessionDescriptionObserver {
    result_callback: RefCell<Option<SetResultCallback>>,
}

impl SetSessionDescriptionObserver {
    /// `Create()`.
    fn create(result_callback: SetResultCallback) -> Rc<Self> {
        Rc::new(Self::new(result_callback))
    }

    /// The constructor.
    fn new(result_callback: SetResultCallback) -> Self {
        Self {
            result_callback: RefCell::new(Some(result_callback)),
        }
    }

    fn take_callback(&self) -> Option<SetResultCallback> {
        self.result_callback.borrow_mut().take()
    }
}

impl api::SetSessionDescriptionObserver for SetSessionDescriptionObserver {
    fn on_success(&self) {
        if let Some(callback) = self.take_callback() {
            callback(true, String::new());
        }
    }

    fn on_failure(&self, error: api::RtcError) {
        if let Some(callback) = self.take_callback() {
            callback(false, error.message().to_string());
        }
    }
}

/// `RtcEventLogOutput`: writes the WebRTC event log into the event log data of
/// the transport.
struct RtcEventLogOutput {
    event_log_data: Rc<WebrtcEventLogData>,
}

impl api::RtcEventLogOutput for RtcEventLogOutput {
    fn is_active(&self) -> bool {
        true
    }

    fn write(&self, output: &str) -> bool {
        self.event_log_data.write(output.as_bytes());
        true
    }
}

/// `WebrtcTransport::PeerConnectionWrapper`: creates and owns the peer
/// connection and its factory.
///
/// The C++ wrapper is also the peer connection observer. Here the observer is
/// [`PeerConnectionWrapperObserver`], which the peer connection holds, so that
/// the peer connection and the wrapper do not hold each other.
struct PeerConnectionWrapper {
    audio_module: Rc<WebrtcAudioModule>,
    peer_connection_factory: Option<Rc<dyn api::PeerConnectionFactory>>,
    peer_connection: Option<Rc<dyn api::PeerConnection>>,
}

impl PeerConnectionWrapper {
    /// Creates the factory and the peer connection. If the library refuses the
    /// peer connection, `peer_connection()` is `None`, as in C++.
    fn new(
        library: &dyn api::WebrtcLibrary,
        video_encoder_factory: Option<Box<dyn api::VideoEncoderFactory>>,
        video_decoder_factory: Option<Box<dyn api::VideoDecoderFactory>>,
        port_allocator: Option<Box<dyn api::PortAllocator>>,
        observer: Rc<dyn api::PeerConnectionObserver>,
    ) -> Self {
        let audio_module = WebrtcAudioModule::new();

        let video_decoder_factory =
            video_decoder_factory.unwrap_or_else(|| library.create_builtin_video_decoder_factory());
        let peer_connection_factory =
            library.create_peer_connection_factory(api::PeerConnectionFactoryDependencies {
                adm: audio_module.clone(),
                video_encoder_factory,
                video_decoder_factory,
            });

        let configuration = api::RtcConfiguration {
            // Set bundle_policy and rtcp_mux_policy to ensure that all channels are
            // multiplexed over a single channel.
            bundle_policy: api::BundlePolicy::MaxBundle,
            rtcp_mux_policy: api::RtcpMuxPolicy::Require,
            periodic_alr_bandwidth_probing: true,
            sdp_semantics: api::SdpSemantics::UnifiedPlan,
        };
        let peer_connection = peer_connection_factory
            .create_peer_connection_or_error(configuration, observer, port_allocator)
            .ok();

        Self {
            audio_module,
            peer_connection_factory: Some(peer_connection_factory),
            peer_connection,
        }
    }

    fn audio_module(&self) -> Rc<WebrtcAudioModule> {
        self.audio_module.clone()
    }

    fn peer_connection(&self) -> Option<Rc<dyn api::PeerConnection>> {
        self.peer_connection.clone()
    }

    fn peer_connection_factory(&self) -> Option<Rc<dyn api::PeerConnectionFactory>> {
        self.peer_connection_factory.clone()
    }
}

impl Drop for PeerConnectionWrapper {
    fn drop(&mut self) {
        // The peer connection creates threads internally, which are joined when
        // the connection is closed. See crbug.com/660081.
        //
        // The call is skipped when the peer connection was never created.
        if let Some(peer_connection) = self.peer_connection.take() {
            peer_connection.close();
        }
        self.peer_connection_factory = None;
    }
}

/// The peer connection observer of a [`PeerConnectionWrapper`]. Each event is
/// passed to the transport if it is still valid.
struct PeerConnectionWrapperObserver {
    transport: Weak<Core>,
}

impl api::PeerConnectionObserver for PeerConnectionWrapperObserver {
    fn on_signaling_change(&self, new_state: api::SignalingState) {
        if let Some(core) = live(&self.transport) {
            core.on_signaling_change(new_state);
        }
    }

    fn on_add_stream(&self, stream: Rc<dyn api::MediaStreamInterface>) {
        if let Some(core) = live(&self.transport) {
            core.on_add_stream(stream);
        }
    }

    fn on_remove_stream(&self, stream: Rc<dyn api::MediaStreamInterface>) {
        if let Some(core) = live(&self.transport) {
            core.on_remove_stream(stream);
        }
    }

    fn on_data_channel(&self, data_channel: Rc<dyn DataChannelInterface>) {
        if let Some(core) = live(&self.transport) {
            core.on_data_channel(data_channel);
        }
    }

    fn on_renegotiation_needed(&self) {
        if let Some(core) = live(&self.transport) {
            core.on_renegotiation_needed();
        }
    }

    fn on_ice_connection_change(&self, new_state: api::IceConnectionState) {
        if let Some(core) = live(&self.transport) {
            core.on_ice_connection_change(new_state);
        }
    }

    fn on_ice_gathering_change(&self, new_state: api::IceGatheringState) {
        if let Some(core) = live(&self.transport) {
            core.on_ice_gathering_change(new_state);
        }
    }

    fn on_ice_candidate(&self, candidate: &api::IceCandidate) {
        if let Some(core) = live(&self.transport) {
            core.on_ice_candidate(candidate);
        }
    }

    fn on_ice_selected_candidate_pair_changed(&self, event: &api::CandidatePairChangeEvent) {
        if let Some(core) = live(&self.transport) {
            core.on_ice_selected_candidate_pair_changed(event);
        }
    }
}

/// A timer that runs one task after a delay, on a task queue. Starting it again
/// cancels the earlier run. This is `base::OneShotTimer`.
#[derive(Default)]
struct OneShotTimer {
    task: Option<TaskId>,
}

impl OneShotTimer {
    fn start(&mut self, task_queue: &TaskQueue, delay: TimeDelta, task: impl FnOnce() + 'static) {
        self.stop(task_queue);
        self.task = Some(task_queue.post_delayed(delay, task));
    }

    fn stop(&mut self, task_queue: &TaskQueue) {
        if let Some(id) = self.task.take() {
            task_queue.cancel(id);
        }
    }

    fn is_running(&self, task_queue: &TaskQueue) -> bool {
        self.task
            .as_ref()
            .is_some_and(|id| task_queue.is_pending(*id))
    }
}

/// The state of a transport that the transport changes. It is kept in a
/// `RefCell`, and no borrow is held while a call goes to the peer connection,
/// the transport-info callback or the event handler.
#[derive(Default)]
struct State {
    send_transport_info_callback: Option<SendTransportInfoCallback>,
    hmac_key: Vec<u8>,
    peer_connection_wrapper: Option<Box<PeerConnectionWrapper>>,
    negotiation_pending: bool,
    connected: bool,
    connection_relayed: Option<bool>,
    transport_protocol: String,
    want_ice_restart: bool,
    pending_transport_info_message: Option<Box<TransportInfo>>,
    transport_info_timer: OneShotTimer,
    /// Timer that closes the transport after the ICE connection has become
    /// disconnected for the specified timeout.
    close_after_disconnect_timer: OneShotTimer,
    pending_incoming_candidates: Vec<api::IceCandidate>,
    /// Track the data channels so the transport can close them before it closes
    /// the peer connection. This prevents RTCErrors being thrown on the other
    /// side of the WebRTC connection.
    control_data_channel: Option<Rc<dyn DataChannelInterface>>,
    event_data_channel: Option<Rc<dyn DataChannelInterface>>,
    preferred_min_bitrate_bps: Option<i32>,
    preferred_max_bitrate_bps: Option<i32>,
    /// Applies the network settings on the port allocator. Reset to `None` once
    /// the settings are applied.
    apply_network_settings: Option<ApplyNetworkSettingsCallback>,
}

/// The shared part of a [`WebrtcTransport`]. Posted tasks and the peer
/// connection observer keep a `Weak` to it.
struct Core {
    weak_self: Weak<Core>,
    /// False once the transport is closed or destroyed: the `WeakPtr`s of the C++
    /// no longer work then.
    valid: Cell<bool>,
    library: Rc<dyn api::WebrtcLibrary>,
    primitives: Rc<dyn Primitives>,
    task_queue: TaskQueue,
    disable_authentication: bool,
    transport_context: Rc<dyn WebrtcTransportContext>,
    event_handler: Weak<dyn EventHandler>,
    rtc_event_log: Rc<WebrtcEventLogData>,
    /// The session options. See [`Core::apply_session_options`].
    session_options: Cell<&'static SessionOptions>,
    state: RefCell<State>,
}

/// The session options of a transport before `ApplySessionOptions()`.
fn default_session_options() -> &'static SessionOptions {
    static DEFAULT: OnceLock<SessionOptions> = OnceLock::new();
    DEFAULT.get_or_init(SessionOptions::default)
}

/// Upgrades `weak` if the transport is still valid. This is the `WeakPtr` check.
fn live(weak: &Weak<Core>) -> Option<Rc<Core>> {
    weak.upgrade().filter(|core| core.valid.get())
}

fn update_codec_parameters(sdp_message: &mut SdpMessage, incoming: bool) {
    // Update SDP format to use 160kbps stereo for opus codec.
    if sdp_message.has_audio()
        && !sdp_message.add_codec_parameter("opus", "stereo=1; maxaveragebitrate=163840")
    {
        if incoming {
            // LOG(WARNING) "Opus not found in an incoming SDP."
        } else {
            // LOG(FATAL) "Opus not found in SDP generated by WebRTC."
            panic!("Opus not found in SDP generated by WebRTC.");
        }
    }
}

fn get_transport_protocol(candidate_pair: &api::CandidatePair) -> String {
    let local_candidate = candidate_pair.local_candidate();
    if local_candidate.is_relay() {
        local_candidate.relay_protocol().to_string()
    } else {
        local_candidate.protocol().to_string()
    }
}

/// Returns true if the selected candidate-pair indicates a relay connection.
fn is_connection_relayed(selected_candidate_pair: &api::CandidatePair) -> bool {
    let local_candidate = selected_candidate_pair.local_candidate();
    let remote_candidate = selected_candidate_pair.remote_candidate();
    local_candidate.is_relay() || remote_candidate.is_relay()
}

/// Maps a WebRTC candidate type to a route type.
fn candidate_type_to_transport_route_type(candidate: &api::Candidate) -> RouteType {
    if candidate.is_stun() || candidate.is_prflx() {
        RouteType::Stun
    } else if candidate.is_relay() {
        RouteType::Relay
    } else {
        debug_assert!(candidate.is_local());
        RouteType::Direct
    }
}

/// The index of a route type in order of indirectness: direct, STUN, relay.
fn route_type_rank(route_type: RouteType) -> u8 {
    match route_type {
        RouteType::Direct => 0,
        RouteType::Stun => 1,
        RouteType::Relay => 2,
    }
}

/// `std::max()` of two route types, which are ordered by indirectness.
fn max_route_type(a: RouteType, b: RouteType) -> RouteType {
    if route_type_rank(a) < route_type_rank(b) {
        b
    } else {
        a
    }
}

fn set_sender_parameters(sender: &dyn api::RtpSender, parameters: api::RtpParameters) {
    let result = sender.set_parameters(parameters);
    let message = result
        .as_ref()
        .err()
        .map(|error| error.message().to_string())
        .unwrap_or_default();
    debug_assert!(result.is_ok(), "SetParameters() failed: {message}");
}

/// Initializes default parameters for a sender that may be different from
/// WebRTC's defaults.
fn set_default_sender_parameters(sender: &dyn api::RtpSender) {
    if sender.media_type() == api::MediaType::Video {
        let mut parameters = sender.get_parameters();
        if parameters.encodings.is_empty() {
            // LOG(ERROR) "No encodings found for sender".
            return;
        }

        for encoding in parameters.encodings.iter_mut() {
            encoding.max_framerate = Some(f64::from(TARGET_FRAME_RATE));
        }

        set_sender_parameters(sender, parameters);
    }
}

/// `CreateSessionDescriptionObserver` of the `Create()` call is in
/// [`CreateSessionDescriptionObserver::create`]. This is the observer of the
/// `base::BindOnce` that the transport creates for it.
fn on_local_description_callback(weak: Weak<Core>) -> CreateResultCallback {
    Box::new(move |description, error| {
        if let Some(core) = live(&weak) {
            core.on_local_session_description_created(description, &error);
        }
    })
}

/// The callback of `SetLocalDescription()`.
fn on_local_set_callback(weak: Weak<Core>) -> SetResultCallback {
    Box::new(move |success, error| {
        if let Some(core) = live(&weak) {
            core.on_local_description_set(success, &error);
        }
    })
}

/// The callback of `SetRemoteDescription()`.
fn on_remote_set_callback(weak: Weak<Core>, send_answer: bool) -> SetResultCallback {
    Box::new(move |success, error| {
        if let Some(core) = live(&weak) {
            core.on_remote_description_set(send_answer, success, &error);
        }
    })
}

/// Closes the PeerConnection after `control_data_channel` and
/// `event_data_channel` have closed. The wrapper is always destroyed
/// asynchronously, to let the call stack unwind first.
fn close_peer_connection(
    task_queue: &TaskQueue,
    control_data_channel: Option<Rc<dyn DataChannelInterface>>,
    event_data_channel: Option<Rc<dyn DataChannelInterface>>,
    peer_connection_wrapper: Box<PeerConnectionWrapper>,
    start_time: Time,
) {
    let (control_data_channel, event_data_channel) =
        match (control_data_channel, event_data_channel) {
            (Some(control), Some(event)) => (control, event),
            _ => {
                // LOG(WARNING) "One or more data channels were not initialized,
                // destroying PeerConnection."
                task_queue.post(move || drop(peer_connection_wrapper));
                return;
            }
        };

    if task_queue.now() - start_time > WAIT_FOR_DATA_CHANNELS_CLOSED_TIMEOUT {
        // LOG(ERROR) "Timed out waiting for data channels to close".
        task_queue.post(move || drop(peer_connection_wrapper));
        return;
    }

    // The data channels should have started the closing process before this
    // function was called.
    debug_assert!(matches!(
        control_data_channel.state(),
        DataState::Closed | DataState::Closing
    ));
    debug_assert!(matches!(
        event_data_channel.state(),
        DataState::Closed | DataState::Closing
    ));

    if event_data_channel.state() == DataState::Closed
        && control_data_channel.state() == DataState::Closed
    {
        // VLOG(0) "Data channels closed, destroying PeerConnection."
        task_queue.post(move || drop(peer_connection_wrapper));
        return;
    }

    let polling_interval = TimeDelta::from_micros(
        DATA_CHANNEL_STATE_POLLING_INTERVAL_US.with(|interval_us| interval_us.get()),
    );
    let queue = task_queue.clone();
    task_queue.post_delayed(polling_interval, move || {
        close_peer_connection(
            &queue,
            Some(control_data_channel),
            Some(event_data_channel),
            peer_connection_wrapper,
            start_time,
        );
    });
}

impl Core {
    /// `WeakPtr` to this transport.
    fn weak(&self) -> Weak<Core> {
        self.weak_self.clone()
    }

    fn event_handler(&self) -> Option<Rc<dyn EventHandler>> {
        self.event_handler.upgrade()
    }

    fn peer_connection(&self) -> Option<Rc<dyn api::PeerConnection>> {
        self.state
            .borrow()
            .peer_connection_wrapper
            .as_ref()
            .and_then(|wrapper| wrapper.peer_connection())
    }

    /// Runs the transport-info callback with `message`.
    ///
    /// # Panics
    ///
    /// Panics if the callback was not set by `Start()`.
    fn send_transport_info_to_peer(&self, message: Box<TransportInfo>) {
        let callback = self.state.borrow().send_transport_info_callback.clone();
        let Some(callback) = callback else {
            panic!("the transport-info callback is not set: Start() was not called");
        };
        (*callback)(message);
    }

    /// `ApplySessionOptions()`. The provider of the session options is read by
    /// the port allocator while it works, so the options have to stay where a
    /// `&SessionOptions` can point. Safe Rust cannot keep a reference into a
    /// value that is replaced later, so each new value is leaked. This happens
    /// once per call, which is once per session in practice.
    fn apply_session_options(&self, options: &SessionOptions) {
        let leaked: &'static SessionOptions = Box::leak(Box::new(options.clone()));
        self.session_options.set(leaked);
    }

    /// `ProcessTransportInfo()`.
    fn process_transport_info(&self, transport_info: &TransportInfo) -> bool {
        let Some(peer_connection) = self.peer_connection() else {
            return false;
        };

        if let Some(session_description) = &transport_info.session_description {
            let expected_state = if self.transport_context.role() == TransportRole::Client {
                api::SignalingState::Stable
            } else {
                api::SignalingState::HaveLocalOffer
            };
            if peer_connection.signaling_state() != expected_state {
                // LOG(ERROR) "Received unexpected WebRTC session_description."
                return false;
            }

            let (sdp_type, type_string) = match session_description.r#type {
                SessionDescriptionType::Offer => (api::SdpType::Offer, "offer"),
                SessionDescriptionType::Answer => (api::SdpType::Answer, "answer"),
                SessionDescriptionType::Unspecified => {
                    // LOG(ERROR) "Incorrect session description format."
                    return false;
                }
            };

            if session_description.sdp.is_empty() {
                // LOG(ERROR) "Incorrect session description format."
                return false;
            }

            let mut sdp_message = SdpMessage::new(&session_description.sdp);

            let hmac_key = self.state.borrow().hmac_key.clone();
            let mut verifier =
                HmacVerifier::new(self.primitives.as_ref(), HashKind::Sha256, &hmac_key);
            verifier.update(type_string.as_bytes());
            verifier.update(b" ");
            verifier.update(sdp_message.normalized_for_signature().as_bytes());
            if session_description.signature.is_empty()
                || !verifier.finish(&session_description.signature)
            {
                const ERROR_DETAILS: &str = "Received session-description with invalid signature.";
                let ignore_error = cfg!(debug_assertions) && self.disable_authentication;
                if !ignore_error {
                    self.close(
                        ErrorCode::AuthenticationFailed,
                        ERROR_DETAILS,
                        &source_location_here!(),
                    );
                    return true;
                }
                // LOG(WARNING) ERROR_DETAILS.
            }

            update_codec_parameters(&mut sdp_message, true);

            let webrtc_session_description = match self
                .library
                .create_session_description(sdp_type, &sdp_message.to_sdp_string())
            {
                Ok(description) => description,
                Err(_error) => {
                    // LOG(ERROR) "Failed to parse the session description".
                    return false;
                }
            };

            let observer = SetSessionDescriptionObserver::create(on_remote_set_callback(
                self.weak(),
                sdp_type == api::SdpType::Offer,
            ));
            peer_connection.set_remote_description(observer, webrtc_session_description);

            // SetRemoteDescription() might overwrite any bitrate caps previously
            // set, so (re)apply them here. This might happen if ICE state were
            // already connected and OnIceSelectedCandidatePairChanged() had
            // already set the caps.
            self.update_bitrates();
        }

        for candidate in &transport_info.candidates {
            let Some(sdp_m_line_index) = candidate.sdp_m_line_index else {
                // LOG(ERROR) "Failed to parse incoming candidates."
                return false;
            };

            let Some(peer_connection) = self.peer_connection() else {
                return false;
            };
            if peer_connection.signaling_state() == api::SignalingState::Stable {
                let webrtc_candidate = api::IceCandidate::new(
                    &candidate.name,
                    sdp_m_line_index,
                    candidate.candidate.clone(),
                );
                if !peer_connection.add_ice_candidate(&webrtc_candidate) {
                    // LOG(ERROR) "Failed to add incoming ICE candidate."
                    return false;
                }
            } else {
                self.state
                    .borrow_mut()
                    .pending_incoming_candidates
                    .push(api::IceCandidate::new(
                        &candidate.name,
                        sdp_m_line_index,
                        candidate.candidate.clone(),
                    ));
            }
        }

        true
    }

    fn set_preferred_bitrates(&self, min_bitrate_bps: Option<i32>, max_bitrate_bps: Option<i32>) {
        let connected = {
            let mut state = self.state.borrow_mut();
            state.preferred_min_bitrate_bps = min_bitrate_bps;
            state.preferred_max_bitrate_bps = max_bitrate_bps;
            state.connected
        };
        if connected {
            self.update_bitrates();
        }
    }

    fn request_ice_restart(&self) {
        if self.transport_context.role() != TransportRole::Server {
            // NOTIMPLEMENTED(): "ICE restart only implemented for TransportRole::SERVER"
            return;
        }

        if !self.state.borrow().connected {
            // LOG(WARNING) "Not connected, ignoring ICE restart request."
            return;
        }

        // VLOG(0) "Restarting ICE due to client request."
        {
            let mut state = self.state.borrow_mut();
            state.connected = false;
            state.want_ice_restart = true;
        }
        self.request_negotiation();
    }

    fn request_sdp_restart(&self) {
        if self.transport_context.role() != TransportRole::Server {
            // NOTIMPLEMENTED(): "SDP restart only implemented for TransportRole::SERVER"
            return;
        }

        if !self.state.borrow().connected {
            // LOG(WARNING) "Not connected, ignoring SDP restart request."
            return;
        }

        // VLOG(0) "Restarting SDP due to client request."
        self.request_negotiation();
    }

    /// `Close()`. Closes the peer connection after its data channels, and
    /// reports `error` to the event handler unless it is `Ok`.
    fn close(&self, error: ErrorCode, error_details: &str, error_location: &SourceLocation) {
        if self.state.borrow().peer_connection_wrapper.is_none() {
            return;
        }

        // Stop the posted tasks and the observers from reaching this transport.
        self.valid.set(false);

        // Stop recording into the buffer, otherwise WebRTC might try to record
        // events into the buffer while closing the connection, after the
        // transport has been destroyed.
        self.stop_rtc_event_logging();

        let (control_data_channel, event_data_channel, peer_connection_wrapper) = {
            let mut state = self.state.borrow_mut();
            (
                state.control_data_channel.take(),
                state.event_data_channel.take(),
                state.peer_connection_wrapper.take(),
            )
        };
        if let Some(peer_connection_wrapper) = peer_connection_wrapper {
            close_peer_connection(
                &self.task_queue,
                control_data_channel,
                event_data_channel,
                peer_connection_wrapper,
                self.task_queue.now(),
            );
        }

        if error != ErrorCode::Ok {
            if let Some(handler) = self.event_handler() {
                handler.on_webrtc_transport_error(error, error_details, error_location);
            }
        }
    }

    /// `OnLocalSessionDescriptionCreated()`: sets, signs and sends a description
    /// that the peer connection created.
    fn on_local_session_description_created(
        &self,
        description: Option<Box<api::SessionDescriptionInterface>>,
        error: &str,
    ) {
        if self.peer_connection().is_none() {
            return;
        }

        let Some(description) = description else {
            self.close(
                ErrorCode::ChannelConnectionError,
                &format!("PeerConnection offer creation failed: {error}"),
                &source_location_here!(),
            );
            return;
        };

        let Some(description_sdp) = description.to_sdp_string() else {
            self.close(
                ErrorCode::ChannelConnectionError,
                "Failed to serialize description.",
                &source_location_here!(),
            );
            return;
        };

        let mut sdp_message = SdpMessage::new(&description_sdp);
        update_codec_parameters(&mut sdp_message, false);
        if sdp_message.has_video() {
            if let Some(format) = self.transport_context.preferred_video_format() {
                sdp_message.set_preferred_video_format(&format);
            }
        }
        let description_sdp = sdp_message.to_sdp_string();

        let sdp_type = description.get_type();
        let description = match self
            .library
            .create_session_description(sdp_type, &description_sdp)
        {
            Ok(description) => description,
            Err(parse_error) => {
                self.close(
                    ErrorCode::ChannelConnectionError,
                    &format!(
                        "Failed to parse the session description: {} line: {}",
                        parse_error.description, parse_error.line
                    ),
                    &source_location_here!(),
                );
                return;
            }
        };

        // Format and send the session description to the peer.
        let mut transport_info = TransportInfo::default();

        let session_type = match sdp_type {
            api::SdpType::Offer => SessionDescriptionType::Offer,
            api::SdpType::Answer => SessionDescriptionType::Answer,
            api::SdpType::PrAnswer | api::SdpType::Rollback => {
                // NOTREACHED() in C++. The library creates only offers and answers.
                self.close(
                    ErrorCode::ChannelConnectionError,
                    "Unexpected type of session description.",
                    &source_location_here!(),
                );
                return;
            }
        };

        let hmac_key = self.state.borrow().hmac_key.clone();
        let mut signer = HmacSigner::new(self.primitives.as_ref(), HashKind::Sha256, &hmac_key);
        signer.update(description.type_string().as_bytes());
        signer.update(b" ");
        signer.update(sdp_message.normalized_for_signature().as_bytes());
        let digest = signer.finish();

        transport_info.session_description = Some(SessionDescription {
            r#type: session_type,
            sdp: description_sdp,
            signature: digest,
        });

        let pending = self
            .state
            .borrow_mut()
            .pending_transport_info_message
            .take();
        if let Some(pending) = pending {
            transport_info.candidates = pending.candidates;
            self.state
                .borrow_mut()
                .transport_info_timer
                .stop(&self.task_queue);
        }

        self.send_transport_info_to_peer(Box::new(transport_info));

        if let Some(peer_connection) = self.peer_connection() {
            let observer =
                SetSessionDescriptionObserver::create(on_local_set_callback(self.weak()));
            peer_connection.set_local_description(observer, description);
        }
    }

    /// `OnLocalDescriptionSet()`.
    fn on_local_description_set(&self, success: bool, error: &str) {
        let Some(peer_connection) = self.peer_connection() else {
            return;
        };

        if !success {
            self.close(
                ErrorCode::ChannelConnectionError,
                &format!("Failed to set local description: {error}"),
                &source_location_here!(),
            );
            return;
        }

        // AddPendingCandidatesIfPossible() calls Close() if adding a queued ICE
        // candidate fails, which notifies the event handler of the error and may
        // synchronously destroy the transport. The valid flag is cleared then.
        self.add_pending_candidates_if_possible();
        if !self.valid.get() {
            return;
        }

        // The sender "encodings" parameters are initialized after the local
        // description is set. At this point, it is possible to set parameters
        // such as maximum framerate.
        for sender in peer_connection.get_senders() {
            set_default_sender_parameters(sender.as_ref());
        }
    }

    /// `OnRemoteDescriptionSet()`.
    fn on_remote_description_set(&self, send_answer: bool, success: bool, error: &str) {
        if self.peer_connection().is_none() {
            return;
        }

        if !success {
            self.close(
                ErrorCode::ChannelConnectionError,
                &format!("Failed to set remote description: {error}"),
                &source_location_here!(),
            );
            return;
        }

        // Create and send answer on the server.
        if send_answer {
            let pending_apply = self.state.borrow_mut().apply_network_settings.take();
            match pending_apply {
                None => self.send_answer(),
                Some(apply) => {
                    // HOST_LOG "SendAnswer is delayed until network settings are applied."
                    let weak = self.weak();
                    self.state.borrow_mut().apply_network_settings =
                        Some(Box::new(move |network_settings: &NetworkSettings| {
                            apply(network_settings);
                            if let Some(core) = live(&weak) {
                                core.send_answer();
                            }
                        }));
                }
            }
        }

        self.add_pending_candidates_if_possible();
    }

    /// `SendAnswer()`.
    fn send_answer(&self) {
        let options = api::RtcOfferAnswerOptions::default();
        let Some(peer_connection) = self.peer_connection() else {
            return;
        };
        let observer =
            CreateSessionDescriptionObserver::create(on_local_description_callback(self.weak()));
        peer_connection.create_answer(observer, &options);
    }

    /// `OnCloseAfterDisconnectTimeout()`.
    fn on_close_after_disconnect_timeout(&self) {
        // Close() fails DCHECKs if the data channels are not in the kClosing or
        // kClosed state.
        let (control_data_channel, event_data_channel) = {
            let state = self.state.borrow();
            (
                state.control_data_channel.clone(),
                state.event_data_channel.clone(),
            )
        };
        if let Some(control_data_channel) = control_data_channel {
            control_data_channel.close();
        }
        if let Some(event_data_channel) = event_data_channel {
            event_data_channel.close();
        }
        self.close(
            ErrorCode::PeerIsOffline,
            &format!(
                "ICE has not reconnected in {}s. Client may be offline.",
                CLOSE_AFTER_DISCONNECT_TIMEOUT.in_secs()
            ),
            &source_location_here!(),
        );
    }

    fn on_signaling_change(&self, _new_state: api::SignalingState) {}

    fn on_add_stream(&self, stream: Rc<dyn api::MediaStreamInterface>) {
        if let Some(handler) = self.event_handler() {
            handler.on_webrtc_transport_media_stream_added(stream);
        }
    }

    fn on_remove_stream(&self, stream: Rc<dyn api::MediaStreamInterface>) {
        if let Some(handler) = self.event_handler() {
            handler.on_webrtc_transport_media_stream_removed(stream);
        }
    }

    fn on_data_channel(&self, data_channel: Rc<dyn DataChannelInterface>) {
        let data_channel_name = data_channel.label();
        if data_channel_name == CONTROL_CHANNEL_NAME {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.control_data_channel.is_none());
            state.control_data_channel = Some(data_channel.clone());
        } else if data_channel_name == EVENT_CHANNEL_NAME {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.event_data_channel.is_none());
            state.event_data_channel = Some(data_channel.clone());
        }

        if let Some(handler) = self.event_handler() {
            let pipe = WebrtcDataStreamAdapter::new(data_channel, self.task_queue.clone());
            handler.on_webrtc_transport_incoming_data_channel(&data_channel_name, Box::new(pipe));
        }
    }

    fn on_renegotiation_needed(&self) {
        if self.transport_context.role() == TransportRole::Server {
            self.request_negotiation();
        } else {
            // NOTIMPLEMENTED(): renegotiation initiated by the client is not
            // supported.
        }
    }

    fn on_ice_connection_change(&self, new_state: api::IceConnectionState) {
        let (connected, role_is_server) = {
            let state = self.state.borrow();
            (
                state.connected,
                self.transport_context.role() == TransportRole::Server,
            )
        };

        if !connected && new_state == api::IceConnectionState::Connected {
            {
                let mut state = self.state.borrow_mut();
                state.connected = true;
                state.close_after_disconnect_timer.stop(&self.task_queue);
            }
            if let Some(handler) = self.event_handler() {
                handler.on_webrtc_transport_connected();
            }
        } else if connected && new_state == api::IceConnectionState::Disconnected && role_is_server
        {
            {
                let weak = self.weak();
                let mut state = self.state.borrow_mut();
                state.connected = false;
                state.want_ice_restart = true;
                state.close_after_disconnect_timer.start(
                    &self.task_queue,
                    CLOSE_AFTER_DISCONNECT_TIMEOUT,
                    move || {
                        if let Some(core) = live(&weak) {
                            core.on_close_after_disconnect_timeout();
                        }
                    },
                );
            }
            self.request_negotiation();
        }
    }

    fn on_ice_gathering_change(&self, _new_state: api::IceGatheringState) {}

    fn on_ice_candidate(&self, candidate: &api::IceCandidate) {
        self.ensure_pending_transport_info_message();
        let mut state = self.state.borrow_mut();
        if let Some(pending) = state.pending_transport_info_message.as_mut() {
            pending.candidates.push(NamedCandidate::new(
                candidate.sdp_mid(),
                candidate.candidate().clone(),
                Some(candidate.sdp_mline_index()),
            ));
        }
    }

    fn on_ice_selected_candidate_pair_changed(&self, event: &api::CandidatePairChangeEvent) {
        let transport_protocol = get_transport_protocol(&event.selected_candidate_pair);
        let protocol_changed = {
            let mut state = self.state.borrow_mut();
            if transport_protocol != state.transport_protocol {
                state.transport_protocol = transport_protocol;
                true
            } else {
                false
            }
        };
        if protocol_changed {
            if let Some(handler) = self.event_handler() {
                handler.on_webrtc_transport_protocol_changed();
            }
        }

        // Unknown -> direct/relayed is treated as a change, so the correct
        // initial bitrate caps are set.
        let connection_relayed = is_connection_relayed(&event.selected_candidate_pair);
        let relayed_changed = {
            let mut state = self.state.borrow_mut();
            if state.connection_relayed != Some(connection_relayed) {
                state.connection_relayed = Some(connection_relayed);
                true
            } else {
                false
            }
        };
        if relayed_changed {
            // The max-bitrate needs to be applied even for direct (non-TURN)
            // connections. Otherwise the video-sender b/w estimate is capped to a
            // low default value (~600kbps). Set the global bitrate caps in addition
            // to the VideoSender bitrates. The global caps affect the probing
            // configuration used by b/w estimator.
            self.update_bitrates();
        }

        let local_candidate = event.selected_candidate_pair.local_candidate();
        let remote_candidate = event.selected_candidate_pair.remote_candidate();

        let mut route = TransportRoute {
            route_type: max_route_type(
                candidate_type_to_transport_route_type(local_candidate),
                candidate_type_to_transport_route_type(remote_candidate),
            ),
            ..TransportRoute::default()
        };

        // Try to convert local and peer addresses. These may sometimes be
        // invalid, for example, a "relay" or "prflx" candidate from a relay
        // connection might have the IP address stripped away by WebRTC.
        if !socket_address_to_ip_endpoint(
            &api::SocketAddressTypes,
            remote_candidate.address(),
            &mut route.remote_address,
        ) {
            // VLOG(0) "Peer IP address is invalid."
        }
        if !socket_address_to_ip_endpoint(
            &api::SocketAddressTypes,
            local_candidate.address(),
            &mut route.local_address,
        ) {
            // VLOG(0) "Local IP address is invalid."
        }

        // VLOG(0) "Sending route-changed notification."
        if let Some(handler) = self.event_handler() {
            handler.on_webrtc_transport_route_changed(&route);
        }
    }

    /// Returns the min and max bitrate for this connection, taking into account
    /// any relay bitrate cap and client overrides. The default range is
    /// [0, default max bitrate]. Client overrides that go beyond this bound or
    /// exceed the relay server's max bitrate are ignored.
    fn bitrates_for_connection(&self) -> (i32, i32) {
        let (connection_relayed, preferred_min, preferred_max) = {
            let state = self.state.borrow();
            (
                state.connection_relayed,
                state.preferred_min_bitrate_bps,
                state.preferred_max_bitrate_bps,
            )
        };

        let mut max_bitrate_bps = MAX_BITRATE_BPS;
        if connection_relayed.unwrap_or(false) {
            let turn_max_rate_kbps = self.transport_context.get_turn_max_rate_kbps();
            if turn_max_rate_kbps <= 0 {
                // VLOG(0) "No TURN bitrate cap set."
            } else {
                // Apply the TURN bitrate cap to prevent large amounts of packet
                // loss. The Google TURN/relay server limits the connection speed
                // by dropping packets, which may interact badly with WebRTC's
                // bandwidth-estimation. The C++ multiplication overflows for large
                // values; here it saturates.
                // VLOG(0) "Capping bitrate to ... kbps."
                max_bitrate_bps = turn_max_rate_kbps.saturating_mul(1000);
            }
        }

        if let Some(preferred_max) = preferred_max {
            if preferred_max >= 0 && preferred_max <= max_bitrate_bps {
                // VLOG(0) "Client sets max bitrate".
                max_bitrate_bps = preferred_max;
            } else {
                // LOG(WARNING) "Max bitrate setting ... ignored".
            }
        }

        let mut min_bitrate_bps = 0;
        if let Some(preferred_min) = preferred_min {
            if preferred_min >= 0 && preferred_min <= max_bitrate_bps {
                // VLOG(0) "Client sets min bitrate".
                min_bitrate_bps = preferred_min;
            } else {
                // LOG(WARNING) "Min bitrate setting ... ignored".
            }
        }
        (min_bitrate_bps, max_bitrate_bps)
    }

    /// Sets the min and max bitrate on the peer connection and on each video
    /// sender.
    fn update_bitrates(&self) {
        let (min_bitrate_bps, max_bitrate_bps) = self.bitrates_for_connection();
        self.set_peer_connection_bitrates(min_bitrate_bps, max_bitrate_bps);
        let Some(peer_connection) = self.peer_connection() else {
            return;
        };
        for sender in peer_connection.get_senders() {
            if sender.media_type() == api::MediaType::Video {
                self.set_sender_bitrates(sender.as_ref(), min_bitrate_bps, max_bitrate_bps);
            }
        }
    }

    /// Sets bitrates on the PeerConnection.
    fn set_peer_connection_bitrates(&self, min_bitrate_bps: i32, max_bitrate_bps: i32) {
        debug_assert!(min_bitrate_bps <= max_bitrate_bps);
        let bitrate = api::BitrateSettings {
            min_bitrate_bps: (min_bitrate_bps > 0).then_some(min_bitrate_bps),
            max_bitrate_bps: Some(max_bitrate_bps),
        };
        if let Some(peer_connection) = self.peer_connection() {
            peer_connection.set_bitrate(&bitrate);
        }
    }

    /// Sets bitrates on the (video) sender.
    fn set_sender_bitrates(
        &self,
        sender: &dyn api::RtpSender,
        min_bitrate_bps: i32,
        max_bitrate_bps: i32,
    ) {
        debug_assert!(min_bitrate_bps <= max_bitrate_bps);
        let mut parameters = sender.get_parameters();
        if parameters.encodings.is_empty() {
            // LOG(ERROR) "No encodings found for sender".
            return;
        }

        if parameters.encodings.len() != 1 {
            // LOG(ERROR) "Unexpected number of encodings".
        }

        if let Some(encoding) = parameters.encodings.first_mut() {
            encoding.min_bitrate_bps = (min_bitrate_bps > 0).then_some(min_bitrate_bps);
            encoding.max_bitrate_bps = Some(max_bitrate_bps);
        }

        set_sender_parameters(sender, parameters);
    }

    /// Starts a negotiation, or waits for one that is pending. Only the server
    /// offers.
    fn request_negotiation(&self) {
        debug_assert!(self.transport_context.role() == TransportRole::Server);

        let mut state = self.state.borrow_mut();
        if state.send_transport_info_callback.is_none() {
            return;
        }

        if state.negotiation_pending {
            return;
        }
        state.negotiation_pending = true;

        let weak = self.weak();
        let send_offer_cb: Box<dyn FnOnce()> = Box::new(move || {
            if let Some(core) = live(&weak) {
                core.send_offer();
            }
        });

        if let Some(apply) = state.apply_network_settings.take() {
            // HOST_LOG "SendOffer is delayed until network settings are applied."
            state.apply_network_settings =
                Some(Box::new(move |network_settings: &NetworkSettings| {
                    apply(network_settings);
                    send_offer_cb();
                }));
            return;
        }
        drop(state);

        self.task_queue.post(send_offer_cb);
    }

    /// `SendOffer()`.
    fn send_offer(&self) {
        debug_assert!(self.transport_context.role() == TransportRole::Server);

        let want_ice_restart = {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.negotiation_pending);
            state.negotiation_pending = false;
            state.want_ice_restart
        };

        let options = api::RtcOfferAnswerOptions {
            offer_to_receive_video: Some(false),
            // The host always offers `sendrecv` but the client will downgrade it
            // to `recvonly` if microphone remoting is not enabled. Only Linux
            // hosts support audio injection (microphone remoting).
            offer_to_receive_audio: Some(cfg!(target_os = "linux")),
            ice_restart: want_ice_restart,
        };
        let Some(peer_connection) = self.peer_connection() else {
            return;
        };
        let observer =
            CreateSessionDescriptionObserver::create(on_local_description_callback(self.weak()));
        peer_connection.create_offer(observer, &options);
    }

    fn ensure_pending_transport_info_message(&self) {
        let weak = self.weak();
        let mut state = self.state.borrow_mut();
        if state.pending_transport_info_message.is_none() {
            state.pending_transport_info_message = Some(Box::default());
        }

        // Delay sending the new candidates in case we get more candidates than
        // we can send in one message.
        if state.send_transport_info_callback.is_some()
            && !state.transport_info_timer.is_running(&self.task_queue)
        {
            state.transport_info_timer.start(
                &self.task_queue,
                TRANSPORT_INFO_SEND_DELAY,
                move || {
                    if let Some(core) = live(&weak) {
                        core.send_transport_info();
                    }
                },
            );
        }
    }

    fn send_transport_info(&self) {
        let message = self
            .state
            .borrow_mut()
            .pending_transport_info_message
            .take();
        // DCHECK(pending_transport_info_message_) in C++.
        if let Some(message) = message {
            self.send_transport_info_to_peer(message);
        }
    }

    fn add_pending_candidates_if_possible(&self) {
        let Some(peer_connection) = self.peer_connection() else {
            return;
        };
        if peer_connection.signaling_state() != api::SignalingState::Stable {
            return;
        }

        let pending: Vec<api::IceCandidate> =
            self.state.borrow().pending_incoming_candidates.clone();
        for candidate in &pending {
            if !peer_connection.add_ice_candidate(candidate) {
                self.close(
                    ErrorCode::ChannelConnectionError,
                    "Failed to add incoming candidate",
                    &source_location_here!(),
                );
                return;
            }
        }
        self.state.borrow_mut().pending_incoming_candidates.clear();
    }

    fn start_rtc_event_logging(&self) {
        let Some(peer_connection) = self.peer_connection() else {
            return;
        };

        // Start recording into the event log data. This is safe because, when the
        // transport is destroyed, it calls Close(), which stops the recording.
        self.rtc_event_log.clear();
        peer_connection.start_rtc_event_log(Box::new(RtcEventLogOutput {
            event_log_data: self.rtc_event_log.clone(),
        }));
    }

    fn stop_rtc_event_logging(&self) {
        if let Some(peer_connection) = self.peer_connection() {
            peer_connection.stop_rtc_event_log();
        }
    }

    /// Starts the transport: sends the offer if this is the server, after the
    /// network settings are applied.
    fn start(&self, auth_key: &str, send_transport_info_callback: SendTransportInfoCallback) {
        self.library.prepare_current_thread();

        {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.send_transport_info_callback.is_none());
            state.send_transport_info_callback = Some(send_transport_info_callback);
            state.hmac_key = auth_key.as_bytes().to_vec();
        }

        if let Some(handler) = self.event_handler() {
            handler.on_webrtc_transport_connecting();
        }

        if self.transport_context.role() == TransportRole::Server {
            self.request_negotiation();
        }
    }
}

impl SessionOptionsProvider for Core {
    fn session_options(&self) -> &SessionOptions {
        self.session_options.get()
    }
}

/// The WebRTC transport: a [`Transport`] that connects over a WebRTC peer
/// connection.
///
/// The methods take `&self`, so that the transport can be shared: callers keep
/// it in an `Rc`. Dropping it closes the connection.
pub struct WebrtcTransport {
    core: Rc<Core>,
}

impl WebrtcTransport {
    /// Creates the transport and its peer connection. `video_encoder_factory`
    /// can be `None` if the connection is not used for sending video.
    /// `video_decoder_factory` defaults to the library's built-in factory when
    /// `None`.
    pub fn new(
        environment: WebrtcTransportEnvironment,
        transport_context: Rc<dyn WebrtcTransportContext>,
        video_encoder_factory: Option<Box<dyn api::VideoEncoderFactory>>,
        event_handler: Weak<dyn EventHandler>,
        video_decoder_factory: Option<Box<dyn api::VideoDecoderFactory>>,
    ) -> Self {
        let core = Rc::new_cyclic(|weak| Core {
            weak_self: weak.clone(),
            valid: Cell::new(true),
            library: environment.library.clone(),
            primitives: environment.primitives.clone(),
            task_queue: environment.task_queue.clone(),
            disable_authentication: environment.disable_authentication,
            transport_context: transport_context.clone(),
            event_handler,
            rtc_event_log: Rc::new(WebrtcEventLogData::new()),
            session_options: Cell::new(default_session_options()),
            state: RefCell::new(State::default()),
        });

        let provider: Rc<dyn SessionOptionsProvider> = core.clone();
        let session_options_provider: Weak<dyn SessionOptionsProvider> = Rc::downgrade(&provider);
        let create_port_allocator_result = transport_context
            .clone()
            .create_port_allocator(session_options_provider);

        core.state.borrow_mut().apply_network_settings =
            create_port_allocator_result.apply_network_settings;
        let observer: Rc<dyn api::PeerConnectionObserver> =
            Rc::new(PeerConnectionWrapperObserver {
                transport: core.weak(),
            });
        let peer_connection_wrapper = PeerConnectionWrapper::new(
            core.library.as_ref(),
            video_encoder_factory,
            video_decoder_factory,
            create_port_allocator_result.allocator,
            observer,
        );
        core.state.borrow_mut().peer_connection_wrapper = Some(Box::new(peer_connection_wrapper));

        core.start_rtc_event_logging();

        Self { core }
    }

    /// The peer connection. `None` if it could not be created, or after `Close()`.
    pub fn peer_connection(&self) -> Option<Rc<dyn api::PeerConnection>> {
        self.core.peer_connection()
    }

    /// The peer connection factory.
    pub fn peer_connection_factory(&self) -> Option<Rc<dyn api::PeerConnectionFactory>> {
        self.core
            .state
            .borrow()
            .peer_connection_wrapper
            .as_ref()
            .and_then(|wrapper| wrapper.peer_connection_factory())
    }

    /// The audio module of the connection.
    pub fn audio_module(&self) -> Option<Rc<WebrtcAudioModule>> {
        self.core
            .state
            .borrow()
            .peer_connection_wrapper
            .as_ref()
            .map(|wrapper| wrapper.audio_module())
    }

    /// The event log of the connection, which WebRTC fills in.
    pub fn rtc_event_log(&self) -> &WebrtcEventLogData {
        &self.core.rtc_event_log
    }

    /// Creates an outgoing data channel named `name`. The channel is in the
    /// connecting state, and the caller must wait for the pipe to open before it
    /// sends messages. Returns `None` if the channel cannot be created.
    pub fn create_outgoing_channel(
        &self,
        name: &str,
    ) -> Option<Box<dyn MessagePipe<CompoundBuffer>>> {
        let peer_connection = self.core.peer_connection()?;
        // We don't set maxRetransmits or maxRetransmitTime, so the channel is
        // reliable.
        let config = api::DataChannelInit;
        let data_channel = match peer_connection.create_data_channel_or_error(name, &config) {
            Ok(data_channel) => data_channel,
            Err(_error) => {
                // LOG(ERROR) "CreateDataChannelOrError() failed".
                return None;
            }
        };

        {
            let mut state = self.core.state.borrow_mut();
            if name == CONTROL_CHANNEL_NAME {
                debug_assert!(state.control_data_channel.is_none());
                state.control_data_channel = Some(data_channel.clone());
            } else if name == EVENT_CHANNEL_NAME {
                debug_assert!(state.event_data_channel.is_none());
                state.event_data_channel = Some(data_channel.clone());
            }
        }

        Some(Box::new(WebrtcDataStreamAdapter::new(
            data_channel,
            self.core.task_queue.clone(),
        )))
    }

    /// Applies network settings. This can be called after `start()`, but
    /// negotiation does not start until the settings are applied.
    ///
    /// # Panics
    ///
    /// Panics if there is no pending callback to apply the settings with, that
    /// is if they were already applied.
    pub fn apply_network_settings(&self, network_settings: &NetworkSettings) {
        let callback = self.core.state.borrow_mut().apply_network_settings.take();
        let Some(callback) = callback else {
            panic!(
                "ApplyNetworkSettings() has no pending callback: the settings were already applied"
            );
        };
        callback(network_settings);
    }

    /// The transport layer protocol used to connect to the relay server or the
    /// peer. Empty if not known yet, and "api-error" if the protocol could not be
    /// read.
    pub fn transport_protocol(&self) -> String {
        self.core.state.borrow().transport_protocol.clone()
    }

    /// Sets the session options that apply to this connection.
    pub fn apply_session_options(&self, options: &SessionOptions) {
        self.core.apply_session_options(options);
    }

    /// Called when a new audio transceiver has been created by the peer
    /// connection.
    pub fn on_audio_transceiver_created(&self, _transceiver: Rc<dyn api::RtpTransceiver>) {}

    /// Called when a new video transceiver has been created by the peer
    /// connection.
    pub fn on_video_transceiver_created(&self, transceiver: Rc<dyn api::RtpTransceiver>) {
        // Sender is always present, regardless of the direction of media.
        let sender = transceiver.sender();
        let (min_bitrate_bps, max_bitrate_bps) = self.core.bitrates_for_connection();
        self.core
            .set_sender_bitrates(sender.as_ref(), min_bitrate_bps, max_bitrate_bps);
        set_default_sender_parameters(sender.as_ref());
    }

    /// Closes the transport. Reports `error` to the event handler unless it is
    /// `Ok`.
    pub fn close(&self, error: ErrorCode, error_details: &str, error_location: &SourceLocation) {
        self.core.close(error, error_details, error_location);
    }

    /// Sets how often the transport polls the data channels while it waits for
    /// them to close, for tests. Returns the previous interval.
    pub fn set_data_channel_polling_interval_for_tests(
        new_polling_interval: TimeDelta,
    ) -> TimeDelta {
        let previous_us = DATA_CHANNEL_STATE_POLLING_INTERVAL_US
            .with(|interval_us| interval_us.replace(new_polling_interval.in_micros()));
        TimeDelta::from_micros(previous_us)
    }

    /// `Start()`. `send_transport_info_callback` receives each transport-info
    /// message for the peer.
    ///
    /// # Panics
    ///
    /// Panics if the transport was already started.
    pub fn start(&self, auth_key: &str, send_transport_info_callback: SendTransportInfoCallback) {
        self.core.start(auth_key, send_transport_info_callback);
    }

    /// `ProcessTransportInfo()`. Returns false if the message is refused.
    pub fn process_transport_info(&self, transport_info: &TransportInfo) -> bool {
        self.core.process_transport_info(transport_info)
    }

    /// The session options of the connection.
    pub fn session_options(&self) -> &SessionOptions {
        self.core.session_options.get()
    }

    /// Sets the preferred minimum and maximum bitrates.
    pub fn set_preferred_bitrates(
        &self,
        min_bitrate_bps: Option<i32>,
        max_bitrate_bps: Option<i32>,
    ) {
        self.core
            .set_preferred_bitrates(min_bitrate_bps, max_bitrate_bps);
    }

    /// Asks the peer for an ICE restart. Only the server does this.
    pub fn request_ice_restart(&self) {
        self.core.request_ice_restart();
    }

    /// Asks the peer for a new SDP negotiation. Only the server does this.
    pub fn request_sdp_restart(&self) {
        self.core.request_sdp_restart();
    }
}

impl Drop for WebrtcTransport {
    fn drop(&mut self) {
        self.core.close(ErrorCode::Ok, "", &source_location_here!());
        // The transport is destroyed, so its `WeakPtr`s stop working.
        self.core.valid.set(false);
    }
}

impl Transport for WebrtcTransport {
    type TransportInfo = TransportInfo;

    fn start(&mut self, auth_key: &str, send_transport_info_callback: SendTransportInfoCallback) {
        WebrtcTransport::start(self, auth_key, send_transport_info_callback);
    }

    fn process_transport_info(&mut self, transport_info: &TransportInfo) -> bool {
        WebrtcTransport::process_transport_info(self, transport_info)
    }
}

impl SessionOptionsProvider for WebrtcTransport {
    fn session_options(&self) -> &SessionOptions {
        WebrtcTransport::session_options(self)
    }
}

impl PeerConnectionControls for WebrtcTransport {
    fn set_preferred_bitrates(
        &mut self,
        min_bitrate_bps: Option<i32>,
        max_bitrate_bps: Option<i32>,
    ) {
        WebrtcTransport::set_preferred_bitrates(self, min_bitrate_bps, max_bitrate_bps);
    }

    fn request_ice_restart(&mut self) {
        WebrtcTransport::request_ice_restart(self);
    }

    fn request_sdp_restart(&mut self) {
        WebrtcTransport::request_sdp_restart(self);
    }
}
