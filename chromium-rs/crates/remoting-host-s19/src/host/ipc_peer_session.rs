// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/ipc_peer_session.{h,cc}`: a peer session whose
//! transport and services run in another process, reached over Mojo.
//!
//! [`IpcPeerSession`] sends the calls of the session to the peer session
//! process through a `mojom::PeerSession` remote. The peer process calls back
//! through the receivers of the session: the transport event handler, the ICE
//! configuration fetcher, the pairing requester, the desktop session requester,
//! and the event handler, which the session passes on to its [`EventHandler`].
//! [`IpcPeerSessionFactory`] launches the peer sessions and asks the daemon for
//! the desktop sessions.
//!
//! ## Typemaps
//!
//! The C++ Mojo bindings convert the C++ types of the session to the Mojo
//! structs with typemaps, in `remoting_mojom_traits.h`. That file is in no
//! crate, so the conversions are the trait [`MojomTypemaps`], which the caller
//! supplies. The class calls exactly those conversions.
//!
//! ## Differences from the C++
//!
//! - The C++ objects are bound to the current sequence. The port runs them on
//!   the task queue that is given to the constructors. Every call that the C++
//!   posts to the sequence is posted to that queue.
//! - A Mojo pipe end is a `Receiver` or a `Remote` here. The receivers of the
//!   session call through a `Weak` pointer to the shared state, so the state is
//!   freed when the session is dropped, as the C++ weak pointers allow.
//! - `AssociatedRemote` and `AssociatedReceiver` are plain `Remote` and
//!   `Receiver` pipes, since the bindings have no associated interfaces.
//! - `ReportBadMessage` closes the pipe that the message came on. The message
//!   text is not kept, since the bindings have no bad message handler.
//! - `PeerSessionFactory::create()` of the trait cannot return null, which the
//!   C++ `Create()` does when a manager is not bound. The inherent
//!   [`IpcPeerSessionFactory::create_session`] has the C++ behaviour. The trait
//!   method returns a session that reports the failure when it is started.
//! - The C++ logs its messages. Those are not ported.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::remoting::host::mojom::chromoting_host_services::ChromotingSessionServices;
use chromium_mojom::remoting::host::mojom::common::{
    ProtocolErrorCode, SessionOptions as MojomSessionOptions,
    SessionPolicies as MojomSessionPolicies, SourceLocation as MojomSourceLocation,
    TransportRoute as MojomTransportRoute,
};
use chromium_mojom::remoting::host::mojom::desktop_session::{
    DesktopEnvironmentOptions as MojomDesktopEnvironmentOptions, DesktopSession,
    DesktopSessionEvents, DesktopSessionManager, DesktopSessionOptions, ScreenResolution,
};
use chromium_mojom::remoting::host::mojom::peer_session::{
    DesktopSessionRequester, IceConfig as MojomIceConfig,
    IceConfigFetcher as MojomIceConfigFetcher, JingleTransportInfo as MojomJingleTransportInfo,
    PairingRequester, PairingResponse as MojomPairingResponse, PeerSession as MojomPeerSession,
    PeerSessionEventHandler, PeerSessionManager, TransportEventHandler,
};
use chromium_proto::remoting::proto::control::PairingResponse;
use components_sync_s6::signaling::jingle_data_structures::JingleTransportInfo;
use remoting_base_s1::errors::ErrorCode;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_base_s2::protocol::ice_config_fetcher::IceConfigFetcher;
use remoting_base_s2::protocol::transport::{Transport, TransportRoute};
use remoting_base_s2::session_options::SessionOptions;
use remoting_base_s2::source_location::SourceLocation;
use remoting_host_s1::base::desktop_environment_options::DesktopEnvironmentOptions;
use remoting_host_s3::peer_session::{
    EventHandler, PeerSession, PeerSessionFactory, RequestPairingCallback,
    RequestPairingOnceCallback, RequestPairingResponseCallback,
};
use remoting_protocol_s1::ice_config::IceConfig;
use remoting_signaling_4::signaling_id_util::split_signaling_id_resource;

/// The conversions between the C++ types of the session and the Mojo structs.
/// See the module documentation.
pub trait MojomTypemaps {
    /// The candidate type of `JingleTransportInfo`.
    type Candidate;

    /// `ErrorCode` to `ProtocolErrorCode`.
    fn error_code_to_mojom(&self, error: ErrorCode) -> ProtocolErrorCode;

    /// `ProtocolErrorCode` to `ErrorCode`. `None` if the value is not valid,
    /// which makes the message invalid.
    fn error_code_from_mojom(&self, error: ProtocolErrorCode) -> Option<ErrorCode>;

    /// `SourceLocation` to the Mojo struct.
    fn source_location_to_mojom(&self, location: &SourceLocation) -> MojomSourceLocation;

    /// The Mojo struct to `SourceLocation`.
    fn source_location_from_mojom(&self, location: &MojomSourceLocation) -> SourceLocation;

    /// `TransportRoute` from the Mojo struct. `None` if the route type is not valid.
    fn transport_route_from_mojom(&self, route: &MojomTransportRoute) -> Option<TransportRoute>;

    /// `DesktopEnvironmentOptions` to the Mojo struct.
    fn desktop_environment_options_to_mojom(
        &self,
        options: &DesktopEnvironmentOptions,
    ) -> MojomDesktopEnvironmentOptions;

    /// `SessionPolicies` to the Mojo struct.
    fn session_policies_to_mojom(&self, policies: &SessionPolicies) -> MojomSessionPolicies;

    /// `SessionOptions` to the Mojo struct.
    fn session_options_to_mojom(&self, options: &SessionOptions) -> MojomSessionOptions;

    /// `IceConfig` to the Mojo struct.
    fn ice_config_to_mojom(&self, config: &IceConfig) -> MojomIceConfig;

    /// `PairingResponse` to the Mojo struct.
    fn pairing_response_to_mojom(&self, response: &PairingResponse) -> MojomPairingResponse;

    /// `JingleTransportInfo` to the Mojo struct.
    fn transport_info_to_mojom(
        &self,
        info: &JingleTransportInfo<Self::Candidate>,
    ) -> MojomJingleTransportInfo;

    /// The Mojo struct to `JingleTransportInfo`. `None` if the struct is not valid.
    fn transport_info_from_mojom(
        &self,
        info: &MojomJingleTransportInfo,
    ) -> Option<JingleTransportInfo<Self::Candidate>>;
}

/// The callback that gets the desktop session of the daemon, for the request of
/// the peer session. `GetDesktopSessionCallback` in C++.
pub type GetDesktopSessionCallback = Rc<
    dyn Fn(
        PendingReceiver<dyn DesktopSession>,
        PendingRemote<dyn DesktopSessionEvents>,
        DesktopSessionOptions,
    ),
>;

/// `send_transport_info_callback`: gives the transport info that the peer sends.
pub type SendTransportInfoCallback<C> = Rc<dyn Fn(Box<JingleTransportInfo<C>>)>;

/// The shared state of a session. The Mojo receivers reach it through `Weak`
/// pointers, so the session owns it.
pub struct SessionState<T: MojomTypemaps> {
    queue: TaskQueue,
    typemaps: Rc<T>,
    /// `event_handler_`: the handler of the session events, set until the
    /// session is closed.
    event_handler: RefCell<Option<Rc<dyn EventHandler>>>,
    /// `remote_`: the peer session process.
    remote: RefCell<Option<Remote<dyn MojomPeerSession>>>,
    /// `event_handler_receiver_`.
    event_handler_receiver: RefCell<Option<Receiver<dyn PeerSessionEventHandler>>>,
    /// `transport_event_handler_receiver_`.
    transport_event_handler_receiver: RefCell<Option<Receiver<dyn TransportEventHandler>>>,
    /// `ice_config_fetcher_receiver_`.
    ice_config_fetcher_receiver: RefCell<Option<Receiver<dyn MojomIceConfigFetcher>>>,
    /// `pairing_requester_receiver_`.
    pairing_requester_receiver: RefCell<Option<Receiver<dyn PairingRequester>>>,
    /// `desktop_session_requester_receiver_`.
    desktop_session_requester_receiver: RefCell<Option<Receiver<dyn DesktopSessionRequester>>>,
    /// `get_desktop_session_callback_`.
    get_desktop_session_callback: GetDesktopSessionCallback,
    /// `ice_config_fetcher_`.
    ice_config_fetcher: RefCell<Box<dyn IceConfigFetcher<IceConfig>>>,
    /// `request_pairing_cb_`, which is taken by the first request.
    request_pairing_cb: RefCell<Option<RequestPairingOnceCallback>>,
    /// `send_transport_info_callback_`.
    send_transport_info_callback: RefCell<Option<SendTransportInfoCallback<T::Candidate>>>,
    /// `desktop_session_options_`: set until the desktop session is requested.
    desktop_session_options: RefCell<Option<DesktopSessionOptions>>,
}

/// Takes a value out of a cell, so that it can be used or dropped after the
/// borrow ends.
fn take_cell<V>(cell: &RefCell<Option<V>>) -> Option<V> {
    cell.borrow_mut().take()
}

impl<T: MojomTypemaps + 'static> SessionState<T> {
    /// `NotifySessionClosed()`: posts `DoNotifySessionClosed` to the queue.
    fn notify_session_closed(
        this: &Rc<Self>,
        error: ErrorCode,
        error_details: String,
        error_location: SourceLocation,
    ) {
        let weak = Rc::downgrade(this);
        this.queue.post(move || {
            if let Some(this) = weak.upgrade() {
                Self::do_notify_session_closed(&this, error, &error_details, &error_location);
            }
        });
    }

    /// `DoNotifySessionClosed()`: closes every receiver, then tells the event
    /// handler, which is no longer set after that.
    fn do_notify_session_closed(
        this: &Rc<Self>,
        error: ErrorCode,
        error_details: &str,
        error_location: &SourceLocation,
    ) {
        // The receivers are dropped after their borrows end, since dropping a
        // pipe end can run its disconnect handler.
        let event_handler_receiver = take_cell(&this.event_handler_receiver);
        let transport_receiver = take_cell(&this.transport_event_handler_receiver);
        let ice_receiver = take_cell(&this.ice_config_fetcher_receiver);
        let pairing_receiver = take_cell(&this.pairing_requester_receiver);
        let desktop_receiver = take_cell(&this.desktop_session_requester_receiver);
        drop(event_handler_receiver);
        drop(transport_receiver);
        drop(ice_receiver);
        drop(pairing_receiver);
        drop(desktop_receiver);
        let options = take_cell(&this.desktop_session_options);
        drop(options);
        let callback = this.send_transport_info_callback.borrow_mut().take();
        drop(callback);
        let handler = this.event_handler.borrow_mut().take();
        if let Some(handler) = handler {
            handler.on_session_closed(error, error_details, error_location);
        }
    }

    /// `OnPeerSessionDisconnected()`.
    fn on_peer_session_disconnected(this: &Rc<Self>) {
        let remote = take_cell(&this.remote);
        drop(remote);
        Self::notify_session_closed(
            this,
            ErrorCode::InvalidState,
            "PeerSession remote dropped unexpectedly.".to_string(),
            remoting_base_s2::source_location_here!(),
        );
    }

    /// `OnEventHandlerDisconnected()`.
    fn on_event_handler_disconnected(this: &Rc<Self>) {
        let receiver = take_cell(&this.event_handler_receiver);
        drop(receiver);
        Self::notify_session_closed(
            this,
            ErrorCode::InvalidState,
            "PeerSessionEventHandler dropped unexpectedly.".to_string(),
            remoting_base_s2::source_location_here!(),
        );
    }

    /// `IpcPeerSession::RequestDesktopSession()`.
    fn request_desktop_session(
        &self,
        control_receiver: PendingReceiver<dyn DesktopSession>,
        events_remote: PendingRemote<dyn DesktopSessionEvents>,
        screen_resolution: ScreenResolution,
    ) {
        let options = take_cell(&self.desktop_session_options);
        let Some(mut options) = options else {
            // A bad message: the pipe closes, as ReportBadMessage does in C++.
            let receiver = take_cell(&self.desktop_session_requester_receiver);
            drop(receiver);
            return;
        };
        options.screen_resolution = screen_resolution;
        let callback = self.get_desktop_session_callback.clone();
        callback(control_receiver, events_remote, options);
    }

    /// `IpcPeerSession::GetIceConfig()`.
    fn get_ice_config(&self, callback: Box<dyn FnOnce(Option<MojomIceConfig>)>) {
        let typemaps = self.typemaps.clone();
        self.ice_config_fetcher
            .borrow_mut()
            .get_ice_config(Box::new(move |config: Option<IceConfig>| {
                callback(config.map(|config| typemaps.ice_config_to_mojom(&config)));
            }));
    }

    /// `IpcPeerSession::RequestPairing()`.
    fn request_pairing(
        &self,
        client_name: String,
        callback: Box<dyn FnOnce(Option<MojomPairingResponse>)>,
    ) {
        // Pairing can be requested once per connection, so the callback is taken.
        let request = take_cell(&self.request_pairing_cb);
        let Some(request) = request else {
            callback(None);
            return;
        };
        let typemaps = self.typemaps.clone();
        let respond: RequestPairingResponseCallback =
            Box::new(move |response: Option<PairingResponse>| {
                callback(response.map(|response| typemaps.pairing_response_to_mojom(&response)));
            });
        request(&client_name, respond);
    }

    /// `IpcPeerSession::SendTransportInfo()`.
    fn send_transport_info(&self, info: MojomJingleTransportInfo) -> bool {
        // The conversion comes first: a message that does not convert is
        // rejected even when no callback is set, as the C++ typemap does.
        let Some(info) = self.typemaps.transport_info_from_mojom(&info) else {
            return false;
        };
        let callback = self.send_transport_info_callback.borrow().clone();
        if let Some(callback) = callback {
            callback(Box::new(info));
        }
        true
    }
}

/// `IpcPeerSession`: the peer session that runs in another process.
pub struct IpcPeerSession<T: MojomTypemaps + 'static> {
    state: Rc<SessionState<T>>,
}

impl<T: MojomTypemaps + 'static> IpcPeerSession<T> {
    /// `IpcPeerSession(peer_session_remote, get_desktop_session_callback,
    /// ice_config_fetcher, request_pairing_cb)`. `peer_session_remote` may be
    /// unbound, which the session reports when it is started.
    ///
    /// # Panics
    ///
    /// Panics if `ice_config_fetcher` is not set, which the C++ `CHECK`s too.
    pub fn new(
        queue: TaskQueue,
        typemaps: Rc<T>,
        peer_session_remote: Option<PendingRemote<dyn MojomPeerSession>>,
        get_desktop_session_callback: GetDesktopSessionCallback,
        ice_config_fetcher: Box<dyn IceConfigFetcher<IceConfig>>,
        request_pairing_cb: Option<RequestPairingOnceCallback>,
    ) -> Self {
        let state = Rc::new(SessionState {
            queue,
            typemaps,
            event_handler: RefCell::new(None),
            remote: RefCell::new(None),
            event_handler_receiver: RefCell::new(None),
            transport_event_handler_receiver: RefCell::new(None),
            ice_config_fetcher_receiver: RefCell::new(None),
            pairing_requester_receiver: RefCell::new(None),
            desktop_session_requester_receiver: RefCell::new(None),
            get_desktop_session_callback,
            ice_config_fetcher: RefCell::new(ice_config_fetcher),
            request_pairing_cb: RefCell::new(request_pairing_cb),
            send_transport_info_callback: RefCell::new(None),
            desktop_session_options: RefCell::new(None),
        });
        if let Some(peer_session_remote) = peer_session_remote {
            let remote = peer_session_remote.bind();
            let weak = Rc::downgrade(&state);
            remote.set_disconnect_handler(move || {
                if let Some(state) = weak.upgrade() {
                    SessionState::on_peer_session_disconnected(&state);
                }
            });
            *state.remote.borrow_mut() = Some(remote);
        }
        Self { state }
    }

    /// Makes a receiver of `pending`, bound to `target`, and keeps it in `slot`.
    /// Returns the remote end for the peer.
    fn bind_new_pipe<I: ?Sized + 'static>(
        queue: &TaskQueue,
        target: Rc<I>,
    ) -> (PendingRemote<I>, Receiver<I>) {
        let (remote, receiver) = bindings::pipe::<I>(queue);
        (remote, receiver.bind(target))
    }
}

impl<T: MojomTypemaps + 'static> PeerSession for IpcPeerSession<T> {
    type TransportInfo = JingleTransportInfo<T::Candidate>;

    /// `Start(event_handler, client_jid, desktop_environment_options,
    /// session_policies, session_options)`.
    fn start(
        &mut self,
        event_handler: Rc<dyn EventHandler>,
        client_jid: &str,
        desktop_environment_options: &DesktopEnvironmentOptions,
        session_policies: &SessionPolicies,
        session_options: &SessionOptions,
    ) {
        let state = self.state.clone();
        *state.event_handler.borrow_mut() = Some(event_handler.clone());
        if state.remote.borrow().is_none() {
            // The remote is not bound, which the C++ reports as an invalid state.
            SessionState::notify_session_closed(
                &state,
                ErrorCode::InvalidState,
                "PeerSession remote is not bound.".to_string(),
                remoting_base_s2::source_location_here!(),
            );
            return;
        }

        let mut options = DesktopSessionOptions {
            screen_resolution: ScreenResolution::default(),
            curtain_required: false,
            terminate_local_session: false,
            required_username: String::new(),
            client_id: String::new(),
        };
        split_signaling_id_resource(client_jid, Some(&mut options.client_id), None);
        options.curtain_required = desktop_environment_options.enable_curtaining();
        // Linux only.
        options.terminate_local_session = session_options.terminate_local_session.unwrap_or(false);
        *state.desktop_session_options.borrow_mut() = Some(options);

        let (requester_remote, requester_receiver) =
            Self::bind_new_pipe::<dyn DesktopSessionRequester>(
                &state.queue,
                Rc::new(DesktopSessionRequesterAdapter {
                    state: Rc::downgrade(&state),
                }),
            );
        *state.desktop_session_requester_receiver.borrow_mut() = Some(requester_receiver);

        let (event_remote, event_receiver) = Self::bind_new_pipe::<dyn PeerSessionEventHandler>(
            &state.queue,
            Rc::new(EventHandlerBridge {
                handler: event_handler,
                typemaps: state.typemaps.clone(),
                state: Rc::downgrade(&state),
            }),
        );
        {
            let weak = Rc::downgrade(&state);
            event_receiver.set_disconnect_handler(move || {
                if let Some(state) = weak.upgrade() {
                    SessionState::on_event_handler_disconnected(&state);
                }
            });
        }
        *state.event_handler_receiver.borrow_mut() = Some(event_receiver);

        let (ice_remote, ice_receiver) = Self::bind_new_pipe::<dyn MojomIceConfigFetcher>(
            &state.queue,
            Rc::new(IceConfigFetcherAdapter {
                state: Rc::downgrade(&state),
            }),
        );
        *state.ice_config_fetcher_receiver.borrow_mut() = Some(ice_receiver);

        let (pairing_remote, pairing_receiver) = Self::bind_new_pipe::<dyn PairingRequester>(
            &state.queue,
            Rc::new(PairingRequesterAdapter {
                state: Rc::downgrade(&state),
            }),
        );
        *state.pairing_requester_receiver.borrow_mut() = Some(pairing_receiver);

        let typemaps = &state.typemaps;
        let mojom_environment =
            typemaps.desktop_environment_options_to_mojom(desktop_environment_options);
        let mojom_policies = typemaps.session_policies_to_mojom(session_policies);
        let mojom_options = typemaps.session_options_to_mojom(session_options);
        let client_jid = client_jid.to_string();
        let remote_guard = state.remote.borrow();
        if let Some(remote) = remote_guard.as_ref() {
            remote.call(move |peer| {
                peer.start(
                    client_jid,
                    event_remote,
                    requester_remote,
                    ice_remote,
                    pairing_remote,
                    mojom_environment,
                    mojom_policies,
                    mojom_options,
                );
            });
        }
    }

    /// `DisconnectSession(error, error_details, error_location)`.
    fn disconnect_session(
        &mut self,
        error: ErrorCode,
        error_details: &str,
        error_location: &SourceLocation,
    ) {
        let state = self.state.clone();
        if state.remote.borrow().is_none() {
            SessionState::notify_session_closed(
                &state,
                error,
                error_details.to_string(),
                error_location.clone(),
            );
            return;
        }
        let mojom_error = state.typemaps.error_code_to_mojom(error);
        let mojom_location = state.typemaps.source_location_to_mojom(error_location);
        let details = error_details.to_string();
        let remote_guard = state.remote.borrow();
        if let Some(remote) = remote_guard.as_ref() {
            remote.call(move |peer| peer.disconnect_session(mojom_error, details, mojom_location));
        }
    }

    /// `OnSessionServicesClientConnected()`. The C++ never calls this on an
    /// `IpcPeerSession`, since the daemon connects the services client directly,
    /// so it is `NOTREACHED()`.
    fn on_session_services_client_connected(
        &mut self,
        _receiver: PendingReceiver<dyn ChromotingSessionServices>,
    ) {
        // The C++ `NOTREACHED()`: in a release build nothing happens, and the
        // receiver is dropped, which closes its pipe.
    }

    /// `transport()`: this object is the transport.
    fn transport(&mut self) -> Option<&mut dyn Transport<TransportInfo = Self::TransportInfo>> {
        Some(self)
    }
}

impl<T: MojomTypemaps + 'static> Transport for IpcPeerSession<T> {
    type TransportInfo = JingleTransportInfo<T::Candidate>;

    /// `Start(auth_key, send_transport_info_callback)`.
    fn start(
        &mut self,
        auth_key: &str,
        send_transport_info_callback: Rc<dyn Fn(Box<JingleTransportInfo<T::Candidate>>)>,
    ) {
        let state = self.state.clone();
        *state.send_transport_info_callback.borrow_mut() = Some(send_transport_info_callback);
        if state.remote.borrow().is_none() {
            return;
        }
        // Rebinds the receiver: the old pipe closes first.
        let old = take_cell(&state.transport_event_handler_receiver);
        drop(old);
        let (remote, receiver) = Self::bind_new_pipe::<dyn TransportEventHandler>(
            &state.queue,
            Rc::new(TransportEventHandlerAdapter {
                state: Rc::downgrade(&state),
            }),
        );
        *state.transport_event_handler_receiver.borrow_mut() = Some(receiver);
        let auth_key = auth_key.to_string();
        let peer_guard = state.remote.borrow();
        if let Some(peer) = peer_guard.as_ref() {
            peer.call(move |peer| peer.start_transport(auth_key, remote));
        }
    }

    /// `ProcessTransportInfo(transport_info)`. Always returns true, as the C++
    /// does, even when there is no remote.
    fn process_transport_info(
        &mut self,
        transport_info: &JingleTransportInfo<T::Candidate>,
    ) -> bool {
        let state = self.state.clone();
        let remote_guard = state.remote.borrow();
        if let Some(remote) = remote_guard.as_ref() {
            let mojom_info = state.typemaps.transport_info_to_mojom(transport_info);
            remote.call(move |peer| peer.process_transport_info(mojom_info));
        }
        true
    }
}

/// The `TransportEventHandler` receiver of a session. It holds a `Weak` pointer.
struct TransportEventHandlerAdapter<T: MojomTypemaps> {
    state: Weak<SessionState<T>>,
}

impl<T: MojomTypemaps + 'static> TransportEventHandler for TransportEventHandlerAdapter<T> {
    /// `SendTransportInfo(transport_info)`. A message that does not convert
    /// closes the pipe, as the C++ bindings do.
    fn send_transport_info(&self, transport_info: MojomJingleTransportInfo) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        if !state.send_transport_info(transport_info) {
            let receiver = take_cell(&state.transport_event_handler_receiver);
            drop(receiver);
        }
    }
}

/// The `IceConfigFetcher` receiver of a session.
struct IceConfigFetcherAdapter<T: MojomTypemaps> {
    state: Weak<SessionState<T>>,
}

impl<T: MojomTypemaps + 'static> MojomIceConfigFetcher for IceConfigFetcherAdapter<T> {
    /// `GetIceConfig(callback)`.
    fn get_ice_config(&self, callback: Box<dyn FnOnce(Option<MojomIceConfig>)>) {
        if let Some(state) = self.state.upgrade() {
            state.get_ice_config(callback);
        }
    }
}

/// The `PairingRequester` receiver of a session.
struct PairingRequesterAdapter<T: MojomTypemaps> {
    state: Weak<SessionState<T>>,
}

impl<T: MojomTypemaps + 'static> PairingRequester for PairingRequesterAdapter<T> {
    /// `RequestPairing(client_name, callback)`.
    fn request_pairing(
        &self,
        client_name: String,
        callback: Box<dyn FnOnce(Option<MojomPairingResponse>)>,
    ) {
        if let Some(state) = self.state.upgrade() {
            state.request_pairing(client_name, callback);
        }
    }
}

/// The `DesktopSessionRequester` receiver of a session.
struct DesktopSessionRequesterAdapter<T: MojomTypemaps> {
    state: Weak<SessionState<T>>,
}

impl<T: MojomTypemaps + 'static> DesktopSessionRequester for DesktopSessionRequesterAdapter<T> {
    /// `RequestDesktopSession(control_receiver, events_remote, screen_resolution)`.
    fn request_desktop_session(
        &self,
        control_receiver: PendingReceiver<dyn DesktopSession>,
        events_remote: PendingRemote<dyn DesktopSessionEvents>,
        screen_resolution: ScreenResolution,
    ) {
        if let Some(state) = self.state.upgrade() {
            state.request_desktop_session(control_receiver, events_remote, screen_resolution);
        }
    }
}

/// The `PeerSessionEventHandler` receiver of a session. It passes the events to
/// the handler of the session, after converting them.
struct EventHandlerBridge<T: MojomTypemaps> {
    handler: Rc<dyn EventHandler>,
    typemaps: Rc<T>,
    state: Weak<SessionState<T>>,
}

impl<T: MojomTypemaps + 'static> EventHandlerBridge<T> {
    /// Closes the event handler pipe, for a message that does not convert.
    fn bad_message(&self) {
        if let Some(state) = self.state.upgrade() {
            let receiver = take_cell(&state.event_handler_receiver);
            drop(receiver);
        }
    }
}

impl<T: MojomTypemaps + 'static> PeerSessionEventHandler for EventHandlerBridge<T> {
    fn on_session_channels_connected(&self) {
        self.handler.on_session_channels_connected();
    }

    fn on_session_closed(
        &self,
        error: ProtocolErrorCode,
        error_details: String,
        error_location: MojomSourceLocation,
    ) {
        let Some(error) = self.typemaps.error_code_from_mojom(error) else {
            self.bad_message();
            return;
        };
        let location = self.typemaps.source_location_from_mojom(&error_location);
        self.handler
            .on_session_closed(error, &error_details, &location);
    }

    fn on_session_route_change(&self, channel_name: String, route: MojomTransportRoute) {
        let Some(route) = self.typemaps.transport_route_from_mojom(&route) else {
            self.bad_message();
            return;
        };
        self.handler.on_session_route_change(&channel_name, &route);
    }
}

/// The inner state of a factory. The callbacks it gives out hold a `Weak`.
struct FactoryState<T: MojomTypemaps> {
    queue: TaskQueue,
    typemaps: Rc<T>,
    /// If set to a non-empty value, the login user of the desktop session must
    /// match it.
    required_username: String,
    pending_peer_session_manager: Option<PendingRemote<dyn PeerSessionManager>>,
    pending_desktop_session_manager: Option<PendingRemote<dyn DesktopSessionManager>>,
    peer_session_manager: Option<Remote<dyn PeerSessionManager>>,
    desktop_session_manager: Option<Remote<dyn DesktopSessionManager>>,
    get_ice_config_fetcher_cb: Rc<dyn Fn() -> Box<dyn IceConfigFetcher<IceConfig>>>,
    request_pairing_cb: Option<RequestPairingCallback>,
}

/// `IpcPeerSessionFactory`: creates the peer sessions, and gives out the
/// desktop sessions through the daemon.
pub struct IpcPeerSessionFactory<T: MojomTypemaps + 'static> {
    state: Rc<RefCell<FactoryState<T>>>,
}

impl<T: MojomTypemaps + 'static> IpcPeerSessionFactory<T> {
    /// `IpcPeerSessionFactory(peer_session_manager, desktop_session_manager,
    /// get_ice_config_fetcher_cb)`. The managers are bound on first use.
    pub fn new(
        queue: TaskQueue,
        typemaps: Rc<T>,
        peer_session_manager: PendingRemote<dyn PeerSessionManager>,
        desktop_session_manager: PendingRemote<dyn DesktopSessionManager>,
        get_ice_config_fetcher_cb: Rc<dyn Fn() -> Box<dyn IceConfigFetcher<IceConfig>>>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(FactoryState {
                queue,
                typemaps,
                required_username: String::new(),
                pending_peer_session_manager: Some(peer_session_manager),
                pending_desktop_session_manager: Some(desktop_session_manager),
                peer_session_manager: None,
                desktop_session_manager: None,
                get_ice_config_fetcher_cb,
                request_pairing_cb: None,
            })),
        }
    }

    /// `SetRequiredUsername(username)`.
    pub fn set_required_username(&mut self, username: &str) {
        self.state.borrow_mut().required_username = username.to_string();
    }

    /// `EnsureBound()`: binds the pending managers, once.
    fn ensure_bound(state: &Rc<RefCell<FactoryState<T>>>) {
        let pending_peer = state.borrow_mut().pending_peer_session_manager.take();
        if let Some(pending) = pending_peer {
            let remote = pending.bind();
            let weak = Rc::downgrade(state);
            if remote.is_connected() {
                remote.set_disconnect_handler(move || {
                    if let Some(state) = weak.upgrade() {
                        Self::on_peer_session_manager_disconnected(&state);
                    }
                });
                state.borrow_mut().peer_session_manager = Some(remote);
            }
        }
        let pending_desktop = state.borrow_mut().pending_desktop_session_manager.take();
        if let Some(pending) = pending_desktop {
            let remote = pending.bind();
            let weak = Rc::downgrade(state);
            if remote.is_connected() {
                remote.set_disconnect_handler(move || {
                    if let Some(state) = weak.upgrade() {
                        Self::on_desktop_session_manager_disconnected(&state);
                    }
                });
                state.borrow_mut().desktop_session_manager = Some(remote);
            }
        }
    }

    /// `OnPeerSessionManagerDisconnected()`: forgets the manager. A new one is
    /// bound by the next `EnsureBound()`.
    fn on_peer_session_manager_disconnected(state: &Rc<RefCell<FactoryState<T>>>) {
        let remote = state.borrow_mut().peer_session_manager.take();
        drop(remote);
    }

    /// `OnDesktopSessionManagerDisconnected()`: forgets the manager.
    fn on_desktop_session_manager_disconnected(state: &Rc<RefCell<FactoryState<T>>>) {
        let remote = state.borrow_mut().desktop_session_manager.take();
        drop(remote);
    }

    /// `GetDesktopSession(control_receiver, events_remote, options)`: sends the
    /// request to the daemon.
    fn get_desktop_session(
        state: &Rc<RefCell<FactoryState<T>>>,
        control_receiver: PendingReceiver<dyn DesktopSession>,
        events_remote: PendingRemote<dyn DesktopSessionEvents>,
        mut options: DesktopSessionOptions,
    ) {
        Self::ensure_bound(state);
        let manager = state.borrow().desktop_session_manager.is_some();
        if !manager {
            // The receiver and the remote are dropped, which closes their pipes.
            return;
        }
        options.required_username = state.borrow().required_username.clone();
        if let Some(manager) = state.borrow().desktop_session_manager.as_ref() {
            manager.call(move |manager| {
                manager.get_desktop_session(control_receiver, events_remote, options);
            });
        }
    }

    /// `Create()`. Returns `None` when a manager is not bound, as the C++ does
    /// with null.
    pub fn create_session(&mut self) -> Option<IpcPeerSession<T>> {
        let state = self.state.clone();
        Self::ensure_bound(&state);
        let peer_bound = state.borrow().peer_session_manager.is_some();
        if !peer_bound {
            return None;
        }
        let desktop_bound = state.borrow().desktop_session_manager.is_some();
        if !desktop_bound {
            return None;
        }
        let ice_config_fetcher = (state.borrow().get_ice_config_fetcher_cb)();

        let (pending_remote, pending_receiver) =
            bindings::pipe::<dyn MojomPeerSession>(&state.borrow().queue);
        if let Some(manager) = state.borrow().peer_session_manager.as_ref() {
            manager.call(move |manager| manager.launch_peer_session(pending_receiver));
        }

        let weak = Rc::downgrade(&state);
        let get_desktop_session: GetDesktopSessionCallback =
            Rc::new(move |control_receiver, events_remote, options| {
                if let Some(state) = weak.upgrade() {
                    Self::get_desktop_session(&state, control_receiver, events_remote, options);
                }
            });
        let request_pairing: Option<RequestPairingOnceCallback> = state
            .borrow()
            .request_pairing_cb
            .clone()
            .map(|cb| -> RequestPairingOnceCallback {
                Box::new(
                    move |client_name: &str, respond: RequestPairingResponseCallback| {
                        cb(client_name, respond);
                    },
                )
            });
        let queue = state.borrow().queue.clone();
        let typemaps = state.borrow().typemaps.clone();
        Some(IpcPeerSession::new(
            queue,
            typemaps,
            Some(pending_remote),
            get_desktop_session,
            ice_config_fetcher,
            request_pairing,
        ))
    }
}

/// The session that the trait gives when the C++ `Create()` would return null.
/// Starting it reports that the session could not be created.
pub struct UnboundPeerSession<C> {
    candidate: std::marker::PhantomData<C>,
}

impl<C> UnboundPeerSession<C> {
    fn new() -> Self {
        Self {
            candidate: std::marker::PhantomData,
        }
    }
}

impl<C: 'static> PeerSession for UnboundPeerSession<C> {
    type TransportInfo = JingleTransportInfo<C>;

    fn start(
        &mut self,
        event_handler: Rc<dyn EventHandler>,
        _client_jid: &str,
        _desktop_environment_options: &DesktopEnvironmentOptions,
        _session_policies: &SessionPolicies,
        _session_options: &SessionOptions,
    ) {
        event_handler.on_session_closed(
            ErrorCode::InvalidState,
            "PeerSession could not be created.",
            &remoting_base_s2::source_location_here!(),
        );
    }

    fn disconnect_session(
        &mut self,
        _error: ErrorCode,
        _error_details: &str,
        _error_location: &SourceLocation,
    ) {
    }

    fn on_session_services_client_connected(
        &mut self,
        _receiver: PendingReceiver<dyn ChromotingSessionServices>,
    ) {
    }

    fn transport(&mut self) -> Option<&mut dyn Transport<TransportInfo = Self::TransportInfo>> {
        None
    }
}

impl<T: MojomTypemaps + 'static> PeerSessionFactory for IpcPeerSessionFactory<T> {
    type TransportInfo = JingleTransportInfo<T::Candidate>;

    /// `Create()`. See [`IpcPeerSessionFactory::create_session`] for the null
    /// case, which this returns as [`UnboundPeerSession`].
    fn create(&mut self) -> Box<dyn PeerSession<TransportInfo = Self::TransportInfo>> {
        match self.create_session() {
            Some(session) => Box::new(session),
            None => Box::new(UnboundPeerSession::<T::Candidate>::new()),
        }
    }

    /// `set_request_pairing_callback(request_pairing_cb)`.
    fn set_request_pairing_callback(&mut self, request_pairing_cb: RequestPairingCallback) {
        self.state.borrow_mut().request_pairing_cb = Some(request_pairing_cb);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromium_mojom::bindings::pipe;
    use chromium_mojom::remoting::host::mojom::common::{
        ProtocolErrorCode as MojomError, TransportRoute as MojomRoute,
    };
    use chromium_mojom::remoting::host::mojom::desktop_session::DesktopEnvironmentOptions as MojomEnv;
    use chromium_mojom::remoting::host::mojom::peer_session::PeerSession as MojomPeerSessionTrait;
    use chromium_mojom::remoting::host::mojom::webrtc_types::{
        DesktopSize, DesktopVector, WebrtcCandidate, WebrtcRelayServerConfig, WebrtcSocketAddress,
    };
    use chromium_proto::remoting::proto::control::PairingResponse as ProtoPairing;
    use components_sync_s6::signaling::jingle_data_structures::NamedCandidate;
    use remoting_base_s2::protocol::ice_config_fetcher::IceConfigFetcher as FetcherTrait;
    use remoting_protocol_s1::ice_config::{ProtocolType, RelayServerConfig, SocketAddress};

    /// The conversions of the test. They cover the fields that the tests use.
    /// The tests send no session description and no route, so those are not
    /// converted. The C++ typemaps are in `remoting_mojom_traits.h`.
    struct TestTypemaps;

    impl MojomTypemaps for TestTypemaps {
        type Candidate = WebrtcCandidate;

        fn error_code_to_mojom(&self, error: ErrorCode) -> MojomError {
            match error {
                ErrorCode::Ok => MojomError::kOk,
                ErrorCode::InvalidState => MojomError::kInvalidState,
                _ => MojomError::kUnknownError,
            }
        }

        fn error_code_from_mojom(&self, error: MojomError) -> Option<ErrorCode> {
            match error {
                MojomError::kOk => Some(ErrorCode::Ok),
                MojomError::kInvalidState => Some(ErrorCode::InvalidState),
                _ => None,
            }
        }

        fn source_location_to_mojom(&self, location: &SourceLocation) -> MojomSourceLocation {
            MojomSourceLocation {
                function_name: location.function_name().map(str::to_string),
                file_name: location.file_name().map(str::to_string),
                line_number: 0,
            }
        }

        fn source_location_from_mojom(&self, _location: &MojomSourceLocation) -> SourceLocation {
            // The tests never send a location from the peer.
            SourceLocation::default()
        }

        fn transport_route_from_mojom(&self, _route: &MojomRoute) -> Option<TransportRoute> {
            // The tests never send a route from the peer.
            None
        }

        fn desktop_environment_options_to_mojom(
            &self,
            options: &DesktopEnvironmentOptions,
        ) -> MojomEnv {
            MojomEnv {
                enable_curtaining: options.enable_curtaining(),
                enable_privacy_overlay: options.enable_privacy_overlay(),
                ..Default::default()
            }
        }

        fn session_policies_to_mojom(&self, policies: &SessionPolicies) -> MojomSessionPolicies {
            MojomSessionPolicies {
                clipboard_size_bytes: policies.clipboard_size_bytes.map(|v| v as u64),
                allow_file_transfer: policies.allow_file_transfer,
                ..Default::default()
            }
        }

        fn session_options_to_mojom(&self, options: &SessionOptions) -> MojomSessionOptions {
            MojomSessionOptions {
                detect_updated_region: options.detect_updated_region,
                disable_udp: options.disable_udp,
                ..Default::default()
            }
        }

        fn ice_config_to_mojom(&self, config: &IceConfig) -> MojomIceConfig {
            MojomIceConfig {
                expiration_time: config.expiration_time,
                stun_servers: config
                    .stun_servers
                    .iter()
                    .map(|server| WebrtcSocketAddress {
                        hostname: server.host.clone(),
                        port: server.port as u16,
                    })
                    .collect(),
                turn_servers: config
                    .turn_servers
                    .iter()
                    .map(|server| WebrtcRelayServerConfig {
                        username: server.username.clone(),
                        password: server.password.clone(),
                        ..Default::default()
                    })
                    .collect(),
                max_bitrate_kbps: config.max_bitrate_kbps,
            }
        }

        fn pairing_response_to_mojom(&self, response: &ProtoPairing) -> MojomPairingResponse {
            MojomPairingResponse {
                client_id: response.client_id.clone().unwrap_or_default(),
                shared_secret: response.shared_secret.clone().unwrap_or_default(),
            }
        }

        fn transport_info_to_mojom(
            &self,
            info: &JingleTransportInfo<WebrtcCandidate>,
        ) -> MojomJingleTransportInfo {
            MojomJingleTransportInfo {
                candidates: info
                    .candidates
                    .iter()
                    .map(|c| MojomNamedCandidate {
                        sdp_mid: c.name.clone(),
                        sdp_m_line_index: c.sdp_m_line_index,
                        candidate: c.candidate.clone(),
                    })
                    .collect(),
                session_description: None,
            }
        }

        fn transport_info_from_mojom(
            &self,
            info: &MojomJingleTransportInfo,
        ) -> Option<JingleTransportInfo<WebrtcCandidate>> {
            if info.session_description.is_some() {
                return None;
            }
            Some(JingleTransportInfo {
                candidates: info
                    .candidates
                    .iter()
                    .map(|c| NamedCandidate {
                        name: c.sdp_mid.clone(),
                        candidate: c.candidate.clone(),
                        sdp_m_line_index: c.sdp_m_line_index,
                    })
                    .collect(),
                session_description: None,
            })
        }
    }

    use chromium_mojom::remoting::host::mojom::common::SessionOptions as MojomSessionOptions;
    use chromium_mojom::remoting::host::mojom::common::SessionPolicies as MojomSessionPolicies;
    use chromium_mojom::remoting::host::mojom::common::SourceLocation as MojomSourceLocation;
    use chromium_mojom::remoting::host::mojom::peer_session::IceConfig as MojomIceConfig;
    use chromium_mojom::remoting::host::mojom::peer_session::PairingResponse as MojomPairingResponse;
    use chromium_mojom::remoting::host::mojom::peer_session::{
        JingleTransportInfo as MojomJingleTransportInfo, NamedCandidate as MojomNamedCandidate,
    };

    /// The ICE config fetcher of the tests: it always gives its config.
    struct FakeIceConfigFetcher(IceConfig);

    impl FetcherTrait<IceConfig> for FakeIceConfigFetcher {
        fn get_ice_config(&mut self, callback: Box<dyn FnOnce(Option<IceConfig>)>) {
            callback(Some(self.0.clone()));
        }
    }

    fn fetcher(config: IceConfig) -> Box<dyn FetcherTrait<IceConfig>> {
        Box::new(FakeIceConfigFetcher(config))
    }

    /// The peer session process of the tests. It keeps what it is sent.
    #[derive(Default)]
    struct FakePeerSession {
        start_calls: Cell<u32>,
        start_transport_calls: Cell<u32>,
        process_transport_info_calls: Cell<u32>,
        last_client_jid: RefCell<String>,
        last_auth_key: RefCell<String>,
        last_transport_info: RefCell<Option<MojomJingleTransportInfo>>,
        last_policies: RefCell<Option<MojomSessionPolicies>>,
        last_options: RefCell<Option<MojomSessionOptions>>,
        event_handler: RefCell<Option<Remote<dyn PeerSessionEventHandler>>>,
        requester: RefCell<Option<Remote<dyn DesktopSessionRequester>>>,
        ice_fetcher: RefCell<Option<Remote<dyn MojomIceConfigFetcher>>>,
        pairing: RefCell<Option<Remote<dyn PairingRequester>>>,
        transport_handler: RefCell<Option<Remote<dyn TransportEventHandler>>>,
    }

    impl MojomPeerSessionTrait for FakePeerSession {
        fn start(
            &self,
            client_jid: String,
            event_handler: PendingRemote<dyn PeerSessionEventHandler>,
            desktop_session_requester: PendingRemote<dyn DesktopSessionRequester>,
            ice_config_fetcher: PendingRemote<dyn MojomIceConfigFetcher>,
            pairing_requester: PendingRemote<dyn PairingRequester>,
            _environment: MojomEnv,
            session_policies: MojomSessionPolicies,
            session_options: MojomSessionOptions,
        ) {
            self.start_calls.set(self.start_calls.get() + 1);
            *self.event_handler.borrow_mut() = Some(event_handler.bind());
            *self.requester.borrow_mut() = Some(desktop_session_requester.bind());
            *self.ice_fetcher.borrow_mut() = Some(ice_config_fetcher.bind());
            *self.pairing.borrow_mut() = Some(pairing_requester.bind());
            *self.last_client_jid.borrow_mut() = client_jid;
            *self.last_policies.borrow_mut() = Some(session_policies);
            *self.last_options.borrow_mut() = Some(session_options);
        }

        fn start_transport(
            &self,
            auth_key: String,
            transport_event_handler: PendingRemote<dyn TransportEventHandler>,
        ) {
            self.start_transport_calls
                .set(self.start_transport_calls.get() + 1);
            *self.last_auth_key.borrow_mut() = auth_key;
            *self.transport_handler.borrow_mut() = Some(transport_event_handler.bind());
        }

        fn process_transport_info(&self, transport_info: MojomJingleTransportInfo) {
            self.process_transport_info_calls
                .set(self.process_transport_info_calls.get() + 1);
            *self.last_transport_info.borrow_mut() = Some(transport_info);
        }

        fn disconnect_session(
            &self,
            _error: MojomError,
            _details: String,
            _location: MojomSourceLocation,
        ) {
        }
    }

    /// The peer session manager of the tests. It keeps the receiver it is sent.
    #[derive(Default)]
    struct FakePeerSessionManager {
        launch_calls: Cell<u32>,
        last_receiver: RefCell<Option<PendingReceiver<dyn MojomPeerSessionTrait>>>,
    }

    impl PeerSessionManager for FakePeerSessionManager {
        fn launch_peer_session(&self, receiver: PendingReceiver<dyn MojomPeerSessionTrait>) {
            self.launch_calls.set(self.launch_calls.get() + 1);
            *self.last_receiver.borrow_mut() = Some(receiver);
        }
    }

    /// The desktop session manager of the tests. It keeps the options it is sent.
    #[derive(Default)]
    struct FakeDesktopSessionManager {
        calls: Cell<u32>,
        last_options: RefCell<Option<DesktopSessionOptions>>,
    }

    impl DesktopSessionManager for FakeDesktopSessionManager {
        fn get_desktop_session(
            &self,
            _control_receiver: PendingReceiver<dyn DesktopSession>,
            _events_remote: PendingRemote<dyn DesktopSessionEvents>,
            options: DesktopSessionOptions,
        ) {
            self.calls.set(self.calls.get() + 1);
            *self.last_options.borrow_mut() = Some(options);
        }
    }

    /// The event handler of the session, which keeps the close it is told.
    #[derive(Default)]
    struct MockEventHandler {
        closed: RefCell<Option<(ErrorCode, String)>>,
    }

    impl EventHandler for MockEventHandler {
        fn on_session_channels_connected(&self) {}

        fn on_session_closed(
            &self,
            error: ErrorCode,
            error_details: &str,
            _error_location: &SourceLocation,
        ) {
            *self.closed.borrow_mut() = Some((error, error_details.to_string()));
        }

        fn on_session_route_change(&self, _channel_name: &str, _route: &TransportRoute) {}
    }

    /// A pending remote whose receiver is already closed: a null remote.
    fn null_remote<I: ?Sized + 'static>(queue: &TaskQueue) -> PendingRemote<I> {
        let (remote, receiver) = pipe::<I>(queue);
        drop(receiver);
        remote
    }

    /// The fake peer session process, bound to the pipe of the session.
    struct Peer {
        fake: Rc<FakePeerSession>,
        receiver: Receiver<dyn MojomPeerSessionTrait>,
    }

    /// Makes a session with a fake peer process, and returns the process end.
    fn session_with_peer(
        queue: &TaskQueue,
        desktop_cb: GetDesktopSessionCallback,
        config: IceConfig,
        pairing: Option<RequestPairingOnceCallback>,
    ) -> (IpcPeerSession<TestTypemaps>, Peer) {
        let (remote, pending_receiver) = pipe::<dyn MojomPeerSessionTrait>(queue);
        let fake = Rc::new(FakePeerSession::default());
        let receiver = pending_receiver.bind(fake.clone());
        let session = IpcPeerSession::new(
            queue.clone(),
            Rc::new(TestTypemaps),
            Some(remote),
            desktop_cb,
            fetcher(config),
            pairing,
        );
        (session, Peer { fake, receiver })
    }

    fn no_desktop_cb() -> GetDesktopSessionCallback {
        Rc::new(|_, _, _| {})
    }

    /// The pipe ends that a peer keeps alive after it asks for a desktop session.
    type KeptEnds = (
        PendingRemote<dyn DesktopSession>,
        PendingReceiver<dyn DesktopSessionEvents>,
    );

    /// Asks the session for a desktop session, as the peer process does. The
    /// ends that the session does not get are returned, so the test keeps them.
    fn request_desktop(
        queue: &TaskQueue,
        fake: &FakePeerSession,
        resolution: ScreenResolution,
    ) -> KeptEnds {
        let (control_remote, control_receiver) = pipe::<dyn DesktopSession>(queue);
        let (events_remote, events_receiver) = pipe::<dyn DesktopSessionEvents>(queue);
        if let Some(requester) = fake.requester.borrow().as_ref() {
            requester.call(move |r| {
                r.request_desktop_session(control_receiver, events_remote, resolution)
            });
        }
        (control_remote, events_receiver)
    }

    /// The `webrtc::Candidate` of the tests: `Candidate(1, "udp", 192.168.1.10:5000,
    /// 2130706431, "user", "pass", kHost, 0, "found1", 0, 0)`.
    fn test_candidate() -> WebrtcCandidate {
        WebrtcCandidate {
            foundation: "found1".to_string(),
            component: 1,
            protocol: "udp".to_string(),
            priority: 2130706431,
            address: WebrtcSocketAddress {
                hostname: "192.168.1.10".to_string(),
                port: 5000,
            },
            r#type:
                chromium_mojom::remoting::host::mojom::webrtc_types::WebrtcIceCandidateType::kHost,
            tcptype: String::new(),
            related_address: WebrtcSocketAddress::default(),
            username: "user".to_string(),
            password: "pass".to_string(),
            generation: 0,
            network_id: 0,
            network_cost: 0,
        }
    }

    fn resolution(width: i32, height: i32) -> ScreenResolution {
        ScreenResolution {
            dimensions: DesktopSize { width, height },
            dpi: DesktopVector { x: 96, y: 96 },
        }
    }

    fn as_handler(event: &Rc<MockEventHandler>) -> Rc<dyn EventHandler> {
        event.clone()
    }

    fn closed_with(event: &MockEventHandler) -> Option<(ErrorCode, String)> {
        event.closed.borrow().clone()
    }

    /// The config of the C++ test: it expires one hour after `now`.
    fn ice_with_one_server(now: chromium_base::time::Time) -> IceConfig {
        IceConfig {
            expiration_time: now + chromium_base::time::TimeDelta::from_hours(1),
            max_bitrate_kbps: 1500,
            stun_servers: vec![SocketAddress {
                host: "stun.example.com".to_string(),
                port: 3478,
            }],
            turn_servers: vec![RelayServerConfig {
                host: "turn.example.com".to_string(),
                port: 3478,
                username: "test_user".to_string(),
                password: "test_pass".to_string(),
                transport_type: ProtocolType::Udp,
                secure: false,
            }],
        }
    }

    /// The desktop session manager and the peer session manager of a factory,
    /// bound to fakes, with the receivers that keep them bound.
    struct FactoryFixture {
        factory: IpcPeerSessionFactory<TestTypemaps>,
        peer_manager: Rc<FakePeerSessionManager>,
        desktop_manager: Rc<FakeDesktopSessionManager>,
        _receivers: (
            Receiver<dyn PeerSessionManager>,
            Receiver<dyn DesktopSessionManager>,
        ),
    }

    fn factory_fixture(queue: &TaskQueue) -> FactoryFixture {
        let (peer_remote, peer_pending) = pipe::<dyn PeerSessionManager>(queue);
        let peer_manager = Rc::new(FakePeerSessionManager::default());
        let peer_receiver = peer_pending.bind(peer_manager.clone());
        let (desktop_remote, desktop_pending) = pipe::<dyn DesktopSessionManager>(queue);
        let desktop_manager = Rc::new(FakeDesktopSessionManager::default());
        let desktop_receiver = desktop_pending.bind(desktop_manager.clone());
        let factory = IpcPeerSessionFactory::new(
            queue.clone(),
            Rc::new(TestTypemaps),
            peer_remote,
            desktop_remote,
            Rc::new(|| fetcher(IceConfig::default())),
        );
        FactoryFixture {
            factory,
            peer_manager,
            desktop_manager,
            _receivers: (peer_receiver, desktop_receiver),
        }
    }

    type DesktopRequest = (
        PendingReceiver<dyn DesktopSession>,
        PendingRemote<dyn DesktopSessionEvents>,
        DesktopSessionOptions,
    );

    #[test]
    fn disconnect_handler_fires_when_session_destroyed() {
        let queue = TaskQueue::default();
        let (session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), None);
        let disconnected = Rc::new(Cell::new(false));
        let flag = disconnected.clone();
        peer.receiver.set_disconnect_handler(move || flag.set(true));
        queue.run_until_idle();
        assert!(!disconnected.get());
        drop(session);
        queue.run_until_idle();
        assert!(disconnected.get());
    }

    #[test]
    fn calling_stubbed_methods_does_not_crash() {
        let queue = TaskQueue::default();
        let (mut session, _peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), None);
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        session.disconnect_session(ErrorCode::Ok, "", &SourceLocation::default());
        queue.run_until_idle();
        assert!(session.transport().is_some());
    }

    #[test]
    fn transport_start_propagates_auth_key() {
        let queue = TaskQueue::default();
        let (mut session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), None);
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        session.transport().expect("transport").start(
            "secret_auth_key",
            Rc::new(|_: Box<JingleTransportInfo<WebrtcCandidate>>| {}),
        );
        queue.run_until_idle();
        assert_eq!(peer.fake.start_transport_calls.get(), 1);
        assert_eq!(*peer.fake.last_auth_key.borrow(), "secret_auth_key");
        assert!(peer.fake.transport_handler.borrow().is_some());
    }

    #[test]
    fn transport_process_transport_info_calls_remote() {
        let queue = TaskQueue::default();
        let (mut session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), None);
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        let info = JingleTransportInfo {
            candidates: vec![NamedCandidate::new("audio", test_candidate(), Some(0))],
            session_description: None,
        };
        assert!(session
            .transport()
            .expect("transport")
            .process_transport_info(&info));
        queue.run_until_idle();
        assert_eq!(peer.fake.process_transport_info_calls.get(), 1);
        let last = peer.fake.last_transport_info.borrow();
        let last = last.as_ref().expect("transport info");
        assert_eq!(last.candidates.len(), 1);
        assert_eq!(last.candidates[0].sdp_mid, "audio");
    }

    #[test]
    fn send_transport_info_dispatches_to_callback() {
        let queue = TaskQueue::default();
        let (mut session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), None);
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        let received: Rc<RefCell<Option<Box<JingleTransportInfo<WebrtcCandidate>>>>> =
            Rc::new(RefCell::new(None));
        let sink = received.clone();
        session.transport().expect("transport").start(
            "auth_key",
            Rc::new(move |info: Box<JingleTransportInfo<WebrtcCandidate>>| {
                *sink.borrow_mut() = Some(info);
            }),
        );
        queue.run_until_idle();
        peer.fake
            .transport_handler
            .borrow()
            .as_ref()
            .expect("transport handler")
            .call(|h| {
                h.send_transport_info(MojomJingleTransportInfo {
                    candidates: vec![MojomNamedCandidate {
                        sdp_mid: "video".to_string(),
                        sdp_m_line_index: Some(1),
                        candidate: test_candidate(),
                    }],
                    session_description: None,
                })
            });
        queue.run_until_idle();
        let received = received.borrow();
        let info = received.as_ref().expect("transport info");
        assert_eq!(info.candidates.len(), 1);
        assert_eq!(info.candidates[0].name, "video");
    }

    #[test]
    fn send_transport_info_rejects_an_invalid_message_without_callback() {
        let queue = TaskQueue::default();
        let session = IpcPeerSession::new(
            queue,
            Rc::new(TestTypemaps),
            None,
            no_desktop_cb(),
            fetcher(IceConfig::default()),
            None,
        );
        // The test typemap rejects a session description, so this message does
        // not convert. No callback is set, and the message is still rejected.
        let invalid = MojomJingleTransportInfo {
            candidates: Vec::new(),
            session_description: Some(
                chromium_mojom::remoting::host::mojom::peer_session::SessionDescription::default(),
            ),
        };
        assert!(!session.state.send_transport_info(invalid));
    }

    #[test]
    fn unbound_transport_operations_do_not_crash() {
        let queue = TaskQueue::default();
        let mut session = IpcPeerSession::new(
            queue.clone(),
            Rc::new(TestTypemaps),
            None,
            no_desktop_cb(),
            fetcher(IceConfig::default()),
            None,
        );
        assert!(session.transport().is_some());
        session.transport().expect("transport").start(
            "auth_key",
            Rc::new(|_: Box<JingleTransportInfo<WebrtcCandidate>>| {}),
        );
        let info = JingleTransportInfo {
            candidates: Vec::new(),
            session_description: None,
        };
        assert!(session
            .transport()
            .expect("transport")
            .process_transport_info(&info));
    }

    #[test]
    fn create_invokes_launch_peer_session() {
        let queue = TaskQueue::default();
        let mut fixture = factory_fixture(&queue);
        let session = fixture.factory.create_session();
        assert!(session.is_some());
        queue.run_until_idle();
        assert_eq!(fixture.peer_manager.launch_calls.get(), 1);
    }

    #[test]
    fn set_required_username_propagates_to_desktop_session_options() {
        let queue = TaskQueue::default();
        let mut fixture = factory_fixture(&queue);
        fixture.factory.set_required_username("testuser");
        let mut session = fixture.factory.create_session().expect("session");
        queue.run_until_idle();
        let launched = fixture
            .peer_manager
            .last_receiver
            .borrow_mut()
            .take()
            .expect("receiver");
        let fake = Rc::new(FakePeerSession::default());
        let _peer_receiver = launched.bind(fake.clone());
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "user@domain.com/resource",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        let _kept = request_desktop(&queue, &fake, resolution(1920, 1080));
        queue.run_until_idle();
        assert_eq!(fixture.desktop_manager.calls.get(), 1);
        let options = fixture.desktop_manager.last_options.borrow();
        let options = options.as_ref().expect("options");
        assert_eq!(options.required_username, "testuser");
        assert_eq!(options.client_id, "user@domain.com");
        assert_eq!(options.screen_resolution.dimensions.width, 1920);
        assert_eq!(options.screen_resolution.dimensions.height, 1080);
    }

    #[test]
    fn request_desktop_session_propagates_resolution_and_enforces_policies() {
        let queue = TaskQueue::default();
        let requests: Rc<RefCell<Vec<DesktopRequest>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = requests.clone();
        let cb: GetDesktopSessionCallback = Rc::new(move |c, e, o| {
            sink.borrow_mut().push((c, e, o));
        });
        let (mut session, peer) = session_with_peer(&queue, cb, IceConfig::default(), None);
        let mut env = DesktopEnvironmentOptions::create_default();
        env.set_enable_curtaining(true);
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client_id_123@domain.com/channel",
            &env,
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        let _kept = request_desktop(&queue, &peer.fake, resolution(1600, 900));
        queue.run_until_idle();
        let requests = requests.borrow();
        assert_eq!(requests.len(), 1);
        let options = &requests[0].2;
        assert_eq!(options.client_id, "client_id_123@domain.com");
        assert!(options.curtain_required);
        assert!(!options.terminate_local_session);
        assert_eq!(options.screen_resolution.dimensions.width, 1600);
        assert_eq!(options.screen_resolution.dimensions.height, 900);
    }

    #[test]
    fn request_desktop_session_propagates_terminate_local_session() {
        let queue = TaskQueue::default();
        let requests: Rc<RefCell<Vec<DesktopRequest>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = requests.clone();
        let cb: GetDesktopSessionCallback = Rc::new(move |c, e, o| {
            sink.borrow_mut().push((c, e, o));
        });
        let (mut session, peer) = session_with_peer(&queue, cb, IceConfig::default(), None);
        let event = Rc::new(MockEventHandler::default());
        let options = SessionOptions {
            terminate_local_session: Some(true),
            ..Default::default()
        };
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client_id_123@domain.com/channel",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &options,
        );
        queue.run_until_idle();
        let _kept = request_desktop(&queue, &peer.fake, ScreenResolution::default());
        queue.run_until_idle();
        let requests = requests.borrow();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].2.terminate_local_session);
    }

    #[test]
    fn request_desktop_session_rejects_duplicate_requests() {
        let queue = TaskQueue::default();
        let count = Rc::new(Cell::new(0));
        let sink = count.clone();
        let cb: GetDesktopSessionCallback = Rc::new(move |_, _, _| sink.set(sink.get() + 1));
        let (mut session, peer) = session_with_peer(&queue, cb, IceConfig::default(), None);
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client@domain.com/channel",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        let disconnected = Rc::new(Cell::new(false));
        let flag = disconnected.clone();
        peer.fake
            .requester
            .borrow()
            .as_ref()
            .expect("requester")
            .set_disconnect_handler(move || flag.set(true));
        let _first = request_desktop(&queue, &peer.fake, ScreenResolution::default());
        let _second = request_desktop(&queue, &peer.fake, ScreenResolution::default());
        queue.run_until_idle();
        assert!(disconnected.get());
        assert_eq!(count.get(), 1);
        assert!(!peer
            .fake
            .requester
            .borrow()
            .as_ref()
            .expect("requester")
            .is_connected());
    }

    #[test]
    fn request_desktop_session_disconnects_when_session_closed() {
        let queue = TaskQueue::default();
        let (mut session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), None);
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client@domain.com/channel",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        let disconnected = Rc::new(Cell::new(false));
        let flag = disconnected.clone();
        peer.fake
            .requester
            .borrow()
            .as_ref()
            .expect("requester")
            .set_disconnect_handler(move || flag.set(true));
        let Peer { fake, receiver } = peer;
        drop(receiver);
        queue.run_until_idle();
        assert!(disconnected.get());
        assert!(!fake
            .requester
            .borrow()
            .as_ref()
            .expect("requester")
            .is_connected());
    }

    #[test]
    fn start_propagates_session_policies_and_options() {
        let queue = TaskQueue::default();
        let (mut session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), None);
        let policies = SessionPolicies {
            allow_file_transfer: Some(false),
            clipboard_size_bytes: Some(2048),
            ..Default::default()
        };
        let options = SessionOptions {
            detect_updated_region: Some(true),
            disable_udp: Some(true),
            ..Default::default()
        };
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "test_client_jid",
            &DesktopEnvironmentOptions::create_default(),
            &policies,
            &options,
        );
        queue.run_until_idle();
        assert_eq!(peer.fake.start_calls.get(), 1);
        let sent_policies = peer.fake.last_policies.borrow();
        let sent_policies = sent_policies.as_ref().expect("policies");
        assert_eq!(sent_policies.allow_file_transfer, Some(false));
        assert_eq!(sent_policies.clipboard_size_bytes, Some(2048));
        let sent_options = peer.fake.last_options.borrow();
        let sent_options = sent_options.as_ref().expect("options");
        assert_eq!(sent_options.detect_updated_region, Some(true));
        assert_eq!(sent_options.disable_udp, Some(true));
    }

    #[test]
    fn create_returns_null_when_manager_unbound() {
        let queue = TaskQueue::default();
        let mut factory = IpcPeerSessionFactory::new(
            queue.clone(),
            Rc::new(TestTypemaps),
            null_remote::<dyn PeerSessionManager>(&queue),
            null_remote::<dyn DesktopSessionManager>(&queue),
            Rc::new(|| fetcher(IceConfig::default())),
        );
        assert!(factory.create_session().is_none());
    }

    #[test]
    fn ice_config_fetcher_fetches_config_over_mojo() {
        let queue = TaskQueue::default();
        let (mut session, peer) = session_with_peer(
            &queue,
            no_desktop_cb(),
            ice_with_one_server(chromium_base::time::Clock::now(&queue)),
            None,
        );
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client@example.com/test",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        assert_eq!(
            *peer.fake.last_client_jid.borrow(),
            "client@example.com/test"
        );
        let out: Rc<RefCell<Option<Option<MojomIceConfig>>>> = Rc::new(RefCell::new(None));
        let sink = out.clone();
        let fetcher = peer.fake.ice_fetcher.borrow();
        let fetcher = fetcher.as_ref().expect("fetcher");
        fetcher.call(move |f| {
            f.get_ice_config(Box::new(move |config| {
                *sink.borrow_mut() = Some(config);
            }))
        });
        queue.run_until_idle();
        let out = out.borrow();
        let config = out
            .as_ref()
            .expect("callback ran")
            .as_ref()
            .expect("config");
        assert_eq!(config.max_bitrate_kbps, 1500);
        assert_eq!(config.stun_servers.len(), 1);
        assert_eq!(config.stun_servers[0].hostname, "stun.example.com");
        assert_eq!(config.stun_servers[0].port, 3478);
        assert_eq!(config.turn_servers.len(), 1);
        assert_eq!(config.turn_servers[0].username, "test_user");
        assert_eq!(config.turn_servers[0].password, "test_pass");
    }

    #[test]
    fn pairing_requester_requests_pairing_over_mojo() {
        let queue = TaskQueue::default();
        let requested = Rc::new(RefCell::new(String::new()));
        let seen = requested.clone();
        let pairing: RequestPairingOnceCallback =
            Box::new(move |name: &str, respond: RequestPairingResponseCallback| {
                *seen.borrow_mut() = name.to_string();
                respond(Some(ProtoPairing {
                    client_id: Some("test_client_id_999".to_string()),
                    shared_secret: Some("test_shared_secret_888".to_string()),
                    unknown_fields: Vec::new(),
                }));
            });
        let (mut session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), Some(pairing));
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client@example.com/test",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        let out: Rc<RefCell<Option<Option<MojomPairingResponse>>>> = Rc::new(RefCell::new(None));
        let sink = out.clone();
        let requester = peer.fake.pairing.borrow();
        let requester = requester.as_ref().expect("pairing requester");
        requester.call(move |p| {
            p.request_pairing(
                "my_test_client".to_string(),
                Box::new(move |response| *sink.borrow_mut() = Some(response)),
            )
        });
        queue.run_until_idle();
        assert_eq!(*requested.borrow(), "my_test_client");
        let out = out.borrow();
        let response = out
            .as_ref()
            .expect("callback ran")
            .as_ref()
            .expect("response");
        assert_eq!(response.client_id, "test_client_id_999");
        assert_eq!(response.shared_secret, "test_shared_secret_888");
    }

    #[test]
    fn pairing_requester_returns_null_when_no_callback() {
        let queue = TaskQueue::default();
        let (mut session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), None);
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client@example.com/test",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        let out: Rc<RefCell<Option<Option<MojomPairingResponse>>>> = Rc::new(RefCell::new(None));
        let sink = out.clone();
        let requester = peer.fake.pairing.borrow();
        let requester = requester.as_ref().expect("pairing requester");
        requester.call(move |p| {
            p.request_pairing(
                "my_test_client".to_string(),
                Box::new(move |response| *sink.borrow_mut() = Some(response)),
            )
        });
        queue.run_until_idle();
        assert_eq!(*out.borrow(), Some(None));
    }

    #[test]
    fn pairing_requester_rejects_subsequent_requests() {
        let queue = TaskQueue::default();
        let count = Rc::new(Cell::new(0));
        let seen = count.clone();
        let pairing: RequestPairingOnceCallback = Box::new(
            move |_name: &str, respond: RequestPairingResponseCallback| {
                seen.set(seen.get() + 1);
                respond(Some(ProtoPairing::default()));
            },
        );
        let (mut session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), Some(pairing));
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client@example.com/test",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        let requester = peer.fake.pairing.borrow();
        let requester = requester.as_ref().expect("pairing requester");
        let first: Rc<RefCell<Option<Option<MojomPairingResponse>>>> = Rc::new(RefCell::new(None));
        let sink = first.clone();
        requester.call(move |p| {
            p.request_pairing(
                "my_test_client".to_string(),
                Box::new(move |response| *sink.borrow_mut() = Some(response)),
            )
        });
        queue.run_until_idle();
        let second: Rc<RefCell<Option<Option<MojomPairingResponse>>>> = Rc::new(RefCell::new(None));
        let sink = second.clone();
        requester.call(move |p| {
            p.request_pairing(
                "my_test_client".to_string(),
                Box::new(move |response| *sink.borrow_mut() = Some(response)),
            )
        });
        queue.run_until_idle();
        assert_eq!(count.get(), 1);
        assert!(matches!(first.borrow().as_ref(), Some(Some(_))));
        assert_eq!(*second.borrow(), Some(None));
    }

    #[test]
    fn ipc_peer_session_factory_sets_request_pairing_callback() {
        let queue = TaskQueue::default();
        let mut fixture = factory_fixture(&queue);
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        fixture.factory.set_request_pairing_callback(Rc::new(
            move |_name: &str, respond: RequestPairingResponseCallback| {
                flag.set(true);
                respond(Some(ProtoPairing::default()));
            },
        ));
        let session = fixture.factory.create_session().expect("session");
        queue.run_until_idle();
        session
            .state
            .request_pairing("test_client".to_string(), Box::new(|_| {}));
        assert!(called.get());
    }

    #[test]
    fn start_when_remote_unbound_notifies_invalid_state() {
        let queue = TaskQueue::default();
        let mut session = IpcPeerSession::new(
            queue.clone(),
            Rc::new(TestTypemaps),
            None,
            no_desktop_cb(),
            fetcher(IceConfig::default()),
            None,
        );
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client@example.com/test",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        assert!(matches!(
            closed_with(&event),
            Some((ErrorCode::InvalidState, ref details)) if details == "PeerSession remote is not bound."
        ));
    }

    #[test]
    fn peer_session_remote_disconnected_notifies_invalid_state() {
        let queue = TaskQueue::default();
        let (mut session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), None);
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client@example.com/test",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        assert_eq!(peer.fake.start_calls.get(), 1);
        assert!(closed_with(&event).is_none());
        drop(peer.receiver);
        queue.run_until_idle();
        assert!(matches!(
            closed_with(&event),
            Some((ErrorCode::InvalidState, ref details)) if details == "PeerSession remote dropped unexpectedly."
        ));
    }

    #[test]
    fn event_handler_remote_disconnected_notifies_invalid_state() {
        let queue = TaskQueue::default();
        let (mut session, peer) =
            session_with_peer(&queue, no_desktop_cb(), IceConfig::default(), None);
        let event = Rc::new(MockEventHandler::default());
        <IpcPeerSession<TestTypemaps> as PeerSession>::start(
            &mut session,
            as_handler(&event),
            "client@example.com/test",
            &DesktopEnvironmentOptions::create_default(),
            &SessionPolicies::default(),
            &SessionOptions::default(),
        );
        queue.run_until_idle();
        assert_eq!(peer.fake.start_calls.get(), 1);
        let remote = peer.fake.event_handler.borrow_mut().take();
        drop(remote);
        queue.run_until_idle();
        assert!(matches!(
            closed_with(&event),
            Some((ErrorCode::InvalidState, ref details)) if details == "PeerSessionEventHandler dropped unexpectedly."
        ));
    }
}
