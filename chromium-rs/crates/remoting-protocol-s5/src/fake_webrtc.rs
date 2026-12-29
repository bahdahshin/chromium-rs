// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A fake WebRTC library for the tests of the WebRTC transport.
//!
//! The fake pairs the peer connections in creation order: the first one made
//! is the host and the second is the client. Each description is kept as text
//! and checked only for the m-lines that the transport looks at. The callbacks
//! of the library are posted to the task queue, as the real library runs them
//! on its own threads.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use net_base_s1::ip_address::IPAddress;
use remoting_host_s11::protocol::webrtc_data_stream_adapter::{
    DataBuffer, DataChannelInterface, DataChannelObserver, DataState,
};
use remoting_host_s12::transport_context::TransportContext;
use remoting_protocol_s1::port_allocator_factory::{
    CreatePortAllocatorResult, PortAllocatorFactory,
};
use remoting_protocol_s1::session_options_provider::SessionOptionsProvider;

use crate::webrtc_api::*;

/// The fake allocator. The transport passes it to the library only.
pub struct FakePortAllocator;

impl PortAllocator for FakePortAllocator {}

/// Creates a [`FakePortAllocator`] with network settings that do nothing.
#[derive(Default)]
pub struct FakePortAllocatorFactory;

impl PortAllocatorFactory<TransportContext<(), FakePortAllocator>> for FakePortAllocatorFactory {
    type Allocator = FakePortAllocator;

    fn create_port_allocator(
        &mut self,
        _transport_context: Rc<TransportContext<(), FakePortAllocator>>,
        _session_options_provider: Weak<dyn SessionOptionsProvider>,
    ) -> CreatePortAllocatorResult<FakePortAllocator> {
        CreatePortAllocatorResult {
            allocator: Some(Box::new(FakePortAllocator)),
            apply_network_settings: Some(Box::new(|_settings| {})),
        }
    }
}

/// The video encoder factory of the host. It is only passed on.
pub struct FakeVideoEncoderFactory;

impl VideoEncoderFactory for FakeVideoEncoderFactory {}

/// The decoder factory. It is only passed on.
pub struct FakeVideoDecoderFactory;

impl VideoDecoderFactory for FakeVideoDecoderFactory {}

struct FakeShared {
    queue: TaskQueue,
    /// The first peer connection made, until its peer is made.
    pending: RefCell<Option<Rc<FakePeerConnection>>>,
}

/// The fake WebRTC library.
pub struct FakeLibrary {
    shared: Rc<FakeShared>,
}

impl FakeLibrary {
    /// Makes a library whose callbacks run on `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            shared: Rc::new(FakeShared {
                queue,
                pending: RefCell::new(None),
            }),
        }
    }
}

impl WebrtcLibrary for FakeLibrary {
    fn prepare_current_thread(&self) {}

    fn create_peer_connection_factory(
        &self,
        _dependencies: PeerConnectionFactoryDependencies,
    ) -> Rc<dyn PeerConnectionFactory> {
        Rc::new(FakeFactory {
            shared: self.shared.clone(),
        })
    }

    fn create_builtin_video_decoder_factory(&self) -> Box<dyn VideoDecoderFactory> {
        Box::new(FakeVideoDecoderFactory)
    }

    fn create_session_description(
        &self,
        sdp_type: SdpType,
        sdp: &str,
    ) -> Result<Box<SessionDescriptionInterface>, SdpParseError> {
        if sdp.is_empty() {
            return Err(SdpParseError {
                description: "empty session description".to_string(),
                line: String::new(),
            });
        }
        Ok(Box::new(SessionDescriptionInterface::new(
            sdp_type,
            sdp.to_string(),
        )))
    }
}

struct FakeFactory {
    shared: Rc<FakeShared>,
}

impl PeerConnectionFactory for FakeFactory {
    fn create_peer_connection_or_error(
        &self,
        _configuration: RtcConfiguration,
        observer: Rc<dyn PeerConnectionObserver>,
        _allocator: Option<Box<dyn PortAllocator>>,
    ) -> Result<Rc<dyn PeerConnection>, RtcError> {
        let connection = Rc::new(FakePeerConnection::new(self.shared.clone(), observer));
        let first = self.shared.pending.borrow_mut().take();
        match first {
            Some(peer) => {
                *peer.peer.borrow_mut() = Some(Rc::downgrade(&connection));
                *connection.peer.borrow_mut() = Some(Rc::downgrade(&peer));
            }
            None => {
                *self.shared.pending.borrow_mut() = Some(connection.clone());
            }
        }
        Ok(connection)
    }
}

/// The m-lines of a session description, with the mids of the sections.
fn make_sdp(video: bool, audio: bool) -> String {
    let mut sdp = String::from("v=0\r\n");
    if video {
        sdp.push_str("m=video 9 UDP/TLS/RTP/SAVPF 96\r\na=mid:video\r\n");
    }
    if audio {
        sdp.push_str(
            "m=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=rtpmap:111 opus/48000/2\r\na=mid:audio\r\n",
        );
    }
    sdp
}

struct FakeRtpSender {
    media_type: MediaType,
    parameters: RefCell<RtpParameters>,
}

impl RtpSender for FakeRtpSender {
    fn id(&self) -> String {
        match self.media_type {
            MediaType::Video => "video".to_string(),
            MediaType::Audio => "audio".to_string(),
            MediaType::Data | MediaType::Unsupported => String::new(),
        }
    }

    fn media_type(&self) -> MediaType {
        self.media_type
    }

    fn get_parameters(&self) -> RtpParameters {
        self.parameters.borrow().clone()
    }

    fn set_parameters(&self, parameters: RtpParameters) -> Result<(), RtcError> {
        *self.parameters.borrow_mut() = parameters;
        Ok(())
    }
}

struct FakeRtpTransceiver {
    sender: Rc<FakeRtpSender>,
}

impl RtpTransceiver for FakeRtpTransceiver {
    fn sender(&self) -> Rc<dyn RtpSender> {
        self.sender.clone()
    }
}

/// A fake peer connection. Its peer is the other side of the connection.
pub struct FakePeerConnection {
    shared: Rc<FakeShared>,
    observer: Rc<dyn PeerConnectionObserver>,
    peer: RefCell<Option<Weak<FakePeerConnection>>>,
    signaling: Cell<SignalingState>,
    local: RefCell<Option<(SdpType, String)>>,
    remote: RefCell<Option<(SdpType, String)>>,
    candidate_sent: Cell<bool>,
    ice_connected: Cell<bool>,
    channels: RefCell<Vec<Rc<FakeDataChannel>>>,
    senders: RefCell<Vec<Rc<FakeRtpSender>>>,
}

impl FakePeerConnection {
    fn new(shared: Rc<FakeShared>, observer: Rc<dyn PeerConnectionObserver>) -> Self {
        Self {
            shared,
            observer,
            peer: RefCell::new(None),
            signaling: Cell::new(SignalingState::Stable),
            local: RefCell::new(None),
            remote: RefCell::new(None),
            candidate_sent: Cell::new(false),
            ice_connected: Cell::new(false),
            channels: RefCell::new(Vec::new()),
            senders: RefCell::new(Vec::new()),
        }
    }

    fn peer(&self) -> Option<Rc<FakePeerConnection>> {
        self.peer.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// Calls `callback` with the observer, after the current call returns.
    fn post_to_observer(
        &self,
        observer: Rc<dyn PeerConnectionObserver>,
        callback: impl FnOnce(&dyn PeerConnectionObserver) + 'static,
    ) {
        self.shared.queue.post(move || callback(observer.as_ref()));
    }

    fn has_video(&self) -> bool {
        self.senders
            .borrow()
            .iter()
            .any(|sender| sender.media_type == MediaType::Video)
    }

    fn after_description_change(&self) {
        if self.local.borrow().is_some() && !self.candidate_sent.replace(true) {
            let candidate = IceCandidate::new(
                "video",
                0,
                Candidate::new(
                    "local",
                    "udp",
                    "",
                    SocketAddress::new(IPAddress::from_ipv4(127, 0, 0, 1), 1234),
                ),
            );
            self.post_to_observer(self.observer.clone(), move |observer| {
                observer.on_ice_candidate(&candidate)
            });
        }
        self.try_connect();
    }

    /// Connects both sides once both have exchanged their descriptions.
    fn try_connect(&self) {
        let Some(peer) = self.peer() else {
            return;
        };
        if self.ice_connected.get() {
            return;
        }
        let ready = |connection: &FakePeerConnection| {
            connection.signaling.get() == SignalingState::Stable
                && connection.local.borrow().is_some()
                && connection.remote.borrow().is_some()
        };
        if !ready(self) || !ready(&peer) {
            return;
        }
        self.ice_connected.set(true);
        peer.ice_connected.set(true);
        for connection in [self, peer.as_ref()] {
            self.post_to_observer(connection.observer.clone(), |observer| {
                observer.on_ice_connection_change(IceConnectionState::Connected)
            });
        }
        self.announce_channels();
        peer.announce_channels();
    }

    /// Makes the channels of this side visible to the peer, once connected.
    fn announce_channels(&self) {
        let Some(peer) = self.peer() else {
            return;
        };
        let pending: Vec<Rc<FakeDataChannel>> = self
            .channels
            .borrow()
            .iter()
            .filter(|channel| !channel.announced.get())
            .cloned()
            .collect();
        for channel in pending {
            channel.announced.set(true);
            let remote = Rc::new(FakeDataChannel::new(
                channel.label.clone(),
                self.shared.queue.clone(),
            ));
            *channel.peer.borrow_mut() = Some(Rc::downgrade(&remote));
            *remote.peer.borrow_mut() = Some(Rc::downgrade(&channel));
            remote.announced.set(true);
            peer.channels.borrow_mut().push(remote.clone());

            let remote_interface: Rc<dyn DataChannelInterface> = remote.clone();
            self.post_to_observer(peer.observer.clone(), move |observer| {
                observer.on_data_channel(remote_interface)
            });
            channel.open();
            remote.open();
        }
    }
}

impl PeerConnection for FakePeerConnection {
    fn close(&self) {}

    fn signaling_state(&self) -> SignalingState {
        self.signaling.get()
    }

    fn create_data_channel_or_error(
        &self,
        label: &str,
        _config: &DataChannelInit,
    ) -> Result<Rc<dyn DataChannelInterface>, RtcError> {
        let channel = Rc::new(FakeDataChannel::new(
            label.to_string(),
            self.shared.queue.clone(),
        ));
        self.channels.borrow_mut().push(channel.clone());
        if self.ice_connected.get() {
            self.announce_channels();
            let observer = self.observer.clone();
            self.post_to_observer(observer, |observer| observer.on_renegotiation_needed());
        }
        Ok(channel)
    }

    fn create_offer(
        &self,
        observer: Rc<dyn CreateSessionDescriptionObserver>,
        options: &RtcOfferAnswerOptions,
    ) {
        let video = self.has_video() || options.offer_to_receive_video == Some(true);
        let audio = options.offer_to_receive_audio == Some(true);
        let description = SessionDescriptionInterface::new(SdpType::Offer, make_sdp(video, audio));
        self.shared
            .queue
            .post(move || observer.on_success(Box::new(description)));
    }

    fn create_answer(
        &self,
        observer: Rc<dyn CreateSessionDescriptionObserver>,
        _options: &RtcOfferAnswerOptions,
    ) {
        let offer_sdp = self
            .remote
            .borrow()
            .as_ref()
            .map(|(_, sdp)| sdp.clone())
            .unwrap_or_default();
        let description = SessionDescriptionInterface::new(SdpType::Answer, offer_sdp);
        self.shared
            .queue
            .post(move || observer.on_success(Box::new(description)));
    }

    fn set_local_description(
        &self,
        observer: Rc<dyn SetSessionDescriptionObserver>,
        description: Box<SessionDescriptionInterface>,
    ) {
        let sdp_type = description.get_type();
        let next = match (sdp_type, self.signaling.get()) {
            (SdpType::Offer, SignalingState::Stable) => Some(SignalingState::HaveLocalOffer),
            (SdpType::Answer, SignalingState::HaveRemoteOffer) => Some(SignalingState::Stable),
            _ => None,
        };
        let Some(next) = next else {
            self.shared.queue.post(move || {
                observer.on_failure(RtcError::new("SetLocalDescription() in the wrong state"))
            });
            return;
        };
        self.signaling.set(next);
        let sdp = description.to_sdp_string().unwrap_or_default();
        *self.local.borrow_mut() = Some((sdp_type, sdp));
        self.shared.queue.post(move || observer.on_success());
        self.after_description_change();
    }

    fn set_remote_description(
        &self,
        observer: Rc<dyn SetSessionDescriptionObserver>,
        description: Box<SessionDescriptionInterface>,
    ) {
        let sdp_type = description.get_type();
        let next = match (sdp_type, self.signaling.get()) {
            (SdpType::Offer, SignalingState::Stable) => Some(SignalingState::HaveRemoteOffer),
            (SdpType::Answer, SignalingState::HaveLocalOffer) => Some(SignalingState::Stable),
            _ => None,
        };
        let Some(next) = next else {
            self.shared.queue.post(move || {
                observer.on_failure(RtcError::new("SetRemoteDescription() in the wrong state"))
            });
            return;
        };
        self.signaling.set(next);
        let sdp = description.to_sdp_string().unwrap_or_default();
        *self.remote.borrow_mut() = Some((sdp_type, sdp));
        self.shared.queue.post(move || observer.on_success());
        self.after_description_change();
    }

    fn add_ice_candidate(&self, candidate: &IceCandidate) -> bool {
        // Only the mids of the sections that the descriptions have are known.
        let known = matches!(candidate.sdp_mid(), "video" | "audio");
        known && self.remote.borrow().is_some() && candidate.sdp_mline_index() >= 0
    }

    fn get_senders(&self) -> Vec<Rc<dyn RtpSender>> {
        self.senders
            .borrow()
            .iter()
            .map(|sender| sender.clone() as Rc<dyn RtpSender>)
            .collect()
    }

    fn set_bitrate(&self, _bitrate: &BitrateSettings) {}

    fn start_rtc_event_log(&self, _output: Box<dyn RtcEventLogOutput>) -> bool {
        true
    }

    fn stop_rtc_event_log(&self) {}

    fn add_transceiver(&self, media_type: MediaType) -> Result<Rc<dyn RtpTransceiver>, RtcError> {
        let sender = Rc::new(FakeRtpSender {
            media_type,
            parameters: RefCell::new(RtpParameters {
                encodings: vec![RtpEncodingParameters::default()],
            }),
        });
        self.senders.borrow_mut().push(sender.clone());
        Ok(Rc::new(FakeRtpTransceiver { sender }))
    }
}

/// A fake data channel. The peer channel is announced once the connection is
/// up, and then both channels are open.
pub struct FakeDataChannel {
    label: String,
    queue: TaskQueue,
    state: Cell<DataState>,
    observer: RefCell<Option<Weak<dyn DataChannelObserver>>>,
    peer: RefCell<Option<Weak<FakeDataChannel>>>,
    announced: Cell<bool>,
}

impl FakeDataChannel {
    fn new(label: String, queue: TaskQueue) -> Self {
        Self {
            label,
            queue,
            state: Cell::new(DataState::Connecting),
            observer: RefCell::new(None),
            peer: RefCell::new(None),
            announced: Cell::new(false),
        }
    }

    /// Moves to the open state and tells the observer.
    fn open(&self) {
        self.state.set(DataState::Open);
        self.notify_state();
    }

    /// Posts a state change to the observer.
    fn notify_state(&self) {
        let observer = self.observer.borrow().clone();
        self.queue.post(move || {
            if let Some(observer) = observer.as_ref().and_then(Weak::upgrade) {
                observer.on_state_change();
            }
        });
    }
}

impl DataChannelInterface for FakeDataChannel {
    fn label(&self) -> String {
        self.label.clone()
    }

    fn state(&self) -> DataState {
        self.state.get()
    }

    fn register_observer(&self, observer: Weak<dyn DataChannelObserver>) {
        *self.observer.borrow_mut() = Some(observer);
    }

    fn unregister_observer(&self) {
        *self.observer.borrow_mut() = None;
    }

    fn close(&self) {
        if matches!(self.state.get(), DataState::Closed | DataState::Closing) {
            return;
        }
        self.state.set(DataState::Closed);
        self.notify_state();
        let peer = self.peer.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(peer) = peer {
            if peer.state.get() != DataState::Closed {
                peer.state.set(DataState::Closed);
                peer.notify_state();
            }
        }
    }

    fn buffered_amount(&self) -> u64 {
        0
    }

    fn send(&self, buffer: DataBuffer) -> bool {
        if self.state.get() != DataState::Open {
            return false;
        }
        let peer = self.peer.borrow().as_ref().and_then(Weak::upgrade);
        let Some(peer) = peer else {
            return false;
        };
        let observer = peer.observer.borrow().clone();
        self.queue.post(move || {
            if let Some(observer) = observer.as_ref().and_then(Weak::upgrade) {
                observer.on_message(&buffer);
            }
        });
        true
    }
}
