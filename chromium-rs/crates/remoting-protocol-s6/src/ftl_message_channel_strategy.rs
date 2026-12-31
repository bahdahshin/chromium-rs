// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_message_channel_strategy.{h,cc}`.
//!
//! The strategy opens the FTL receive-messages stream through a stream opener
//! that the caller supplies, and passes the messages of the stream to the
//! caller. A pong message marks the channel as active.
//!
//! The C++ `WeakPtrFactory` is a shared state here: the stream callbacks hold a
//! `Weak` to the state, so they do nothing after the strategy is dropped.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{
    InboxMessage, ReceiveMessagesResponse, ReceiveMessagesResponse_BodyOneof,
};
use remoting_host_s12::message_channel_strategy::{ChannelClosedCallback, MessageChannelStrategy};
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;

/// `kPongTimeout`: how long the channel waits for a pong before it reopens.
const K_PONG_TIMEOUT: TimeDelta = TimeDelta::from_secs(15);

/// The callback that gets each received message response.
/// `FtlMessageChannelStrategy::MessageReceivedCallback`.
pub type MessageReceivedCallback = Rc<dyn Fn(Box<ReceiveMessagesResponse>)>;

/// The function that opens the stream. It is given the callback for when the
/// channel is ready, the callback for each response, and the callback for when
/// the channel closes. It returns the request that holds the stream.
/// `FtlMessageChannelStrategy::StreamOpener`.
pub type StreamOpener = Rc<
    dyn Fn(
        Box<dyn FnOnce()>,
        MessageReceivedCallback,
        ChannelClosedCallback,
    ) -> Box<ScopedProtobufHttpRequest>,
>;

/// The callback that gets each inbox message.
/// `FtlMessageChannelStrategy::MessageCallback`.
pub type MessageCallback = Rc<dyn Fn(&InboxMessage)>;

/// The callback that the channel sets for a pong. It is shared so that it can
/// run while the state is not borrowed.
type ChannelActiveCallback = Rc<RefCell<Box<dyn FnMut()>>>;

/// The state of the strategy that the stream callbacks reach through a `Weak`.
#[derive(Default)]
struct Inner {
    stream_opener: Option<StreamOpener>,
    on_incoming_msg: Option<MessageCallback>,
    on_channel_active: Option<ChannelActiveCallback>,
}

/// `remoting::FtlMessageChannelStrategy`.
pub struct FtlMessageChannelStrategy {
    inner: Rc<RefCell<Inner>>,
}

impl FtlMessageChannelStrategy {
    /// Creates a strategy. It must be initialized before a channel is created.
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner::default())),
        }
    }

    /// `Initialize`: sets the function that opens the stream and the callback
    /// for the inbox messages.
    pub fn initialize(&mut self, stream_opener: StreamOpener, on_incoming_msg: MessageCallback) {
        let mut inner = self.inner.borrow_mut();
        inner.stream_opener = Some(stream_opener);
        inner.on_incoming_msg = Some(on_incoming_msg);
    }
}

impl Default for FtlMessageChannelStrategy {
    fn default() -> Self {
        Self::new()
    }
}

/// `FtlMessageChannelStrategy::OnReceiveMessagesResponse`.
fn on_receive_messages_response(inner: &RefCell<Inner>, response: Box<ReceiveMessagesResponse>) {
    match response.body.as_ref() {
        Some(ReceiveMessagesResponse_BodyOneof::InboxMessage(message)) => {
            let on_incoming_msg = inner.borrow().on_incoming_msg.clone();
            if let Some(on_incoming_msg) = on_incoming_msg {
                on_incoming_msg(message);
            }
        }
        Some(ReceiveMessagesResponse_BodyOneof::Pong(_)) => {
            let on_channel_active = inner.borrow().on_channel_active.clone();
            if let Some(on_channel_active) = on_channel_active {
                (on_channel_active.borrow_mut().as_mut())();
            }
        }
        Some(ReceiveMessagesResponse_BodyOneof::StartOfBatch(_))
        | Some(ReceiveMessagesResponse_BodyOneof::EndOfBatch(_)) => {}
        other => {
            // The number is the proto field number of the body, which is what
            // the C++ BodyCase prints. 0 is an unset body.
            let body_case = match other {
                None => 0,
                Some(ReceiveMessagesResponse_BodyOneof::InboxMessage(_)) => 2,
                Some(ReceiveMessagesResponse_BodyOneof::Pong(_)) => 3,
                Some(ReceiveMessagesResponse_BodyOneof::StartOfBatch(_)) => 4,
                Some(ReceiveMessagesResponse_BodyOneof::EndOfBatch(_)) => 5,
                Some(ReceiveMessagesResponse_BodyOneof::RefreshResult(_)) => 6,
            };
            eprintln!("Received unknown message type: {body_case}");
        }
    }
}

impl MessageChannelStrategy for FtlMessageChannelStrategy {
    fn set_on_channel_active(&mut self, on_channel_active: Box<dyn FnMut()>) {
        self.inner.borrow_mut().on_channel_active = Some(Rc::new(RefCell::new(on_channel_active)));
    }

    /// `CreateChannel`.
    ///
    /// # Panics
    ///
    /// Panics if [`FtlMessageChannelStrategy::initialize`] has not been called.
    /// Panics if no stream opener was given.
    fn create_channel(
        &mut self,
        on_channel_ready: Box<dyn FnOnce()>,
        on_channel_closed: ChannelClosedCallback,
    ) -> Box<ScopedProtobufHttpRequest> {
        let stream_opener = self.inner.borrow().stream_opener.clone();
        let Some(stream_opener) = stream_opener else {
            panic!("FtlMessageChannelStrategy::initialize must be called before create_channel");
        };
        let weak_inner: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        let on_message: MessageReceivedCallback = Rc::new(move |response| {
            if let Some(inner) = weak_inner.upgrade() {
                on_receive_messages_response(&inner, response);
            }
        });
        stream_opener(on_channel_ready, on_message, on_channel_closed)
    }

    fn get_inactivity_timeout(&self) -> TimeDelta {
        K_PONG_TIMEOUT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{
        ReceiveMessagesResponse_EndOfBatch, ReceiveMessagesResponse_Pong,
        ReceiveMessagesResponse_StartOfBatch,
    };
    use std::cell::Cell;

    /// What the fake stream opener saw: the ready callback and the
    /// response callback of the last stream that was opened.
    #[derive(Default)]
    struct OpenerState {
        on_message: Option<MessageReceivedCallback>,
        on_ready: Option<Box<dyn FnOnce()>>,
        opened: u32,
    }

    fn fake_opener(state: Rc<RefCell<OpenerState>>) -> StreamOpener {
        Rc::new(move |on_ready, on_message, _on_closed| {
            let mut state = state.borrow_mut();
            state.opened += 1;
            state.on_message = Some(on_message);
            state.on_ready = Some(on_ready);
            Box::new(ScopedProtobufHttpRequest::new(Box::new(|| {})))
        })
    }

    fn inbox(message_id: &str) -> Box<ReceiveMessagesResponse> {
        Box::new(ReceiveMessagesResponse {
            body: Some(ReceiveMessagesResponse_BodyOneof::InboxMessage(
                InboxMessage {
                    message_id: message_id.to_string(),
                    ..Default::default()
                },
            )),
            ..Default::default()
        })
    }

    fn strategy_with(
        on_incoming: MessageCallback,
    ) -> (FtlMessageChannelStrategy, Rc<RefCell<OpenerState>>) {
        let state = Rc::new(RefCell::new(OpenerState::default()));
        let mut strategy = FtlMessageChannelStrategy::new();
        strategy.initialize(fake_opener(state.clone()), on_incoming);
        (strategy, state)
    }

    fn message_recorder() -> (MessageCallback, Rc<RefCell<Vec<String>>>) {
        let received = Rc::new(RefCell::new(Vec::new()));
        let sink = received.clone();
        let callback: MessageCallback = Rc::new(move |message: &InboxMessage| {
            sink.borrow_mut().push(message.message_id.clone());
        });
        (callback, received)
    }

    fn response_callback(state: &Rc<RefCell<OpenerState>>) -> MessageReceivedCallback {
        state
            .borrow()
            .on_message
            .clone()
            .expect("a stream must have been opened")
    }

    #[test]
    fn inactivity_timeout_is_the_pong_timeout() {
        let (strategy, _) = strategy_with(Rc::new(|_: &InboxMessage| {}));
        assert_eq!(strategy.get_inactivity_timeout(), TimeDelta::from_secs(15));
    }

    #[test]
    fn create_channel_opens_a_stream_and_runs_on_ready() {
        let (mut strategy, state) = strategy_with(Rc::new(|_: &InboxMessage| {}));
        let ready = Rc::new(Cell::new(false));
        let flag = ready.clone();
        let _request =
            strategy.create_channel(Box::new(move || flag.set(true)), Box::new(|_status| {}));
        assert_eq!(state.borrow().opened, 1);
        let on_ready = state.borrow_mut().on_ready.take().expect("ready callback");
        on_ready();
        assert!(ready.get());
    }

    #[test]
    fn inbox_message_is_passed_to_the_incoming_callback() {
        let (callback, received) = message_recorder();
        let (mut strategy, state) = strategy_with(callback);
        let _request = strategy.create_channel(Box::new(|| {}), Box::new(|_status| {}));
        let on_message = response_callback(&state);
        on_message(inbox("msg_1"));
        on_message(inbox("msg_2"));
        assert_eq!(
            received.borrow().as_slice(),
            &["msg_1".to_string(), "msg_2".to_string()]
        );
    }

    #[test]
    fn pong_runs_the_channel_active_callback() {
        let (mut strategy, state) = strategy_with(Rc::new(|_: &InboxMessage| {}));
        let count = Rc::new(Cell::new(0));
        let counter = count.clone();
        strategy.set_on_channel_active(Box::new(move || counter.set(counter.get() + 1)));
        let _request = strategy.create_channel(Box::new(|| {}), Box::new(|_status| {}));
        let on_message = response_callback(&state);
        on_message(Box::new(ReceiveMessagesResponse {
            body: Some(ReceiveMessagesResponse_BodyOneof::Pong(
                ReceiveMessagesResponse_Pong::default(),
            )),
            ..Default::default()
        }));
        on_message(Box::new(ReceiveMessagesResponse {
            body: Some(ReceiveMessagesResponse_BodyOneof::Pong(
                ReceiveMessagesResponse_Pong::default(),
            )),
            ..Default::default()
        }));
        assert_eq!(count.get(), 2);
    }

    #[test]
    fn batch_markers_and_unknown_bodies_do_not_reach_the_callbacks() {
        let (callback, received) = message_recorder();
        let (mut strategy, state) = strategy_with(callback);
        let count = Rc::new(Cell::new(0));
        let counter = count.clone();
        strategy.set_on_channel_active(Box::new(move || counter.set(counter.get() + 1)));
        let _request = strategy.create_channel(Box::new(|| {}), Box::new(|_status| {}));
        let on_message = response_callback(&state);
        on_message(Box::new(ReceiveMessagesResponse {
            body: Some(ReceiveMessagesResponse_BodyOneof::StartOfBatch(
                ReceiveMessagesResponse_StartOfBatch::default(),
            )),
            ..Default::default()
        }));
        on_message(Box::new(ReceiveMessagesResponse {
            body: Some(ReceiveMessagesResponse_BodyOneof::EndOfBatch(
                ReceiveMessagesResponse_EndOfBatch::default(),
            )),
            ..Default::default()
        }));
        on_message(Box::default());
        assert!(received.borrow().is_empty());
        assert_eq!(count.get(), 0);
    }

    #[test]
    fn responses_after_the_strategy_is_dropped_do_nothing() {
        let (callback, received) = message_recorder();
        let (mut strategy, state) = strategy_with(callback);
        let _request = strategy.create_channel(Box::new(|| {}), Box::new(|_status| {}));
        let on_message = response_callback(&state);
        drop(strategy);
        on_message(inbox("late"));
        assert!(received.borrow().is_empty());
    }

    #[test]
    #[should_panic(expected = "initialize must be called")]
    fn create_channel_without_initialize_panics() {
        let mut strategy = FtlMessageChannelStrategy::new();
        let _request = strategy.create_channel(Box::new(|| {}), Box::new(|_status| {}));
    }
}

#[cfg(test)]
mod channel_tests;
