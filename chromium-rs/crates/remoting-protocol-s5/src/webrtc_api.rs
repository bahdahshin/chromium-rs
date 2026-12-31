// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of the WebRTC library that the WebRTC transport calls.
//!
//! WebRTC (`third_party/webrtc/api`) is in no crate. This module lists the
//! calls that `remoting/protocol/webrtc_transport.cc` makes, as traits and
//! plain types with the WebRTC names in Rust style. A binding to the real
//! library implements the traits. The tests use a fake, which is in
//! `fake_webrtc.rs`.
//!
//! The library runs its callbacks later, on the task queue of the transport,
//! as the real library does on its own threads. Callbacks are not run inside
//! the call that starts them unless the library says so.

use std::rc::Rc;

use components_autofill_s13::net_address_utils::WebrtcAddressTypes;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use remoting_host_s11::protocol::webrtc_data_stream_adapter::DataChannelInterface;
use remoting_protocol_s2::webrtc_audio_module::AudioDeviceModule;
use remoting_protocol_s3::webrtc_audio_fifo_sink_adapter::AudioTrack;

use crate::webrtc_video_api::VideoTrack;

pub use remoting_host_s11::protocol::webrtc_data_stream_adapter::{
    DataBuffer, DataChannelObserver, DataState,
};

/// `webrtc::RTCError`. The message of an error; a success has no `RtcError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RtcError {
    message: String,
}

impl RtcError {
    /// Makes an error with `message`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// `message()`.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// `webrtc::PeerConnectionInterface::SignalingState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalingState {
    Stable,
    HaveLocalOffer,
    HaveLocalPrAnswer,
    HaveRemoteOffer,
    HaveRemotePrAnswer,
    Closed,
}

/// `webrtc::PeerConnectionInterface::IceConnectionState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IceConnectionState {
    New,
    Checking,
    Connected,
    Completed,
    Failed,
    Disconnected,
    Closed,
}

/// `webrtc::PeerConnectionInterface::IceGatheringState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IceGatheringState {
    New,
    Gathering,
    Complete,
}

/// `webrtc::SdpType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdpType {
    Offer,
    PrAnswer,
    Answer,
    Rollback,
}

/// `webrtc::MediaType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaType {
    Audio,
    Video,
    Data,
    Unsupported,
}

/// `webrtc::BundlePolicy` as used here: `kBundlePolicyMaxBundle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundlePolicy {
    MaxBundle,
}

/// `webrtc::RtcpMuxPolicy` as used here: `kRtcpMuxPolicyRequire`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RtcpMuxPolicy {
    Require,
}

/// `webrtc::SdpSemantics` as used here: `kUnifiedPlan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdpSemantics {
    UnifiedPlan,
}

/// `webrtc::PeerConnectionInterface::RTCConfiguration`, the fields that the
/// transport sets. The other fields keep their WebRTC defaults in the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RtcConfiguration {
    pub bundle_policy: BundlePolicy,
    pub rtcp_mux_policy: RtcpMuxPolicy,
    pub periodic_alr_bandwidth_probing: bool,
    pub sdp_semantics: SdpSemantics,
}

/// `webrtc::DataChannelInit`. The transport sets no field: the channel is
/// reliable, with no retransmit limits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataChannelInit;

/// `webrtc::PeerConnectionInterface::RTCOfferAnswerOptions`. `None` for the
/// `offer_to_receive_*` fields is WebRTC's `kUndefined`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RtcOfferAnswerOptions {
    pub offer_to_receive_video: Option<bool>,
    pub offer_to_receive_audio: Option<bool>,
    pub ice_restart: bool,
}

/// `webrtc::BitrateSettings`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BitrateSettings {
    pub min_bitrate_bps: Option<i32>,
    pub max_bitrate_bps: Option<i32>,
}

/// `webrtc::RtpEncodingParameters`, the fields that the transport uses.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RtpEncodingParameters {
    pub max_framerate: Option<f64>,
    pub min_bitrate_bps: Option<i32>,
    pub max_bitrate_bps: Option<i32>,
}

/// `webrtc::RtpParameters`, the encodings that the transport uses.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RtpParameters {
    pub encodings: Vec<RtpEncodingParameters>,
}

/// `webrtc::SocketAddress`: an address and a port. The address may be
/// invalid, for example when WebRTC has stripped it from a relay candidate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SocketAddress {
    ip: IPAddress,
    port: u16,
}

impl SocketAddress {
    /// `SocketAddress(const IPAddress&, int port)`.
    pub fn new(ip: IPAddress, port: u16) -> Self {
        Self { ip, port }
    }

    /// `ipaddr()`.
    pub fn ip(&self) -> &IPAddress {
        &self.ip
    }

    /// `port()`.
    pub fn port(&self) -> u16 {
        self.port
    }
}

/// `webrtc::Candidate`, the fields that the transport uses. The type is the
/// name WebRTC gives it: "local", "stun", "prflx" or "relay". A default
/// candidate has no type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Candidate {
    type_name: String,
    protocol: String,
    relay_protocol: String,
    address: SocketAddress,
}

impl Candidate {
    /// Makes a candidate.
    pub fn new(
        type_name: &str,
        protocol: &str,
        relay_protocol: &str,
        address: SocketAddress,
    ) -> Self {
        Self {
            type_name: type_name.to_string(),
            protocol: protocol.to_string(),
            relay_protocol: relay_protocol.to_string(),
            address,
        }
    }

    /// `is_local()`.
    pub fn is_local(&self) -> bool {
        self.type_name == "local"
    }

    /// `is_stun()`.
    pub fn is_stun(&self) -> bool {
        self.type_name == "stun"
    }

    /// `is_prflx()`.
    pub fn is_prflx(&self) -> bool {
        self.type_name == "prflx"
    }

    /// `is_relay()`.
    pub fn is_relay(&self) -> bool {
        self.type_name == "relay"
    }

    /// `type_name()`.
    pub fn type_name(&self) -> &str {
        &self.type_name
    }

    /// `protocol()`: the transport protocol of the candidate.
    pub fn protocol(&self) -> &str {
        &self.protocol
    }

    /// `relay_protocol()`: the protocol to the relay server.
    pub fn relay_protocol(&self) -> &str {
        &self.relay_protocol
    }

    /// `address()`.
    pub fn address(&self) -> &SocketAddress {
        &self.address
    }
}

/// `webrtc::CandidatePair`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CandidatePair {
    local_candidate: Candidate,
    remote_candidate: Candidate,
}

impl CandidatePair {
    /// Makes a pair of candidates.
    pub fn new(local_candidate: Candidate, remote_candidate: Candidate) -> Self {
        Self {
            local_candidate,
            remote_candidate,
        }
    }

    /// `local_candidate()`.
    pub fn local_candidate(&self) -> &Candidate {
        &self.local_candidate
    }

    /// `remote_candidate()`.
    pub fn remote_candidate(&self) -> &Candidate {
        &self.remote_candidate
    }
}

/// `webrtc::CandidatePairChangeEvent`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CandidatePairChangeEvent {
    pub selected_candidate_pair: CandidatePair,
    /// The reason for the change, for the log.
    pub reason: String,
}

/// `webrtc::IceCandidate`: a candidate with the media section it belongs to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IceCandidate {
    sdp_mid: String,
    sdp_mline_index: i32,
    candidate: Candidate,
}

impl IceCandidate {
    /// `IceCandidate(sdp_mid, sdp_mline_index, candidate)`.
    pub fn new(sdp_mid: &str, sdp_mline_index: i32, candidate: Candidate) -> Self {
        Self {
            sdp_mid: sdp_mid.to_string(),
            sdp_mline_index,
            candidate,
        }
    }

    /// `sdp_mid()`.
    pub fn sdp_mid(&self) -> &str {
        &self.sdp_mid
    }

    /// `sdp_mline_index()`.
    pub fn sdp_mline_index(&self) -> i32 {
        self.sdp_mline_index
    }

    /// `candidate()`.
    pub fn candidate(&self) -> &Candidate {
        &self.candidate
    }
}

/// `webrtc::SessionDescriptionInterface`: a session description, which is the
/// SDP text with its type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionDescriptionInterface {
    sdp_type: SdpType,
    sdp: String,
}

impl SessionDescriptionInterface {
    /// Makes a description of `sdp_type` with the SDP text `sdp`.
    pub fn new(sdp_type: SdpType, sdp: String) -> Self {
        Self { sdp_type, sdp }
    }

    /// `GetType()`.
    pub fn get_type(&self) -> SdpType {
        self.sdp_type
    }

    /// `type()`: the name of the type, as WebRTC gives it.
    pub fn type_string(&self) -> &'static str {
        match self.sdp_type {
            SdpType::Offer => "offer",
            SdpType::PrAnswer => "pranswer",
            SdpType::Answer => "answer",
            SdpType::Rollback => "rollback",
        }
    }

    /// `ToString(&out)`: the SDP text. `None` if the description cannot be
    /// serialized.
    pub fn to_sdp_string(&self) -> Option<String> {
        Some(self.sdp.clone())
    }
}

/// `webrtc::SdpParseError`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SdpParseError {
    pub description: String,
    pub line: String,
}

/// `webrtc::RtpSenderInterface`.
pub trait RtpSender {
    /// `id()`.
    fn id(&self) -> String;
    /// `media_type()`.
    fn media_type(&self) -> MediaType;
    /// `GetParameters()`.
    fn get_parameters(&self) -> RtpParameters;
    /// `SetParameters()`.
    fn set_parameters(&self, parameters: RtpParameters) -> Result<(), RtcError>;
}

/// `webrtc::RtpTransceiverInterface`.
pub trait RtpTransceiver {
    /// `sender()`. The sender exists whatever the direction of the media.
    fn sender(&self) -> Rc<dyn RtpSender>;
}

/// `webrtc::MediaStreamInterface`. The transport only passes streams on. The
/// client reads the ID and the tracks of a stream.
pub trait MediaStreamInterface {
    /// `id()`.
    fn id(&self) -> String;
    /// `GetVideoTracks()`.
    fn get_video_tracks(&self) -> Vec<Rc<dyn VideoTrack>>;
    /// `GetAudioTracks()`.
    fn get_audio_tracks(&self) -> Vec<Rc<dyn AudioTrack>>;
}

/// `webrtc::PortAllocator`. The transport only passes the allocator on to the
/// library.
pub trait PortAllocator {}

/// `webrtc::VideoEncoderFactory`. The transport only passes the factory on.
pub trait VideoEncoderFactory {}

/// `webrtc::VideoDecoderFactory`. The transport only passes the factory on.
pub trait VideoDecoderFactory {}

/// `webrtc::RtcEventLogOutput`: receives the event log of a connection.
pub trait RtcEventLogOutput {
    /// `IsActive()`.
    fn is_active(&self) -> bool;
    /// `Write()`.
    fn write(&self, output: &str) -> bool;
}

/// `webrtc::PeerConnectionObserver`, which the library calls.
pub trait PeerConnectionObserver {
    /// `OnSignalingChange()`.
    fn on_signaling_change(&self, new_state: SignalingState);
    /// `OnAddStream()`.
    fn on_add_stream(&self, stream: Rc<dyn MediaStreamInterface>);
    /// `OnRemoveStream()`.
    fn on_remove_stream(&self, stream: Rc<dyn MediaStreamInterface>);
    /// `OnDataChannel()`.
    fn on_data_channel(&self, data_channel: Rc<dyn DataChannelInterface>);
    /// `OnRenegotiationNeeded()`.
    fn on_renegotiation_needed(&self);
    /// `OnIceConnectionChange()`.
    fn on_ice_connection_change(&self, new_state: IceConnectionState);
    /// `OnIceGatheringChange()`.
    fn on_ice_gathering_change(&self, new_state: IceGatheringState);
    /// `OnIceCandidate()`.
    fn on_ice_candidate(&self, candidate: &IceCandidate);
    /// `OnIceSelectedCandidatePairChanged()`.
    fn on_ice_selected_candidate_pair_changed(&self, event: &CandidatePairChangeEvent);
}

/// `webrtc::CreateSessionDescriptionObserver`, which the library calls.
pub trait CreateSessionDescriptionObserver {
    /// `OnSuccess()`. The library gives up the description.
    fn on_success(&self, description: Box<SessionDescriptionInterface>);
    /// `OnFailure()`.
    fn on_failure(&self, error: RtcError);
}

/// `webrtc::SetSessionDescriptionObserver`, which the library calls.
pub trait SetSessionDescriptionObserver {
    /// `OnSuccess()`.
    fn on_success(&self);
    /// `OnFailure()`.
    fn on_failure(&self, error: RtcError);
}

/// `webrtc::PeerConnectionInterface`: the calls that the transport makes.
pub trait PeerConnection {
    /// `Close()`.
    fn close(&self);
    /// `signaling_state()`.
    fn signaling_state(&self) -> SignalingState;
    /// `CreateDataChannelOrError()`. The channel is in the connecting state.
    fn create_data_channel_or_error(
        &self,
        label: &str,
        config: &DataChannelInit,
    ) -> Result<Rc<dyn DataChannelInterface>, RtcError>;
    /// `CreateOffer()`. The observer is called later.
    fn create_offer(
        &self,
        observer: Rc<dyn CreateSessionDescriptionObserver>,
        options: &RtcOfferAnswerOptions,
    );
    /// `CreateAnswer()`. The observer is called later.
    fn create_answer(
        &self,
        observer: Rc<dyn CreateSessionDescriptionObserver>,
        options: &RtcOfferAnswerOptions,
    );
    /// `SetLocalDescription()`. The observer is called later.
    fn set_local_description(
        &self,
        observer: Rc<dyn SetSessionDescriptionObserver>,
        description: Box<SessionDescriptionInterface>,
    );
    /// `SetRemoteDescription()`. The observer is called later.
    fn set_remote_description(
        &self,
        observer: Rc<dyn SetSessionDescriptionObserver>,
        description: Box<SessionDescriptionInterface>,
    );
    /// `AddIceCandidate()`. Returns false if the candidate is refused.
    fn add_ice_candidate(&self, candidate: &IceCandidate) -> bool;
    /// `GetSenders()`.
    fn get_senders(&self) -> Vec<Rc<dyn RtpSender>>;
    /// `SetBitrate()`.
    fn set_bitrate(&self, bitrate: &BitrateSettings);
    /// `StartRtcEventLog()`. The output receives the log until it is stopped.
    fn start_rtc_event_log(&self, output: Box<dyn RtcEventLogOutput>) -> bool;
    /// `StopRtcEventLog()`.
    fn stop_rtc_event_log(&self);
    /// `AddTransceiver()`. The transport calls it only in tests.
    fn add_transceiver(&self, media_type: MediaType) -> Result<Rc<dyn RtpTransceiver>, RtcError>;
}

/// `webrtc::PeerConnectionFactoryInterface`.
pub trait PeerConnectionFactory {
    /// `CreatePeerConnectionOrError()`. `allocator` is the port allocator that
    /// the dependencies of the connection carry.
    fn create_peer_connection_or_error(
        &self,
        configuration: RtcConfiguration,
        observer: Rc<dyn PeerConnectionObserver>,
        allocator: Option<Box<dyn PortAllocator>>,
    ) -> Result<Rc<dyn PeerConnection>, RtcError>;
}

/// `webrtc::PeerConnectionFactoryDependencies`, the parts the transport sets.
/// The network and signaling threads, the environment and the event log
/// factory belong to the library: the library runs on the thread that makes
/// the factory.
pub struct PeerConnectionFactoryDependencies {
    /// The audio device module, `adm`.
    pub adm: Rc<dyn AudioDeviceModule>,
    /// `video_encoder_factory`. `None` when the connection does not send video.
    pub video_encoder_factory: Option<Box<dyn VideoEncoderFactory>>,
    /// `video_decoder_factory`.
    pub video_decoder_factory: Box<dyn VideoDecoderFactory>,
}

/// The WebRTC library: the entry points that the transport uses.
pub trait WebrtcLibrary {
    /// `webrtc::ThreadWrapper::EnsureForCurrentMessageLoop()`, and
    /// `set_send_allowed(true)` on the wrapper of the current thread.
    fn prepare_current_thread(&self);
    /// `CreateModularPeerConnectionFactory()` with the dependencies.
    fn create_peer_connection_factory(
        &self,
        dependencies: PeerConnectionFactoryDependencies,
    ) -> Rc<dyn PeerConnectionFactory>;
    /// `webrtc::CreateBuiltinVideoDecoderFactory()`.
    fn create_builtin_video_decoder_factory(&self) -> Box<dyn VideoDecoderFactory>;
    /// `webrtc::CreateSessionDescription()`.
    fn create_session_description(
        &self,
        sdp_type: SdpType,
        sdp: &str,
    ) -> Result<Box<SessionDescriptionInterface>, SdpParseError>;
}

/// The `webrtc::SocketAddress` and `webrtc::IPAddress` operations of
/// `components/webrtc/net_address_utils`, over the types of this module.
#[derive(Clone, Copy, Debug, Default)]
pub struct SocketAddressTypes;

impl WebrtcAddressTypes for SocketAddressTypes {
    type IpAddress = IPAddress;
    type SocketAddress = SocketAddress;

    fn ip_address_from_v4(&self, address: u32) -> IPAddress {
        let [b0, b1, b2, b3] = address.to_be_bytes();
        IPAddress::from_ipv4(b0, b1, b2, b3)
    }

    fn ip_address_from_v6(&self, address: [u8; 16]) -> IPAddress {
        IPAddress::from_ipv6(address)
    }

    fn ip_address_unspecified(&self) -> IPAddress {
        IPAddress::default()
    }

    fn socket_address_new(&self, ip: &IPAddress, port: u16) -> SocketAddress {
        SocketAddress::new(*ip, port)
    }

    fn socket_address_from_sockaddr_storage(&self, storage: &[u8; 128]) -> Option<SocketAddress> {
        let endpoint = IPEndPoint::from_sock_addr(storage)?;
        Some(SocketAddress::new(*endpoint.address(), endpoint.port()))
    }

    fn socket_address_to_sockaddr_storage(
        &self,
        address: &SocketAddress,
        storage: &mut [u8; 128],
    ) -> usize {
        if !address.ip().is_valid() {
            return 0;
        }
        let endpoint = IPEndPoint::new(*address.ip(), address.port(), None);
        endpoint.to_sock_addr(storage).unwrap_or(0)
    }
}
