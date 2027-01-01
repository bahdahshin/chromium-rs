// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::RepeatingCallbackList` with a removal callback, and its subscription.
//!
//! `chromium_base::observers::CallbackList` has no removal callback and does not
//! let the caller pass a different argument to each callback, so the element
//! tracker uses this list instead. A callback is removed when its
//! [`Subscription`] is dropped. The removal callback runs after that.
//!
//! No borrow of the list is held while a callback runs, or while the
//! subscription is dropped, so a callback may add or remove callbacks.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

type Entry<A> = (u64, Rc<dyn Fn(A)>);

struct Inner<A> {
    next_id: Cell<u64>,
    entries: RefCell<Vec<Entry<A>>>,
    removal_callback: RefCell<Option<Rc<dyn Fn()>>>,
}

/// `base::RepeatingCallbackList<void(A)>`.
pub struct CallbackList<A: 'static> {
    inner: Rc<Inner<A>>,
}

impl<A: 'static> Clone for CallbackList<A> {
    /// A second handle to the same list, as C++ shares the list through a
    /// pointer.
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
        }
    }
}

impl<A: 'static> Default for CallbackList<A> {
    fn default() -> Self {
        Self {
            inner: Rc::new(Inner {
                next_id: Cell::new(0),
                entries: RefCell::new(Vec::new()),
                removal_callback: RefCell::new(None),
            }),
        }
    }
}

/// `base::CallbackListSubscription`: the callback stays in its list while this
/// value lives. The default value holds nothing.
#[must_use]
#[derive(Default)]
pub struct Subscription {
    remove: Option<Box<dyn FnOnce()>>,
}

impl Subscription {
    /// Returns true if the subscription holds a callback (`operator bool`).
    pub fn is_set(&self) -> bool {
        self.remove.is_some()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(remove) = self.remove.take() {
            remove();
        }
    }
}

impl<A: 'static> CallbackList<A> {
    /// Sets the callback that runs after a callback is removed. It runs with
    /// no borrow of this list held. `set_removal_callback` in C++.
    pub fn set_removal_callback(&self, callback: Rc<dyn Fn()>) {
        *self.inner.removal_callback.borrow_mut() = Some(callback);
    }

    /// `Add`: adds a callback. It is removed when the subscription is dropped.
    pub fn add(&self, callback: Rc<dyn Fn(A)>) -> Subscription {
        let id = self.inner.next_id.get();
        self.inner.next_id.set(id + 1);
        self.inner.entries.borrow_mut().push((id, callback));
        let list = Rc::downgrade(&self.inner);
        Subscription {
            remove: Some(Box::new(move || remove_entry(&list, id))),
        }
    }

    /// Returns true if no callback is in the list.
    pub fn is_empty(&self) -> bool {
        self.inner.entries.borrow().is_empty()
    }

    /// `Notify`: calls each callback in order with the argument from `arg`,
    /// which is evaluated just before each call. A callback added during the
    /// notification is not called. A callback removed during it is not called
    /// either.
    pub fn notify_with(&self, mut arg: impl FnMut() -> A) {
        let ids: Vec<u64> = self.inner.entries.borrow().iter().map(|e| e.0).collect();
        for id in ids {
            let callback = self
                .inner
                .entries
                .borrow()
                .iter()
                .find(|e| e.0 == id)
                .map(|e| Rc::clone(&e.1));
            if let Some(callback) = callback {
                let value = arg();
                callback(value);
            }
        }
    }
}

fn remove_entry<A: 'static>(list: &Weak<Inner<A>>, id: u64) {
    let Some(inner) = list.upgrade() else {
        return;
    };
    // The removed callback is dropped after the borrow ends, since dropping it
    // can drop other subscriptions.
    let removed = {
        let mut entries = inner.entries.borrow_mut();
        let position = entries.iter().position(|e| e.0 == id);
        position.map(|index| entries.remove(index))
    };
    drop(removed);
    let removal = inner.removal_callback.borrow().clone();
    if let Some(removal) = removal {
        removal();
    }
}
