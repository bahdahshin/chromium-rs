// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/host_event_dispatcher.{h,cc}`.
//!
//! The host receives the input events of the client on the event channel and
//! passes them to the [`InputStub`] that is set. The C++ `OnIncomingMessage` is
//! the handler [`HostIncomingMessageHandler`], which shares its state with the
//! dispatcher through an `Rc`, so the channel never keeps the dispatcher alive
//! through a cycle.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_proto::remoting::proto::internal::EventMessage;
use remoting_base_s1::constants::EVENT_CHANNEL_NAME;
use remoting_base_s2::protocol::input_stub::InputStub;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_protocol_s1::input_event_timestamps::{
    InputEventTimestamps, InputEventTimestampsSource, InputEventTimestampsSourceImpl,
};
use remoting_protocol_s4::channel_dispatcher_base::{
    ChannelDispatcherBase, ChannelDispatcherEventHandler, IncomingMessageHandler,
};
use remoting_protocol_s4::message_serialization::parse_message;

use crate::system_clock::SystemClock;

/// The largest event message that is dispatched, in bytes. A larger message is
/// dropped.
pub const K_MAX_EVENT_MESSAGE_SIZE_BYTES: usize = 4096;

/// The interval in which a dropped oversized message is logged.
const K_OVERSIZED_MESSAGE_LOG_INTERVAL: TimeDelta = TimeDelta::from_secs(10);

/// The sink for the warnings of the dispatcher. The C++ `LOG(WARNING)` writes
/// the message to the log, which is standard error in this port.
pub type WarningLog = Rc<dyn Fn(&str)>;

/// The state that the dispatcher and its message handler share.
struct Shared {
    /// Not owned: the caller keeps the input stub alive, as the C++ requires.
    input_stub: RefCell<Option<Weak<RefCell<dyn InputStub>>>>,
    timestamps_source: Rc<InputEventTimestampsSourceImpl>,
    /// The last time a dropped oversized message was logged.
    last_oversized_message_log_time: Cell<TimeTicks>,
    clock: Rc<dyn Clock>,
    log: WarningLog,
}

impl Shared {
    /// `HostEventDispatcher::OnOversizedMessageDropped`.
    fn on_oversized_message_dropped(&self, message_size: usize) {
        // The C++ comment about telling the client is not carried over.
        let now = self.clock.now_ticks();
        let last = self.last_oversized_message_log_time.get();
        if !last.is_null() && (now - last) < K_OVERSIZED_MESSAGE_LOG_INTERVAL {
            return;
        }
        self.last_oversized_message_log_time.set(now);
        (self.log)(&format!(
            "Dropped an event message of {} bytes (limit is {} bytes).",
            message_size, K_MAX_EVENT_MESSAGE_SIZE_BYTES
        ));
    }

    /// `HostEventDispatcher::OnIncomingMessage`.
    fn on_incoming_message(&self, buffer: Box<CompoundBuffer>) {
        if buffer.total_bytes() > K_MAX_EVENT_MESSAGE_SIZE_BYTES {
            self.on_oversized_message_dropped(buffer.total_bytes());
            return;
        }
        let stub = match self.input_stub.borrow().as_ref().and_then(Weak::upgrade) {
            Some(stub) => stub,
            None => return,
        };
        let Some(message) = parse_message::<EventMessage>(&buffer) else {
            return;
        };

        self.timestamps_source
            .on_event_received(InputEventTimestamps {
                client_timestamp: TimeTicks::from_origin(TimeDelta::from_micros(
                    message.timestamp(),
                )),
                host_timestamp: self.clock.now_ticks(),
            });

        let mut stub = stub.borrow_mut();
        if let Some(event) = message.key_event.as_ref() {
            if event.has_usb_keycode() && event.has_pressed() {
                stub.inject_key_event(event);
            } else {
                (self.log)("Received invalid key event.");
            }
        } else if let Some(event) = message.text_event.as_ref() {
            if event.has_text() {
                stub.inject_text_event(event);
            } else {
                (self.log)("Received invalid text event.");
            }
        } else if let Some(event) = message.mouse_event.as_ref() {
            let has_absolute = event.has_x() || event.has_y() || event.has_fractional_coordinate();
            let has_relative = event.has_delta_x() || event.has_delta_y();
            if has_absolute && has_relative {
                (self.log)("Received mouse event with both absolute and relative coordinates.");
            } else {
                stub.inject_mouse_event(event);
            }
        } else if let Some(event) = message.touch_event.as_ref() {
            stub.inject_touch_event(event);
        } else {
            (self.log)("Unknown event message received.");
        }
    }
}

/// The `OnIncomingMessage` of the host dispatcher.
struct HostIncomingMessageHandler {
    shared: Rc<Shared>,
}

impl IncomingMessageHandler for HostIncomingMessageHandler {
    fn on_incoming_message(&self, buffer: Box<CompoundBuffer>) {
        self.shared.on_incoming_message(buffer);
    }
}

/// `remoting::protocol::HostEventDispatcher`: receives the input events of the
/// client and passes them to the input stub.
pub struct HostEventDispatcher {
    base: ChannelDispatcherBase,
    shared: Rc<Shared>,
}

impl HostEventDispatcher {
    /// Creates a dispatcher that reads the system clock and writes its warnings
    /// to standard error.
    pub fn new() -> Self {
        Self::new_with_clock_and_log(
            Rc::new(SystemClock),
            Rc::new(|message: &str| eprintln!("{message}")),
        )
    }

    /// Creates a dispatcher that reads `clock` and passes its warnings to `log`.
    pub fn new_with_clock_and_log(clock: Rc<dyn Clock>, log: WarningLog) -> Self {
        let shared = Rc::new(Shared {
            input_stub: RefCell::new(None),
            timestamps_source: Rc::new(InputEventTimestampsSourceImpl::new()),
            last_oversized_message_log_time: Cell::new(TimeTicks::default()),
            clock,
            log,
        });
        let handler = Rc::new(HostIncomingMessageHandler {
            shared: shared.clone(),
        });
        Self {
            base: ChannelDispatcherBase::new(EVENT_CHANNEL_NAME, handler),
            shared,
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

    /// Sets the input stub that gets each incoming input message. The dispatcher
    /// does not own it. Messages received while no input stub is set are
    /// dropped, and so are messages whose stub has been dropped.
    pub fn set_input_stub(&self, input_stub: Option<Weak<RefCell<dyn InputStub>>>) {
        *self.shared.input_stub.borrow_mut() = input_stub;
    }

    /// The timestamps source of the events received on the input channel.
    ///
    /// The timestamps are generated as the events are received. Any delay in
    /// the input injector is not included.
    pub fn event_timestamps_source(&self) -> Rc<dyn InputEventTimestampsSource> {
        self.shared.timestamps_source.clone()
    }
}

impl Default for HostEventDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{open_pipe, receive_bytes, FakeMessagePipe, NoEvents};
    use chromium_base::time::TestClock;
    use chromium_proto::remoting::proto::event::{KeyEvent, MouseEvent, TextEvent, TouchEvent};
    use chromium_proto::wire::Message;
    use std::cell::RefCell;

    const K_KEY_A: u32 = 0x070004;

    /// An input stub that records the events it gets.
    #[derive(Default)]
    struct RecordingInputStub {
        keys: Vec<KeyEvent>,
        texts: Vec<TextEvent>,
        mice: Vec<MouseEvent>,
        touches: Vec<TouchEvent>,
    }

    impl InputStub for RecordingInputStub {
        fn inject_key_event(&mut self, event: &KeyEvent) {
            self.keys.push(event.clone());
        }
        fn inject_text_event(&mut self, event: &TextEvent) {
            self.texts.push(event.clone());
        }
        fn inject_mouse_event(&mut self, event: &MouseEvent) {
            self.mice.push(event.clone());
        }
        fn inject_touch_event(&mut self, event: &TouchEvent) {
            self.touches.push(event.clone());
        }
    }

    fn key_event_message() -> EventMessage {
        EventMessage {
            timestamp: Some(1),
            key_event: Some(KeyEvent {
                usb_keycode: Some(K_KEY_A),
                pressed: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// A text event message of exactly `size_bytes` bytes when encoded.
    fn text_event_message_of_size(size_bytes: usize) -> EventMessage {
        let with_text = |len: usize| EventMessage {
            timestamp: Some(1),
            text_event: Some(TextEvent {
                text: Some("a".repeat(len)),
                ..Default::default()
            }),
            ..Default::default()
        };
        // The bytes used for everything except the text.
        let overhead = with_text(size_bytes).encode().len() - size_bytes;
        with_text(size_bytes - overhead)
    }

    struct Fixture {
        dispatcher: HostEventDispatcher,
        pipe: Rc<RefCell<crate::test_support::FakePipeState>>,
        stub: Rc<RefCell<RecordingInputStub>>,
        clock: TestClock,
        logs: Rc<RefCell<Vec<String>>>,
        _handler: Rc<dyn ChannelDispatcherEventHandler>,
    }

    fn fixture() -> Fixture {
        let clock = TestClock::default();
        let logs = Rc::new(RefCell::new(Vec::new()));
        let log_sink = logs.clone();
        let dispatcher = HostEventDispatcher::new_with_clock_and_log(
            Rc::new(clock.clone()),
            Rc::new(move |message: &str| log_sink.borrow_mut().push(message.to_string())),
        );
        let stub = Rc::new(RefCell::new(RecordingInputStub::default()));
        let stub_dyn: Rc<RefCell<dyn InputStub>> = stub.clone();
        dispatcher.set_input_stub(Some(Rc::downgrade(&stub_dyn)));
        let (pipe, state) = FakeMessagePipe::new();
        let handler: Rc<dyn ChannelDispatcherEventHandler> = Rc::new(NoEvents);
        dispatcher.init(Box::new(pipe), Rc::downgrade(&handler));
        open_pipe(&state);
        Fixture {
            dispatcher,
            pipe: state,
            stub,
            clock,
            logs,
            _handler: handler,
        }
    }

    fn deliver(fixture: &Fixture, message: &EventMessage) {
        receive_bytes(&fixture.pipe, &message.encode());
    }

    #[test]
    fn dispatches_key_event() {
        let f = fixture();
        deliver(&f, &key_event_message());
        let stub = f.stub.borrow();
        assert_eq!(stub.keys.len(), 1);
        assert_eq!(stub.keys[0].usb_keycode(), K_KEY_A);
        assert!(stub.keys[0].pressed());
    }

    #[test]
    fn dispatches_text_event() {
        let f = fixture();
        let message = EventMessage {
            timestamp: Some(1),
            text_event: Some(TextEvent {
                text: Some("text".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };
        deliver(&f, &message);
        let stub = f.stub.borrow();
        assert_eq!(stub.texts.len(), 1);
        assert_eq!(stub.texts[0].text(), "text");
    }

    #[test]
    fn dispatches_event_message_at_size_limit() {
        let f = fixture();
        let message = text_event_message_of_size(K_MAX_EVENT_MESSAGE_SIZE_BYTES);
        assert_eq!(message.encode().len(), K_MAX_EVENT_MESSAGE_SIZE_BYTES);
        deliver(&f, &message);
        assert_eq!(f.stub.borrow().texts.len(), 1);
    }

    #[test]
    fn drops_event_message_over_size_limit() {
        let f = fixture();
        // A well-formed message that would be dispatched if it were not for
        // the size limit.
        let oversized = text_event_message_of_size(K_MAX_EVENT_MESSAGE_SIZE_BYTES + 1);
        assert_eq!(oversized.encode().len(), K_MAX_EVENT_MESSAGE_SIZE_BYTES + 1);
        deliver(&f, &oversized);
        assert!(f.stub.borrow().texts.is_empty());
        assert!(f
            .dispatcher
            .event_timestamps_source()
            .take_last_event_timestamps()
            .is_null());

        // The channel stays open and later messages are dispatched.
        assert!(f.dispatcher.base().is_connected());
        deliver(&f, &key_event_message());
        assert_eq!(f.stub.borrow().keys.len(), 1);
    }

    #[test]
    fn drops_event_message_when_no_input_stub_is_set() {
        let f = fixture();
        f.dispatcher.set_input_stub(None);
        deliver(&f, &key_event_message());
        assert!(f.stub.borrow().keys.is_empty());

        let stub_dyn: Rc<RefCell<dyn InputStub>> = f.stub.clone();
        f.dispatcher.set_input_stub(Some(Rc::downgrade(&stub_dyn)));
        deliver(&f, &key_event_message());
        assert_eq!(f.stub.borrow().keys.len(), 1);
    }

    #[test]
    fn records_timestamps_of_received_events() {
        let f = fixture();
        deliver(&f, &key_event_message());
        let timestamps = f
            .dispatcher
            .event_timestamps_source()
            .take_last_event_timestamps();
        assert!(!timestamps.is_null());
        assert_eq!(
            timestamps.client_timestamp,
            TimeTicks::from_origin(TimeDelta::from_micros(1))
        );
        assert_eq!(timestamps.host_timestamp, f.clock.now_ticks());
    }

    #[test]
    fn mouse_event_with_absolute_and_relative_coordinates_is_dropped() {
        let f = fixture();
        let message = EventMessage {
            timestamp: Some(1),
            mouse_event: Some(MouseEvent {
                x: Some(1),
                delta_x: Some(2),
                ..Default::default()
            }),
            ..Default::default()
        };
        deliver(&f, &message);
        assert!(f.stub.borrow().mice.is_empty());
        assert_eq!(
            f.logs.borrow().as_slice(),
            &["Received mouse event with both absolute and relative coordinates."]
        );
    }

    #[test]
    fn limits_oversized_message_warning_rate() {
        let f = fixture();
        let oversized = text_event_message_of_size(K_MAX_EVENT_MESSAGE_SIZE_BYTES + 1);
        let larger = text_event_message_of_size(K_MAX_EVENT_MESSAGE_SIZE_BYTES + 100);
        assert_eq!(oversized.encode().len(), K_MAX_EVENT_MESSAGE_SIZE_BYTES + 1);
        assert_eq!(larger.encode().len(), K_MAX_EVENT_MESSAGE_SIZE_BYTES + 100);

        // Only the first of these messages is logged.
        deliver(&f, &oversized);
        deliver(&f, &oversized);
        f.clock.advance(TimeDelta::from_secs(9));
        deliver(&f, &oversized);
        // The logging interval has passed, so this message is logged.
        f.clock.advance(TimeDelta::from_secs(1));
        deliver(&f, &larger);

        assert_eq!(
            f.logs.borrow().as_slice(),
            &[
                "Dropped an event message of 4097 bytes (limit is 4096 bytes).".to_string(),
                "Dropped an event message of 4196 bytes (limit is 4096 bytes).".to_string(),
            ]
        );
    }
}
