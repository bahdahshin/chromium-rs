// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of the dispatchers. They are compiled only for tests.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use remoting_base_s2::protocol::message_pipe::{MessageLite, MessagePipe, MessagePipeEventHandler};
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_protocol_s4::channel_dispatcher_base::{
    ChannelDispatcherBase, ChannelDispatcherEventHandler,
};

/// What a [`FakeMessagePipe`] has seen. The test keeps a handle to it, since
/// the pipe itself is moved into the dispatcher.
#[derive(Default)]
pub struct FakePipeState {
    /// The serialized messages that were sent, in order.
    pub sent: Vec<Vec<u8>>,
    /// The handler that `start` was given.
    pub handler: Option<Weak<dyn MessagePipeEventHandler<CompoundBuffer>>>,
}

/// A message pipe that records what is sent and calls `done` at once.
pub struct FakeMessagePipe {
    state: Rc<RefCell<FakePipeState>>,
}

impl FakeMessagePipe {
    /// Creates a pipe and the handle to its state.
    pub fn new() -> (Self, Rc<RefCell<FakePipeState>>) {
        let state = Rc::new(RefCell::new(FakePipeState::default()));
        (
            Self {
                state: state.clone(),
            },
            state,
        )
    }
}

impl MessagePipe<CompoundBuffer> for FakeMessagePipe {
    fn start(&mut self, event_handler: Weak<dyn MessagePipeEventHandler<CompoundBuffer>>) {
        self.state.borrow_mut().handler = Some(event_handler);
    }

    fn send(&mut self, message: &dyn MessageLite, done: Box<dyn FnOnce()>) {
        let mut bytes = Vec::new();
        message.serialize_to(&mut bytes);
        self.state.borrow_mut().sent.push(bytes);
        done();
    }
}

/// Opens the pipe of `state`: the handler is told the pipe is open.
pub fn open_pipe(state: &Rc<RefCell<FakePipeState>>) {
    let handler = state.borrow().handler.clone();
    if let Some(handler) = handler.and_then(|h| h.upgrade()) {
        handler.on_message_pipe_open();
    }
}

/// Delivers `bytes` to the handler of the pipe, as if the peer sent them.
pub fn receive_bytes(state: &Rc<RefCell<FakePipeState>>, bytes: &[u8]) {
    let handler = state.borrow().handler.clone();
    if let Some(handler) = handler.and_then(|h| h.upgrade()) {
        let mut buffer = CompoundBuffer::new();
        buffer.append_copy_of(bytes);
        handler.on_message_received(Box::new(buffer));
    }
}

/// An event handler of the dispatchers that does nothing.
pub struct NoEvents;

impl ChannelDispatcherEventHandler for NoEvents {
    fn on_channel_initialized(&self, _channel_dispatcher: &ChannelDispatcherBase) {}
    fn on_channel_closed(&self, _channel_dispatcher: &ChannelDispatcherBase) {}
}
