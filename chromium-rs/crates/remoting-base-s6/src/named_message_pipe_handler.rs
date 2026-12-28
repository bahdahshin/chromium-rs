// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/named_message_pipe_handler.h` and `.cc`.
//!
//! The C++ class is a base class: derived classes override `OnIncomingMessage`,
//! `OnConnected` and `OnDisconnecting`. Here the derived part is a value of a
//! type that implements [`NamedMessagePipeHooks`], stored in the handler. The
//! hooks get the handler, so that they can call `send()` and `close()` as the
//! C++ subclasses do.
//!
//! The C++ `Close()` ends with `delete this`. A Rust value cannot delete
//! itself, so `close()` releases the pipe and the handler is freed when its
//! last `Rc` is dropped. The C++ thread checker is a `ThreadId` that is
//! checked with `debug_assert!`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::thread::{self, ThreadId};

use remoting_base_s2::protocol::message_pipe::{MessageLite, MessagePipe, MessagePipeEventHandler};
use remoting_base_s4::compound_buffer::CompoundBuffer;

/// The overridable part of `NamedMessagePipeHandler`: the virtual functions
/// `OnIncomingMessage`, `OnConnected` and `OnDisconnecting`. The base class
/// implementations do nothing, so the defaults here do nothing too.
pub trait NamedMessagePipeHooks: Sized + 'static {
    /// `OnIncomingMessage(message)`: a message was received on an open pipe.
    #[allow(clippy::boxed_local)]
    fn on_incoming_message(
        &self,
        _handler: &NamedMessagePipeHandler<Self>,
        _message: Box<CompoundBuffer>,
    ) {
    }

    /// `OnConnected()`: the pipe was opened.
    fn on_connected(&self, _handler: &NamedMessagePipeHandler<Self>) {}

    /// `OnDisconnecting()`: called by `close()` while the pipe is still
    /// connected.
    fn on_disconnecting(&self, _handler: &NamedMessagePipeHandler<Self>) {}
}

/// `remoting::protocol::NamedMessagePipeHandler`. `derived` is the object of
/// the derived class, which the hooks implement.
pub struct NamedMessagePipeHandler<H: NamedMessagePipeHooks> {
    name: String,
    /// `pipe_`. Released by `close()`, so it is `None` after that.
    pipe: RefCell<Option<Box<dyn MessagePipe<CompoundBuffer>>>>,
    /// `is_connected_`.
    is_connected: Cell<bool>,
    /// Set by `close()`. The pipe is then released when no send holds it.
    closed: Cell<bool>,
    /// `thread_checker_`: the thread that created the handler.
    thread_id: ThreadId,
    derived: H,
}

impl<H: NamedMessagePipeHooks> NamedMessagePipeHandler<H> {
    /// The constructor. The C++ constructor is protected, and it starts the
    /// pipe with `this` as the event handler. The Rc is created first, so the
    /// pipe gets a `Weak` to it.
    pub fn new(name: &str, pipe: Box<dyn MessagePipe<CompoundBuffer>>, derived: H) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let mut pipe = pipe;
            let handler: Weak<dyn MessagePipeEventHandler<CompoundBuffer>> = weak.clone();
            pipe.start(handler);
            Self {
                name: name.to_string(),
                pipe: RefCell::new(Some(pipe)),
                is_connected: Cell::new(false),
                closed: Cell::new(false),
                thread_id: thread::current().id(),
                derived,
            }
        })
    }

    fn check_thread(&self) {
        debug_assert_eq!(
            thread::current().id(),
            self.thread_id,
            "NamedMessagePipeHandler used on the wrong thread"
        );
    }

    /// `pipe_name()`.
    pub fn pipe_name(&self) -> &str {
        &self.name
    }

    /// `connected()`: whether the pipe has been connected.
    pub fn connected(&self) -> bool {
        self.is_connected.get()
    }

    /// The object of the derived class.
    pub fn derived(&self) -> &H {
        &self.derived
    }

    /// `Close()`: if connected, calls `OnDisconnecting()` and marks the
    /// handler as disconnected. Then releases the pipe. No operation should
    /// follow.
    pub fn close(&self) {
        self.check_thread();
        if self.connected() {
            self.derived.on_disconnecting(self);
            self.is_connected.set(false);
        }
        // The C++ `delete this` also destroys `pipe_`.
        self.closed.set(true);
        self.release_pipe();
    }

    /// Drops the pipe. A `send()` that is running holds the pipe, and releases
    /// it when it returns (see `send()`).
    fn release_pipe(&self) {
        let pipe = match self.pipe.try_borrow_mut() {
            Ok(mut slot) => slot.take(),
            Err(_) => None,
        };
        drop(pipe);
    }

    /// `Send(message, done)`. Only valid while `connected()`. `done` is
    /// dropped without being called if the pipe was closed, since the message
    /// is then never sent.
    pub fn send(&self, message: &dyn MessageLite, done: Box<dyn FnOnce()>) {
        self.check_thread();
        debug_assert!(self.connected());
        let state = Rc::new(SendState {
            done: RefCell::new(Some(done)),
            in_send: Cell::new(true),
            done_during_send: Cell::new(false),
        });
        {
            // The pipe is borrowed only while it sends. If `done` is called
            // during the send, it runs after the borrow ends, since it may call
            // back into this handler.
            let mut slot = self.pipe.borrow_mut();
            if let Some(pipe) = slot.as_mut() {
                let callback_state = state.clone();
                pipe.send(
                    message,
                    Box::new(move || {
                        if callback_state.in_send.get() {
                            callback_state.done_during_send.set(true);
                        } else {
                            callback_state.run_done();
                        }
                    }),
                );
            }
        }
        state.in_send.set(false);
        if state.done_during_send.get() {
            state.run_done();
        }
        if self.closed.get() {
            self.release_pipe();
        }
    }
}

/// The `done` callback of one `send()`.
struct SendState {
    done: RefCell<Option<Box<dyn FnOnce()>>>,
    /// Whether the pipe's `send()` is still running.
    in_send: Cell<bool>,
    /// Whether `done` was called while `in_send` was set.
    done_during_send: Cell<bool>,
}

impl SendState {
    fn run_done(&self) {
        let done = self.done.borrow_mut().take();
        if let Some(done) = done {
            done();
        }
    }
}

impl<H: NamedMessagePipeHooks> MessagePipeEventHandler<CompoundBuffer>
    for NamedMessagePipeHandler<H>
{
    /// `OnMessagePipeOpen()`.
    fn on_message_pipe_open(&self) {
        self.check_thread();
        debug_assert!(!self.is_connected.get());
        self.is_connected.set(true);
        self.derived.on_connected(self);
    }

    /// `OnMessageReceived(message)`.
    fn on_message_received(&self, message: Box<CompoundBuffer>) {
        self.check_thread();
        self.derived.on_incoming_message(self, message);
    }

    /// `OnMessagePipeClosed()`: closes the handler.
    fn on_message_pipe_closed(&self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct FakePipe {
        sent: Rc<Cell<usize>>,
    }

    impl MessagePipe<CompoundBuffer> for FakePipe {
        fn start(&mut self, _event_handler: Weak<dyn MessagePipeEventHandler<CompoundBuffer>>) {}

        fn send(&mut self, _message: &dyn MessageLite, done: Box<dyn FnOnce()>) {
            self.sent.set(self.sent.get() + 1);
            done();
        }
    }

    #[derive(Default)]
    struct Recorder {
        log: Rc<RefCell<Vec<&'static str>>>,
    }

    impl NamedMessagePipeHooks for Recorder {
        fn on_incoming_message(
            &self,
            _handler: &NamedMessagePipeHandler<Self>,
            _message: Box<CompoundBuffer>,
        ) {
            self.log.borrow_mut().push("incoming");
        }

        fn on_connected(&self, _handler: &NamedMessagePipeHandler<Self>) {
            self.log.borrow_mut().push("connected");
        }

        fn on_disconnecting(&self, _handler: &NamedMessagePipeHandler<Self>) {
            self.log.borrow_mut().push("disconnecting");
        }
    }

    type Observed = (
        Rc<NamedMessagePipeHandler<Recorder>>,
        Rc<Cell<usize>>,
        Rc<RefCell<Vec<&'static str>>>,
    );

    fn make_handler() -> Observed {
        let sent = Rc::new(Cell::new(0));
        let log = Rc::new(RefCell::new(Vec::new()));
        let pipe = Box::new(FakePipe { sent: sent.clone() });
        let handler =
            NamedMessagePipeHandler::new("test-pipe", pipe, Recorder { log: log.clone() });
        (handler, sent, log)
    }

    #[test]
    fn pipe_name_is_kept() {
        let (handler, _, _) = make_handler();
        assert_eq!(handler.pipe_name(), "test-pipe");
        assert!(!handler.connected());
    }

    #[test]
    fn open_connects_and_calls_on_connected() {
        let (handler, _, log) = make_handler();
        handler.on_message_pipe_open();
        assert!(handler.connected());
        assert_eq!(std::mem::take(&mut *log.borrow_mut()), vec!["connected"]);
    }

    #[test]
    fn received_message_is_passed_to_hook() {
        let (handler, _, log) = make_handler();
        handler.on_message_pipe_open();
        handler.on_message_received(Box::new(CompoundBuffer::default()));
        assert_eq!(
            std::mem::take(&mut *log.borrow_mut()),
            vec!["connected", "incoming"]
        );
    }

    #[test]
    fn close_disconnects_once_and_calls_on_disconnecting() {
        let (handler, _, log) = make_handler();
        handler.on_message_pipe_open();
        handler.close();
        assert!(!handler.connected());
        assert_eq!(
            std::mem::take(&mut *log.borrow_mut()),
            vec!["connected", "disconnecting"]
        );
    }

    #[test]
    fn closed_pipe_closes_handler_without_hook_when_not_connected() {
        let (handler, _, log) = make_handler();
        handler.on_message_pipe_closed();
        assert!(!handler.connected());
        assert!(std::mem::take(&mut *log.borrow_mut()).is_empty());
    }

    #[test]
    fn pipe_closed_while_connected_calls_on_disconnecting() {
        let (handler, _, log) = make_handler();
        handler.on_message_pipe_open();
        handler.on_message_pipe_closed();
        assert!(!handler.connected());
        assert_eq!(
            std::mem::take(&mut *log.borrow_mut()),
            vec!["connected", "disconnecting"]
        );
    }

    #[test]
    fn done_may_call_back_into_the_handler() {
        let (handler, _, log) = make_handler();
        handler.on_message_pipe_open();
        struct Empty;
        impl MessageLite for Empty {
            fn serialize_to(&self, _out: &mut Vec<u8>) {}
        }
        // The fake pipe calls `done` during `send()`, and `done` closes the handler.
        let weak = Rc::downgrade(&handler);
        handler.send(
            &Empty,
            Box::new(move || {
                if let Some(handler) = weak.upgrade() {
                    handler.close();
                }
            }),
        );
        assert!(!handler.connected());
        assert_eq!(
            std::mem::take(&mut *log.borrow_mut()),
            vec!["connected", "disconnecting"]
        );
    }

    #[test]
    fn send_forwards_to_pipe_and_runs_done() {
        let (handler, sent, _) = make_handler();
        handler.on_message_pipe_open();
        let done_ran = Rc::new(Cell::new(false));
        let flag = done_ran.clone();
        struct Empty;
        impl MessageLite for Empty {
            fn serialize_to(&self, _out: &mut Vec<u8>) {}
        }
        handler.send(&Empty, Box::new(move || flag.set(true)));
        assert_eq!(sent.get(), 1);
        assert!(done_ran.get());
    }
}
