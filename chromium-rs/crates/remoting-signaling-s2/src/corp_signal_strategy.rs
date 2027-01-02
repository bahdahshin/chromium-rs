// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/corp_signal_strategy.{h,cc}`.
//!
//! [`CorpSignalStrategy`] sends and receives Jingle messages through the corp
//! messaging client. The C++ class keeps its state in a `Core`, which owns the
//! client. Here [`Core`] is shared with the callbacks through a `Weak`, and the
//! client is a [`CorpMessagingClientApi`] that the strategy holds as an `Rc`, so
//! no `RefCell` borrow is held while the client or a listener runs.
//!
//! Two things differ from the C++ because of the traits that this port uses:
//!
//! - The conversion of a `JingleMessage` to and from an `IqStanzaStruct` is the
//!   `JingleMessageStructConverter` trait. The converters of
//!   `jingle_message_struct_converter.cc` that take a `JingleMessage` are not in
//!   any crate yet, so the caller supplies them. The reply converters are the
//!   functions of `remoting_base_s6`.
//! - Re-entry from a listener. The C++ `ObserverList` lets a listener call
//!   back into the strategy from its own callback, and the nested notification
//!   reaches it. Here a listener that is already running is borrowed, so a
//!   notification that would reach it again is skipped instead of panicking.
//!   A busy listener does not get the state change or the incoming message
//!   that a nested call causes. Other listeners still get them, in order.
//! - `SignalStrategy::get_local_address` returns a reference, so the strategy
//!   keeps its own copy of the local address. The copy is refreshed by each call
//!   that takes `&mut self`, and the callbacks of the corp client update the
//!   shared value. A read through `&self` alone can see the address from the
//!   last such call.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::task::TaskQueue;
use components_sync_s6::signaling::jingle_data_structures::{JingleMessage, JingleMessageReply};
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s6::jingle_message_struct_converter::{
    jingle_message_reply_from_struct, jingle_message_reply_to_struct,
    signaling_address_to_jabber_id_struct,
};
use remoting_host_s12::signal_strategy::{Error, Listener, SignalStrategy, State};
use remoting_protocol_s3::messaging_service::{
    IqStanzaStruct, MachineInfo, PeerMessageStruct, PeerPayload,
};
use remoting_signaling_4::signaling_address::SignalingAddress;

use crate::corp_messaging_client::{
    CorpHttpTransport, CorpMessagingClient, CorpMessagingClientApi, DoneCallback, MessageCallback,
};

#[cfg(test)]
mod tests;

/// The listener type of the strategy: `SignalStrategy::Listener` for
/// `JingleMessage<C>` and [`JingleMessageReply`].
pub type DynListener<C> =
    dyn Listener<JingleMessage = JingleMessage<C>, JingleMessageReply = JingleMessageReply>;

/// The conversion of a Jingle message to and from its IQ stanza. These are the
/// `JingleMessageToStruct()` and `JingleMessageFromStruct()` functions of
/// `jingle_message_struct_converter.h`.
pub trait JingleMessageStructConverter<C> {
    /// `JingleMessageToStruct(message)`.
    fn jingle_message_to_struct(&self, message: &JingleMessage<C>) -> IqStanzaStruct;

    /// `JingleMessageFromStruct(stanza, &message, &error)`. Returns `None` when
    /// the stanza is not a Jingle message. The C++ error text is not kept.
    fn jingle_message_from_struct(&self, stanza: &IqStanzaStruct) -> Option<JingleMessage<C>>;
}

/// The state of the strategy that the callbacks update (`Core`'s members).
struct CoreState<C> {
    state: State,
    error: Error,
    messaging_authz_token: String,
    local_address: SignalingAddress,
    next_id: i32,
    is_signin_error: bool,
    incoming_message_subscription: Option<Subscription>,
    listeners: Vec<Weak<RefCell<DynListener<C>>>>,
}

/// `CorpSignalStrategy::Core`. The callbacks of the messaging client hold a
/// `Weak` to it.
struct Core<C> {
    messaging_client: Rc<dyn CorpMessagingClientApi>,
    converter: Rc<dyn JingleMessageStructConverter<C>>,
    state: RefCell<CoreState<C>>,
}

/// The listeners that are still alive, in order. The list is copied, and the
/// borrow of the state ends before any listener runs, so a listener can add or
/// remove listeners.
fn live_listeners<C>(core: &Core<C>) -> Vec<Rc<RefCell<DynListener<C>>>> {
    let mut state = core.state.borrow_mut();
    state
        .listeners
        .retain(|listener| listener.strong_count() > 0);
    state.listeners.iter().filter_map(Weak::upgrade).collect()
}

/// `Core::SetState()`: updates the state and tells the listeners, if it changed.
fn set_state<C>(core: &Core<C>, state: State) {
    {
        let mut current = core.state.borrow_mut();
        if current.state == state {
            return;
        }
        current.state = state;
    }
    for listener in live_listeners(core) {
        // A listener that is already running can call back into the strategy,
        // and the change it causes then is not delivered to it: see the module
        // documentation.
        if let Ok(mut listener) = listener.try_borrow_mut() {
            // The C++ loop passes `state_` of the core at each call
            // (`observer.OnSignalingStateChanged(state_)`), not the state of
            // this call, so a nested change is what the later listeners see.
            let current = core.state.borrow().state;
            listener.on_signaling_state_changed(current);
        }
    }
}

/// `Core::Disconnect()`.
fn disconnect<C>(core: &Core<C>) {
    if core.state.borrow().state == State::Disconnected {
        return;
    }
    core.messaging_client.stop_receiving_messages();
    // Dropped after the borrow ends, since dropping it can run code.
    let subscription = core.state.borrow_mut().incoming_message_subscription.take();
    drop(subscription);
    // The local address is not reset: it is cached at a lower layer, and its
    // update callback runs only when the value changes.
    core.state.borrow_mut().messaging_authz_token = String::new();
    set_state(core, State::Disconnected);
}

/// `Core::OnIncomingMessage()`.
fn on_incoming_message<C>(
    core: &Core<C>,
    sender_address: &SignalingAddress,
    message: &PeerMessageStruct,
) {
    let PeerPayload::Iq(iq_stanza) = &message.payload else {
        // A message with a non-IqStanza payload is dropped.
        return;
    };
    let authz_token = &iq_stanza.messaging_authz_token;
    if authz_token.is_empty() {
        // A message without an authz token is dropped.
        return;
    }
    {
        let mut state = core.state.borrow_mut();
        if *authz_token != state.messaging_authz_token {
            state.messaging_authz_token = authz_token.clone();
        }
    }
    if let Some(jingle_message) = core.converter.jingle_message_from_struct(iq_stanza) {
        for listener in live_listeners(core) {
            let Ok(mut listener) = listener.try_borrow_mut() else {
                continue;
            };
            if listener.on_signaling_message(sender_address, &jingle_message) {
                return;
            }
        }
        return;
    }
    let mut jingle_reply = JingleMessageReply::default();
    if jingle_message_reply_from_struct(iq_stanza, &mut jingle_reply) {
        for listener in live_listeners(core) {
            let Ok(mut listener) = listener.try_borrow_mut() else {
                continue;
            };
            if listener.on_signaling_reply(sender_address, &jingle_reply) {
                return;
            }
        }
    }
}

/// `Core::OnChannelReady()`.
fn on_channel_ready<C>(core: &Core<C>) {
    set_state(core, State::Connected);
}

/// `Core::OnSignalingAddressChanged()`.
fn on_signaling_address_changed<C>(core: &Core<C>, address: &SignalingAddress) {
    core.state.borrow_mut().local_address = address.clone();
}

/// `Core::OnChannelClosed()`.
fn on_channel_closed<C>(core: &Core<C>, status: &HttpStatus) {
    {
        let mut state = core.state.borrow_mut();
        if status.error_code() == Code::UNAUTHENTICATED {
            state.error = Error::AuthenticationFailed;
            state.is_signin_error = true;
        } else {
            state.error = Error::NetworkError;
        }
    }
    disconnect(core);
}

/// `Core::Send()`. The message is converted to an IQ stanza with the local
/// address as the sender, and it goes to the authz token of the last message
/// received. Returns false if it is not connected or there is no token.
fn send_iq<C>(core: &Core<C>, iq_stanza: IqStanzaStruct) -> bool {
    let token = {
        let state = core.state.borrow();
        if state.state != State::Connected {
            return false;
        }
        if state.messaging_authz_token.is_empty() {
            return false;
        }
        state.messaging_authz_token.clone()
    };
    let mut iq_stanza = iq_stanza;
    // Use the latest local address for the sender.
    iq_stanza.sender = signaling_address_to_jabber_id_struct(&core.state.borrow().local_address);
    let peer_message = PeerMessageStruct {
        message_id: String::new(),
        payload: PeerPayload::Iq(Box::new(iq_stanza)),
    };
    // The C++ logs a warning for a failed send. That is not ported.
    let on_done: DoneCallback = Box::new(|_status: &HttpStatus| {});
    core.messaging_client
        .send_message(&SignalingAddress::from_id(&token), peer_message, on_done);
    true
}

/// `CorpSignalStrategy`: the signaling connection to the corp messaging service.
pub struct CorpSignalStrategy<C> {
    core: Rc<Core<C>>,
    /// The copy of the local address that [`SignalStrategy::get_local_address`]
    /// returns. See the module documentation.
    local_address: SignalingAddress,
}

impl<C: 'static> CorpSignalStrategy<C> {
    /// `CorpSignalStrategy(url_loader_factory, username, key_pair)`. The C++ makes
    /// the corp messaging client here. In this port the caller gives the
    /// transport, the machine details and the queue of that client, and the
    /// public key that `RsaKeyPair::GetPublicKey()` gives.
    pub fn new(
        username: &str,
        public_key: &str,
        transport: Rc<RefCell<dyn CorpHttpTransport>>,
        machine_info: MachineInfo,
        queue: TaskQueue,
        converter: Rc<dyn JingleMessageStructConverter<C>>,
    ) -> Self {
        let core = Rc::new_cyclic(|weak: &Weak<Core<C>>| {
            let weak_for_address = weak.clone();
            let on_address_changed: Rc<dyn Fn(&SignalingAddress)> =
                Rc::new(move |address: &SignalingAddress| {
                    if let Some(core) = weak_for_address.upgrade() {
                        on_signaling_address_changed(&core, address);
                    }
                });
            let client = CorpMessagingClient::new(
                username,
                public_key,
                transport,
                machine_info,
                on_address_changed,
                queue,
            );
            Core {
                messaging_client: Rc::new(client),
                converter,
                state: RefCell::new(initial_state(SignalingAddress::default())),
            }
        });
        Self {
            core,
            local_address: SignalingAddress::default(),
        }
    }

    /// The private constructor of the C++ class, which the tests use with a
    /// fake messaging client. `local_address` is the address before the first
    /// update.
    #[cfg(test)]
    fn with_messaging_client(
        messaging_client: Rc<dyn CorpMessagingClientApi>,
        local_address: SignalingAddress,
        converter: Rc<dyn JingleMessageStructConverter<C>>,
    ) -> Self {
        let core = Rc::new(Core {
            messaging_client,
            converter,
            state: RefCell::new(initial_state(local_address.clone())),
        });
        Self {
            core,
            local_address,
        }
    }

    /// The copy that `get_local_address` returns, brought up to date with the
    /// core.
    fn refresh_local_address(&mut self) {
        self.local_address = self.core.state.borrow().local_address.clone();
    }

    /// Creates the callback of the incoming messages, which holds a `Weak`.
    fn incoming_message_callback(core: &Rc<Core<C>>) -> MessageCallback {
        let weak = Rc::downgrade(core);
        Rc::new(
            move |sender: &SignalingAddress, message: &PeerMessageStruct| {
                if let Some(core) = weak.upgrade() {
                    on_incoming_message(&core, sender, message);
                }
            },
        )
    }
}

fn initial_state<C>(local_address: SignalingAddress) -> CoreState<C> {
    CoreState {
        state: State::Disconnected,
        error: Error::Ok,
        messaging_authz_token: String::new(),
        local_address,
        next_id: 0,
        is_signin_error: false,
        incoming_message_subscription: None,
        listeners: Vec::new(),
    }
}

impl<C: 'static> SignalStrategy for CorpSignalStrategy<C> {
    type JingleMessage = JingleMessage<C>;
    type JingleMessageReply = JingleMessageReply;
    type Listener = DynListener<C>;

    /// `Connect()`.
    fn connect(&mut self) {
        let core = Rc::clone(&self.core);
        set_state(&core, State::Connecting);
        let subscription = core
            .messaging_client
            .register_message_callback(Self::incoming_message_callback(&core));
        // The old subscription is dropped after the borrow ends.
        let previous = core
            .state
            .borrow_mut()
            .incoming_message_subscription
            .replace(subscription);
        drop(previous);
        let on_ready_core = Rc::downgrade(&core);
        let on_closed_core = Rc::downgrade(&core);
        core.messaging_client.start_receiving_messages(
            Box::new(move || {
                if let Some(core) = on_ready_core.upgrade() {
                    on_channel_ready(&core);
                }
            }),
            Box::new(move |status: &HttpStatus| {
                if let Some(core) = on_closed_core.upgrade() {
                    on_channel_closed(&core, status);
                }
            }),
        );
        self.refresh_local_address();
    }

    /// `Disconnect()`.
    fn disconnect(&mut self) {
        let core = Rc::clone(&self.core);
        disconnect(&core);
        self.refresh_local_address();
    }

    /// `GetState()`.
    fn get_state(&self) -> State {
        self.core.state.borrow().state
    }

    /// `GetError()`.
    fn get_error(&self) -> Error {
        self.core.state.borrow().error
    }

    /// `GetLocalAddress()`: the copy as of the last call that takes `&mut self`.
    fn get_local_address(&self) -> &SignalingAddress {
        &self.local_address
    }

    /// `AddListener()`.
    fn add_listener(&mut self, listener: Weak<RefCell<DynListener<C>>>) {
        self.core.state.borrow_mut().listeners.push(listener);
    }

    /// `RemoveListener()`.
    fn remove_listener(&mut self, listener: &Weak<RefCell<DynListener<C>>>) {
        self.core
            .state
            .borrow_mut()
            .listeners
            .retain(|candidate| !Weak::ptr_eq(candidate, listener));
    }

    /// `SendMessage()`.
    fn send_message(&mut self, message: JingleMessage<C>) -> bool {
        let iq_stanza = self.core.converter.jingle_message_to_struct(&message);
        let sent = send_iq(&self.core, iq_stanza);
        self.refresh_local_address();
        sent
    }

    /// `SendReply()`.
    fn send_reply(&mut self, message: JingleMessageReply) -> bool {
        let iq_stanza = jingle_message_reply_to_struct(&message);
        let sent = send_iq(&self.core, iq_stanza);
        self.refresh_local_address();
        sent
    }

    /// `GetNextId()`: the numbers 0, 1, 2 and so on, as text.
    fn get_next_id(&mut self) -> String {
        let mut state = self.core.state.borrow_mut();
        let id = state.next_id;
        state.next_id += 1;
        id.to_string()
    }

    /// `IsSignInError()`.
    fn is_sign_in_error(&self) -> bool {
        self.core.state.borrow().is_signin_error
    }
}
