// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/corp_message_channel_strategy.{h,cc}`.
//!
//! [`CorpMessageChannelStrategy`] opens the corp message stream, and passes the
//! messages of the stream to the callbacks of the caller. The stream itself is
//! made by the `StreamOpener` that the caller gives to
//! [`CorpMessageChannelStrategy::initialize`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use remoting_host_s12::message_channel_strategy::{ChannelClosedCallback, MessageChannelStrategy};
use remoting_protocol_s3::messaging_service::{
    HostOpenChannelMessage, HostOpenChannelResponseStruct, PeerMessageStruct,
};
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;
use remoting_signaling_4::signaling_address::SignalingAddress;

/// `CorpMessageChannelStrategy::MessageReceivedCallback`: gets each response
/// of the stream. It runs once per response.
pub type MessageReceivedCallback = Rc<dyn Fn(Box<HostOpenChannelResponseStruct>)>;

/// `CorpMessageChannelStrategy::StreamOpener`: opens the stream. `on_channel_ready`
/// runs when the stream starts, and `on_channel_closed` when it closes.
pub type StreamOpener = Rc<
    dyn Fn(
        Box<dyn FnOnce()>,
        MessageReceivedCallback,
        ChannelClosedCallback,
    ) -> Box<ScopedProtobufHttpRequest>,
>;

/// `CorpMessageChannelStrategy::MessageCallback`: gets the peer messages.
pub type MessageCallback = Rc<dyn Fn(&PeerMessageStruct)>;

/// `CorpMessageChannelStrategy::SignalingAddressChangedCallback`.
pub type SignalingAddressChangedCallback = Rc<dyn Fn(&SignalingAddress)>;

/// The inactivity timeout before `initialize` has set one: the value that the
/// C++ comment calls generous.
const K_INITIAL_INACTIVITY_TIMEOUT_SECONDS: i64 = 60;

/// The state that the callbacks of the stream update.
#[derive(Default)]
struct State {
    stream_opener: Option<StreamOpener>,
    on_incoming_msg: Option<MessageCallback>,
    local_address: SignalingAddress,
    on_signaling_address_changed: Option<SignalingAddressChangedCallback>,
    on_channel_active: Option<Box<dyn FnMut()>>,
    inactivity_timeout: Option<TimeDelta>,
}

/// `CorpMessageChannelStrategy`: the message channel of the corp service.
#[derive(Default)]
pub struct CorpMessageChannelStrategy {
    state: Rc<RefCell<State>>,
}

impl CorpMessageChannelStrategy {
    /// `CorpMessageChannelStrategy()`. The strategy must be initialized before
    /// it creates a channel.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Initialize()`: sets the stream opener and the callbacks.
    pub fn initialize(
        &mut self,
        stream_opener: StreamOpener,
        on_incoming_msg: MessageCallback,
        on_signaling_address_changed: SignalingAddressChangedCallback,
    ) {
        let mut state = self.state.borrow_mut();
        state.stream_opener = Some(stream_opener);
        state.on_incoming_msg = Some(on_incoming_msg);
        state.on_signaling_address_changed = Some(on_signaling_address_changed);
        // The message channel expects an inactivity timeout as soon as the
        // channel is created. The server gives the real one in the channel
        // open message, which replaces this value.
        state.inactivity_timeout = Some(TimeDelta::from_secs(K_INITIAL_INACTIVITY_TIMEOUT_SECONDS));
    }
}

/// `OnReceiveMessagesResponse()`: handles one response of the stream.
fn on_receive_messages_response(state: &RefCell<State>, response: HostOpenChannelResponseStruct) {
    match response.message {
        HostOpenChannelMessage::ChannelOpen(channel_open) => {
            let new_address = SignalingAddress::from_id(&channel_open.signaling_address.jid);
            let changed = {
                let mut state = state.borrow_mut();
                state.inactivity_timeout = channel_open.inactivity_timeout;
                if state.local_address != new_address {
                    state.local_address = new_address;
                    Some((
                        state.on_signaling_address_changed.clone(),
                        state.local_address.clone(),
                    ))
                } else {
                    None
                }
            };
            if let Some((Some(on_changed), address)) = changed {
                on_changed(&address);
            }
        }
        HostOpenChannelMessage::ChannelActive(_) => {
            // Take the callback out while it runs, so that the state is not
            // borrowed during the call. Put it back unless it was replaced.
            let callback = state.borrow_mut().on_channel_active.take();
            if let Some(mut callback) = callback {
                callback();
                let mut state = state.borrow_mut();
                if state.on_channel_active.is_none() {
                    state.on_channel_active = Some(callback);
                }
            }
        }
        HostOpenChannelMessage::PeerMessage(peer_message) => {
            let on_incoming_msg = state.borrow().on_incoming_msg.clone();
            if let Some(on_incoming_msg) = on_incoming_msg {
                on_incoming_msg(&peer_message);
            }
        }
    }
}

impl MessageChannelStrategy for CorpMessageChannelStrategy {
    /// `set_on_channel_active()`: the closure runs for each channel active
    /// message.
    fn set_on_channel_active(&mut self, on_channel_active: Box<dyn FnMut()>) {
        self.state.borrow_mut().on_channel_active = Some(on_channel_active);
    }

    /// `CreateChannel()`: opens the stream. The responses of the stream reach
    /// this strategy only while it is alive.
    fn create_channel(
        &mut self,
        on_channel_ready: Box<dyn FnOnce()>,
        on_channel_closed: ChannelClosedCallback,
    ) -> Box<ScopedProtobufHttpRequest> {
        let stream_opener = self.state.borrow().stream_opener.clone();
        let Some(stream_opener) = stream_opener else {
            unreachable!("CreateChannel() is called after Initialize()");
        };
        let weak_state: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        let on_incoming_msg: MessageReceivedCallback =
            Rc::new(move |response: Box<HostOpenChannelResponseStruct>| {
                if let Some(state) = weak_state.upgrade() {
                    on_receive_messages_response(&state, *response);
                }
            });
        stream_opener(on_channel_ready, on_incoming_msg, on_channel_closed)
    }

    /// `GetInactivityTimeout()`. If no timeout has been set, the result is
    /// zero.
    fn get_inactivity_timeout(&self) -> TimeDelta {
        self.state.borrow().inactivity_timeout.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
