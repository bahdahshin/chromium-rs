// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_signal_strategy.{h,cc}`.
//!
//! [`FtlSignalStrategy`] sends and receives Jingle messages through the FTL
//! messaging service. The C++ class keeps its state in a `Core`, which owns the
//! OAuth token getter, the registration manager and the messaging client. Here
//! [`Core`] is shared with the callbacks through a `Weak`.
//!
//! The collaborators are traits, because their classes are in other crates or
//! need a network stack that this crate does not have:
//!
//! - [`FtlMessagingClientApi`]: the calls of `FtlMessagingClient` that the
//!   strategy makes.
//! - `OAuthTokenGetter` and `RegistrationManager` of `remoting-base-s1` and
//!   `remoting-host-s12`.
//! - [`FtlStanzaCodec`]: the Jingle conversions of `jingle_message_proto_converter`
//!   and `jingle_message_xml_converter`, and `SignalStrategy::ParseStanzaXml`,
//!   which needs libjingle's XML parser.
//!
//! The header's `FtlListener` is the trait [`FtlListener`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::token::{Random, SystemRandom};
use chromium_proto::remoting::proto::ftl::v1::chromoting_message::{
    ChromotingMessage, ChromotingMessage_MessageOneof, ChromotingXmppMessage,
};
use chromium_proto::remoting::proto::ftl::v1::xmpp::IqStanza;
use components_sync_s6::signaling::jingle_data_structures::{
    ActionType, ErrorType, JingleMessage, JingleMessageReply,
};
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::oauth_token_getter::{OAuthTokenGetter, TokenStatus};
use remoting_base_s1::oauth_token_info::OAuthTokenInfo;
use remoting_base_s1::protobuf_http_request_config::{get_simple_retry_policy, RetryPolicy};
use remoting_host_s12::registration_manager::RegistrationManager;
use remoting_host_s12::signal_strategy::{Error, Listener, Message, SignalStrategy, State};
use remoting_signaling_4::signaling_address::{Channel, SignalingAddress};

use crate::lru_cache::LruCache;

#[cfg(test)]
mod tests;

/// `FtlSignalStrategy::FtlListener`: an observer of the FTL messages that are
/// not signaling messages.
pub trait FtlListener {
    /// Returns true if the message was handled, false otherwise.
    fn on_incoming_ftl_message(
        &mut self,
        sender_address: &SignalingAddress,
        message: &ChromotingMessage,
    ) -> bool;
}

/// The listener type of the strategy: `SignalStrategy::Listener` for
/// `JingleMessage<C>` and [`JingleMessageReply`].
pub type DynListener<C> =
    dyn Listener<JingleMessage = JingleMessage<C>, JingleMessageReply = JingleMessageReply>;

/// The callback that the messaging client gives each incoming FTL message. It
/// is `FtlMessagingClient::MessageCallback`.
pub type FtlMessageCallback = Rc<dyn Fn(&SignalingAddress, &ChromotingMessage)>;

/// `FtlMessagingClient::DoneCallback`, which is `remoting::HttpStatus` in C++.
pub type DoneCallback = Box<dyn FnOnce(&HttpStatus)>;

/// The calls of `FtlMessagingClient` that the strategy makes.
pub trait FtlMessagingClientApi {
    /// `RegisterMessageCallback()`. The callback stays until the subscription
    /// is dropped.
    fn register_message_callback(&self, callback: FtlMessageCallback) -> Subscription;

    /// `SendMessage(destination, message, callback, retry_policy)`. A `None`
    /// policy means no retries.
    fn send_message(
        &self,
        destination_address: &SignalingAddress,
        message: ChromotingMessage,
        on_done: DoneCallback,
        retry_policy: Option<Rc<RetryPolicy>>,
    );

    /// `StartReceivingMessages(on_ready, on_closed)`.
    fn start_receiving_messages(&self, on_ready: Box<dyn FnOnce()>, on_closed: DoneCallback);

    /// `StopReceivingMessages()`.
    fn stop_receiving_messages(&self);

    /// `IsReceivingMessages()`.
    fn is_receiving_messages(&self) -> bool;
}

/// The Jingle conversions and the stanza parser that the strategy uses. Each
/// function is the C++ function of the same meaning.
pub trait FtlStanzaCodec<C> {
    /// `JingleMessage::ToSerializedXml()`.
    fn jingle_message_to_xml(&self, message: &JingleMessage<C>) -> String;

    /// `JingleMessageReply::ToSerializedXml()`.
    fn jingle_message_reply_to_xml(&self, reply: &JingleMessageReply) -> String;

    /// `JingleMessageToProto(message)`.
    fn jingle_message_to_proto(&self, message: &JingleMessage<C>) -> IqStanza;

    /// `JingleMessageReplyToProto(reply)`.
    fn jingle_message_reply_to_proto(&self, reply: &JingleMessageReply) -> IqStanza;

    /// `JingleMessageFromProto(stanza, &message, &error)`. On failure, returns
    /// the error text of the C++ call.
    fn jingle_message_from_proto(&self, stanza: &IqStanza) -> Result<JingleMessage<C>, String>;

    /// `JingleMessageReplyFromProto(stanza, &reply)`. Returns `None` when the
    /// stanza is not a reply.
    fn jingle_message_reply_from_proto(&self, stanza: &IqStanza) -> Option<JingleMessageReply>;

    /// `SignalStrategy::ParseStanzaXml(stanza)`.
    fn parse_stanza_xml(
        &self,
        stanza: &str,
    ) -> Option<Message<JingleMessage<C>, JingleMessageReply>>;
}

/// `SignalingFormat` of `ftl_signal_strategy.cc`: how a message is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SignalingFormat {
    Xml,
    Protobuf,
    Both,
}

/// `PendingInitiate`: an outbound session-initiate that waits for its reply.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingInitiate {
    peer_address: SignalingAddress,
    sid: String,
}

/// `PeerMessageKey`: the peer id and the message id.
type PeerMessageKey = (String, String);

/// `PeerSessionKey`: the peer id and the session id.
type PeerSessionKey = (String, String);

/// `GetNotFoundRetryPolicy()`: the simple policy, which retries `NOT_FOUND`.
fn get_not_found_retry_policy() -> Rc<RetryPolicy> {
    let simple = get_simple_retry_policy();
    Rc::new(RetryPolicy {
        backoff_policy: simple.backoff_policy,
        retry_timeout: simple.retry_timeout,
        retriable_error_codes: BTreeSet::from([Code::NOT_FOUND]),
    })
}

/// The state that the callbacks and the public methods update.
struct CoreState<C: 'static> {
    user_email: String,
    local_address: SignalingAddress,
    error: Error,
    is_sign_in_error: bool,
    send_protobuf_in_initiate: bool,
    receive_message_subscription: Option<Subscription>,
    listeners: Vec<Weak<RefCell<DynListener<C>>>>,
    ftl_listeners: Vec<Weak<RefCell<dyn FtlListener>>>,
    incoming_request_formats: LruCache<PeerMessageKey, SignalingFormat>,
    session_formats: LruCache<PeerSessionKey, SignalingFormat>,
    outbound_request_to_sid: LruCache<PeerMessageKey, PendingInitiate>,
}

/// `FtlSignalStrategy::Core`. The callbacks of the collaborators hold a `Weak`.
///
/// No `RefCell` borrow is held while a collaborator or a listener is called.
/// The OAuth token getter and the registration manager are called through
/// their own `RefCell`: a call that comes back synchronously from inside one of
/// them finds it busy, and the call that it would make is skipped.
struct Core<C: 'static> {
    oauth_token_getter: RefCell<Box<dyn OAuthTokenGetter>>,
    registration_manager: RefCell<Box<dyn RegistrationManager>>,
    messaging_client: Rc<dyn FtlMessagingClientApi>,
    codec: Rc<dyn FtlStanzaCodec<C>>,
    random: Rc<dyn Random>,
    state: RefCell<CoreState<C>>,
    weak_self: Weak<Core<C>>,
    /// `InvalidateCache()` and `SignOut()` that came back while the getter or
    /// the registration manager was running. They are made when it returns.
    pending_invalidate: Cell<bool>,
    pending_sign_out: Cell<bool>,
}

/// The listeners that are still alive, in order. The list is copied, so a
/// listener can add or remove listeners.
fn live_listeners<C: 'static>(
    listeners: &mut Vec<Weak<RefCell<DynListener<C>>>>,
) -> Vec<Rc<RefCell<DynListener<C>>>> {
    listeners.retain(|listener| listener.strong_count() > 0);
    listeners.iter().filter_map(Weak::upgrade).collect()
}

fn live_ftl_listeners(
    listeners: &mut Vec<Weak<RefCell<dyn FtlListener>>>,
) -> Vec<Rc<RefCell<dyn FtlListener>>> {
    listeners.retain(|listener| listener.strong_count() > 0);
    listeners.iter().filter_map(Weak::upgrade).collect()
}

impl<C: 'static> Core<C> {
    /// `Core::Core(oauth_token_getter, registration_manager, messaging_client)`.
    fn new(
        oauth_token_getter: Box<dyn OAuthTokenGetter>,
        registration_manager: Box<dyn RegistrationManager>,
        messaging_client: Rc<dyn FtlMessagingClientApi>,
        codec: Rc<dyn FtlStanzaCodec<C>>,
        random: Rc<dyn Random>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            oauth_token_getter: RefCell::new(oauth_token_getter),
            registration_manager: RefCell::new(registration_manager),
            messaging_client,
            codec,
            random,
            state: RefCell::new(CoreState {
                user_email: String::new(),
                local_address: SignalingAddress::default(),
                error: Error::Ok,
                is_sign_in_error: false,
                send_protobuf_in_initiate: false,
                receive_message_subscription: None,
                listeners: Vec::new(),
                ftl_listeners: Vec::new(),
                incoming_request_formats: LruCache::new(1000),
                session_formats: LruCache::new(100),
                outbound_request_to_sid: LruCache::new(100),
            }),
            weak_self: weak_self.clone(),
            pending_invalidate: Cell::new(false),
            pending_sign_out: Cell::new(false),
        })
    }

    /// Calls `f` with the registration manager, unless it is already running.
    /// The calls that were deferred while it ran are made after it returns.
    fn with_registration<R>(&self, f: impl FnOnce(&mut dyn RegistrationManager) -> R) -> Option<R> {
        let result = {
            let mut registration = self.registration_manager.try_borrow_mut().ok()?;
            f(registration.as_mut())
        };
        self.flush_pending();
        Some(result)
    }

    /// Calls `f` with the OAuth token getter, unless it is already running.
    /// The calls that were deferred while it ran are made after it returns.
    fn with_oauth<R>(&self, f: impl FnOnce(&mut dyn OAuthTokenGetter) -> R) -> Option<R> {
        let result = {
            let mut getter = self.oauth_token_getter.try_borrow_mut().ok()?;
            f(getter.as_mut())
        };
        self.flush_pending();
        Some(result)
    }

    /// Makes the `InvalidateCache()` and `SignOut()` that were deferred, if the
    /// object they are for is free now.
    fn flush_pending(&self) {
        if self.pending_invalidate.get() {
            if let Ok(mut getter) = self.oauth_token_getter.try_borrow_mut() {
                self.pending_invalidate.set(false);
                getter.invalidate_cache();
            }
        }
        if self.pending_sign_out.get() {
            if let Ok(mut registration) = self.registration_manager.try_borrow_mut() {
                self.pending_sign_out.set(false);
                registration.sign_out();
            }
        }
    }

    /// `Core::Core`'s destructor, `~Core()`.
    fn drop_core(&self) {
        self.with_registration(|registration| registration.sign_out());
        self.disconnect();
    }

    /// `Core::Connect()`.
    fn connect(&self) {
        if self.get_state() != State::Disconnected {
            // "Signaling is not disconnected." The C++ logs a warning.
            return;
        }
        let weak = self.weak_self.clone();
        let callback: FtlMessageCallback = Rc::new(
            move |sender: &SignalingAddress, message: &ChromotingMessage| {
                if let Some(core) = weak.upgrade() {
                    core.on_message_received(sender, message);
                }
            },
        );
        let subscription = self.messaging_client.register_message_callback(callback);
        {
            let mut state = self.state.borrow_mut();
            state.error = Error::Ok;
            state.is_sign_in_error = false;
            state.receive_message_subscription = Some(subscription);
        }
        self.notify_state(State::Connecting);
        self.start_receiving_messages();
    }

    /// `Core::Disconnect()`.
    fn disconnect(&self) {
        let subscription = {
            let mut state = self.state.borrow_mut();
            if state.receive_message_subscription.is_none() {
                return;
            }
            state.local_address = SignalingAddress::default();
            state.receive_message_subscription.take()
        };
        // Dropped after the borrow ends, since dropping it can run code.
        drop(subscription);
        self.messaging_client.stop_receiving_messages();
        {
            let mut state = self.state.borrow_mut();
            state.session_formats.clear();
            state.incoming_request_formats.clear();
            state.outbound_request_to_sid.clear();
        }
        self.notify_state(State::Disconnected);
    }

    /// `Core::GetState()`.
    fn get_state(&self) -> State {
        let state = self.state.borrow();
        if !state.local_address.is_empty() {
            State::Connected
        } else if state.receive_message_subscription.is_some() {
            State::Connecting
        } else {
            State::Disconnected
        }
    }

    /// `Core::GetError()`.
    fn get_error(&self) -> Error {
        self.state.borrow().error
    }

    /// `Core::GetLocalAddress()`.
    fn get_local_address(&self) -> SignalingAddress {
        self.state.borrow().local_address.clone()
    }

    /// `Core::AddListener()`.
    fn add_listener(&self, listener: Weak<RefCell<DynListener<C>>>) {
        self.state.borrow_mut().listeners.push(listener);
    }

    /// `Core::RemoveListener()`.
    fn remove_listener(&self, listener: &Weak<RefCell<DynListener<C>>>) {
        self.state
            .borrow_mut()
            .listeners
            .retain(|candidate| !Weak::ptr_eq(candidate, listener));
    }

    /// `Core::AddFtlListener()`.
    fn add_ftl_listener(&self, listener: Weak<RefCell<dyn FtlListener>>) {
        self.state.borrow_mut().ftl_listeners.push(listener);
    }

    /// `Core::RemoveFtlListener()`.
    fn remove_ftl_listener(&self, listener: &Weak<RefCell<dyn FtlListener>>) {
        self.state
            .borrow_mut()
            .ftl_listeners
            .retain(|candidate| !Weak::ptr_eq(candidate, listener));
    }

    /// `Core::SetSendProtobufInInitiate()`.
    fn set_send_protobuf_in_initiate(&self, send: bool) {
        self.state.borrow_mut().send_protobuf_in_initiate = send;
    }

    /// `Core::IsSignInError()`.
    fn is_sign_in_error(&self) -> bool {
        self.state.borrow().is_sign_in_error
    }

    /// Tells every listener about the state, as `Core::Disconnect` and the
    /// others do with `OnSignalingStateChanged`. A listener that is already
    /// running is skipped, as in the corp strategy.
    fn notify_state(&self, state: State) {
        let listeners = live_listeners(&mut self.state.borrow_mut().listeners);
        for listener in listeners {
            if let Ok(mut listener) = listener.try_borrow_mut() {
                listener.on_signaling_state_changed(state);
            }
        }
    }

    /// `Core::SendMessage()`.
    fn send_message(&self, mut message: JingleMessage<C>) -> bool {
        let action = message.action();
        let destination_address = message.to.clone();
        let sid = message.sid.clone();
        if self.get_state() == State::Connected && action == ActionType::SessionInitiate {
            self.state.borrow_mut().outbound_request_to_sid.put(
                (
                    destination_address.id().to_string(),
                    message.message_id.clone(),
                ),
                PendingInitiate {
                    peer_address: destination_address.clone(),
                    sid: sid.clone(),
                },
            );
        }
        let policy = if action == ActionType::SessionAccept {
            Some(get_not_found_retry_policy())
        } else {
            None
        };
        let result = self.send_jingle(&mut message, policy);
        if result && action == ActionType::SessionTerminate {
            self.erase_session_state(&destination_address, &sid);
        }
        result
    }

    /// `Core::SendReply()`.
    fn send_reply(&self, mut message: JingleMessageReply) -> bool {
        if self.get_state() != State::Connected {
            // "Dropping reply because FTL is not connected."
            return false;
        }
        message.from = self.get_local_address();
        let message_id = message.message_id.clone();
        let destination_address = message.to.clone();
        let format = self.get_format_for_reply(&message);
        let xmpp = self.build_xmpp(
            format,
            || self.codec.jingle_message_reply_to_xml(&message),
            || self.codec.jingle_message_reply_to_proto(&message),
        );
        self.send_crd_message(
            &destination_address,
            xmpp,
            Some(self.on_send_message_response_callback(destination_address.clone(), message_id)),
            Some(get_not_found_retry_policy()),
        );
        self.get_state() == State::Connected
    }

    /// `Core::Send(message, "message", retry_policy)` for a Jingle message.
    fn send_jingle(
        &self,
        message: &mut JingleMessage<C>,
        retry_policy: Option<Rc<RetryPolicy>>,
    ) -> bool {
        if self.get_state() != State::Connected {
            // "Dropping message because FTL is not connected."
            return false;
        }
        message.from = self.get_local_address();
        let message_id = message.message_id.clone();
        let destination_address = message.to.clone();
        let format = self.get_format_for_message(message);
        let xmpp = self.build_xmpp(
            format,
            || self.codec.jingle_message_to_xml(message),
            || self.codec.jingle_message_to_proto(message),
        );
        self.send_crd_message(
            &destination_address,
            xmpp,
            Some(self.on_send_message_response_callback(destination_address.clone(), message_id)),
            retry_policy,
        );
        self.get_state() == State::Connected
    }

    /// The XMPP part of a message in `format`. `xml` and `proto` make the two
    /// representations.
    fn build_xmpp(
        &self,
        format: SignalingFormat,
        xml: impl FnOnce() -> String,
        proto: impl FnOnce() -> IqStanza,
    ) -> ChromotingXmppMessage {
        let mut xmpp = ChromotingXmppMessage::default();
        match format {
            SignalingFormat::Both => {
                xmpp.stanza = Some(xml());
                xmpp.iq_stanza = Some(proto());
            }
            SignalingFormat::Protobuf => xmpp.iq_stanza = Some(proto()),
            SignalingFormat::Xml => xmpp.stanza = Some(xml()),
        }
        xmpp
    }

    /// `Core::SendFtlMessage()`.
    fn send_ftl_message(
        &self,
        destination_address: &SignalingAddress,
        message: ChromotingMessage,
    ) -> bool {
        if self.get_state() != State::Connected {
            // "Dropping message because FTL is not connected."
            return false;
        }
        let callback =
            self.on_send_message_response_callback(destination_address.clone(), String::new());
        self.send_message_impl(destination_address, message, Some(callback), None);
        true
    }

    /// `SendMessageImpl()`: sends `message` to `receiver`. Nothing is sent when
    /// the address has no FTL information (`LOG(DFATAL)` in C++).
    fn send_message_impl(
        &self,
        receiver: &SignalingAddress,
        message: ChromotingMessage,
        callback: Option<DoneCallback>,
        retry_policy: Option<Rc<RetryPolicy>>,
    ) {
        if receiver.get_ftl_info().is_none() {
            return;
        }
        let on_done: DoneCallback = callback.unwrap_or_else(|| Box::new(|_: &HttpStatus| {}));
        self.messaging_client
            .send_message(receiver, message, on_done, retry_policy);
    }

    /// `Core::Send()`'s call of `SendMessageImpl` for the CRD message that
    /// carries `xmpp`.
    fn send_crd_message(
        &self,
        receiver: &SignalingAddress,
        xmpp: ChromotingXmppMessage,
        callback: Option<DoneCallback>,
        retry_policy: Option<Rc<RetryPolicy>>,
    ) {
        let crd_message = ChromotingMessage {
            message: Some(ChromotingMessage_MessageOneof::Xmpp(xmpp)),
            ..ChromotingMessage::default()
        };
        self.send_message_impl(receiver, crd_message, callback, retry_policy);
    }

    /// The callback of a send: `Core::OnSendMessageResponse` with the receiver
    /// and the stanza id.
    fn on_send_message_response_callback(
        &self,
        receiver: SignalingAddress,
        stanza_id: String,
    ) -> DoneCallback {
        let weak = self.weak_self.clone();
        Box::new(move |status: &HttpStatus| {
            if let Some(core) = weak.upgrade() {
                core.on_send_message_response(&receiver, &stanza_id, status);
            }
        })
    }

    /// `Core::OnGetOAuthTokenResponse()`.
    fn on_get_oauth_token_response(&self, status: TokenStatus, token_info: &OAuthTokenInfo) {
        if status != TokenStatus::Success {
            {
                let mut state = self.state.borrow_mut();
                state.error = match status {
                    TokenStatus::NetworkError => Error::NetworkError,
                    _ => Error::AuthenticationFailed,
                };
                state.is_sign_in_error = true;
            }
            self.disconnect();
            return;
        }
        let user_email = token_info.user_email().to_string();
        if user_email.is_empty() {
            // "No user email in the OAuth token response"
            self.disconnect();
            return;
        }
        self.state.borrow_mut().user_email = user_email;
        self.start_receiving_messages();
    }

    /// `Core::OnSignInGaiaResponse()`.
    fn on_sign_in_gaia_response(&self, status: &HttpStatus) {
        if !status.ok() {
            self.state.borrow_mut().is_sign_in_error = true;
            self.handle_http_status_error(status);
            return;
        }
        self.start_receiving_messages();
    }

    /// `Core::StartReceivingMessages()`.
    fn start_receiving_messages(&self) {
        let user_email = self.state.borrow().user_email.clone();
        if user_email.is_empty() {
            let weak = self.weak_self.clone();
            self.with_oauth(|getter| {
                getter.call_with_token(Box::new(
                    move |status: TokenStatus, token_info: &OAuthTokenInfo| {
                        if let Some(core) = weak.upgrade() {
                            core.on_get_oauth_token_response(status, token_info);
                        }
                    },
                ));
            });
            return;
        }
        let signed_in = self.with_registration(|registration| registration.is_signed_in());
        if signed_in == Some(false) {
            let weak = self.weak_self.clone();
            self.with_registration(|registration| {
                registration.sign_in_gaia(Box::new(move |status: &HttpStatus| {
                    if let Some(core) = weak.upgrade() {
                        core.on_sign_in_gaia_response(status);
                    }
                }));
            });
            return;
        }
        let weak_started = self.weak_self.clone();
        let weak_closed = self.weak_self.clone();
        self.messaging_client.start_receiving_messages(
            Box::new(move || {
                if let Some(core) = weak_started.upgrade() {
                    core.on_receive_messages_stream_started();
                }
            }),
            Box::new(move |status: &HttpStatus| {
                if let Some(core) = weak_closed.upgrade() {
                    core.on_receive_messages_stream_closed(status);
                }
            }),
        );
    }

    /// `Core::OnReceiveMessagesStreamStarted()`.
    fn on_receive_messages_stream_started(&self) {
        let registration_id = self
            .with_registration(|registration| registration.get_registration_id())
            .unwrap_or_default();
        {
            let mut state = self.state.borrow_mut();
            state.local_address =
                SignalingAddress::create_ftl_signaling_address(&state.user_email, &registration_id);
        }
        self.notify_state(State::Connected);
    }

    /// `Core::OnReceiveMessagesStreamClosed()`.
    fn on_receive_messages_stream_closed(&self, status: &HttpStatus) {
        // A CANCELLED close is logged as a warning in C++.
        self.handle_http_status_error(status);
    }

    /// `Core::OnMessageReceived()`.
    fn on_message_received(&self, sender_address: &SignalingAddress, message: &ChromotingMessage) {
        if sender_address.channel() != Channel::Ftl {
            // "Ignoring message sent from non-FTL JID."
            return;
        }
        let ftl_listeners = live_ftl_listeners(&mut self.state.borrow_mut().ftl_listeners);
        for listener in ftl_listeners {
            let Ok(mut listener) = listener.try_borrow_mut() else {
                continue;
            };
            if listener.on_incoming_ftl_message(sender_address, message) {
                return;
            }
        }
        if !message.has_xmpp() {
            return;
        }
        let xmpp = message.xmpp();
        let mut parsed_message: Option<Message<JingleMessage<C>, JingleMessageReply>> = None;
        let mut incoming_format = SignalingFormat::Xml;
        if xmpp.has_iq_stanza() {
            match self.codec.jingle_message_from_proto(xmpp.iq_stanza()) {
                Ok(jingle_message) => {
                    parsed_message = Some(Message::Jingle(jingle_message));
                    incoming_format = if xmpp.has_stanza() {
                        SignalingFormat::Both
                    } else {
                        SignalingFormat::Protobuf
                    };
                }
                Err(_) => {
                    if let Some(reply) =
                        self.codec.jingle_message_reply_from_proto(xmpp.iq_stanza())
                    {
                        parsed_message = Some(Message::Reply(reply));
                        incoming_format = if xmpp.has_stanza() {
                            SignalingFormat::Both
                        } else {
                            SignalingFormat::Protobuf
                        };
                    }
                    // Otherwise "Failed to parse iq_stanza" is logged.
                }
            }
        }
        if parsed_message.is_none() && xmpp.has_stanza() {
            parsed_message = self.codec.parse_stanza_xml(xmpp.stanza());
            if parsed_message.is_some() {
                incoming_format = SignalingFormat::Xml;
            }
        }
        let Some(parsed_message) = parsed_message else {
            // "Message could not be parsed as XML or Protobuf. Dropping message."
            return;
        };
        let (from, to) = match &parsed_message {
            Message::Jingle(jm) => (jm.from.clone(), jm.to.clone()),
            Message::Reply(jmr) => (jmr.from.clone(), jmr.to.clone()),
        };
        if from != *sender_address {
            // "Sender address mismatch!"
            return;
        }
        if to != self.get_local_address() {
            // "Receiver address mismatch!"
            return;
        }
        match &parsed_message {
            Message::Jingle(jm) => {
                let action = jm.action();
                let peer_key = sender_address.id().to_string();
                let mut state = self.state.borrow_mut();
                if action == ActionType::SessionInitiate {
                    let chosen = if incoming_format == SignalingFormat::Both {
                        SignalingFormat::Protobuf
                    } else {
                        incoming_format
                    };
                    state
                        .session_formats
                        .put((peer_key.clone(), jm.sid.clone()), chosen);
                } else if action == ActionType::SessionAccept {
                    if Self::is_session_pending_in(&state, sender_address, &jm.sid) {
                        let chosen = if incoming_format == SignalingFormat::Protobuf {
                            SignalingFormat::Protobuf
                        } else {
                            SignalingFormat::Xml
                        };
                        state
                            .session_formats
                            .put((peer_key.clone(), jm.sid.clone()), chosen);
                        Self::erase_pending_initiates_in(&mut state, sender_address, &jm.sid);
                    }
                } else if action == ActionType::SessionTerminate {
                    Self::erase_session_state_in(&mut state, sender_address, &jm.sid);
                }
                let reply_format = if action == ActionType::SessionInitiate {
                    if incoming_format == SignalingFormat::Xml {
                        SignalingFormat::Xml
                    } else {
                        SignalingFormat::Protobuf
                    }
                } else if incoming_format == SignalingFormat::Protobuf {
                    SignalingFormat::Protobuf
                } else {
                    SignalingFormat::Xml
                };
                state
                    .incoming_request_formats
                    .put((peer_key, jm.message_id.clone()), reply_format);
            }
            Message::Reply(jmr) => {
                let mut state = self.state.borrow_mut();
                let key = (sender_address.id().to_string(), jmr.message_id.clone());
                let pending = state.outbound_request_to_sid.peek(&key).cloned();
                if let Some(pending) = pending {
                    if pending.peer_address == *sender_address {
                        let chosen = if incoming_format == SignalingFormat::Protobuf {
                            SignalingFormat::Protobuf
                        } else {
                            SignalingFormat::Xml
                        };
                        state.session_formats.put(
                            (sender_address.id().to_string(), pending.sid.clone()),
                            chosen,
                        );
                        Self::erase_pending_initiates_in(&mut state, sender_address, &pending.sid);
                    }
                }
            }
        }
        let listeners = live_listeners(&mut self.state.borrow_mut().listeners);
        for listener in listeners {
            let Ok(mut listener) = listener.try_borrow_mut() else {
                continue;
            };
            let handled = match &parsed_message {
                Message::Jingle(jm) => listener.on_signaling_message(sender_address, jm),
                Message::Reply(jmr) => listener.on_signaling_reply(sender_address, jmr),
            };
            if handled {
                return;
            }
        }
    }

    /// `Core::OnSendMessageResponse()`.
    fn on_send_message_response(
        &self,
        receiver: &SignalingAddress,
        stanza_id: &str,
        status: &HttpStatus,
    ) {
        if status.ok() {
            return;
        }
        if status.error_code() == Code::UNAUTHENTICATED {
            self.handle_http_status_error(status);
            return;
        }
        // "Failed to send message to peer." is logged in C++.
        if stanza_id.is_empty() {
            return;
        }
        let mut error_reply = JingleMessageReply::with_error(ErrorType::Unspecified);
        error_reply.to = self.get_local_address();
        error_reply.from = receiver.clone();
        error_reply.message_id = stanza_id.to_string();
        let xmpp = ChromotingXmppMessage {
            stanza: Some(self.codec.jingle_message_reply_to_xml(&error_reply)),
            iq_stanza: Some(self.codec.jingle_message_reply_to_proto(&error_reply)),
            ..ChromotingXmppMessage::default()
        };
        let crd_message = ChromotingMessage {
            message: Some(ChromotingMessage_MessageOneof::Xmpp(xmpp)),
            ..ChromotingMessage::default()
        };
        self.on_message_received(receiver, &crd_message);
    }

    /// `Core::HandleHttpStatusError()`.
    fn handle_http_status_error(&self, status: &HttpStatus) {
        self.state.borrow_mut().error = Error::NetworkError;
        // The C++ logs the error code, the message and the location.
        if status.error_code() == Code::UNAUTHENTICATED
            || status.error_code() == Code::PERMISSION_DENIED
        {
            if self
                .with_oauth(|getter| getter.invalidate_cache())
                .is_none()
            {
                self.pending_invalidate.set(true);
            }
            if self
                .with_registration(|registration| registration.sign_out())
                .is_none()
            {
                self.pending_sign_out.set(true);
            }
        }
        self.disconnect();
    }

    /// `Core::IsSessionPending()`, over a state that the caller holds.
    fn is_session_pending_in(
        state: &CoreState<C>,
        peer_address: &SignalingAddress,
        sid: &str,
    ) -> bool {
        state
            .outbound_request_to_sid
            .iter()
            .any(|(_, pending)| pending.peer_address == *peer_address && pending.sid == sid)
    }

    /// `Core::ErasePendingInitiates()`, over a state that the caller holds.
    fn erase_pending_initiates_in(
        state: &mut CoreState<C>,
        peer_address: &SignalingAddress,
        sid: &str,
    ) {
        state
            .outbound_request_to_sid
            .retain(|_, pending| !(pending.peer_address == *peer_address && pending.sid == sid));
    }

    /// `Core::EraseSessionState()`, over a state that the caller holds.
    fn erase_session_state_in(
        state: &mut CoreState<C>,
        peer_address: &SignalingAddress,
        sid: &str,
    ) {
        state
            .session_formats
            .erase(&(peer_address.id().to_string(), sid.to_string()));
        Self::erase_pending_initiates_in(state, peer_address, sid);
    }

    /// `Core::EraseSessionState()`.
    fn erase_session_state(&self, peer_address: &SignalingAddress, sid: &str) {
        Self::erase_session_state_in(&mut self.state.borrow_mut(), peer_address, sid);
    }

    /// `Core::GetFormatForMessage(JingleMessage)`.
    fn get_format_for_message(&self, message: &JingleMessage<C>) -> SignalingFormat {
        let mut state = self.state.borrow_mut();
        if message.action() == ActionType::SessionInitiate {
            return if state.send_protobuf_in_initiate {
                SignalingFormat::Both
            } else {
                SignalingFormat::Xml
            };
        }
        let key = (message.to.id().to_string(), message.sid.clone());
        if let Some(format) = state.session_formats.get(&key) {
            return *format;
        }
        // A pending session and an unknown session both default to XML. The
        // C++ logs which of the two it was.
        SignalingFormat::Xml
    }

    /// `Core::GetFormatForMessage(JingleMessageReply)`. The entry is removed.
    fn get_format_for_reply(&self, reply: &JingleMessageReply) -> SignalingFormat {
        let key = (reply.to.id().to_string(), reply.message_id.clone());
        let mut state = self.state.borrow_mut();
        let format = state.incoming_request_formats.peek(&key).copied();
        match format {
            Some(format) => {
                state.incoming_request_formats.erase(&key);
                format
            }
            // "No signaling format recorded for incoming request" is logged.
            None => SignalingFormat::Xml,
        }
    }

    /// `GetNextId()`: `base::NumberToString(base::RandUint64())`.
    fn get_next_id(&self) -> String {
        self.random.next_u64().to_string()
    }
}

impl<C: 'static> Drop for Core<C> {
    fn drop(&mut self) {
        // `~Core()`: signs out, then disconnects. The C++ runs it on the
        // sequence of the strategy, and here the core has no other owner.
        self.drop_core();
    }
}

/// `FtlSignalStrategy`: signaling through the FTL messaging service.
///
/// The C++ class deletes its `Core` after the current task. Here the `Core` is
/// dropped with the strategy, so a message that the messaging client already
/// has is still sent, and its callback finds no core and does nothing.
pub struct FtlSignalStrategy<C: 'static> {
    core: Rc<Core<C>>,
    local_address: SignalingAddress,
}

impl<C: 'static> FtlSignalStrategy<C> {
    /// `FtlSignalStrategy(oauth, registration_manager, messaging_client)`: the
    /// protected constructor of C++, made public, with the codec and the
    /// random numbers that the C++ takes from its globals.
    pub fn new(
        oauth_token_getter: Box<dyn OAuthTokenGetter>,
        registration_manager: Box<dyn RegistrationManager>,
        messaging_client: Rc<dyn FtlMessagingClientApi>,
        codec: Rc<dyn FtlStanzaCodec<C>>,
    ) -> Self {
        Self::with_random(
            oauth_token_getter,
            registration_manager,
            messaging_client,
            codec,
            Rc::new(SystemRandom),
        )
    }

    /// As [`FtlSignalStrategy::new`], with the random numbers of `random`.
    pub fn with_random(
        oauth_token_getter: Box<dyn OAuthTokenGetter>,
        registration_manager: Box<dyn RegistrationManager>,
        messaging_client: Rc<dyn FtlMessagingClientApi>,
        codec: Rc<dyn FtlStanzaCodec<C>>,
        random: Rc<dyn Random>,
    ) -> Self {
        Self {
            core: Core::new(
                oauth_token_getter,
                registration_manager,
                messaging_client,
                codec,
                random,
            ),
            local_address: SignalingAddress::default(),
        }
    }

    /// `FtlSignalStrategy::AddFtlListener()`.
    pub fn add_ftl_listener(&mut self, listener: Weak<RefCell<dyn FtlListener>>) {
        self.core.add_ftl_listener(listener);
    }

    /// `FtlSignalStrategy::RemoveFtlListener()`.
    pub fn remove_ftl_listener(&mut self, listener: &Weak<RefCell<dyn FtlListener>>) {
        self.core.remove_ftl_listener(listener);
    }

    /// `FtlSignalStrategy::SetSendProtobufInInitiate()`.
    pub fn set_send_protobuf_in_initiate(&mut self, send: bool) {
        self.core.set_send_protobuf_in_initiate(send);
    }

    /// `FtlSignalStrategy::SendFtlMessage()`. Returns false if the message
    /// could not be sent.
    pub fn send_ftl_message(
        &mut self,
        destination_address: &SignalingAddress,
        message: ChromotingMessage,
    ) -> bool {
        self.core.send_ftl_message(destination_address, message)
    }
}

impl<C: 'static> SignalStrategy for FtlSignalStrategy<C> {
    type JingleMessage = JingleMessage<C>;
    type JingleMessageReply = JingleMessageReply;
    type Listener = DynListener<C>;

    fn connect(&mut self) {
        self.core.connect();
        self.refresh_local_address();
    }

    fn disconnect(&mut self) {
        self.core.disconnect();
        self.refresh_local_address();
    }

    fn get_state(&self) -> State {
        self.core.get_state()
    }

    fn get_error(&self) -> Error {
        self.core.get_error()
    }

    fn get_local_address(&self) -> &SignalingAddress {
        &self.local_address
    }

    fn add_listener(&mut self, listener: Weak<RefCell<Self::Listener>>) {
        self.core.add_listener(listener);
    }

    fn remove_listener(&mut self, listener: &Weak<RefCell<Self::Listener>>) {
        self.core.remove_listener(listener);
    }

    fn send_message(&mut self, message: JingleMessage<C>) -> bool {
        let result = self.core.send_message(message);
        self.refresh_local_address();
        result
    }

    fn send_reply(&mut self, message: JingleMessageReply) -> bool {
        let result = self.core.send_reply(message);
        self.refresh_local_address();
        result
    }

    fn get_next_id(&mut self) -> String {
        self.core.get_next_id()
    }

    fn is_sign_in_error(&self) -> bool {
        self.core.is_sign_in_error()
    }
}

impl<C: 'static> FtlSignalStrategy<C> {
    /// Copies the local address of the core, since `get_local_address` returns
    /// a reference. The copy is refreshed by each call that takes `&mut self`.
    fn refresh_local_address(&mut self) {
        self.local_address = self.core.get_local_address();
    }
}
