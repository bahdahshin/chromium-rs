// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/renderer_host/cookie_access_observers`: a set of
//! `network::mojom::CookieAccessObserver` receivers. Each receiver has the
//! `CookieAccessDetails::Source` of its observer, which is passed to the
//! callback with the cookies.
//!
//! The C++ class is a thin wrapper around a `ReceiverSet` with a context. Here
//! each receiver is served by its own target, which knows its source, and which
//! holds only a `Weak` reference to the set's owner, so there is no cycle.

use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};
use chromium_mojom::services::network::public::mojom::cookie_access_observer::{
    CookieAccessDetails, CookieAccessObserver,
};
use content_public_s9::cookie_access_details::Source;

/// `CookieAccessObservers::NotifyCookiesAccessedCallback`: gets the cookies that
/// were accessed, and the source of the observer that received them.
pub type NotifyCookiesAccessedCallback = Box<dyn Fn(Vec<CookieAccessDetails>, Source)>;

/// `content::CookieAccessObservers`. It is kept in an `Rc`, since its receivers
/// point back to it.
pub struct CookieAccessObservers {
    callback: NotifyCookiesAccessedCallback,
    cookie_observer_set: ReceiverSet<dyn CookieAccessObserver>,
}

/// The target of one receiver. It holds the source of the receiver, which is
/// the C++ `current_context()`, and a `Weak` reference to the set's owner.
struct ObserverTarget {
    owner: Weak<CookieAccessObservers>,
    source: Source,
}

impl CookieAccessObservers {
    /// `CookieAccessObservers(NotifyCookiesAccessedCallback callback)`.
    pub fn new(callback: NotifyCookiesAccessedCallback) -> Rc<Self> {
        Rc::new(Self {
            callback,
            cookie_observer_set: ReceiverSet::default(),
        })
    }

    /// `Add(receiver, source)`: serves `receiver`, whose calls carry `source`.
    pub fn add(
        self: &Rc<Self>,
        receiver: PendingReceiver<dyn CookieAccessObserver>,
        source: Source,
    ) {
        self.add_with_source(receiver, source);
    }

    /// `Add`, with the source of the receiver: the target is bound to `source`.
    fn add_with_source(
        self: &Rc<Self>,
        receiver: PendingReceiver<dyn CookieAccessObserver>,
        source: Source,
    ) -> u64 {
        let target: Rc<dyn CookieAccessObserver> = Rc::new(ObserverTarget {
            owner: Rc::downgrade(self),
            source,
        });
        self.cookie_observer_set.add(target, receiver)
    }

    /// The number of receivers that are bound.
    pub fn receiver_count(&self) -> usize {
        self.cookie_observer_set.len()
    }
}

impl CookieAccessObserver for ObserverTarget {
    /// `OnCookiesAccessed`: calls the callback with the source of this receiver.
    fn on_cookies_accessed(&self, details_vector: Vec<CookieAccessDetails>) {
        if let Some(owner) = self.owner.upgrade() {
            (owner.callback)(details_vector, self.source);
        }
    }

    /// `Clone`: binds one more receiver, with the same source.
    fn clone(&self, observer: PendingReceiver<dyn CookieAccessObserver>) {
        if let Some(owner) = self.owner.upgrade() {
            owner.add_with_source(observer, self.source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn new_set_has_no_receivers() {
        let observers = CookieAccessObservers::new(Box::new(|_, _| {}));
        assert_eq!(0, observers.receiver_count());
    }

    #[test]
    fn a_call_on_a_receiver_carries_its_source() {
        let seen: Rc<RefCell<Vec<Source>>> = Rc::new(RefCell::new(Vec::new()));
        let recorded = seen.clone();
        let observers = CookieAccessObservers::new(Box::new(move |_, source| {
            recorded.borrow_mut().push(source);
        }));
        let queue = chromium_base::task::TaskQueue::default();
        let (remote, receiver) = chromium_mojom::bindings::pipe::<dyn CookieAccessObserver>(&queue);
        observers.add(receiver, Source::Navigation);
        assert_eq!(1, observers.receiver_count());
        let remote = remote.bind();
        remote.call(|observer| observer.on_cookies_accessed(Vec::new()));
        queue.run_until_idle();
        assert_eq!(vec![Source::Navigation], *seen.borrow());
        assert_eq!(1, observers.receiver_count());
    }
}
