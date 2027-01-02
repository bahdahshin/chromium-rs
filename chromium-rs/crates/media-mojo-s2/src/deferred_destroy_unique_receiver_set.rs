// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/services/deferred_destroy_unique_receiver_set.h`.
//!
//! `DeferredDestroyUniqueReceiverSet` is like `mojo::UniqueReceiverSet`, but
//! the implementation of a receiver is destroyed only when its owner says that
//! it may be:
//!
//! - When the pipe of a receiver is closed, the receiver is removed from the
//!   set at once. Its implementation is kept, and `on_destroy_pending` is
//!   called on it. The implementation is destroyed when the destroy callback
//!   runs, as a task of the queue.
//! - When the set is closed or dropped, every receiver and implementation is
//!   destroyed at once, without any deferral.
//!
//! The C++ class is a template over the interface, and its implementations
//! derive from `DeferredDestroy<Interface>`. In Rust the caller passes the same
//! object twice: as `Rc<T>` of the interface, and as `Rc<dyn DeferredDestroy>`.
//!
//! The C++ `Deleter` is the private `Deleter` type here: it takes the
//! implementation of a removed receiver, and either moves it to the pending
//! list or drops it at once when the set is gone. [`close_all_receivers`]
//! drops the implementations at once.
//!
//! [`close_all_receivers`]: DeferredDestroyUniqueReceiverSet::close_all_receivers

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};

/// `media::DeferredDestroy<Interface>`: an implementation that can be
/// destroyed only when it says so.
pub trait DeferredDestroy {
    /// Runs `destroy_cb` to say that the implementation may be destroyed. It
    /// may run the callback at once. The implementation is destroyed after the
    /// callback has run, as a task of the queue, so that the callback never
    /// destroys it in the same call.
    fn on_destroy_pending(&self, destroy_cb: Box<dyn FnOnce()>);
}

/// A receiver's implementation, and its deferred-destroy object.
struct Entry<T: ?Sized> {
    target: Rc<T>,
    deferred: Rc<dyn DeferredDestroy>,
}

/// The state that the disconnection handler and the destroy callbacks use.
struct Shared<T: ?Sized> {
    /// The id given to the last implementation that went into `unbound`. The
    /// C++ `uint32_t id_`.
    last_id: u32,
    /// The implementations of the receivers, by receiver id.
    receivers: BTreeMap<u64, Entry<T>>,
    /// The implementations whose receiver was removed and whose destroy is
    /// pending.
    unbound: BTreeMap<u32, Rc<T>>,
}

impl<T: ?Sized> Default for Shared<T> {
    fn default() -> Self {
        Self {
            last_id: 0,
            receivers: BTreeMap::new(),
            unbound: BTreeMap::new(),
        }
    }
}

/// `DeferredDestroyUniqueReceiverSet::Deleter`: what happens to the
/// implementation of a receiver when the receiver is removed. While the set is
/// alive, the implementation goes to `on_receiver_removed`. When the set is
/// gone, the callback is cancelled, and the implementation is dropped at once.
/// `close_all_receivers` takes the implementations out of the state before it
/// clears the receivers, so a removal that it reports finds nothing to delete.
struct Deleter<T: ?Sized + 'static> {
    /// The state of the set. Its weak pointer is the C++ `delete_cb_`.
    shared: Weak<RefCell<Shared<T>>>,
    /// The queue that the destroy callbacks are posted to.
    queue: TaskQueue,
}

impl<T: ?Sized + 'static> Deleter<T> {
    /// `operator()`: takes the implementation of a removed receiver.
    fn delete(&self, entry: Entry<T>) {
        match self.shared.upgrade() {
            Some(shared) => on_receiver_removed(&shared, &self.queue, entry),
            None => drop(entry),
        }
    }
}

/// `OnReceiverRemoved`: moves the implementation of a disconnected receiver to
/// the pending list, and asks it to be destroyed.
fn on_receiver_removed<T: ?Sized + 'static>(
    shared: &Rc<RefCell<Shared<T>>>,
    queue: &TaskQueue,
    entry: Entry<T>,
) {
    let Entry { target, deferred } = entry;
    let id = {
        let mut state = shared.borrow_mut();
        state.last_id = state.last_id.wrapping_add(1);
        let id = state.last_id;
        // The implementation goes into the map before `on_destroy_pending`,
        // because the callback may run at once.
        state.unbound.insert(id, target);
        id
    };
    // The destroy callback posts the erasure to the queue, as the C++
    // `BindPostTaskToCurrentDefault` does, and the erasure runs there.
    let post_queue = queue.clone();
    let weak = Rc::downgrade(shared);
    let destroy_cb: Box<dyn FnOnce()> = Box::new(move || {
        post_queue.post(move || on_destroyable(&weak, id));
    });
    deferred.on_destroy_pending(destroy_cb);
}

/// `OnDestroyable`: drops the implementation whose destroy was allowed. The
/// implementation is dropped after the borrow of the state has ended.
fn on_destroyable<T: ?Sized>(shared: &Weak<RefCell<Shared<T>>>, id: u32) {
    let Some(shared) = shared.upgrade() else {
        return;
    };
    let removed = shared.borrow_mut().unbound.remove(&id);
    drop(removed);
}

/// Like `mojo::UniqueReceiverSet`, but defers the destruction of the
/// implementations. See the module documentation.
pub struct DeferredDestroyUniqueReceiverSet<T: ?Sized + 'static> {
    /// The receivers. The set owns the implementation of each receiver through
    /// its target.
    receivers: ReceiverSet<T>,
    shared: Rc<RefCell<Shared<T>>>,
    /// The queue that the destroy callbacks are posted to.
    queue: TaskQueue,
}

impl<T: ?Sized + 'static> DeferredDestroyUniqueReceiverSet<T> {
    /// An empty set. Destroy callbacks are posted to `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let receivers = ReceiverSet::default();
        let deleter = Deleter {
            shared: Rc::downgrade(&shared),
            queue: queue.clone(),
        };
        receivers.set_disconnect_handler(move |receiver_id| {
            let Some(state) = deleter.shared.upgrade() else {
                return;
            };
            let entry = state.borrow_mut().receivers.remove(&receiver_id);
            if let Some(entry) = entry {
                deleter.delete(entry);
            }
        });
        Self {
            receivers,
            shared,
            queue,
        }
    }

    /// `Add`: binds `receiver` to `target`. `deferred` is the same object as
    /// `target`, as the deferred-destroy interface of it.
    pub fn add(
        &self,
        target: Rc<T>,
        deferred: Rc<dyn DeferredDestroy>,
        receiver: PendingReceiver<T>,
    ) -> u64 {
        let entry = Entry {
            target: Rc::clone(&target),
            deferred,
        };
        let id = self.receivers.add(target, receiver);
        self.shared.borrow_mut().receivers.insert(id, entry);
        id
    }

    /// `CloseAllReceivers`: destroys every receiver and implementation at once,
    /// pending ones included. Receivers added later are deferred as usual.
    pub fn close_all_receivers(&self) {
        // The state is emptied first, so that a disconnection that the clearing
        // reports, and any destroy callback that is still queued, find nothing.
        let (receivers, unbound) = {
            let mut state = self.shared.borrow_mut();
            (
                std::mem::take(&mut state.receivers),
                std::mem::take(&mut state.unbound),
            )
        };
        self.receivers.clear();
        drop(receivers);
        drop(unbound);
    }

    /// `empty()`: true when no receiver is bound.
    pub fn is_empty(&self) -> bool {
        self.receivers.is_empty()
    }

    /// `size()`: the number of bound receivers.
    pub fn len(&self) -> usize {
        self.receivers.len()
    }

    /// `unbound_size()`: the number of implementations that wait for their
    /// destroy.
    pub fn unbound_size(&self) -> usize {
        self.shared.borrow().unbound.len()
    }

    /// The queue that the destroy callbacks are posted to.
    pub fn queue(&self) -> &TaskQueue {
        &self.queue
    }
}

impl<T: ?Sized + 'static> Drop for DeferredDestroyUniqueReceiverSet<T> {
    /// The destructor destroys every implementation at once.
    fn drop(&mut self) {
        self.close_all_receivers();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::{pipe, PendingRemote};
    use std::cell::Cell;

    /// Stands for `mojo::test::PingService`, a test-only interface of the
    /// C++ tests. The tests only bind it and drop it, so it has no methods.
    trait PingService {}

    /// `DeferredDestroyPingImpl`.
    struct DeferredDestroyPingImpl {
        can_destroy: Cell<bool>,
        destroy_cb: RefCell<Option<Box<dyn FnOnce()>>>,
    }

    impl DeferredDestroyPingImpl {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                can_destroy: Cell::new(false),
                destroy_cb: RefCell::new(None),
            })
        }

        /// `set_can_destroy()`: runs the destroy callback now, or later when
        /// `on_destroy_pending` is called.
        fn set_can_destroy(&self) {
            self.can_destroy.set(true);
            // The callback is taken out of the cell before it runs.
            let destroy_cb = self.destroy_cb.borrow_mut().take();
            if let Some(destroy_cb) = destroy_cb {
                destroy_cb();
            }
        }
    }

    impl PingService for DeferredDestroyPingImpl {}

    impl DeferredDestroy for DeferredDestroyPingImpl {
        fn on_destroy_pending(&self, destroy_cb: Box<dyn FnOnce()>) {
            *self.destroy_cb.borrow_mut() = Some(destroy_cb);
            if self.can_destroy.get() {
                let destroy_cb = self.destroy_cb.borrow_mut().take();
                if let Some(destroy_cb) = destroy_cb {
                    destroy_cb();
                }
            }
        }
    }

    /// Adds an implementation and returns it, with the pending end of the
    /// remote that the test keeps.
    fn add_deferred_destroy_receiver(
        receivers: &DeferredDestroyUniqueReceiverSet<dyn PingService>,
        queue: &TaskQueue,
    ) -> (Rc<DeferredDestroyPingImpl>, PendingRemote<dyn PingService>) {
        let (remote, receiver) = pipe::<dyn PingService>(queue);
        let implementation = DeferredDestroyPingImpl::new();
        let target: Rc<dyn PingService> = implementation.clone();
        let deferred: Rc<dyn DeferredDestroy> = implementation.clone();
        receivers.add(target, deferred, receiver);
        (implementation, remote)
    }

    /// The number of implementations that are alive, given their weak
    /// references. The tests keep no strong reference of their own.
    fn alive(weaks: &[Weak<DeferredDestroyPingImpl>]) -> usize {
        weaks.iter().filter(|weak| weak.upgrade().is_some()).count()
    }

    /// Allows the implementation of `weak` to be destroyed.
    fn allow_destroy(weak: &Weak<DeferredDestroyPingImpl>) {
        let implementation = weak.upgrade();
        assert!(implementation.is_some());
        if let Some(implementation) = implementation {
            implementation.set_can_destroy();
        }
    }

    #[test]
    fn destructor_destroys_every_implementation() {
        let queue = TaskQueue::default();
        let receivers = DeferredDestroyUniqueReceiverSet::new(queue.clone());
        let mut weaks = Vec::new();
        let mut remotes = Vec::new();
        for _ in 0..2 {
            let (implementation, remote) = add_deferred_destroy_receiver(&receivers, &queue);
            weaks.push(Rc::downgrade(&implementation));
            remotes.push(remote);
        }
        assert_eq!(alive(&weaks), 2);
        drop(receivers);
        assert_eq!(alive(&weaks), 0);
    }

    #[test]
    fn connection_error_defers_the_destroy_until_it_is_allowed() {
        let queue = TaskQueue::default();
        let receivers = DeferredDestroyUniqueReceiverSet::new(queue.clone());
        let mut weaks = Vec::new();
        let mut remotes = Vec::new();
        for _ in 0..4 {
            let (implementation, remote) = add_deferred_destroy_receiver(&receivers, &queue);
            weaks.push(Rc::downgrade(&implementation));
            remotes.push(Some(remote));
        }
        assert_eq!(alive(&weaks), 4);

        // Destroy deferred after disconnection until `set_can_destroy`.
        remotes[0] = None;
        queue.run_until_idle();
        assert_eq!(alive(&weaks), 4);
        assert_eq!(receivers.unbound_size(), 1);
        allow_destroy(&weaks[0]);
        queue.run_until_idle();
        assert_eq!(alive(&weaks), 3);
        assert_eq!(receivers.unbound_size(), 0);

        // Destroyed immediately after disconnection if `set_can_destroy` was
        // called in advance.
        let implementation = weaks[1].upgrade();
        if let Some(implementation) = &implementation {
            implementation.set_can_destroy();
        }
        drop(implementation);
        remotes[1] = None;
        queue.run_until_idle();
        assert_eq!(alive(&weaks), 2);

        // Deferred after the connection is closed until the set is destroyed.
        remotes[2] = None;
        queue.run_until_idle();
        assert_eq!(alive(&weaks), 2);
        assert_eq!(receivers.unbound_size(), 1);

        // Destroying the set destroys every implementation, the deferred ones
        // included.
        drop(receivers);
        assert_eq!(alive(&weaks), 0);
    }

    #[test]
    fn close_all_receivers_destroys_at_once_and_the_set_is_reusable() {
        let queue = TaskQueue::default();
        let receivers = DeferredDestroyUniqueReceiverSet::new(queue.clone());
        let mut weaks = Vec::new();
        let mut remotes = Vec::new();
        for _ in 0..2 {
            let (implementation, remote) = add_deferred_destroy_receiver(&receivers, &queue);
            weaks.push(Rc::downgrade(&implementation));
            remotes.push(remote);
        }
        assert_eq!(alive(&weaks), 2);
        assert!(!receivers.is_empty());
        assert_eq!(receivers.len(), 2);
        receivers.close_all_receivers();
        assert_eq!(alive(&weaks), 0);
        assert!(receivers.is_empty());
        drop(remotes);

        // After `close_all_receivers`, a receiver that is added can still be
        // deferred.
        let (implementation, remote) = add_deferred_destroy_receiver(&receivers, &queue);
        let weak = Rc::downgrade(&implementation);
        drop(implementation);
        drop(remote);
        queue.run_until_idle();
        assert_eq!(receivers.unbound_size(), 1);
        assert!(weak.upgrade().is_some());
        allow_destroy(&weak);
        queue.run_until_idle();
        assert_eq!(receivers.unbound_size(), 0);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn deleter_drops_the_implementation_at_once_when_the_set_is_gone() {
        let queue = TaskQueue::default();
        let shared: Rc<RefCell<Shared<dyn PingService>>> = Rc::new(RefCell::new(Shared::default()));
        let deleter = Deleter {
            shared: Rc::downgrade(&shared),
            queue: queue.clone(),
        };
        drop(shared);

        let implementation = DeferredDestroyPingImpl::new();
        let weak = Rc::downgrade(&implementation);
        let target: Rc<dyn PingService> = implementation.clone();
        let deferred: Rc<dyn DeferredDestroy> = implementation.clone();
        drop(implementation);
        deleter.delete(Entry { target, deferred });
        assert_eq!(alive(std::slice::from_ref(&weak)), 0);
        // Nothing was pending, and nothing is queued.
        queue.run_until_idle();
    }

    #[test]
    fn deleter_keeps_the_implementation_pending_while_the_set_is_alive() {
        let queue = TaskQueue::default();
        let receivers = DeferredDestroyUniqueReceiverSet::new(queue.clone());
        let implementation = DeferredDestroyPingImpl::new();
        let weak = Rc::downgrade(&implementation);
        let target: Rc<dyn PingService> = implementation.clone();
        let deferred: Rc<dyn DeferredDestroy> = implementation.clone();
        drop(implementation);
        let deleter = Deleter {
            shared: Rc::downgrade(&receivers.shared),
            queue: queue.clone(),
        };
        deleter.delete(Entry { target, deferred });
        assert_eq!(receivers.unbound_size(), 1);
        assert_eq!(alive(std::slice::from_ref(&weak)), 1);
        allow_destroy(&weak);
        queue.run_until_idle();
        assert_eq!(receivers.unbound_size(), 0);
        assert_eq!(alive(std::slice::from_ref(&weak)), 0);
    }
}
