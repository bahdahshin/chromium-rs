// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/client_event_dispatcher.{h,cc}`.
//!
//! The client sends input events on the event channel. It never receives any,
//! and logs the messages that it does receive.

use std::rc::{Rc, Weak};

use chromium_base::time::Clock;
use chromium_proto::remoting::proto::event::{KeyEvent, MouseEvent, TextEvent, TouchEvent};
use chromium_proto::remoting::proto::internal::EventMessage;
use remoting_base_s1::constants::EVENT_CHANNEL_NAME;
use remoting_base_s2::protocol::input_stub::InputStub;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_protocol_s4::channel_dispatcher_base::{
    ChannelDispatcherBase, ChannelDispatcherEventHandler, IncomingMessageHandler,
};

use crate::system_clock::SystemClock;

/// The `OnIncomingMessage` of the client. It logs each message as unexpected.
struct UnexpectedMessageHandler;

impl IncomingMessageHandler for UnexpectedMessageHandler {
    fn on_incoming_message(&self, _message: Box<CompoundBuffer>) {
        eprintln!("Received unexpected message on the event channel.");
    }
}

/// `remoting::protocol::ClientEventDispatcher`: sends the input events of the
/// client on the event channel.
pub struct ClientEventDispatcher {
    base: ChannelDispatcherBase,
}

impl ClientEventDispatcher {
    /// Creates a dispatcher for the event channel.
    pub fn new() -> Self {
        Self {
            base: ChannelDispatcherBase::new(EVENT_CHANNEL_NAME, Rc::new(UnexpectedMessageHandler)),
        }
    }

    /// The channel dispatcher that this class derives from.
    pub fn base(&self) -> &ChannelDispatcherBase {
        &self.base
    }

    /// `ChannelDispatcherBase::Init`: starts the channel on `message_pipe`.
    pub fn init(
        &self,
        message_pipe: Box<
            dyn remoting_base_s2::protocol::message_pipe::MessagePipe<CompoundBuffer>,
        >,
        event_handler: Weak<dyn ChannelDispatcherEventHandler>,
    ) {
        self.base.init(message_pipe, event_handler);
    }

    /// Builds an event message with the current time, as the C++ does with
    /// `base::TimeTicks::Now().ToInternalValue()`, and sends it.
    fn send_event(&self, fill: impl FnOnce(&mut EventMessage)) {
        let mut message = EventMessage::default();
        let now = SystemClock.now_ticks();
        message.timestamp = Some(now.since_origin().in_micros());
        fill(&mut message);
        self.base.send(&message, Box::new(|| {}));
    }
}

impl Default for ClientEventDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl InputStub for ClientEventDispatcher {
    fn inject_key_event(&mut self, event: &KeyEvent) {
        debug_assert!(event.has_usb_keycode());
        debug_assert!(event.has_pressed());
        let event = event.clone();
        self.send_event(|message| message.key_event = Some(event));
    }

    fn inject_text_event(&mut self, event: &TextEvent) {
        debug_assert!(event.has_text());
        let event = event.clone();
        self.send_event(|message| message.text_event = Some(event));
    }

    fn inject_mouse_event(&mut self, event: &MouseEvent) {
        let event = event.clone();
        self.send_event(|message| message.mouse_event = Some(event));
    }

    fn inject_touch_event(&mut self, event: &TouchEvent) {
        let event = event.clone();
        self.send_event(|message| message.touch_event = Some(event));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{open_pipe, FakeMessagePipe, NoEvents};
    use chromium_proto::wire::Message;
    use std::rc::Rc;

    const K_KEY_A: u32 = 0x070004;

    /// A dispatcher on a fake pipe, opened. The test keeps the pipe state and
    /// the event handler, which the dispatcher refers to weakly.
    fn open_dispatcher() -> (
        ClientEventDispatcher,
        Rc<std::cell::RefCell<crate::test_support::FakePipeState>>,
        Rc<dyn ChannelDispatcherEventHandler>,
    ) {
        let dispatcher = ClientEventDispatcher::new();
        let (pipe, state) = FakeMessagePipe::new();
        let handler: Rc<dyn ChannelDispatcherEventHandler> = Rc::new(NoEvents);
        dispatcher.init(Box::new(pipe), Rc::downgrade(&handler));
        open_pipe(&state);
        (dispatcher, state, handler)
    }

    fn decode_sent(
        state: &Rc<std::cell::RefCell<crate::test_support::FakePipeState>>,
    ) -> Vec<EventMessage> {
        state
            .borrow()
            .sent
            .iter()
            .map(|bytes| EventMessage::decode(bytes).expect("sent message must parse"))
            .collect()
    }

    #[test]
    fn channel_name_is_the_event_channel() {
        let dispatcher = ClientEventDispatcher::new();
        assert_eq!(dispatcher.base().channel_name(), "event");
    }

    #[test]
    fn inject_key_event_sends_key_event_with_timestamp() {
        let (mut dispatcher, state, _handler) = open_dispatcher();
        let event = KeyEvent {
            usb_keycode: Some(K_KEY_A),
            pressed: Some(true),
            ..Default::default()
        };
        dispatcher.inject_key_event(&event);
        let sent = decode_sent(&state);
        assert_eq!(sent.len(), 1);
        assert!(sent[0].timestamp.is_some());
        assert_eq!(sent[0].key_event, Some(event));
        assert!(sent[0].text_event.is_none());
    }

    #[test]
    fn inject_text_event_sends_text_event() {
        let (mut dispatcher, state, _handler) = open_dispatcher();
        let event = TextEvent {
            text: Some("text".to_string()),
            ..Default::default()
        };
        dispatcher.inject_text_event(&event);
        let sent = decode_sent(&state);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].text_event, Some(event));
    }

    #[test]
    fn inject_mouse_event_sends_mouse_event() {
        let (mut dispatcher, state, _handler) = open_dispatcher();
        let event = MouseEvent {
            x: Some(10),
            y: Some(20),
            ..Default::default()
        };
        dispatcher.inject_mouse_event(&event);
        let sent = decode_sent(&state);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].mouse_event, Some(event));
    }

    #[test]
    fn inject_touch_event_sends_touch_event() {
        let (mut dispatcher, state, _handler) = open_dispatcher();
        let event = TouchEvent::default();
        dispatcher.inject_touch_event(&event);
        let sent = decode_sent(&state);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].touch_event, Some(event));
    }

    #[test]
    fn timestamps_do_not_go_backwards() {
        let (mut dispatcher, state, _handler) = open_dispatcher();
        dispatcher.inject_mouse_event(&MouseEvent::default());
        dispatcher.inject_mouse_event(&MouseEvent::default());
        let sent = decode_sent(&state);
        assert!(sent[0].timestamp() <= sent[1].timestamp());
    }
}
