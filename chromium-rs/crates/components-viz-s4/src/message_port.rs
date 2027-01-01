// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cast/message_port/message_port.h` and `.cc`.
//!
//! The C++ interface uses `std::unique_ptr` for ownership of ports. Here a port
//! is an `Rc<dyn MessagePort>`: every method takes `&self`, so a port can be
//! used while a caller holds it, and a `RefCell` need not be borrowed across a
//! call into a port. Receivers are held as `Weak`, which is the non-owning
//! pointer of the C++.
//!
//! The platform implementations (`MessagePortCast`, `MessagePortCore`,
//! `MessagePortFuchsia` and the Blink adapter) are in no slice. The tests in
//! this crate use the in-memory pair in [`test_support`] instead.

use std::rc::{Rc, Weak};

/// A port that can be shared and used through `&self`.
pub type Port = Rc<dyn MessagePort>;

/// `cast_api_bindings::MessagePort::Receiver`.
pub trait MessagePortReceiver {
    /// Receives a `message` and ownership of `ports`. Returns false if the
    /// message was not accepted.
    fn on_message(&self, message: &[u8], ports: Vec<Port>) -> bool;
    /// Receives an error.
    fn on_pipe_error(&self);
}

/// `cast_api_bindings::MessagePort`.
pub trait MessagePort {
    /// Sends a `message` from the port.
    fn post_message(&self, message: &[u8]) -> bool;

    /// Sends a `message` from the port along with transferable `ports`.
    fn post_message_with_transferables(&self, message: &[u8], ports: Vec<Port>) -> bool;

    /// Sets the receiver of the messages that arrive at this port. It may only
    /// be set once.
    fn set_receiver(&self, receiver: Weak<dyn MessagePortReceiver>);

    /// Closes the underlying port.
    fn close(&self);

    /// Whether a message can be posted. It can be used to check the state of the
    /// port without posting a message.
    fn can_post_message(&self) -> bool;

    /// The address of the object, for comparing a port with a port that is kept
    /// by a manager. Two ports are the same object when the addresses are equal.
    fn identity(&self) -> *const () {
        (self as *const Self).cast()
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! An in-memory pair of ports, and a receiver that records its messages.
    //! The messages are delivered as tasks of a `TaskQueue`, as the platform
    //! ports deliver them, so that a test runs them with `run_until_idle`.

    use super::*;
    use chromium_base::task::TaskQueue;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    /// A message that waits for its receiver.
    struct Message {
        data: Vec<u8>,
        ports: Vec<Port>,
    }

    /// One end of the pair.
    #[derive(Default)]
    struct End {
        receiver: Option<Weak<dyn MessagePortReceiver>>,
        pending: VecDeque<Message>,
        /// True once the end, or the other end, was closed.
        closed: bool,
    }

    /// The state shared by the two ends.
    struct Channel {
        queue: TaskQueue,
        ends: RefCell<[End; 2]>,
    }

    impl Channel {
        /// Runs `f` on the end `side`. `f` must not drop a port, since dropping
        /// a port closes its pair and uses these ends again.
        fn with_end<R>(&self, side: usize, f: impl FnOnce(&mut End) -> R) -> Option<R> {
            let mut ends = self.ends.borrow_mut();
            ends.get_mut(side).map(f)
        }

        /// Schedules the delivery of the messages waiting at `side`.
        fn schedule_delivery(self: &Rc<Self>, side: usize) {
            let channel = Rc::clone(self);
            self.queue.post(move || channel.deliver(side));
        }

        /// Delivers one message waiting at `side`, if there is a receiver.
        fn deliver(self: &Rc<Self>, side: usize) {
            // The borrow ends before the receiver runs, which may use the ports.
            let next = self.with_end(side, |end| {
                let receiver = end.receiver.as_ref()?.upgrade()?;
                let message = end.pending.pop_front()?;
                Some((receiver, message))
            });
            let Some(Some((receiver, message))) = next else {
                return;
            };
            let accepted = receiver.on_message(&message.data, message.ports);
            if !accepted {
                // A message that is not accepted breaks the pipe.
                self.break_pipe(side);
            }
        }

        /// Closes both ends, and tells the receivers of the ends that have one.
        fn break_pipe(self: &Rc<Self>, closed_by: usize) {
            let other = 1 - closed_by;
            let already = self
                .with_end(closed_by, |end| std::mem::replace(&mut end.closed, true))
                .unwrap_or(true);
            let _ = self.with_end(other, |end| end.closed = true);
            if already {
                return;
            }
            for side in [closed_by, other] {
                let channel = Rc::clone(self);
                self.queue.post(move || {
                    let receiver = channel
                        .with_end(side, |end| {
                            std::mem::take(&mut end.pending);
                            end.receiver.as_ref().and_then(Weak::upgrade)
                        })
                        .flatten();
                    if let Some(receiver) = receiver {
                        receiver.on_pipe_error();
                    }
                });
            }
        }
    }

    /// One end of an in-memory pair. Dropping it closes the pair.
    pub(crate) struct FakePort {
        channel: Rc<Channel>,
        side: usize,
    }

    /// Creates a connected pair of ports, as `CreatePlatformMessagePortPair`
    /// does. The first is the client, and the second is the server.
    pub(crate) fn create_pair(queue: &TaskQueue) -> (Port, Port) {
        let channel = Rc::new(Channel {
            queue: queue.clone(),
            ends: RefCell::new([End::default(), End::default()]),
        });
        let client: Port = Rc::new(FakePort {
            channel: Rc::clone(&channel),
            side: 0,
        });
        let server: Port = Rc::new(FakePort { channel, side: 1 });
        (client, server)
    }

    impl FakePort {
        fn other(&self) -> usize {
            1 - self.side
        }
    }

    impl MessagePort for FakePort {
        fn post_message(&self, message: &[u8]) -> bool {
            self.post(message, Vec::new())
        }

        fn post_message_with_transferables(&self, message: &[u8], ports: Vec<Port>) -> bool {
            self.post(message, ports)
        }

        fn set_receiver(&self, receiver: Weak<dyn MessagePortReceiver>) {
            let has_pending = self
                .channel
                .with_end(self.side, |end| {
                    end.receiver = Some(receiver);
                    !end.pending.is_empty()
                })
                .unwrap_or(false);
            if has_pending {
                self.channel.schedule_delivery(self.side);
            }
        }

        fn close(&self) {
            self.channel.break_pipe(self.side);
        }

        fn can_post_message(&self) -> bool {
            !self
                .channel
                .with_end(self.side, |end| end.closed)
                .unwrap_or(true)
        }
    }

    impl FakePort {
        /// Queues a message for the other end. It fails when the pair is closed.
        /// The ports are dropped outside the borrow of the ends.
        fn post(&self, data: &[u8], ports: Vec<Port>) -> bool {
            let other = self.other();
            let open = self
                .channel
                .with_end(other, |end| !end.closed)
                .unwrap_or(false);
            if !open {
                return false;
            }
            let message = Message {
                data: data.to_vec(),
                ports,
            };
            let _ = self
                .channel
                .with_end(other, |end| end.pending.push_back(message));
            self.channel.schedule_delivery(other);
            true
        }
    }

    impl Drop for FakePort {
        fn drop(&mut self) {
            self.channel.break_pipe(self.side);
        }
    }

    /// `TestMessagePortReceiver`: records each message and the number of ports
    /// it came with. Its result for `on_message` can be set.
    pub(crate) struct TestMessagePortReceiver {
        pub(crate) buffer: RefCell<Vec<(Vec<u8>, Vec<Port>)>>,
        pub(crate) pipe_errors: RefCell<u32>,
        pub(crate) on_message_result: std::cell::Cell<bool>,
    }

    impl Default for TestMessagePortReceiver {
        fn default() -> Self {
            Self {
                buffer: RefCell::new(Vec::new()),
                pipe_errors: RefCell::new(0),
                on_message_result: std::cell::Cell::new(true),
            }
        }
    }

    impl MessagePortReceiver for TestMessagePortReceiver {
        fn on_message(&self, message: &[u8], ports: Vec<Port>) -> bool {
            self.buffer.borrow_mut().push((message.to_vec(), ports));
            self.on_message_result.get()
        }

        fn on_pipe_error(&self) {
            *self.pipe_errors.borrow_mut() += 1;
        }
    }

    #[test]
    fn fake_pair_delivers_in_order_and_reports_close() {
        let queue = TaskQueue::default();
        let (client, server) = create_pair(&queue);
        let receiver = Rc::new(TestMessagePortReceiver::default());
        let weak = Rc::downgrade(&receiver);
        server.set_receiver(weak);
        assert!(client.post_message(b"a"));
        assert!(client.post_message(b"b"));
        queue.run_until_idle();
        assert_eq!(receiver.buffer.borrow().len(), 2);
        assert_eq!(receiver.buffer.borrow()[0].0, b"a".to_vec());
        assert_eq!(receiver.buffer.borrow()[1].0, b"b".to_vec());
        drop(client);
        queue.run_until_idle();
        assert!(!server.can_post_message());
        assert_eq!(*receiver.pipe_errors.borrow(), 1);
    }
}

#[cfg(test)]
mod tests {
    //! Port of `components/cast/message_port/message_port_unittest.cc`, for the
    //! `PLATFORM` variant of the parameterized tests. The variants that convert
    //! to or from Blink, Fuchsia, Core or Cast ports are not ported.

    use super::test_support::{create_pair, TestMessagePortReceiver};
    use super::*;
    use chromium_base::task::TaskQueue;

    fn weak<T: MessagePortReceiver + 'static>(receiver: &Rc<T>) -> Weak<dyn MessagePortReceiver> {
        let shared: Rc<dyn MessagePortReceiver> = receiver.clone();
        Rc::downgrade(&shared)
    }

    /// `PostMessages`: posts each message, then checks their arrival order.
    fn post_messages(
        queue: &TaskQueue,
        messages: &[&str],
        sender: &dyn MessagePort,
        receiver: &TestMessagePortReceiver,
    ) {
        for message in messages {
            sender.post_message(message.as_bytes());
        }
        queue.run_until_idle();
        let buffer = receiver.buffer.borrow();
        assert_eq!(buffer.len(), messages.len());
        for (index, message) in messages.iter().enumerate() {
            assert_eq!(buffer[index].0, message.as_bytes());
        }
    }

    /// `TestPostMessage` with the default receivers installed.
    fn test_post_message(
        queue: &TaskQueue,
        client: &dyn MessagePort,
        server: &dyn MessagePort,
        client_receiver: &TestMessagePortReceiver,
        server_receiver: &TestMessagePortReceiver,
    ) {
        post_messages(queue, &["from client"], client, server_receiver);
        post_messages(queue, &["from server"], server, client_receiver);
    }

    struct Pair {
        queue: TaskQueue,
        client: Port,
        server: Port,
        client_receiver: Rc<TestMessagePortReceiver>,
        server_receiver: Rc<TestMessagePortReceiver>,
    }

    impl Pair {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let (client, server) = create_pair(&queue);
            let pair = Self {
                queue,
                client,
                server,
                client_receiver: Rc::new(TestMessagePortReceiver::default()),
                server_receiver: Rc::new(TestMessagePortReceiver::default()),
            };
            pair.client.set_receiver(weak(&pair.client_receiver));
            pair.server.set_receiver(weak(&pair.server_receiver));
            pair
        }
    }

    #[test]
    fn platform_close() {
        let pair = Pair::new();
        assert!(pair.client.can_post_message());
        assert!(pair.server.can_post_message());
        pair.server.close();
        assert!(!pair.client.post_message(b""));
        pair.queue.run_until_idle();
        assert!(*pair.client_receiver.pipe_errors.borrow() >= 1);
        assert!(!pair.client.can_post_message());
        assert!(!pair.server.can_post_message());
    }

    #[test]
    fn platform_on_error() {
        let pair = Pair::new();
        pair.server_receiver.on_message_result.set(false);
        assert!(pair.client.post_message(b""));
        pair.queue.run_until_idle();
        assert!(*pair.client_receiver.pipe_errors.borrow() >= 1);
    }

    #[test]
    fn platform_on_error_on_close() {
        let Pair {
            queue,
            client,
            server,
            client_receiver,
            server_receiver: _,
        } = Pair::new();
        drop(server);
        queue.run_until_idle();
        assert!(*client_receiver.pipe_errors.borrow() >= 1);
        drop(client);
    }

    #[test]
    fn platform_post_message() {
        let pair = Pair::new();
        test_post_message(
            &pair.queue,
            pair.client.as_ref(),
            pair.server.as_ref(),
            &pair.client_receiver,
            &pair.server_receiver,
        );
    }

    #[test]
    fn platform_post_message_multiple() {
        let pair = Pair::new();
        post_messages(
            &pair.queue,
            &["c1", "c2", "c3"],
            pair.client.as_ref(),
            &pair.server_receiver,
        );
        post_messages(
            &pair.queue,
            &["s1", "s2", "s3"],
            pair.server.as_ref(),
            &pair.client_receiver,
        );
    }

    #[test]
    fn platform_post_message_with_transferables() {
        let pair = Pair::new();
        let queue = &pair.queue;
        let (port1, port0) = create_pair(queue);
        let port0_receiver = Rc::new(TestMessagePortReceiver::default());
        let port1_receiver = Rc::new(TestMessagePortReceiver::default());

        // The server end of the new pair goes to the client, and the client end
        // goes to the server, as in the C++ test.
        assert!(pair
            .client
            .post_message_with_transferables(b"", vec![port0]));
        queue.run_until_idle();
        let port0 = pair.server_receiver.buffer.borrow_mut().remove(0).1;
        assert_eq!(port0.len(), 1);
        let port0 = port0.into_iter().next();
        let Some(port0) = port0 else {
            panic!("the port was not transferred");
        };

        assert!(pair
            .server
            .post_message_with_transferables(b"", vec![port1]));
        queue.run_until_idle();
        let port1 = pair.client_receiver.buffer.borrow_mut().remove(0).1;
        assert_eq!(port1.len(), 1);
        let port1 = port1.into_iter().next();
        let Some(port1) = port1 else {
            panic!("the port was not transferred");
        };

        port0.set_receiver(weak(&port0_receiver));
        port1.set_receiver(weak(&port1_receiver));
        post_messages(queue, &["from port0"], port0.as_ref(), &port1_receiver);
        post_messages(queue, &["from port1"], port1.as_ref(), &port0_receiver);
    }
}
