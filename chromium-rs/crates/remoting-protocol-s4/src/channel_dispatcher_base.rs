// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/channel_dispatcher_base.h` and `.cc`.
//!
//! The base class is a handle, `ChannelDispatcherBase`, around shared state.
//! The message pipe keeps a `Weak` pointer to that state, as the C++ pipe
//! keeps a raw pointer to the dispatcher, so the pipe can call back into the
//! dispatcher after the caller has moved it. The virtual method
//! `OnIncomingMessage` is the trait [`IncomingMessageHandler`], which the
//! derived dispatcher implements.
//!
//! The C++ `EventHandler` is a raw pointer that the caller keeps alive. Here it
//! is a `Weak`, so the dispatcher never keeps its event handler alive.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use remoting_base_s2::protocol::message_pipe::{MessageLite, MessagePipe, MessagePipeEventHandler};
use remoting_base_s4::compound_buffer::CompoundBuffer;

/// `ChannelDispatcherBase::EventHandler`. The methods take `&self`, since the
/// dispatcher keeps only a weak pointer to its handler.
pub trait ChannelDispatcherEventHandler {
    /// Called after the channel is initialized.
    fn on_channel_initialized(&self, channel_dispatcher: &ChannelDispatcherBase);

    /// Called after the channel is closed.
    fn on_channel_closed(&self, channel_dispatcher: &ChannelDispatcherBase);
}

/// The pure virtual `ChannelDispatcherBase::OnIncomingMessage`. Derived
/// dispatchers implement it to handle the messages of their channel.
pub trait IncomingMessageHandler {
    /// Handles one message received on the channel.
    fn on_incoming_message(&self, message: Box<CompoundBuffer>);
}

/// The state of a dispatcher that the message pipe and the caller both reach.
struct Shared {
    channel_name: String,
    incoming: Rc<dyn IncomingMessageHandler>,
    inner: RefCell<Inner>,
    /// What the message pipe calls. It holds only a `Weak` to this state.
    receiver: Rc<PipeReceiver>,
}

/// The `MessagePipe::EventHandler` of a dispatcher. It keeps a `Weak` to the
/// dispatcher's state, so the pipe does not keep the dispatcher alive.
struct PipeReceiver {
    owner: Weak<Shared>,
}

#[derive(Default)]
struct Inner {
    /// Not owned: the caller keeps its handler alive.
    event_handler: Option<Weak<dyn ChannelDispatcherEventHandler>>,
    is_connected: bool,
    message_pipe: Option<Box<dyn MessagePipe<CompoundBuffer>>>,
    /// Set when the pipe reports that it is closed while it is out of
    /// `message_pipe` because a call on it is running.
    pipe_closed_while_taken: bool,
    /// Whether a call on the pipe is running, so that the pipe is out of
    /// `message_pipe`.
    pipe_taken: bool,
    /// Messages that were sent while a call on the pipe ran. They go out in
    /// order when the call returns.
    pending_sends: VecDeque<PendingSend>,
}

/// A message that waits for the pipe. It holds the serialized bytes, which are
/// the bytes that the pipe writes for the message.
struct PendingSend {
    message: SerializedMessage,
    done: Box<dyn FnOnce()>,
}

/// A message that is already serialized, to be sent later.
struct SerializedMessage(Vec<u8>);

impl MessageLite for SerializedMessage {
    fn serialize_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.0);
    }
}

/// `ChannelDispatcherBase`: creates the named channel, and passes the
/// incoming messages to the derived dispatcher. Derived dispatchers send their
/// outgoing messages through [`ChannelDispatcherBase::send`].
#[derive(Clone)]
pub struct ChannelDispatcherBase {
    shared: Rc<Shared>,
}

impl ChannelDispatcherBase {
    /// The constructor of the C++ class. `incoming` is the `OnIncomingMessage`
    /// of the derived class.
    pub fn new(channel_name: &str, incoming: Rc<dyn IncomingMessageHandler>) -> Self {
        let shared = Rc::new_cyclic(|owner: &Weak<Shared>| Shared {
            channel_name: channel_name.to_string(),
            incoming,
            inner: RefCell::new(Inner::default()),
            receiver: Rc::new(PipeReceiver {
                owner: owner.clone(),
            }),
        });
        Self { shared }
    }

    /// Initializes the channel using `message_pipe`, which is already
    /// connected. `event_handler` is notified when the channel opens and
    /// closes.
    pub fn init(
        &self,
        message_pipe: Box<dyn MessagePipe<CompoundBuffer>>,
        event_handler: Weak<dyn ChannelDispatcherEventHandler>,
    ) {
        self.shared.inner.borrow_mut().event_handler = Some(event_handler);
        self.on_channel_ready(message_pipe);
    }

    /// The name of the channel.
    pub fn channel_name(&self) -> &str {
        &self.shared.channel_name
    }

    /// Returns true if the channel is currently connected.
    pub fn is_connected(&self) -> bool {
        self.shared.inner.borrow().is_connected
    }

    /// Sends `message` through the message pipe. This is the C++
    /// `message_pipe()->Send()`, which derived classes use. It does nothing if
    /// the channel was never initialized or has been closed. `done` is not
    /// called in that case, as `MessagePipe::send` never calls it for a
    /// destroyed pipe.
    ///
    /// When the call is made while the pipe runs a call of its own (for example
    /// from the callback that reports the channel as open), the message is
    /// queued. The message is serialized now, and it is sent in order when the
    /// pipe's call returns, so `done` still runs.
    pub fn send(&self, message: &dyn MessageLite, done: Box<dyn FnOnce()>) {
        {
            let mut inner = self.shared.inner.borrow_mut();
            if inner.pipe_taken {
                let mut bytes = Vec::new();
                message.serialize_to(&mut bytes);
                inner.pending_sends.push_back(PendingSend {
                    message: SerializedMessage(bytes),
                    done,
                });
                return;
            }
        }
        self.with_pipe(|pipe| pipe.send(message, done));
    }

    /// Runs `call` on the message pipe, if there is one. The pipe is taken out
    /// of the state while `call` runs, so that the callbacks of the pipe can
    /// use this dispatcher. It is put back afterwards, unless it was closed
    /// meanwhile.
    fn with_pipe(&self, call: impl FnOnce(&mut dyn MessagePipe<CompoundBuffer>)) {
        let taken = {
            let mut inner = self.shared.inner.borrow_mut();
            if inner.pipe_taken {
                // A call on the pipe is already running, and the pipe is not
                // reachable from here.
                None
            } else {
                let pipe = inner.message_pipe.take();
                inner.pipe_taken = pipe.is_some();
                pipe
            }
        };
        let Some(mut pipe) = taken else {
            return;
        };
        call(pipe.as_mut());
        // Send the messages that were queued during the call, in order. The
        // pipe is still out of the state, so a message queued meanwhile is
        // sent by this loop too.
        loop {
            let next = self.shared.inner.borrow_mut().pending_sends.pop_front();
            let Some(next) = next else {
                break;
            };
            pipe.send(&next.message, next.done);
        }
        let mut inner = self.shared.inner.borrow_mut();
        inner.pipe_taken = false;
        if inner.pipe_closed_while_taken {
            // The pipe was closed during the call. Its queued messages are dropped
            // with it. Dropped after the borrow, since dropping may run code.
            inner.pipe_closed_while_taken = false;
            let pending = std::mem::take(&mut inner.pending_sends);
            drop(inner);
            drop(pending);
            drop(pipe);
        } else {
            inner.message_pipe = Some(pipe);
        }
    }

    /// `OnChannelReady`: stores the pipe and starts it.
    fn on_channel_ready(&self, message_pipe: Box<dyn MessagePipe<CompoundBuffer>>) {
        self.shared.inner.borrow_mut().message_pipe = Some(message_pipe);
        let receiver: Rc<dyn MessagePipeEventHandler<CompoundBuffer>> =
            self.shared.receiver.clone();
        let handler = Rc::downgrade(&receiver);
        self.with_pipe(|pipe| pipe.start(handler));
    }
}

impl Shared {
    /// The event handler, if it is still alive.
    fn event_handler(&self) -> Option<Rc<dyn ChannelDispatcherEventHandler>> {
        self.inner
            .borrow()
            .event_handler
            .as_ref()
            .and_then(Weak::upgrade)
    }

    /// `OnMessagePipeOpen`.
    fn on_message_pipe_open(self: &Rc<Self>) {
        {
            let mut inner = self.inner.borrow_mut();
            debug_assert!(!inner.is_connected);
            inner.is_connected = true;
        }
        if let Some(handler) = self.event_handler() {
            handler.on_channel_initialized(&ChannelDispatcherBase {
                shared: self.clone(),
            });
        }
    }

    /// `OnMessageReceived`: the derived class handles the message.
    fn on_message_received(&self, message: Box<CompoundBuffer>) {
        self.incoming.on_incoming_message(message);
    }

    /// `OnMessagePipeClosed`.
    fn on_message_pipe_closed(self: &Rc<Self>) {
        let dropped_pipe = {
            let mut inner = self.inner.borrow_mut();
            inner.is_connected = false;
            if inner.pipe_taken {
                // The pipe is running a call and is out of the state: it is
                // dropped when the call returns.
                inner.pipe_closed_while_taken = true;
                None
            } else {
                inner.message_pipe.take()
            }
        };
        // Dropped after the borrow, since dropping may run code.
        drop(dropped_pipe);
        if let Some(handler) = self.event_handler() {
            handler.on_channel_closed(&ChannelDispatcherBase {
                shared: self.clone(),
            });
        }
    }
}

impl MessagePipeEventHandler<CompoundBuffer> for PipeReceiver {
    fn on_message_pipe_open(&self) {
        if let Some(shared) = self.owner.upgrade() {
            shared.on_message_pipe_open();
        }
    }

    fn on_message_received(&self, message: Box<CompoundBuffer>) {
        if let Some(shared) = self.owner.upgrade() {
            shared.on_message_received(message);
        }
    }

    fn on_message_pipe_closed(&self) {
        if let Some(shared) = self.owner.upgrade() {
            shared.on_message_pipe_closed();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// A message with fixed bytes.
    struct Text(&'static [u8]);

    impl MessageLite for Text {
        fn serialize_to(&self, out: &mut Vec<u8>) {
            out.extend_from_slice(self.0);
        }
    }

    /// A pipe that records the bytes of each message it sends. With
    /// `open_on_start`, `start` reports the pipe as open before it returns, as a
    /// pipe may do.
    #[derive(Default)]
    struct FakePipe {
        sent: Rc<RefCell<Vec<Vec<u8>>>>,
        open_on_start: bool,
    }

    impl MessagePipe<CompoundBuffer> for FakePipe {
        fn start(&mut self, event_handler: Weak<dyn MessagePipeEventHandler<CompoundBuffer>>) {
            if self.open_on_start {
                if let Some(handler) = event_handler.upgrade() {
                    handler.on_message_pipe_open();
                }
            }
        }

        fn send(&mut self, message: &dyn MessageLite, done: Box<dyn FnOnce()>) {
            let mut bytes = Vec::new();
            message.serialize_to(&mut bytes);
            self.sent.borrow_mut().push(bytes);
            done();
        }
    }

    struct NoIncoming;

    impl IncomingMessageHandler for NoIncoming {
        fn on_incoming_message(&self, _message: Box<CompoundBuffer>) {}
    }

    /// Sends a message from `on_channel_initialized`, which the pipe calls from
    /// `start`.
    struct SendOnOpen {
        done: Rc<Cell<u32>>,
    }

    impl ChannelDispatcherEventHandler for SendOnOpen {
        fn on_channel_initialized(&self, channel_dispatcher: &ChannelDispatcherBase) {
            let done = self.done.clone();
            channel_dispatcher.send(&Text(b"hello"), Box::new(move || done.set(done.get() + 1)));
        }

        fn on_channel_closed(&self, _channel_dispatcher: &ChannelDispatcherBase) {}
    }

    #[test]
    fn send_from_channel_initialized_is_sent_after_start_returns() {
        let sent = Rc::new(RefCell::new(Vec::new()));
        let done = Rc::new(Cell::new(0));
        let dispatcher = ChannelDispatcherBase::new("channel", Rc::new(NoIncoming));
        let handler: Rc<dyn ChannelDispatcherEventHandler> =
            Rc::new(SendOnOpen { done: done.clone() });
        dispatcher.init(
            Box::new(FakePipe {
                sent: sent.clone(),
                open_on_start: true,
            }),
            Rc::downgrade(&handler),
        );
        assert!(dispatcher.is_connected());
        assert_eq!(*sent.borrow(), [b"hello".to_vec()]);
        assert_eq!(done.get(), 1);
    }

    #[test]
    fn send_on_open_channel_is_sent_at_once() {
        let sent = Rc::new(RefCell::new(Vec::new()));
        let done = Rc::new(Cell::new(0));
        let dispatcher = ChannelDispatcherBase::new("channel", Rc::new(NoIncoming));
        let handler: Rc<dyn ChannelDispatcherEventHandler> = Rc::new(SendOnOpen {
            done: Rc::new(Cell::new(0)),
        });
        dispatcher.init(
            Box::new(FakePipe {
                sent: sent.clone(),
                open_on_start: false,
            }),
            Rc::downgrade(&handler),
        );
        assert!(!dispatcher.is_connected());
        let counter = done.clone();
        dispatcher.send(
            &Text(b"world"),
            Box::new(move || counter.set(counter.get() + 1)),
        );
        assert_eq!(*sent.borrow(), [b"world".to_vec()]);
        assert_eq!(done.get(), 1);
    }
}
