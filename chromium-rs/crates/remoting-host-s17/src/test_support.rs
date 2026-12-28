// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test fakes that the C++ tests of this slice use from `remoting/protocol`
//! and `remoting/host/remote_open_url`. They are only compiled for the tests.
//!
//! - `FakeMessagePipe` is `protocol::FakeMessagePipe` in the synchronous mode
//!   (`asynchronous = false`). Sends are recorded and their `done` runs at
//!   once, and the events of the pipe are delivered at once.
//! - `FakeUrlForwarderConfigurator` is `fake_url_forwarder_configurator.{h,cc}`.
//!   It answers "not set up" and `FAILED`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::url_forwarder_control::UrlForwarderControl_SetUpUrlForwarderResponse_State;
use chromium_proto::wire::Message;
use remoting_base_s2::protocol::message_pipe::{MessageLite, MessagePipe, MessagePipeEventHandler};
use remoting_base_s4::compound_buffer::CompoundBuffer;

use remoting_host_s1::remote_open_url::url_forwarder_configurator::{
    IsUrlForwarderSetUpCallback, SetUpUrlForwarderCallback, UrlForwarderConfigurator,
};

/// The state of the fake pipe, shared with the wrapper that the handler owns.
#[derive(Default)]
struct FakeState {
    handler: Option<Weak<dyn MessagePipeEventHandler<CompoundBuffer>>>,
    pipe_opened: bool,
    sent_messages: Vec<Vec<u8>>,
    wrappers: usize,
}

/// `protocol::FakeMessagePipe`, for the synchronous mode.
#[derive(Clone, Default)]
pub struct FakeMessagePipe {
    state: Rc<RefCell<FakeState>>,
}

impl FakeMessagePipe {
    fn handler(&self) -> Option<Rc<dyn MessagePipeEventHandler<CompoundBuffer>>> {
        let weak = self.state.borrow().handler.clone();
        weak.and_then(|weak| weak.upgrade())
    }

    /// `Wrap()`: the pipe that the handler takes.
    pub fn wrap(&self) -> Box<dyn MessagePipe<CompoundBuffer>> {
        self.state.borrow_mut().wrappers += 1;
        Box::new(FakeWrapper { fake: self.clone() })
    }

    /// `HasWrappers()`: whether a wrapper that `wrap()` made is still alive.
    pub fn has_wrappers(&self) -> bool {
        self.state.borrow().wrappers > 0
    }

    /// `OpenPipe()`.
    pub fn open_pipe(&self) {
        {
            let mut state = self.state.borrow_mut();
            assert!(!state.pipe_opened, "the pipe is already open");
            state.pipe_opened = true;
        }
        if let Some(handler) = self.handler() {
            handler.on_message_pipe_open();
        }
    }

    /// `ClosePipe()`.
    pub fn close_pipe(&self) {
        {
            let mut state = self.state.borrow_mut();
            assert!(state.pipe_opened, "the pipe is not open");
            state.pipe_opened = false;
        }
        if let Some(handler) = self.handler() {
            handler.on_message_pipe_closed();
        }
    }

    /// `pipe_opened()`.
    pub fn pipe_opened(&self) -> bool {
        self.state.borrow().pipe_opened
    }

    /// `Receive()`: locks the buffer and delivers it.
    pub fn receive(&self, mut message: Box<CompoundBuffer>) {
        message.lock();
        if let Some(handler) = self.handler() {
            handler.on_message_received(message);
        }
    }

    /// `ReceiveProtobufMessage()`.
    pub fn receive_protobuf_message<M: Message>(&self, message: &M) {
        let mut data = Vec::new();
        message.encode_to(&mut data);
        let mut buffer = CompoundBuffer::new();
        buffer.append_copy_of(&data);
        self.receive(Box::new(buffer));
    }

    /// `sent_messages()`, in the order they were sent.
    pub fn sent_messages(&self) -> Vec<Vec<u8>> {
        self.state.borrow().sent_messages.clone()
    }
}

/// The owner end of a [`FakeMessagePipe`], which the handler takes.
struct FakeWrapper {
    fake: FakeMessagePipe,
}

impl Drop for FakeWrapper {
    fn drop(&mut self) {
        let mut state = self.fake.state.borrow_mut();
        state.wrappers = state.wrappers.saturating_sub(1);
    }
}

impl MessagePipe<CompoundBuffer> for FakeWrapper {
    fn start(&mut self, event_handler: Weak<dyn MessagePipeEventHandler<CompoundBuffer>>) {
        self.fake.state.borrow_mut().handler = Some(event_handler);
    }

    /// `Send()`: records the serialized message and runs `done` at once.
    fn send(&mut self, message: &dyn MessageLite, done: Box<dyn FnOnce()>) {
        {
            let mut state = self.fake.state.borrow_mut();
            assert!(state.pipe_opened, "a message was sent on a closed pipe");
            let mut data = Vec::new();
            message.serialize_to(&mut data);
            state.sent_messages.push(data);
        }
        done();
    }
}

/// `FakeUrlForwarderConfigurator`: `IsUrlForwarderSetUp` answers `false`, and
/// `SetUpUrlForwarder` answers `FAILED`.
#[derive(Default)]
pub struct FakeUrlForwarderConfigurator;

impl UrlForwarderConfigurator for FakeUrlForwarderConfigurator {
    fn is_url_forwarder_set_up(&mut self, callback: IsUrlForwarderSetUpCallback) {
        callback(false);
    }

    fn set_up_url_forwarder(&mut self, callback: SetUpUrlForwarderCallback) {
        callback(UrlForwarderControl_SetUpUrlForwarderResponse_State::FAILED);
    }
}
