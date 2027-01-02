// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/no_op_mdns_responder.{h,cc}`.
//!
//! The responder answers every request with the "no name" result: it never
//! creates a name and never removes one. The address of a request is not read.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress;
use chromium_mojom::services::network::public::mojom::mdns_responder::MdnsResponder;

/// `NoOpMdnsResponder`: the `network::mojom::MdnsResponder` that does nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoOpMdnsResponder;

/// The receivers that `mojo::MakeSelfOwnedReceiver` keeps alive.
#[derive(Default)]
struct SelfOwnedResponders {
    next_id: u64,
    receivers: BTreeMap<u64, Receiver<dyn MdnsResponder>>,
}

thread_local! {
    static SELF_OWNED: RefCell<SelfOwnedResponders> = RefCell::new(SelfOwnedResponders::default());
}

/// `NoOpMdnsResponder::Create`: creates a self-owned responder bound to
/// `receiver`. It is destroyed when the renderer closes the pipe.
pub fn create(receiver: PendingReceiver<dyn MdnsResponder>) {
    let id = SELF_OWNED.with(|owned| {
        let mut owned = owned.borrow_mut();
        let id = owned.next_id;
        owned.next_id += 1;
        id
    });
    let bound = receiver.bind(Rc::new(NoOpMdnsResponder));
    bound.set_disconnect_handler(move || {
        // Take the receiver out before it is dropped, so that no borrow is held.
        let removed = SELF_OWNED.with(|owned| owned.borrow_mut().receivers.remove(&id));
        drop(removed);
    });
    SELF_OWNED.with(|owned| {
        owned.borrow_mut().receivers.insert(id, bound);
    });
}

impl MdnsResponder for NoOpMdnsResponder {
    /// `CreateNameForAddress`: replies with an empty name and no scheduled
    /// announcement.
    fn create_name_for_address(
        &self,
        _address: IPAddress,
        callback: Box<dyn FnOnce(String, bool)>,
    ) {
        callback(String::new(), false);
    }

    /// `RemoveNameForAddress`: replies that nothing was removed and no goodbye
    /// is scheduled.
    fn remove_name_for_address(&self, _address: IPAddress, callback: Box<dyn FnOnce(bool, bool)>) {
        callback(false, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings;

    fn ipv4(a: u8, b: u8, c: u8, d: u8) -> IPAddress {
        IPAddress {
            address_bytes: vec![a, b, c, d],
        }
    }

    /// `net::IPAddress::IPv6Localhost()`: `::1`.
    fn ipv6_localhost() -> IPAddress {
        let mut address_bytes = vec![0u8; 16];
        address_bytes[15] = 1;
        IPAddress { address_bytes }
    }

    type CreateReply = Rc<RefCell<Option<(String, bool)>>>;
    type RemoveReply = Rc<RefCell<Option<(bool, bool)>>>;

    fn create_call(
        remote: &chromium_mojom::bindings::Remote<dyn MdnsResponder>,
        address: IPAddress,
    ) -> CreateReply {
        let reply: CreateReply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        remote.call(move |responder| {
            responder.create_name_for_address(
                address,
                Box::new(move |name, announced| {
                    *sink.borrow_mut() = Some((name, announced));
                }),
            );
        });
        reply
    }

    fn remove_call(
        remote: &chromium_mojom::bindings::Remote<dyn MdnsResponder>,
        address: IPAddress,
    ) -> RemoveReply {
        let reply: RemoveReply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        remote.call(move |responder| {
            responder.remove_name_for_address(
                address,
                Box::new(move |removed, goodbye| {
                    *sink.borrow_mut() = Some((removed, goodbye));
                }),
            );
        });
        reply
    }

    /// Creates the responder on a fresh queue and returns the queue and remote.
    fn responder(queue: &TaskQueue) -> chromium_mojom::bindings::Remote<dyn MdnsResponder> {
        let (remote_end, receiver_end) = bindings::pipe::<dyn MdnsResponder>(queue);
        create(receiver_end);
        remote_end.bind()
    }

    #[test]
    fn create_name_for_address_fails() {
        let queue = TaskQueue::default();
        let remote = responder(&queue);
        let reply = create_call(&remote, ipv4(192, 168, 0, 1));
        queue.run_until_idle();
        assert_eq!(*reply.borrow(), Some((String::new(), false)));
        assert!(remote.is_connected());
    }

    #[test]
    fn create_name_for_address_repeatedly_fails() {
        let queue = TaskQueue::default();
        let remote = responder(&queue);
        for _ in 0..3 {
            let reply = create_call(&remote, ipv4(10, 0, 0, 1));
            queue.run_until_idle();
            assert_eq!(*reply.borrow(), Some((String::new(), false)));
        }
        assert!(remote.is_connected());
    }

    #[test]
    fn remove_name_for_address_fails() {
        let queue = TaskQueue::default();
        let remote = responder(&queue);
        let reply = remove_call(&remote, ipv4(192, 168, 0, 1));
        queue.run_until_idle();
        assert_eq!(*reply.borrow(), Some((false, false)));
        assert!(remote.is_connected());
    }

    #[test]
    fn ipv6_address_fails() {
        let queue = TaskQueue::default();
        let remote = responder(&queue);
        let created = create_call(&remote, ipv6_localhost());
        queue.run_until_idle();
        assert_eq!(*created.borrow(), Some((String::new(), false)));

        let removed = remove_call(&remote, ipv6_localhost());
        queue.run_until_idle();
        assert_eq!(*removed.borrow(), Some((false, false)));
    }
}
