// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/sms/sms_queue.{h,cc}`.
//!
//! The C++ keeps raw subscriber pointers in an `ObserverList` per origin list.
//! Here a subscriber is held weakly. A subscriber that has been dropped counts
//! as removed, and is pruned before each change.

use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use content_public_s8::sms_fetcher::{SmsFetchFailureType, SmsFetcherSubscriber};
use url_s3::origin::Origin;

/// `SmsFetcher::OriginList`.
pub type OriginList = Vec<Origin>;
/// `SmsFetcher::Subscriber`, held without ownership as in C++.
pub type Subscriber = Weak<dyn SmsFetcherSubscriber>;

/// `SmsQueue`: the subscribers that wait for an SMS, per origin list.
#[derive(Default)]
pub struct SmsQueue {
    subscribers: BTreeMap<OriginList, Vec<Subscriber>>,
}

fn is_alive(subscriber: &Subscriber) -> bool {
    subscriber.strong_count() > 0
}

impl SmsQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Removes subscribers that have been dropped, and origins without any.
    fn prune(&mut self) {
        for queue in self.subscribers.values_mut() {
            queue.retain(is_alive);
        }
        self.subscribers.retain(|_, queue| !queue.is_empty());
    }

    /// `Push`. A subscriber that is already waiting for the origin list is not
    /// added twice, as `ObserverList::AddObserver` does.
    pub fn push(&mut self, origin_list: OriginList, subscriber: Subscriber) {
        self.prune();
        let queue = self.subscribers.entry(origin_list).or_default();
        if !queue.iter().any(|s| Weak::ptr_eq(s, &subscriber)) {
            queue.push(subscriber);
        }
    }

    /// `Pop`: removes and returns the first subscriber of the origin list.
    pub fn pop(&mut self, origin_list: &[Origin]) -> Option<Rc<dyn SmsFetcherSubscriber>> {
        self.prune();
        let queue = self.subscribers.get_mut(origin_list)?;
        let first = if queue.is_empty() {
            None
        } else {
            Some(queue.remove(0))
        };
        if queue.is_empty() {
            self.subscribers.remove(origin_list);
        }
        first.and_then(|subscriber| subscriber.upgrade())
    }

    /// `Remove`: removes the subscriber from the origin list, if it is there.
    pub fn remove(&mut self, origin_list: &[Origin], subscriber: &Subscriber) {
        self.prune();
        if let Some(queue) = self.subscribers.get_mut(origin_list) {
            queue.retain(|s| !Weak::ptr_eq(s, subscriber));
            if queue.is_empty() {
                self.subscribers.remove(origin_list);
            }
        }
    }

    /// `HasSubscribers`.
    pub fn has_subscribers(&self) -> bool {
        self.subscribers
            .values()
            .any(|queue| queue.iter().any(is_alive))
    }

    /// `HasSubscriber`.
    pub fn has_subscriber(&self, origin_list: &[Origin], subscriber: &Subscriber) -> bool {
        self.subscribers.get(origin_list).is_some_and(|queue| {
            queue
                .iter()
                .any(|s| is_alive(s) && Weak::ptr_eq(s, subscriber))
        })
    }

    /// Pops and notifies the first subscriber of an origin if there is exactly
    /// one origin in the queue. Returns true if the failure is handled.
    pub fn notify_failure(&mut self, failure_type: SmsFetchFailureType) -> bool {
        self.prune();
        if self.subscribers.len() != 1 {
            return false;
        }
        let Some(implied_origin) = self.subscribers.keys().next().cloned() else {
            return false;
        };
        let Some(subscriber) = self.pop(&implied_origin) else {
            return false;
        };
        subscriber.on_failure(failure_type);
        true
    }
}
