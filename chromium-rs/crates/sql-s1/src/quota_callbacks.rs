// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/quota/quota_callbacks.h`.
//!
//! A C++ `OnceCallback<void(A, B)>` is a `Box<dyn FnOnce((A, B))>` here, and a
//! one-argument callback takes that argument directly. `UsageInfo` and the
//! `blink::StorageKey` of the C++ code are not in this crate. The aliases that
//! use them take them as type parameters.

use std::collections::BTreeSet;

use chromium_mojom::third_party::blink::public::mojom::quota::quota_types::{
    QuotaStatusCode, UsageBreakdown,
};
use components_services_s1::storage::buckets::bucket_locator::BucketLocator;

/// `base::OnceCallback` with the argument or the tuple of arguments `A`.
pub type OnceCallback<A> = Box<dyn FnOnce(A)>;

/// `UsageCallback`: the usage and the unlimited usage.
pub type UsageCallback = OnceCallback<(i64, i64)>;

/// `QuotaCallback`: the status and the quota.
pub type QuotaCallback = OnceCallback<(QuotaStatusCode, i64)>;

/// `UsageWithBreakdownCallback`: the usage and the breakdown by storage type.
pub type UsageWithBreakdownCallback = OnceCallback<(i64, Option<Box<UsageBreakdown>>)>;

/// `StatusCallback`.
pub type StatusCallback = OnceCallback<QuotaStatusCode>;

/// `GetBucketsCallback`.
pub type GetBucketsCallback = OnceCallback<BTreeSet<BucketLocator>>;

/// `GetStorageKeysCallback`, for a set of storage keys of type `K`.
pub type GetStorageKeysCallback<K> = OnceCallback<BTreeSet<K>>;

/// `UsageInfoEntries`: a list of usage entries of type `U`.
pub type UsageInfoEntries<U> = Vec<U>;

/// `GetUsageInfoCallback`, for usage entries of type `U`.
pub type GetUsageInfoCallback<U> = OnceCallback<UsageInfoEntries<U>>;

/// `GetBucketCallback`: the bucket, if there is one.
pub type GetBucketCallback = OnceCallback<Option<BucketLocator>>;

/// `storage::CallbackQueue`: callbacks that are run together, once.
pub struct CallbackQueue<A> {
    callbacks: Vec<OnceCallback<A>>,
}

impl<A> Default for CallbackQueue<A> {
    fn default() -> Self {
        Self {
            callbacks: Vec::new(),
        }
    }
}

impl<A: Clone> CallbackQueue<A> {
    /// `Add`: adds `callback`. Returns true if it is the first one in the queue.
    pub fn add(&mut self, callback: OnceCallback<A>) -> bool {
        self.callbacks.push(callback);
        self.callbacks.len() == 1
    }

    /// `HasCallbacks`.
    pub fn has_callbacks(&self) -> bool {
        !self.callbacks.is_empty()
    }

    /// `Run`: runs the callbacks added to the queue, and clears the queue. Each
    /// callback gets its own copy of `args`.
    pub fn run(&mut self, args: A) {
        let callbacks = std::mem::take(&mut self.callbacks);
        for callback in callbacks {
            callback(args.clone());
        }
    }

    /// `Swap`: exchanges the callbacks of this queue and of `other`.
    pub fn swap(&mut self, other: &mut CallbackQueue<A>) {
        std::mem::swap(&mut self.callbacks, &mut other.callbacks);
    }

    /// `size()`: the number of callbacks in the queue.
    pub fn size(&self) -> usize {
        self.callbacks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn add_reports_the_first_callback() {
        let mut queue: CallbackQueue<i64> = CallbackQueue::default();
        assert!(!queue.has_callbacks());
        assert!(queue.add(Box::new(|_| {})));
        assert!(!queue.add(Box::new(|_| {})));
        assert!(queue.has_callbacks());
        assert_eq!(queue.size(), 2);
    }

    #[test]
    fn run_gives_each_callback_the_arguments_and_clears_the_queue() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut queue: CallbackQueue<(i64, i64)> = CallbackQueue::default();
        for name in ["a", "b"] {
            let seen = Rc::clone(&seen);
            queue.add(Box::new(move |(usage, unlimited)| {
                seen.borrow_mut().push((name, usage, unlimited));
            }));
        }
        queue.run((10, 20));
        assert_eq!(seen.borrow().as_slice(), [("a", 10, 20), ("b", 10, 20)]);
        assert!(!queue.has_callbacks());
        assert_eq!(queue.size(), 0);
    }

    #[test]
    fn run_on_an_empty_queue_does_nothing() {
        let mut queue: CallbackQueue<i64> = CallbackQueue::default();
        queue.run(1);
        assert_eq!(queue.size(), 0);
    }

    #[test]
    fn callbacks_added_while_running_wait_for_the_next_run() {
        let runs = Rc::new(RefCell::new(0));
        let queue = Rc::new(RefCell::new(CallbackQueue::<i64>::default()));
        let inner_queue = Rc::clone(&queue);
        let inner_runs = Rc::clone(&runs);
        queue.borrow_mut().add(Box::new(move |_| {
            *inner_runs.borrow_mut() += 1;
            let runs = Rc::clone(&inner_runs);
            // The queue is not borrowed while the callbacks run, so this works.
            inner_queue
                .borrow_mut()
                .add(Box::new(move |_| *runs.borrow_mut() += 10));
        }));
        // Take the callbacks out of the queue before running them, as `run` does.
        let mut taken = CallbackQueue::default();
        queue.borrow_mut().swap(&mut taken);
        taken.run(0);
        assert_eq!(*runs.borrow(), 1);
        assert_eq!(queue.borrow().size(), 1);
    }

    #[test]
    fn swap_exchanges_callbacks() {
        let mut first: CallbackQueue<i64> = CallbackQueue::default();
        let mut second: CallbackQueue<i64> = CallbackQueue::default();
        first.add(Box::new(|_| {}));
        first.swap(&mut second);
        assert_eq!(first.size(), 0);
        assert_eq!(second.size(), 1);
    }
}
