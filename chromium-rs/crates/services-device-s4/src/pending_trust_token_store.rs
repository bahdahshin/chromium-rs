// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/trust_tokens/pending_trust_token_store.{h,cc}`.

use std::cell::RefCell;
use std::collections::VecDeque;

use services_network_s9::trust_token_store::TrustTokenStore;

/// `base::OnceCallback<void(TrustTokenStore*)>`.
pub type Operation<'a> = Box<dyn FnOnce(&mut TrustTokenStore) + 'a>;

/// `PendingTrustTokenStore`: wraps operations against a `TrustTokenStore`
/// that becomes ready at some point after the pending store's creation.
///
/// The C++ methods take `this` by pointer and may be called from inside an
/// operation. Here the methods take `&self`, and the store is taken out of its
/// cell while an operation runs. A call made from inside an operation is
/// queued, and runs before the outermost call returns. See the crate
/// documentation.
pub struct PendingTrustTokenStore<'a> {
    /// `queue_`: operations that wait for the store, in FIFO order.
    queue: RefCell<VecDeque<Operation<'a>>>,
    /// `store_`: the store, or `None` before `OnStoreReady` and while an
    /// operation is running on it.
    store: RefCell<Option<Box<TrustTokenStore>>>,
}

impl Default for PendingTrustTokenStore<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> PendingTrustTokenStore<'a> {
    /// `PendingTrustTokenStore()`.
    pub fn new() -> Self {
        Self {
            queue: RefCell::new(VecDeque::new()),
            store: RefCell::new(None),
        }
    }

    /// `OnStoreReady`: accepts a token store with which to execute the
    /// operations passed to `execute_or_enqueue`. Call only once.
    pub fn on_store_ready(&self, store: Box<TrustTokenStore>) {
        debug_assert!(self.store.borrow().is_none());
        *self.store.borrow_mut() = Some(store);
        self.execute_all();
    }

    /// `ExecuteOrEnqueue`: executes `op` immediately if the store is
    /// available. Otherwise defers it in FIFO order until the store is ready.
    ///
    /// An operation that is passed while another operation is running on the
    /// store is queued, and runs when that operation has returned.
    pub fn execute_or_enqueue(&self, op: Operation<'a>) {
        let store = self.store.borrow_mut().take();
        match store {
            Some(mut store) => {
                op(&mut store);
                *self.store.borrow_mut() = Some(store);
                self.execute_all();
            }
            None => self.queue.borrow_mut().push_back(op),
        }
    }

    /// `ExecuteAll`: pops and runs the queued operations from front to back.
    fn execute_all(&self) {
        loop {
            let Some(op) = self.queue.borrow_mut().pop_front() else {
                break;
            };
            let store = self.store.borrow_mut().take();
            match store {
                Some(mut store) => {
                    op(&mut store);
                    *self.store.borrow_mut() = Some(store);
                }
                None => {
                    // Not reached: this runs only while the store is set.
                    self.queue.borrow_mut().push_front(op);
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn uses_the_store_that_it_was_given() {
        let pending = PendingTrustTokenStore::new();
        let success = Rc::new(RefCell::new(false));
        let store = Box::new(TrustTokenStore::create_for_testing(None, None));
        let raw_store = &*store as *const TrustTokenStore;
        let success_in_op = Rc::clone(&success);
        pending.execute_or_enqueue(Box::new(move |received_store| {
            *success_in_op.borrow_mut() =
                std::ptr::eq(received_store as *const TrustTokenStore, raw_store);
        }));
        pending.on_store_ready(store);
        assert!(*success.borrow());
    }

    #[test]
    fn executes_enqueued_operations_in_fifo_order() {
        let pending = PendingTrustTokenStore::new();
        let flag = Rc::new(RefCell::new(0));
        let flag_a = Rc::clone(&flag);
        pending.execute_or_enqueue(Box::new(move |_| *flag_a.borrow_mut() += 4));
        let flag_b = Rc::clone(&flag);
        // Pick a couple operations that don't commute.
        pending.execute_or_enqueue(Box::new(move |_| *flag_b.borrow_mut() /= 3));
        pending.on_store_ready(Box::new(TrustTokenStore::create_for_testing(None, None)));
        assert_eq!(*flag.borrow(), 1);
    }

    #[test]
    fn executes_operation_enqueued_after_store_is_ready() {
        let pending = PendingTrustTokenStore::new();
        pending.on_store_ready(Box::new(TrustTokenStore::create_for_testing(None, None)));
        let flag = Rc::new(RefCell::new(0));
        let flag_in_op = Rc::clone(&flag);
        pending.execute_or_enqueue(Box::new(move |_| *flag_in_op.borrow_mut() = 1));
        assert_eq!(*flag.borrow(), 1);
    }

    #[test]
    fn executes_operation_enqueued_while_executing_operation() {
        let pending = Rc::new(PendingTrustTokenStore::new());
        pending.on_store_ready(Box::new(TrustTokenStore::create_for_testing(None, None)));
        let inner_op_success = Rc::new(RefCell::new(false));
        let outer_op_success = Rc::new(RefCell::new(false));
        let pending_in_op = Rc::clone(&pending);
        let inner_in_op = Rc::clone(&inner_op_success);
        let outer_in_op = Rc::clone(&outer_op_success);
        pending.execute_or_enqueue(Box::new(move |_| {
            let inner = Rc::clone(&inner_in_op);
            pending_in_op.execute_or_enqueue(Box::new(move |_| {
                *inner.borrow_mut() = true;
            }));
            *outer_in_op.borrow_mut() = true;
        }));
        assert!(*inner_op_success.borrow());
        assert!(*outer_op_success.borrow());
    }

    #[test]
    fn executes_operation_enqueued_during_on_store_ready() {
        let pending = Rc::new(PendingTrustTokenStore::new());
        let inner_op_success = Rc::new(RefCell::new(false));
        let outer_op_success = Rc::new(RefCell::new(false));
        let pending_in_op = Rc::clone(&pending);
        let inner_in_op = Rc::clone(&inner_op_success);
        let outer_in_op = Rc::clone(&outer_op_success);
        pending.execute_or_enqueue(Box::new(move |_| {
            let inner = Rc::clone(&inner_in_op);
            pending_in_op.execute_or_enqueue(Box::new(move |_| {
                *inner.borrow_mut() = true;
            }));
            *outer_in_op.borrow_mut() = true;
        }));
        // The inner call takes place while the pre-OnStoreReady operation is
        // being executed, distinguishing this case from the prior test.
        pending.on_store_ready(Box::new(TrustTokenStore::create_for_testing(None, None)));
        assert!(*inner_op_success.borrow());
        assert!(*outer_op_success.borrow());
    }
}
