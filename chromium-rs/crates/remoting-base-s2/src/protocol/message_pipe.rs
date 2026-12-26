// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A pipe that sends and receives protobuf messages. Ports
//! `remoting/protocol/message_pipe.h`.
//!
//! `CompoundBuffer` (`remoting/base/compound_buffer.h`) is not ported, so the
//! received buffer is a type parameter `Buffer`.

use std::rc::Weak;

use chromium_proto::wire::Message;

/// `google::protobuf::MessageLite`: a message that can be serialized. It is
/// object safe, so a pipe can take any message. Every `wire::Message` is one.
pub trait MessageLite {
    /// Appends the serialized message to `out`.
    fn serialize_to(&self, out: &mut Vec<u8>);
}

impl<M: Message> MessageLite for M {
    fn serialize_to(&self, out: &mut Vec<u8>) {
        Message::encode_to(self, out);
    }
}

/// Receives the events of a [`MessagePipe`]. The methods take `&self`, since the
/// pipe keeps only a weak pointer to the handler.
pub trait MessagePipeEventHandler<Buffer: ?Sized> {
    /// Called when the channel is open.
    fn on_message_pipe_open(&self);
    /// Called when a message is received.
    fn on_message_received(&self, message: Box<Buffer>);
    /// Called when the channel is closed.
    fn on_message_pipe_closed(&self);
}

pub trait MessagePipe<Buffer: ?Sized> {
    /// Starts the channel. It must be called immediately after the pipe is
    /// created. `event_handler` is notified when the state of the pipe changes or
    /// when a message is received. The pipe does not keep the handler alive.
    fn start(&mut self, event_handler: Weak<dyn MessagePipeEventHandler<Buffer>>);

    /// Sends `message`. `done` is called when the message has been sent to the
    /// client, which does not mean that the client has received it. `done` is
    /// never called if the message is never sent, for example when the pipe is
    /// destroyed first. `message` is used synchronously: it is not referred to
    /// after this call returns.
    fn send(&mut self, message: &dyn MessageLite, done: Box<dyn FnOnce()>);
}
