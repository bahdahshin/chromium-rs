// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/webrtc.{h,cc}`.
//!
//! [`WebRtcMedium`] creates WebRTC peer connections for Nearby Connections. It
//! starts the WebRTC network and signaling threads, creates the network manager
//! and the IPC socket factory, fetches the ICE servers, builds the
//! configuration, and creates the peer connection. It also wraps the observers
//! of the peer connections, and it gives the signaling messenger over mojo.
//!
//! Differences from the C++:
//! - WebRTC (`webrtc::PeerConnectionInterface`, `webrtc::PeerConnectionObserver`,
//!   `webrtc::DataChannelInterface`, the peer connection factory, the port
//!   allocator and the thread wrapper) is not in this tree. Those are the traits
//!   and mirror enums of this module, and the caller implements them through
//!   [`WebRtcLibrary`], [`PeerConnectionFactory`] and [`ThreadWrapper`].
//! - `base::Thread` is the trait [`ChromeThread`]. Its
//!   [`ChromeThread::run_and_wait`] runs a task on the thread and returns when
//!   it has run. The C++ posts the task and waits on a `CountDownLatch`, so the
//!   network and signaling threads are initialized before the factory is made.
//!   The host of a real thread implements `run_and_wait` by posting the task and
//!   waiting for it.
//! - The mojo pipes are traits: [`PendingRemoteListener`] and
//!   [`PendingIncomingListener`] are the two ends of the listener pipe, and
//!   [`ListenerPipeFactory`] makes a pair, as `InitWithNewPipeAndPassReceiver`
//!   does. [`IceConfigFetcher`], [`SignalingMessengerRemote`] and
//!   [`MdnsResponderFactory`] are the other mojo interfaces.
//! - `IpcNetworkManager::Initialize()` is the empty default of WebRTC, so it is
//!   not called, as the C++ comment says.
//! - `base::Lock peer_connection_factory_lock_` is not needed: the medium runs on
//!   one task runner, so the factory is not initialized from two threads.
//! - `base::WeakPtr` is `std::rc::Weak`. A fetch that completes after the
//!   medium is dropped does nothing, as in the C++.
//! - The receiver is bound on the task runner, through a weak token: when the
//!   messenger is dropped before the bind task runs, the pending receiver is
//!   dropped, which disconnects the pipe, as the C++ weak pointer does.
//! - `net::DefineNetworkTrafficAnnotation` is a traffic annotation, which is
//!   not needed by this port, so it is not ported. The socket factory of the
//!   host is created with it.
//! - `CreatePeerConnection(options, ...)` is `NOTIMPLEMENTED()` in the C++. It
//!   does nothing here too.
//! - `base::i18n::GetDefaultIcuLocale().region_subtag()` is the closure
//!   `default_country_code` that the caller gives.
//! - `WebRtcMedium::InitWebRTCThread` is [`WebRtcMedium::init_webrtc_thread`],
//!   and the two `Init...Thread` functions are its methods of the same names.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::sharing::webrtc::ipc_network_manager::{
    IpcNetworkManager, NetworkManagerBase, NetworkNotificationRegistrar, RtcAddressHelpers,
    SingleThreadTaskRunner,
};
use crate::sharing::webrtc::mdns_responder_adapter::{MdnsRemote, MdnsResponderAdapter};

/// `kIceConnectionReceivingTimeout`: `base::Minutes(10)`, in milliseconds.
pub const ICE_CONNECTION_RECEIVING_TIMEOUT_MS: i64 = 10 * 60 * 1000;

/// `kIceCheckIntervalStrongConnectivity`: `base::Seconds(25)`, in milliseconds.
pub const ICE_CHECK_INTERVAL_STRONG_CONNECTIVITY_MS: i64 = 25 * 1000;

/// `kStableWritableConnectionPingInterval`: `base::Seconds(30)`, in milliseconds.
pub const STABLE_WRITABLE_CONNECTION_PING_INTERVAL_MS: i64 = 30 * 1000;

/// `webrtc::PeerConnectionInterface::SignalingState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalingState {
    Stable,
    HaveLocalOffer,
    HaveLocalPranswer,
    HaveRemoteOffer,
    HaveRemotePranswer,
    Closed,
}

/// `webrtc::PeerConnectionInterface::IceGatheringState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IceGatheringState {
    New,
    Gathering,
    Complete,
}

/// `webrtc::PeerConnectionInterface::PeerConnectionState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerConnectionState {
    New,
    Connecting,
    Connected,
    Disconnected,
    Failed,
    Closed,
}

/// `webrtc::IceCandidate`: an opaque handle. The WebRTC object is not in this tree.
#[derive(Debug, Default)]
pub struct IceCandidate;

/// `webrtc::CandidatePairChangeEvent`: an opaque handle.
#[derive(Debug, Default)]
pub struct CandidatePairChangeEvent;

/// `webrtc::DataChannelInterface`: only `Close()` is used here.
pub trait DataChannel {
    /// `Close()`.
    fn close(&self);
}

/// `webrtc::PeerConnectionObserver`.
pub trait PeerConnectionObserver {
    /// `OnSignalingChange(new_state)`.
    fn on_signaling_change(&self, new_state: SignalingState);

    /// `OnDataChannel(channel)`. The channel is owned by the observer.
    fn on_data_channel(&self, channel: Option<Box<dyn DataChannel>>);

    /// `OnIceCandidate(candidate)`.
    fn on_ice_candidate(&self, candidate: &IceCandidate);

    /// `OnIceGatheringChange(new_state)`.
    fn on_ice_gathering_change(&self, new_state: IceGatheringState);

    /// `OnConnectionChange(new_state)`.
    fn on_connection_change(&self, new_state: PeerConnectionState);

    /// `OnRenegotiationNeeded()`.
    fn on_renegotiation_needed(&self);

    /// `OnIceSelectedCandidatePairChanged(event)`.
    fn on_ice_selected_candidate_pair_changed(&self, event: &CandidatePairChangeEvent);
}

/// `webrtc::PeerConnectionInterface::SdpSemantics`. Only Unified Plan is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdpSemantics {
    UnifiedPlan,
}

/// `webrtc::PeerConnectionInterface::IceServer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IceServer {
    pub urls: Vec<String>,
    /// Empty if the server has no username.
    pub username: String,
    /// Empty if the server has no credential.
    pub password: String,
}

/// `webrtc::PeerConnectionInterface::RTCConfiguration`, for the fields that are set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RtcConfiguration {
    pub sdp_semantics: SdpSemantics,
    pub servers: Vec<IceServer>,
    pub ice_connection_receiving_timeout: i64,
    pub ice_check_interval_strong_connectivity: i64,
    pub stable_writable_connection_ping_interval_ms: i64,
}

/// `webrtc::Thread`: the thread that WebRTC runs its tasks on.
pub trait RtcThread {
    /// `set_send_allowed(allowed)`.
    fn set_send_allowed(&self, allowed: bool);
}

/// `webrtc::ThreadWrapper`: wraps the current message loop as a `webrtc::Thread`.
pub trait ThreadWrapper {
    /// `EnsureForCurrentMessageLoop()`.
    fn ensure_for_current_message_loop(&self);

    /// `current()`.
    fn current(&self) -> Rc<dyn RtcThread>;
}

/// `base::Thread`: a thread with a task runner, which the medium starts and stops.
pub trait ChromeThread {
    /// `IsRunning()`.
    fn is_running(&self) -> bool;

    /// `Start()`.
    fn start(&self);

    /// `Stop()`. Does nothing if the thread is not running.
    fn stop(&self);

    /// `task_runner()->PostTask(task)`, then the wait until the task has run.
    /// The task runs on the thread.
    fn run_and_wait(&self, task: &mut dyn FnMut());
}

/// `rtc::SocketAddress`: the host and the port that a lookup is for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SocketAddress {
    pub host: String,
    pub port: i32,
}

/// `webrtc::AsyncDnsResolverInterface`: the resolver of one lookup.
pub trait AsyncDnsResolver {
    /// `Start(addr, callback)`, or `Start(addr, family, callback)` with a family.
    fn start(&self, address: &SocketAddress, family: Option<i32>, callback: Box<dyn FnOnce()>);
}

/// `sharing::IpcPacketSocketFactory`, for the DNS resolvers.
pub trait IpcPacketSocketFactory {
    /// `CreateAsyncDnsResolver()`.
    fn create_async_dns_resolver(&self) -> Box<dyn AsyncDnsResolver>;
}

/// `ProxyAsyncDnsResolverFactory`: the DNS resolvers come from the socket factory.
pub struct ProxyAsyncDnsResolverFactory<'a> {
    socket_factory: &'a dyn IpcPacketSocketFactory,
}

impl<'a> ProxyAsyncDnsResolverFactory<'a> {
    /// `ProxyAsyncDnsResolverFactory(socket_factory)`.
    pub fn new(socket_factory: &'a dyn IpcPacketSocketFactory) -> Self {
        Self { socket_factory }
    }

    /// `Create()`.
    pub fn create(&self) -> Box<dyn AsyncDnsResolver> {
        self.socket_factory.create_async_dns_resolver()
    }

    /// `CreateAndResolve(addr, callback)`: creates a resolver and starts it.
    pub fn create_and_resolve(
        &self,
        address: &SocketAddress,
        callback: Box<dyn FnOnce()>,
    ) -> Box<dyn AsyncDnsResolver> {
        let temp = self.create();
        temp.start(address, None, callback);
        temp
    }

    /// `CreateAndResolve(addr, family, callback)`.
    pub fn create_and_resolve_with_family(
        &self,
        address: &SocketAddress,
        family: i32,
        callback: Box<dyn FnOnce()>,
    ) -> Box<dyn AsyncDnsResolver> {
        let temp = self.create();
        temp.start(address, Some(family), callback);
        temp
    }
}

/// `sharing::mojom::LocationStandardFormat`, for the format that is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocationStandardFormat {
    E164Calling,
    Iso31661Alpha2,
}

/// `location::nearby::connections::LocationHint::format()`, as the caller gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocationFormat {
    E164Calling,
    Iso31661Alpha2,
    Unknown,
}

/// `location::nearby::connections::LocationHint`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocationHint {
    pub location: String,
    pub format: LocationFormat,
}

/// `sharing::mojom::LocationHint`, as sent over mojo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MojomLocationHint {
    pub location: String,
    pub format: LocationStandardFormat,
}

/// `IncomingMessagesListener` of the mojo interface, as the mojo layer calls it.
pub trait IncomingMessagesListener {
    /// `OnMessage(message)`.
    fn on_message(&self, message: &str);

    /// `OnComplete(success)`.
    fn on_complete(&self, success: bool);
}

/// `api::WebRtcSignalingMessenger::OnSignalingMessageCallback`: called for each message.
pub type OnSignalingMessageCallback = Box<dyn Fn(Vec<u8>)>;

/// `api::WebRtcSignalingMessenger::OnSignalingCompleteCallback`.
pub type OnSignalingCompleteCallback = Box<dyn Fn(bool)>;

/// `IncomingMessageListener`: forwards the messages of the mojo pipe.
pub struct IncomingMessageListener {
    signaling_message_callback: OnSignalingMessageCallback,
    signaling_complete_callback: OnSignalingCompleteCallback,
}

impl IncomingMessageListener {
    /// `IncomingMessageListener(message_callback, complete_callback)`.
    pub fn new(
        signaling_message_callback: OnSignalingMessageCallback,
        signaling_complete_callback: OnSignalingCompleteCallback,
    ) -> Self {
        Self {
            signaling_message_callback,
            signaling_complete_callback,
        }
    }
}

impl IncomingMessagesListener for IncomingMessageListener {
    /// `OnMessage(message)`: the message is a `ByteArray`.
    fn on_message(&self, message: &str) {
        (self.signaling_message_callback)(message.as_bytes().to_vec());
    }

    /// `OnComplete(success)`.
    fn on_complete(&self, success: bool) {
        (self.signaling_complete_callback)(success);
    }
}

/// `mojo::PendingRemote<IncomingMessagesListener>`: the remote end, which the
/// messenger gives to the mojo call. The other side of the pipe calls its
/// methods, after it has been bound.
pub trait PendingRemoteListener {
    /// `OnMessage(message)` through the remote.
    fn on_message(&self, message: &str);

    /// `OnComplete(success)` through the remote.
    fn on_complete(&self, success: bool);
}

/// `mojo::PendingReceiver<IncomingMessagesListener>`: the receiving end, which
/// the messenger keeps until it binds it on the task runner.
pub trait PendingIncomingListener {
    /// `mojo::MakeSelfOwnedReceiver(listener, pending_receiver, task_runner)`:
    /// the listener lives as long as the pipe.
    fn bind_self_owned(self: Box<Self>, listener: Rc<dyn IncomingMessagesListener>);
}

/// `pending_remote.InitWithNewPipeAndPassReceiver()`: makes the two ends of a
/// pipe for the incoming messages.
pub trait ListenerPipeFactory {
    /// Returns the remote end and the pending receiver.
    fn init_with_new_pipe_and_pass_receiver(
        &self,
    ) -> (
        Box<dyn PendingRemoteListener>,
        Box<dyn PendingIncomingListener>,
    );
}

/// `BindIncomingReceiver(pending_receiver, message_callback, complete_callback)`:
/// binds a listener that forwards the messages to the two callbacks.
fn bind_incoming_receiver(
    pending_receiver: Box<dyn PendingIncomingListener>,
    message_callback: OnSignalingMessageCallback,
    complete_callback: OnSignalingCompleteCallback,
) {
    pending_receiver.bind_self_owned(Rc::new(IncomingMessageListener::new(
        message_callback,
        complete_callback,
    )));
}

/// `ReceiveMessagesSession`: the session that stops the receiving.
pub trait ReceiveMessagesSession {
    /// `StopReceivingMessages()`.
    fn stop_receiving_messages(&self);
}

/// `sharing::mojom::WebRtcSignalingMessenger`, as the messenger calls it.
pub trait SignalingMessengerRemote {
    /// `SendMessage(self_id, peer_id, location_hint, message, &success)`.
    /// `None` if the call did not reach the other side.
    fn send_message(
        &self,
        self_id: &str,
        peer_id: &str,
        location_hint: MojomLocationHint,
        message: &[u8],
    ) -> Option<bool>;

    /// `StartReceivingMessages(self_id, location_hint, remote, &success,
    /// &session)`. `None` if the call did not reach the other side. Otherwise
    /// the result, and the session.
    fn start_receiving_messages(
        &self,
        self_id: &str,
        location_hint: MojomLocationHint,
        pending_remote: Box<dyn PendingRemoteListener>,
    ) -> Option<(bool, Option<Box<dyn ReceiveMessagesSession>>)>;
}

/// `api::WebRtcSignalingMessenger`.
pub trait WebRtcSignalingMessenger {
    /// `SendMessage(peer_id, message)`.
    fn send_message(&self, peer_id: &str, message: &[u8]) -> bool;

    /// `StartReceivingMessages(message_callback, complete_callback)`.
    fn start_receiving_messages(
        &self,
        message_callback: OnSignalingMessageCallback,
        complete_callback: OnSignalingCompleteCallback,
    ) -> bool;

    /// `StopReceivingMessages()`.
    fn stop_receiving_messages(&self);
}

/// `WebRtcSignalingMessengerImpl`: sends and receives the signaling messages.
pub struct WebRtcSignalingMessengerImpl {
    self_id: String,
    location_hint: LocationHint,
    messenger: Rc<dyn SignalingMessengerRemote>,
    default_country_code: Rc<dyn Fn() -> String>,
    listener_pipes: Rc<dyn ListenerPipeFactory>,
    task_runner: Rc<dyn SingleThreadTaskRunner>,
    /// The owner of the weak token of the posted bind tasks. It is dropped
    /// with the messenger, which cancels the binds that have not run.
    alive: Rc<()>,
    state: RefCell<MessengerState>,
}

#[derive(Default)]
struct MessengerState {
    receiving_messages: bool,
    pending_session: Option<Box<dyn ReceiveMessagesSession>>,
}

impl WebRtcSignalingMessengerImpl {
    /// `WebRtcSignalingMessengerImpl(self_id, location_hint, messenger)`.
    pub fn new(
        self_id: &str,
        location_hint: LocationHint,
        messenger: Rc<dyn SignalingMessengerRemote>,
        default_country_code: Rc<dyn Fn() -> String>,
        listener_pipes: Rc<dyn ListenerPipeFactory>,
        task_runner: Rc<dyn SingleThreadTaskRunner>,
    ) -> Self {
        Self {
            self_id: self_id.to_owned(),
            location_hint,
            messenger,
            default_country_code,
            listener_pipes,
            task_runner,
            alive: Rc::new(()),
            state: RefCell::new(MessengerState::default()),
        }
    }

    /// `CreateLocationHint()`. An unknown format is replaced by the default
    /// country code, in ISO 3166-1 alpha-2.
    pub fn create_location_hint(&self) -> MojomLocationHint {
        match self.location_hint.format {
            LocationFormat::E164Calling => MojomLocationHint {
                location: self.location_hint.location.clone(),
                format: LocationStandardFormat::E164Calling,
            },
            LocationFormat::Iso31661Alpha2 => MojomLocationHint {
                location: self.location_hint.location.clone(),
                format: LocationStandardFormat::Iso31661Alpha2,
            },
            LocationFormat::Unknown => MojomLocationHint {
                location: (self.default_country_code)(),
                format: LocationStandardFormat::Iso31661Alpha2,
            },
        }
    }

    /// `PostTask(BindIncomingReceiver(...))` on the messenger's task runner. The
    /// bind is skipped, and the pending receiver dropped, when the messenger is
    /// gone by then.
    fn post_bind_incoming_receiver(
        &self,
        pending_receiver: Box<dyn PendingIncomingListener>,
        message_callback: OnSignalingMessageCallback,
        complete_callback: OnSignalingCompleteCallback,
    ) {
        let alive = Rc::downgrade(&self.alive);
        self.task_runner.post_task(Box::new(move || {
            if alive.upgrade().is_some() {
                bind_incoming_receiver(pending_receiver, message_callback, complete_callback);
            }
        }));
    }
}

impl WebRtcSignalingMessenger for WebRtcSignalingMessengerImpl {
    fn send_message(&self, peer_id: &str, message: &[u8]) -> bool {
        // The bytes are passed on as they are. The mojo `string` must be UTF-8,
        // and the mojo layer decides what happens to other bytes, as the C++
        // mojo validation does.
        self.messenger
            .send_message(&self.self_id, peer_id, self.create_location_hint(), message)
            .unwrap_or_default()
    }

    fn start_receiving_messages(
        &self,
        message_callback: OnSignalingMessageCallback,
        complete_callback: OnSignalingCompleteCallback,
    ) -> bool {
        let (pending_remote, pending_receiver) =
            self.listener_pipes.init_with_new_pipe_and_pass_receiver();
        // NOTE: this is a Sync mojo call that waits until Fast-Path ready is
        // received on the Instant Messaging (Tachyon) stream before returning.
        let reply = self.messenger.start_receiving_messages(
            &self.self_id,
            self.create_location_hint(),
            pending_remote,
        );
        match reply {
            Some((true, session)) => {
                self.state.borrow_mut().pending_session = session;
                // Bind the pending receiver on the task runner itself, so it
                // can receive messages while the caller is blocked. Any
                // incoming messages are queued until the bind happens.
                self.post_bind_incoming_receiver(
                    pending_receiver,
                    message_callback,
                    complete_callback,
                );
                self.state.borrow_mut().receiving_messages = true;
                true
            }
            _ => {
                self.state.borrow_mut().receiving_messages = false;
                false
            }
        }
    }

    fn stop_receiving_messages(&self) {
        let session = {
            let mut state = self.state.borrow_mut();
            if !state.receiving_messages {
                return;
            }
            state.receiving_messages = false;
            state.pending_session.take()
        };
        if let Some(session) = session {
            // This is a one-way message, so it is sent and forgotten.
            session.stop_receiving_messages();
        }
    }
}

impl Drop for WebRtcSignalingMessengerImpl {
    /// `~WebRtcSignalingMessengerImpl() { StopReceivingMessages(); }`
    fn drop(&mut self) {
        self.stop_receiving_messages();
    }
}

/// `PeerConnectionObserverWrapper`: forwards the observer calls, and allows
/// at most one data channel per peer connection.
///
/// The C++ holds the observer as a raw pointer. Here it is an `Rc`, so the
/// observer stays alive while the wrapper forwards to it.
pub struct PeerConnectionObserverWrapper {
    impl_: RefCell<Option<Rc<dyn PeerConnectionObserver>>>,
    has_data_channel: Cell<bool>,
}

impl PeerConnectionObserverWrapper {
    /// `PeerConnectionObserverWrapper(impl)`.
    pub fn new(observer: Rc<dyn PeerConnectionObserver>) -> Self {
        Self {
            impl_: RefCell::new(Some(observer)),
            has_data_channel: Cell::new(false),
        }
    }

    /// The observer, if it has not been released by a closed connection.
    fn observer(&self) -> Option<Rc<dyn PeerConnectionObserver>> {
        self.impl_.borrow().clone()
    }
}

impl PeerConnectionObserver for PeerConnectionObserverWrapper {
    /// `OnSignalingChange`: a closed connection releases the observer.
    fn on_signaling_change(&self, new_state: SignalingState) {
        let Some(observer) = self.observer() else {
            return;
        };
        if new_state == SignalingState::HaveLocalOffer {
            self.has_data_channel.set(true);
        }
        observer.on_signaling_change(new_state);
        if new_state == SignalingState::Closed {
            // The observer is released after the call, outside the borrow.
            let released = self.impl_.borrow_mut().take();
            drop(released);
        }
    }

    /// `OnDataChannel`: a second data channel, or one after the observer is
    /// released, is closed.
    fn on_data_channel(&self, channel: Option<Box<dyn DataChannel>>) {
        let Some(observer) = self.observer() else {
            if let Some(channel) = channel {
                channel.close();
            }
            return;
        };
        // The data channel flag is set only when the observer is present, as in
        // `!impl_ || std::exchange(has_data_channel_, true)`.
        if self.has_data_channel.replace(true) {
            if let Some(channel) = channel {
                channel.close();
            }
            return;
        }
        observer.on_data_channel(channel);
    }

    fn on_ice_candidate(&self, candidate: &IceCandidate) {
        if let Some(observer) = self.observer() {
            observer.on_ice_candidate(candidate);
        }
    }

    fn on_ice_gathering_change(&self, new_state: IceGatheringState) {
        if let Some(observer) = self.observer() {
            observer.on_ice_gathering_change(new_state);
        }
    }

    fn on_connection_change(&self, new_state: PeerConnectionState) {
        if let Some(observer) = self.observer() {
            observer.on_connection_change(new_state);
        }
    }

    fn on_renegotiation_needed(&self) {
        if let Some(observer) = self.observer() {
            observer.on_renegotiation_needed();
        }
    }

    fn on_ice_selected_candidate_pair_changed(&self, event: &CandidatePairChangeEvent) {
        if let Some(observer) = self.observer() {
            observer.on_ice_selected_candidate_pair_changed(event);
        }
    }
}

/// `P2PPortAllocator::Config`, for the fields that are set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortAllocatorConfig {
    pub enable_multiple_routes: bool,
    pub enable_nonproxied_udp: bool,
}

/// `webrtc::PeerConnectionInterface`: the peer connection that is created.
pub trait PeerConnection {
    /// `Close()`.
    fn close(&self);
}

/// The callback of `CreatePeerConnection`: the connection, or `None`.
pub type PeerConnectionCallback = Box<dyn FnOnce(Option<Box<dyn PeerConnection>>)>;

/// `webrtc::PeerConnectionFactoryInterface`: creates the peer connections.
pub trait PeerConnectionFactory {
    /// `CreatePeerConnectionOrError(config, dependencies)`. The port allocator
    /// is built from `port_config`, the network manager and the socket factory,
    /// and the DNS resolver factory is `dns_resolver_factory`.
    fn create_peer_connection(
        &self,
        config: &RtcConfiguration,
        port_config: PortAllocatorConfig,
        network_manager: &IpcNetworkManager,
        socket_factory: &dyn IpcPacketSocketFactory,
        dns_resolver_factory: &ProxyAsyncDnsResolverFactory<'_>,
        observer: Rc<dyn PeerConnectionObserver>,
    ) -> Option<Box<dyn PeerConnection>>;
}

/// The WebRTC library objects that the medium creates on its threads.
pub trait WebRtcLibrary {
    /// The socket manager, which the network manager registers with.
    fn network_notification_registrar(&self) -> &dyn NetworkNotificationRegistrar;

    /// `base::SingleThreadTaskRunner::GetCurrentDefault()` on the network thread.
    fn network_thread_task_runner(&self) -> Rc<dyn SingleThreadTaskRunner>;

    /// `webrtc::NetworkManagerBase`, for the network manager.
    fn create_network_manager_base(&self) -> Box<dyn NetworkManagerBase>;

    /// The WebRTC address helpers of the network manager.
    fn address_helpers(&self) -> Box<dyn RtcAddressHelpers>;

    /// `IpcPacketSocketFactory(p2p_socket_manager, kTrafficAnnotation)`.
    fn create_socket_factory(&self) -> Box<dyn IpcPacketSocketFactory>;

    /// `CreateModularPeerConnectionFactory(dependencies)`, with the network and
    /// signaling threads that the medium has made.
    fn create_peer_connection_factory(
        &self,
        network_thread: Rc<dyn RtcThread>,
        signaling_thread: Rc<dyn RtcThread>,
    ) -> Box<dyn PeerConnectionFactory>;
}

/// `sharing::mojom::MdnsResponderFactory`: makes the mDNS responder of the
/// network thread.
pub trait MdnsResponderFactory {
    /// `CreateMdnsResponder(pending_receiver)`, with the remote end returned.
    fn create_mdns_responder(&self) -> Box<dyn MdnsRemote>;
}

/// The ICE server of the fetch: the mojom `IceServer`, with the URLs as strings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FetchedIceServer {
    pub urls: Vec<String>,
    pub username: Option<String>,
    pub credential: Option<String>,
}

/// `sharing::mojom::IceConfigFetcher`.
pub trait IceConfigFetcher {
    /// `GetIceServers(callback)`. The callback may run later, on the fetcher's thread.
    fn get_ice_servers(&self, callback: Box<dyn FnOnce(Vec<FetchedIceServer>)>);
}

/// The parts that [`WebRtcMedium::new`] takes.
pub struct WebRtcMediumParts {
    pub ice_config_fetcher: Rc<dyn IceConfigFetcher>,
    pub signaling_messenger: Rc<dyn SignalingMessengerRemote>,
    pub listener_pipes: Rc<dyn ListenerPipeFactory>,
    pub mdns_responder_factory: Rc<dyn MdnsResponderFactory>,
    pub library: Rc<dyn WebRtcLibrary>,
    pub thread_wrapper: Rc<dyn ThreadWrapper>,
    /// `chrome_network_thread_`, named "WebRtc Network Thread".
    pub network_thread: Rc<dyn ChromeThread>,
    /// `chrome_signaling_thread_`, named "WebRtc Signaling Thread".
    pub signaling_thread: Rc<dyn ChromeThread>,
    pub default_country_code: Rc<dyn Fn() -> String>,
    pub task_runner: Rc<dyn SingleThreadTaskRunner>,
}

/// `WebRtcMedium`.
pub struct WebRtcMedium {
    ice_config_fetcher: Rc<dyn IceConfigFetcher>,
    signaling_messenger: Rc<dyn SignalingMessengerRemote>,
    listener_pipes: Rc<dyn ListenerPipeFactory>,
    mdns_responder_factory: Rc<dyn MdnsResponderFactory>,
    library: Rc<dyn WebRtcLibrary>,
    thread_wrapper: Rc<dyn ThreadWrapper>,
    chrome_network_thread: Rc<dyn ChromeThread>,
    chrome_signaling_thread: Rc<dyn ChromeThread>,
    default_country_code: Rc<dyn Fn() -> String>,
    task_runner: Rc<dyn SingleThreadTaskRunner>,
    /// `rtc_network_thread_`.
    rtc_network_thread: RefCell<Option<Rc<dyn RtcThread>>>,
    /// `rtc_signaling_thread_`.
    rtc_signaling_thread: RefCell<Option<Rc<dyn RtcThread>>>,
    /// `network_manager_`.
    network_manager: RefCell<Option<Rc<IpcNetworkManager>>>,
    /// `socket_factory_`.
    socket_factory: RefCell<Option<Rc<dyn IpcPacketSocketFactory>>>,
    /// `peer_connection_factory_`.
    peer_connection_factory: RefCell<Option<Rc<dyn PeerConnectionFactory>>>,
    /// `observer_wrappers_`: keeps the wrappers of the connections alive.
    observer_wrappers: RefCell<Vec<Rc<PeerConnectionObserverWrapper>>>,
}

impl WebRtcMedium {
    /// `WebRtcMedium(...)`. The mojo remotes of the socket manager and the mDNS
    /// responder factory are the caller's, as the network thread uses them.
    pub fn new(parts: WebRtcMediumParts) -> Rc<Self> {
        Rc::new(Self {
            ice_config_fetcher: parts.ice_config_fetcher,
            signaling_messenger: parts.signaling_messenger,
            listener_pipes: parts.listener_pipes,
            mdns_responder_factory: parts.mdns_responder_factory,
            library: parts.library,
            thread_wrapper: parts.thread_wrapper,
            chrome_network_thread: parts.network_thread,
            chrome_signaling_thread: parts.signaling_thread,
            default_country_code: parts.default_country_code,
            task_runner: parts.task_runner,
            rtc_network_thread: RefCell::new(None),
            rtc_signaling_thread: RefCell::new(None),
            network_manager: RefCell::new(None),
            socket_factory: RefCell::new(None),
            peer_connection_factory: RefCell::new(None),
            observer_wrappers: RefCell::new(Vec::new()),
        })
    }

    /// `GetDefaultCountryCode()`.
    pub fn get_default_country_code(&self) -> String {
        (self.default_country_code)()
    }

    /// `CreatePeerConnection(observer, callback)`: the fetch runs on the task runner.
    pub fn create_peer_connection(
        self: &Rc<Self>,
        observer: Rc<dyn PeerConnectionObserver>,
        callback: PeerConnectionCallback,
    ) {
        let weak = Rc::downgrade(self);
        self.task_runner.post_task(Box::new(move || {
            if let Some(medium) = weak.upgrade() {
                medium.fetch_ice_servers(observer, callback);
            }
        }));
    }

    /// `CreatePeerConnection(options, observer, callback)`: `NOTIMPLEMENTED()` in
    /// the C++, so it does nothing.
    pub fn create_peer_connection_with_options(&self) {}

    /// `FetchIceServers(observer, callback)`.
    fn fetch_ice_servers(
        self: &Rc<Self>,
        observer: Rc<dyn PeerConnectionObserver>,
        callback: PeerConnectionCallback,
    ) {
        let weak: Weak<Self> = Rc::downgrade(self);
        let slot = Rc::new(RefCell::new(Some((observer, callback))));
        self.ice_config_fetcher
            .get_ice_servers(Box::new(move |ice_servers| {
                let Some(medium) = weak.upgrade() else {
                    return;
                };
                let taken = slot.borrow_mut().take();
                let Some((observer, callback)) = taken else {
                    return;
                };
                medium.on_ice_servers_fetched(observer, callback, ice_servers);
            }));
    }

    /// `InitWebRTCThread(thread_to_set)`: wraps the current message loop, and
    /// returns it as the WebRTC thread.
    fn init_webrtc_thread(&self) -> Rc<dyn RtcThread> {
        self.thread_wrapper.ensure_for_current_message_loop();
        let current = self.thread_wrapper.current();
        current.set_send_allowed(true);
        current
    }

    /// `InitPeerConnectionFactory()`: starts the network and signaling threads,
    /// initializes both, and creates the factory.
    fn init_peer_connection_factory(&self) {
        self.thread_wrapper.ensure_for_current_message_loop();
        self.thread_wrapper.current().set_send_allowed(true);

        // The two `Init...Thread` calls count down a latch of 2. Each one runs
        // on its own thread, and `run_and_wait` returns once it has run.
        let latch = Cell::new(2u32);
        let count_down = || latch.set(latch.get().saturating_sub(1));

        self.chrome_network_thread.start();
        self.chrome_network_thread
            .run_and_wait(&mut || self.init_network_thread(&count_down));

        self.chrome_signaling_thread.start();
        self.chrome_signaling_thread
            .run_and_wait(&mut || self.init_signaling_thread(&count_down));

        debug_assert_eq!(latch.get(), 0);

        let network = self.rtc_network_thread.borrow().clone();
        let signaling = self.rtc_signaling_thread.borrow().clone();
        let (Some(network), Some(signaling)) = (network, signaling) else {
            return;
        };
        let factory = self
            .library
            .create_peer_connection_factory(network, signaling);
        *self.peer_connection_factory.borrow_mut() = Some(Rc::from(factory));
    }

    /// `InitNetworkThread(complete_callback)`: makes the mDNS responder, the
    /// network manager and the socket factory on the network thread.
    fn init_network_thread(&self, complete_callback: &dyn Fn()) {
        let rtc_thread = self.init_webrtc_thread();
        *self.rtc_network_thread.borrow_mut() = Some(rtc_thread);

        // The factory call has no callback, and the pipe queues calls until the
        // other side is ready.
        let mdns_responder = self.mdns_responder_factory.create_mdns_responder();

        let network_manager = IpcNetworkManager::new(
            self.library.network_notification_registrar(),
            self.library.create_network_manager_base(),
            self.library.address_helpers(),
            Box::new(MdnsResponderAdapter::new(mdns_responder)),
            self.library.network_thread_task_runner(),
        );
        *self.network_manager.borrow_mut() = Some(network_manager);

        let socket_factory: Rc<dyn IpcPacketSocketFactory> =
            Rc::from(self.library.create_socket_factory());
        *self.socket_factory.borrow_mut() = Some(socket_factory);

        // IpcNetworkManager::Initialize() is the empty default in WebRTC, so it
        // is not called here.
        complete_callback();
    }

    /// `ShutdownNetworkManager()`: releases the network manager and the socket
    /// factory on the network thread.
    fn shutdown_network_manager(&self) {
        let network_manager = self.network_manager.borrow_mut().take();
        let socket_factory = self.socket_factory.borrow_mut().take();
        drop(network_manager);
        drop(socket_factory);
    }

    /// `InitSignalingThread(complete_callback)`.
    fn init_signaling_thread(&self, complete_callback: &dyn Fn()) {
        let rtc_thread = self.init_webrtc_thread();
        *self.rtc_signaling_thread.borrow_mut() = Some(rtc_thread);
        complete_callback();
    }

    /// `OnIceServersFetched(observer, callback, ice_servers)`.
    fn on_ice_servers_fetched(
        &self,
        observer: Rc<dyn PeerConnectionObserver>,
        callback: PeerConnectionCallback,
        ice_servers: Vec<FetchedIceServer>,
    ) {
        if self.peer_connection_factory.borrow().is_none() {
            self.init_peer_connection_factory();
        }

        let servers = ice_servers
            .into_iter()
            .map(|ice_server| IceServer {
                urls: ice_server.urls,
                username: ice_server.username.unwrap_or_default(),
                password: ice_server.credential.unwrap_or_default(),
            })
            .collect();

        // The settings keep WebRTC from sending keep-alive pings too often. They
        // are shared by all connections of this factory.
        let rtc_config = RtcConfiguration {
            sdp_semantics: SdpSemantics::UnifiedPlan,
            servers,
            ice_connection_receiving_timeout: ICE_CONNECTION_RECEIVING_TIMEOUT_MS,
            ice_check_interval_strong_connectivity: ICE_CHECK_INTERVAL_STRONG_CONNECTIVITY_MS,
            stable_writable_connection_ping_interval_ms:
                STABLE_WRITABLE_CONNECTION_PING_INTERVAL_MS,
        };

        let observer_wrapper = Rc::new(PeerConnectionObserverWrapper::new(observer));
        let port_config = PortAllocatorConfig {
            enable_multiple_routes: true,
            enable_nonproxied_udp: true,
        };

        let factory = self.peer_connection_factory.borrow().clone();
        let network_manager = self.network_manager.borrow().clone();
        let socket_factory = self.socket_factory.borrow().clone();
        let (Some(factory), Some(network_manager), Some(socket_factory)) =
            (factory, network_manager, socket_factory)
        else {
            callback(None);
            return;
        };

        let dns_resolver_factory = ProxyAsyncDnsResolverFactory::new(socket_factory.as_ref());
        let peer_connection = factory.create_peer_connection(
            &rtc_config,
            port_config,
            &network_manager,
            socket_factory.as_ref(),
            &dns_resolver_factory,
            Rc::clone(&observer_wrapper) as Rc<dyn PeerConnectionObserver>,
        );
        match peer_connection {
            Some(connection) => {
                self.observer_wrappers.borrow_mut().push(observer_wrapper);
                callback(Some(connection));
            }
            None => callback(None),
        }
    }

    /// `GetSignalingMessenger(self_id, location_hint)`.
    pub fn get_signaling_messenger(
        &self,
        self_id: &str,
        location_hint: LocationHint,
    ) -> Box<dyn WebRtcSignalingMessenger> {
        Box::new(WebRtcSignalingMessengerImpl::new(
            self_id,
            location_hint,
            Rc::clone(&self.signaling_messenger),
            Rc::clone(&self.default_country_code),
            Rc::clone(&self.listener_pipes),
            Rc::clone(&self.task_runner),
        ))
    }

    /// `CreatePeerConnectionObserverWrapperForTesting(observer)`.
    pub fn create_peer_connection_observer_wrapper_for_testing(
        observer: Rc<dyn PeerConnectionObserver>,
    ) -> PeerConnectionObserverWrapper {
        PeerConnectionObserverWrapper::new(observer)
    }
}

impl Drop for WebRtcMedium {
    /// `~WebRtcMedium()`: the factory is released, the network manager is
    /// released on the network thread before that thread stops, and then the
    /// signaling thread stops and the observers are released.
    fn drop(&mut self) {
        let factory = self.peer_connection_factory.borrow_mut().take();
        drop(factory);

        if self.chrome_network_thread.is_running() {
            // The network manager frees its resources on the thread they were
            // created on, which is the network thread.
            let this: &Self = self;
            this.chrome_network_thread
                .run_and_wait(&mut || this.shutdown_network_manager());
            this.chrome_network_thread.stop();
        }

        self.chrome_signaling_thread.stop();
        self.observer_wrappers.borrow_mut().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    use chromium_mojom::services::network::public::mojom::mdns_responder::MdnsResponder;

    /// The country code that the medium gives for an unknown location.
    const DEFAULT_COUNTRY_CODE: &str = "US";

    /// Records the observer calls it gets.
    #[derive(Default)]
    struct RecordingObserver {
        signaling: RefCell<Vec<SignalingState>>,
        data_channels: Cell<u32>,
    }

    impl PeerConnectionObserver for RecordingObserver {
        fn on_signaling_change(&self, new_state: SignalingState) {
            self.signaling.borrow_mut().push(new_state);
        }
        fn on_data_channel(&self, _channel: Option<Box<dyn DataChannel>>) {
            self.data_channels.set(self.data_channels.get() + 1);
        }
        fn on_ice_candidate(&self, _candidate: &IceCandidate) {}
        fn on_ice_gathering_change(&self, _new_state: IceGatheringState) {}
        fn on_connection_change(&self, _new_state: PeerConnectionState) {}
        fn on_renegotiation_needed(&self) {}
        fn on_ice_selected_candidate_pair_changed(&self, _event: &CandidatePairChangeEvent) {}
    }

    /// A data channel that records that it was closed.
    struct Channel {
        closed: Rc<Cell<bool>>,
    }

    impl DataChannel for Channel {
        fn close(&self) {
            self.closed.set(true);
        }
    }

    #[test]
    fn second_data_channel_is_closed() {
        let observer = Rc::new(RecordingObserver::default());
        let wrapper = PeerConnectionObserverWrapper::new(observer.clone());
        let first_closed = Rc::new(Cell::new(false));
        let second_closed = Rc::new(Cell::new(false));
        // The first channel is only accepted after a local offer is set.
        wrapper.on_signaling_change(SignalingState::HaveLocalOffer);
        wrapper.on_data_channel(Some(Box::new(Channel {
            closed: Rc::clone(&first_closed),
        })));
        wrapper.on_data_channel(Some(Box::new(Channel {
            closed: Rc::clone(&second_closed),
        })));
        assert_eq!(observer.data_channels.get(), 0);
        assert!(first_closed.get());
        assert!(second_closed.get());
    }

    #[test]
    fn closed_signaling_releases_the_observer() {
        let observer = Rc::new(RecordingObserver::default());
        let wrapper = PeerConnectionObserverWrapper::new(observer.clone());
        wrapper.on_signaling_change(SignalingState::Stable);
        wrapper.on_signaling_change(SignalingState::Closed);
        wrapper.on_signaling_change(SignalingState::Stable);
        assert_eq!(
            observer.signaling.borrow().as_slice(),
            &[SignalingState::Stable, SignalingState::Closed]
        );
    }

    /// The task runner of the test: the tasks run when the test asks for them.
    #[derive(Default)]
    struct FakeTaskRunner {
        tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    }

    impl SingleThreadTaskRunner for FakeTaskRunner {
        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push_back(task);
        }
    }

    impl FakeTaskRunner {
        /// `RunLoop::RunUntilIdle()`: runs the tasks until none is left.
        fn run_until_idle(&self) {
            loop {
                let task = self.tasks.borrow_mut().pop_front();
                let Some(task) = task else {
                    break;
                };
                task();
            }
        }
    }

    /// One mojo message of the incoming pipe, which the other side sent before
    /// the receiver was bound.
    enum Queued {
        Message(String),
        Complete(bool),
    }

    #[derive(Default)]
    struct PipeState {
        listener: Option<Rc<dyn IncomingMessagesListener>>,
        queued: Vec<Queued>,
    }

    /// The remote end of the test pipe. Messages wait until the receiver is bound.
    struct FakePendingRemote(Rc<RefCell<PipeState>>);

    impl PendingRemoteListener for FakePendingRemote {
        fn on_message(&self, message: &str) {
            let listener = self.0.borrow().listener.clone();
            match listener {
                Some(listener) => listener.on_message(message),
                None => self
                    .0
                    .borrow_mut()
                    .queued
                    .push(Queued::Message(message.to_owned())),
            }
        }

        fn on_complete(&self, success: bool) {
            let listener = self.0.borrow().listener.clone();
            match listener {
                Some(listener) => listener.on_complete(success),
                None => self.0.borrow_mut().queued.push(Queued::Complete(success)),
            }
        }
    }

    /// The receiving end of the test pipe.
    struct FakePendingReceiver(Rc<RefCell<PipeState>>);

    impl PendingIncomingListener for FakePendingReceiver {
        fn bind_self_owned(self: Box<Self>, listener: Rc<dyn IncomingMessagesListener>) {
            let queued = {
                let mut state = self.0.borrow_mut();
                state.listener = Some(Rc::clone(&listener));
                std::mem::take(&mut state.queued)
            };
            for event in queued {
                match event {
                    Queued::Message(message) => listener.on_message(&message),
                    Queued::Complete(success) => listener.on_complete(success),
                }
            }
        }
    }

    struct FakePipes;

    impl ListenerPipeFactory for FakePipes {
        fn init_with_new_pipe_and_pass_receiver(
            &self,
        ) -> (
            Box<dyn PendingRemoteListener>,
            Box<dyn PendingIncomingListener>,
        ) {
            let state = Rc::new(RefCell::new(PipeState::default()));
            (
                Box::new(FakePendingRemote(Rc::clone(&state))),
                Box::new(FakePendingReceiver(state)),
            )
        }
    }

    /// A session that records that it was stopped.
    struct FakeSession {
        stopped: Rc<Cell<bool>>,
    }

    impl ReceiveMessagesSession for FakeSession {
        fn stop_receiving_messages(&self) {
            self.stopped.set(true);
        }
    }

    /// One call of the messenger, which the test defines.
    type SendAction = Box<dyn FnOnce(&str, &str, MojomLocationHint, &[u8]) -> Option<bool>>;
    type StartAction = Box<
        dyn FnOnce(
            &str,
            MojomLocationHint,
            Box<dyn PendingRemoteListener>,
        ) -> Option<(bool, Option<Box<dyn ReceiveMessagesSession>>)>,
    >;

    /// Boxes the action of one `SendMessage` call.
    fn send_action(
        action: impl FnOnce(&str, &str, MojomLocationHint, &[u8]) -> Option<bool> + 'static,
    ) -> SendAction {
        Box::new(action)
    }

    /// Boxes the action of one `StartReceivingMessages` call.
    fn start_action(
        action: impl FnOnce(
                &str,
                MojomLocationHint,
                Box<dyn PendingRemoteListener>,
            ) -> Option<(bool, Option<Box<dyn ReceiveMessagesSession>>)>
            + 'static,
    ) -> StartAction {
        Box::new(action)
    }

    #[derive(Default)]
    struct FakeMessenger {
        send_actions: RefCell<VecDeque<SendAction>>,
        start_actions: RefCell<VecDeque<StartAction>>,
    }

    impl SignalingMessengerRemote for FakeMessenger {
        fn send_message(
            &self,
            self_id: &str,
            peer_id: &str,
            location_hint: MojomLocationHint,
            message: &[u8],
        ) -> Option<bool> {
            let action = self
                .send_actions
                .borrow_mut()
                .pop_front()
                .expect("an unexpected SendMessage call");
            action(self_id, peer_id, location_hint, message)
        }

        fn start_receiving_messages(
            &self,
            self_id: &str,
            location_hint: MojomLocationHint,
            pending_remote: Box<dyn PendingRemoteListener>,
        ) -> Option<(bool, Option<Box<dyn ReceiveMessagesSession>>)> {
            let action = self
                .start_actions
                .borrow_mut()
                .pop_front()
                .expect("an unexpected StartReceivingMessages call");
            action(self_id, location_hint, pending_remote)
        }
    }

    /// The ICE config fetcher: it answers at once, with no servers, and counts the calls.
    #[derive(Default)]
    struct FakeIceFetcher {
        calls: Cell<u32>,
    }

    impl IceConfigFetcher for FakeIceFetcher {
        fn get_ice_servers(&self, callback: Box<dyn FnOnce(Vec<FetchedIceServer>)>) {
            self.calls.set(self.calls.get() + 1);
            callback(Vec::new());
        }
    }

    /// A WebRTC thread, which records whether sending is allowed.
    #[derive(Default)]
    struct FakeRtcThread {
        send_allowed: Cell<bool>,
    }

    impl RtcThread for FakeRtcThread {
        fn set_send_allowed(&self, allowed: bool) {
            self.send_allowed.set(allowed);
        }
    }

    struct FakeThreadWrapper;

    impl ThreadWrapper for FakeThreadWrapper {
        fn ensure_for_current_message_loop(&self) {}

        fn current(&self) -> Rc<dyn RtcThread> {
            Rc::new(FakeRtcThread::default())
        }
    }

    /// A `base::Thread` that runs its tasks where they are given.
    #[derive(Default)]
    struct FakeChromeThread {
        running: Cell<bool>,
        tasks_run: Cell<u32>,
    }

    impl ChromeThread for FakeChromeThread {
        fn is_running(&self) -> bool {
            self.running.get()
        }

        fn start(&self) {
            self.running.set(true);
        }

        fn stop(&self) {
            self.running.set(false);
        }

        fn run_and_wait(&self, task: &mut dyn FnMut()) {
            self.tasks_run.set(self.tasks_run.get() + 1);
            task();
        }
    }

    struct FakeRegistrar;

    impl NetworkNotificationRegistrar for FakeRegistrar {
        fn start_network_notifications(
            &self,
            _client: Rc<dyn chromium_mojom::services::network::public::mojom::p2p::P2PNetworkNotificationClient>,
        ) {
        }
    }

    struct FakeNetworkManagerBase;

    impl NetworkManagerBase for FakeNetworkManagerBase {
        fn set_default_local_addresses(
            &self,
            _ipv4: net_base_s1::ip_address::IPAddress,
            _ipv6: net_base_s1::ip_address::IPAddress,
        ) {
        }

        fn merge_network_list(
            &self,
            _networks: Vec<crate::sharing::webrtc::ipc_network_manager::RtcNetwork>,
        ) -> bool {
            false
        }

        fn notify_networks_changed(&self) {}
    }

    struct FakeAddressHelpers;

    impl RtcAddressHelpers for FakeAddressHelpers {
        fn truncate_ip(
            &self,
            ip: &net_base_s1::ip_address::IPAddress,
            _prefix_length: u32,
        ) -> net_base_s1::ip_address::IPAddress {
            *ip
        }

        fn is_mac_based(
            &self,
            _address: &crate::sharing::webrtc::ipc_network_manager::InterfaceAddress,
        ) -> bool {
            false
        }

        fn is_link_local(
            &self,
            _address: &crate::sharing::webrtc::ipc_network_manager::InterfaceAddress,
        ) -> bool {
            false
        }

        fn is_loopback(
            &self,
            _address: &crate::sharing::webrtc::ipc_network_manager::InterfaceAddress,
        ) -> bool {
            false
        }

        fn get_adapter_type_from_name(
            &self,
            _name: &str,
        ) -> crate::sharing::webrtc::ipc_network_manager::AdapterType {
            crate::sharing::webrtc::ipc_network_manager::AdapterType::Unknown
        }
    }

    struct FakeResolver;

    impl AsyncDnsResolver for FakeResolver {
        fn start(
            &self,
            _address: &SocketAddress,
            _family: Option<i32>,
            callback: Box<dyn FnOnce()>,
        ) {
            callback();
        }
    }

    struct FakeSocketFactory;

    impl IpcPacketSocketFactory for FakeSocketFactory {
        fn create_async_dns_resolver(&self) -> Box<dyn AsyncDnsResolver> {
            Box::new(FakeResolver)
        }
    }

    /// The connection of the test: it records that it was closed.
    struct FakePeerConnection {
        closed: Rc<Cell<bool>>,
    }

    impl PeerConnection for FakePeerConnection {
        fn close(&self) {
            self.closed.set(true);
        }
    }

    struct FakePeerConnectionFactory {
        closed: Rc<Cell<bool>>,
    }

    impl PeerConnectionFactory for FakePeerConnectionFactory {
        fn create_peer_connection(
            &self,
            _config: &RtcConfiguration,
            _port_config: PortAllocatorConfig,
            _network_manager: &IpcNetworkManager,
            _socket_factory: &dyn IpcPacketSocketFactory,
            _dns_resolver_factory: &ProxyAsyncDnsResolverFactory<'_>,
            _observer: Rc<dyn PeerConnectionObserver>,
        ) -> Option<Box<dyn PeerConnection>> {
            Some(Box::new(FakePeerConnection {
                closed: Rc::clone(&self.closed),
            }))
        }
    }

    struct FakeLibrary {
        runner: Rc<FakeTaskRunner>,
        registrar: FakeRegistrar,
        closed: Rc<Cell<bool>>,
    }

    impl WebRtcLibrary for FakeLibrary {
        fn network_notification_registrar(&self) -> &dyn NetworkNotificationRegistrar {
            &self.registrar
        }

        fn network_thread_task_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
            Rc::clone(&self.runner) as Rc<dyn SingleThreadTaskRunner>
        }

        fn create_network_manager_base(&self) -> Box<dyn NetworkManagerBase> {
            Box::new(FakeNetworkManagerBase)
        }

        fn address_helpers(&self) -> Box<dyn RtcAddressHelpers> {
            Box::new(FakeAddressHelpers)
        }

        fn create_socket_factory(&self) -> Box<dyn IpcPacketSocketFactory> {
            Box::new(FakeSocketFactory)
        }

        fn create_peer_connection_factory(
            &self,
            _network_thread: Rc<dyn RtcThread>,
            _signaling_thread: Rc<dyn RtcThread>,
        ) -> Box<dyn PeerConnectionFactory> {
            Box::new(FakePeerConnectionFactory {
                closed: Rc::clone(&self.closed),
            })
        }
    }

    /// An mDNS responder whose names are always empty.
    struct FakeMdnsRemote;

    impl MdnsResponder for FakeMdnsRemote {
        fn create_name_for_address(
            &self,
            _address: chromium_mojom::services::network::public::mojom::ip_address::IPAddress,
            callback: Box<dyn FnOnce(String, bool)>,
        ) {
            callback(String::new(), false);
        }

        fn remove_name_for_address(
            &self,
            _address: chromium_mojom::services::network::public::mojom::ip_address::IPAddress,
            callback: Box<dyn FnOnce(bool, bool)>,
        ) {
            callback(false, false);
        }
    }

    impl MdnsRemote for FakeMdnsRemote {
        fn is_bound(&self) -> bool {
            true
        }

        fn is_connected(&self) -> bool {
            true
        }
    }

    struct FakeMdnsFactory;

    impl MdnsResponderFactory for FakeMdnsFactory {
        fn create_mdns_responder(&self) -> Box<dyn MdnsRemote> {
            Box::new(FakeMdnsRemote)
        }
    }

    /// The fixture of the medium tests: the medium, and the fakes it uses.
    struct Fixture {
        runner: Rc<FakeTaskRunner>,
        messenger: Rc<FakeMessenger>,
        ice: Rc<FakeIceFetcher>,
        network_thread: Rc<FakeChromeThread>,
        signaling_thread: Rc<FakeChromeThread>,
        peer_connection_closed: Rc<Cell<bool>>,
        medium: Rc<WebRtcMedium>,
    }

    impl Fixture {
        fn new() -> Self {
            let runner = Rc::new(FakeTaskRunner::default());
            let messenger = Rc::new(FakeMessenger::default());
            let ice = Rc::new(FakeIceFetcher::default());
            let network_thread = Rc::new(FakeChromeThread::default());
            let signaling_thread = Rc::new(FakeChromeThread::default());
            let peer_connection_closed = Rc::new(Cell::new(false));
            let library = Rc::new(FakeLibrary {
                runner: Rc::clone(&runner),
                registrar: FakeRegistrar,
                closed: Rc::clone(&peer_connection_closed),
            });
            let medium = WebRtcMedium::new(WebRtcMediumParts {
                ice_config_fetcher: Rc::clone(&ice) as Rc<dyn IceConfigFetcher>,
                signaling_messenger: Rc::clone(&messenger) as Rc<dyn SignalingMessengerRemote>,
                listener_pipes: Rc::new(FakePipes),
                mdns_responder_factory: Rc::new(FakeMdnsFactory),
                library,
                thread_wrapper: Rc::new(FakeThreadWrapper),
                network_thread: Rc::clone(&network_thread) as Rc<dyn ChromeThread>,
                signaling_thread: Rc::clone(&signaling_thread) as Rc<dyn ChromeThread>,
                default_country_code: Rc::new(|| DEFAULT_COUNTRY_CODE.to_owned()),
                task_runner: Rc::clone(&runner) as Rc<dyn SingleThreadTaskRunner>,
            });
            Self {
                runner,
                messenger,
                ice,
                network_thread,
                signaling_thread,
                peer_connection_closed,
                medium,
            }
        }
    }

    fn country_code_location_hint(country_code: &str) -> LocationHint {
        LocationHint {
            location: country_code.to_owned(),
            format: LocationFormat::Iso31661Alpha2,
        }
    }

    fn calling_code_location_hint(calling_code: &str) -> LocationHint {
        LocationHint {
            location: calling_code.to_owned(),
            format: LocationFormat::E164Calling,
        }
    }

    fn unknown_location_hint() -> LocationHint {
        LocationHint {
            location: String::new(),
            format: LocationFormat::Unknown,
        }
    }

    fn session(stopped: &Rc<Cell<bool>>) -> Option<Box<dyn ReceiveMessagesSession>> {
        Some(Box::new(FakeSession {
            stopped: Rc::clone(stopped),
        }))
    }

    /// Port of `WebRtcMediumTest.CreatePeerConnection`.
    #[test]
    fn create_peer_connection() {
        let fixture = Fixture::new();
        let observer: Rc<dyn PeerConnectionObserver> = Rc::new(RecordingObserver::default());
        let got_connection = Rc::new(Cell::new(false));
        let got = Rc::clone(&got_connection);
        fixture.medium.create_peer_connection(
            observer,
            Box::new(move |connection| {
                let Some(connection) = connection else {
                    return;
                };
                got.set(true);
                connection.close();
            }),
        );
        fixture.runner.run_until_idle();
        assert!(got_connection.get());
        assert_eq!(fixture.ice.calls.get(), 1);
        assert!(fixture.peer_connection_closed.get());
        // The threads were started, and each one ran its initialization once.
        assert!(fixture.network_thread.is_running());
        assert!(fixture.signaling_thread.is_running());
        assert_eq!(fixture.network_thread.tasks_run.get(), 1);
        assert_eq!(fixture.signaling_thread.tasks_run.get(), 1);
    }

    /// Port of `WebRtcMediumTest.GetSignalingMessenger`.
    #[test]
    fn get_signaling_messenger() {
        let fixture = Fixture::new();
        let _messenger = fixture
            .medium
            .get_signaling_messenger("from", country_code_location_hint("ZZ"));
    }

    /// Port of `WebRtcMediumTest.GetMessengerAndSendMessage`.
    #[test]
    fn get_messenger_and_send_message() {
        let fixture = Fixture::new();
        fixture
            .messenger
            .send_actions
            .borrow_mut()
            .push_back(send_action(|self_id, peer_id, _hint, message| {
                assert_eq!(self_id, "from");
                assert_eq!(peer_id, "to");
                assert_eq!(message, b"message");
                Some(true)
            }));
        let messenger = fixture
            .medium
            .get_signaling_messenger("from", country_code_location_hint("ZZ"));
        assert!(messenger.send_message("to", b"message"));
    }

    /// Port of `WebRtcMediumTest.GetMessengerAndSendMessageWithUnknownLocationHint`.
    #[test]
    fn get_messenger_and_send_message_with_unknown_location_hint() {
        let fixture = Fixture::new();
        fixture
            .messenger
            .send_actions
            .borrow_mut()
            .push_back(send_action(|self_id, peer_id, hint, message| {
                assert_eq!(self_id, "from");
                assert_eq!(peer_id, "to");
                assert_eq!(message, b"message");
                // The default country code is given for an UNKNOWN location hint.
                assert_eq!(hint.location, DEFAULT_COUNTRY_CODE);
                assert_eq!(hint.format, LocationStandardFormat::Iso31661Alpha2);
                Some(true)
            }));
        let messenger = fixture
            .medium
            .get_signaling_messenger("from", unknown_location_hint());
        assert!(messenger.send_message("to", b"message"));
    }

    /// Port of `WebRtcMediumTest.GetMessengerAndStartReceivingMessages`.
    #[test]
    fn get_messenger_and_start_receiving_messages() {
        let fixture = Fixture::new();
        let stopped = Rc::new(Cell::new(false));
        let session_stopped = Rc::clone(&stopped);
        fixture
            .messenger
            .start_actions
            .borrow_mut()
            .push_back(start_action(move |self_id, hint, pending_remote| {
                assert_eq!(self_id, "from");
                assert_eq!(hint.location, "ZZ");
                assert_eq!(hint.format, LocationStandardFormat::Iso31661Alpha2);
                // The other side sends before the receiver is bound. The
                // messages are delivered once the bind has run.
                pending_remote.on_message("message");
                pending_remote.on_complete(true);
                Some((true, session(&session_stopped)))
            }));
        let messenger = fixture
            .medium
            .get_signaling_messenger("from", country_code_location_hint("ZZ"));

        let received = Rc::new(RefCell::new(Vec::<Vec<u8>>::new()));
        let received_clone = Rc::clone(&received);
        let completed = Rc::new(RefCell::new(Vec::<bool>::new()));
        let completed_clone = Rc::clone(&completed);
        assert!(messenger.start_receiving_messages(
            Box::new(move |msg| received_clone.borrow_mut().push(msg)),
            Box::new(move |success| completed_clone.borrow_mut().push(success)),
        ));
        fixture.runner.run_until_idle();
        assert_eq!(received.borrow().as_slice(), &[b"message".to_vec()]);
        assert_eq!(completed.borrow().as_slice(), &[true]);
        assert!(!stopped.get());
    }

    /// Port of `WebRtcMediumTest.GetMessengerAndStartReceivingMessagesTwice`.
    #[test]
    fn get_messenger_and_start_receiving_messages_twice() {
        let fixture = Fixture::new();
        let first_stopped = Rc::new(Cell::new(false));
        let first_session = Rc::clone(&first_stopped);
        fixture
            .messenger
            .start_actions
            .borrow_mut()
            .push_back(start_action(move |_self_id, hint, pending_remote| {
                assert_eq!(hint.location, "+1");
                assert_eq!(hint.format, LocationStandardFormat::E164Calling);
                pending_remote.on_message("message");
                Some((true, session(&first_session)))
            }));
        let messenger = fixture
            .medium
            .get_signaling_messenger("from", calling_code_location_hint("+1"));

        let first_received = Rc::new(RefCell::new(Vec::<Vec<u8>>::new()));
        let first_clone = Rc::clone(&first_received);
        assert!(messenger.start_receiving_messages(
            Box::new(move |msg| first_clone.borrow_mut().push(msg)),
            Box::new(|_success| {}),
        ));
        fixture.runner.run_until_idle();
        assert_eq!(first_received.borrow().as_slice(), &[b"message".to_vec()]);

        // The second call gets a second session.
        let second_stopped = Rc::new(Cell::new(false));
        let second_session = Rc::clone(&second_stopped);
        fixture
            .messenger
            .start_actions
            .borrow_mut()
            .push_back(start_action(move |_self_id, hint, pending_remote| {
                assert_eq!(hint.location, "+1");
                assert_eq!(hint.format, LocationStandardFormat::E164Calling);
                pending_remote.on_message("message_2");
                Some((true, session(&second_session)))
            }));
        let second_received = Rc::new(RefCell::new(Vec::<Vec<u8>>::new()));
        let second_clone = Rc::clone(&second_received);
        assert!(messenger.start_receiving_messages(
            Box::new(move |msg| second_clone.borrow_mut().push(msg)),
            Box::new(|_success| {}),
        ));
        fixture.runner.run_until_idle();
        assert_eq!(
            second_received.borrow().as_slice(),
            &[b"message_2".to_vec()]
        );
    }

    /// Port of `WebRtcMediumTest.RejectsExtraIncomingDataChannels`.
    #[test]
    fn rejects_extra_incoming_data_channels() {
        let observer = Rc::new(RecordingObserver::default());
        let wrapper = WebRtcMedium::create_peer_connection_observer_wrapper_for_testing(Rc::clone(
            &observer,
        )
            as Rc<dyn PeerConnectionObserver>);

        let first_closed = Rc::new(Cell::new(false));
        let second_closed = Rc::new(Cell::new(false));
        let third_closed = Rc::new(Cell::new(false));

        wrapper.on_data_channel(Some(Box::new(Channel {
            closed: Rc::clone(&first_closed),
        })));
        assert_eq!(observer.data_channels.get(), 1);
        assert!(!first_closed.get());

        // Subsequent incoming data channels on the same PeerConnection are
        // closed immediately, without being forwarded to the observer.
        wrapper.on_data_channel(Some(Box::new(Channel {
            closed: Rc::clone(&second_closed),
        })));
        wrapper.on_data_channel(Some(Box::new(Channel {
            closed: Rc::clone(&third_closed),
        })));
        assert_eq!(observer.data_channels.get(), 1);
        assert!(second_closed.get());
        assert!(third_closed.get());
    }

    /// Port of `WebRtcMediumTest.RejectsIncomingDataChannelAfterLocalOffer`.
    #[test]
    fn rejects_incoming_data_channel_after_local_offer() {
        let observer = Rc::new(RecordingObserver::default());
        let wrapper = WebRtcMedium::create_peer_connection_observer_wrapper_for_testing(Rc::clone(
            &observer,
        )
            as Rc<dyn PeerConnectionObserver>);

        wrapper.on_signaling_change(SignalingState::HaveLocalOffer);
        assert_eq!(
            observer.signaling.borrow().as_slice(),
            &[SignalingState::HaveLocalOffer]
        );

        // When the local peer is the offerer, any unsolicited remote-opened data
        // channel must be closed and ignored.
        let unsolicited_closed = Rc::new(Cell::new(false));
        wrapper.on_data_channel(Some(Box::new(Channel {
            closed: Rc::clone(&unsolicited_closed),
        })));
        assert_eq!(observer.data_channels.get(), 0);
        assert!(unsolicited_closed.get());
    }

    /// Port of the threads of `WebRtcMedium::InitPeerConnectionFactory`: the
    /// network and signaling threads are started and initialized, and the
    /// medium drop shuts them down in the C++ order.
    #[test]
    fn drop_stops_the_threads() {
        let fixture = Fixture::new();
        let observer: Rc<dyn PeerConnectionObserver> = Rc::new(RecordingObserver::default());
        fixture
            .medium
            .create_peer_connection(observer, Box::new(|_connection| {}));
        fixture.runner.run_until_idle();
        let network = Rc::clone(&fixture.network_thread);
        let signaling = Rc::clone(&fixture.signaling_thread);
        assert!(network.is_running());
        drop(fixture);
        assert!(!network.is_running());
        assert!(!signaling.is_running());
    }
}
