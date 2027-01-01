// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::OnceCallbackList` and `base::CallbackListSubscription`, for one
//! thread. `chromium-base` has only the repeating list, so the once list is
//! written here, with the subscription it returns.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// `base::CallbackListSubscription`: the callback is removed when this is
/// dropped.
#[must_use]
pub struct CallbackListSubscription {
    on_drop: Option<Box<dyn FnOnce()>>,
}

impl CallbackListSubscription {
    /// A subscription that runs `on_drop` when it is dropped.
    pub fn new(on_drop: Box<dyn FnOnce()>) -> Self {
        Self {
            on_drop: Some(on_drop),
        }
    }
}

impl Drop for CallbackListSubscription {
    fn drop(&mut self) {
        if let Some(on_drop) = self.on_drop.take() {
            on_drop();
        }
    }
}

/// The callbacks of a list, with the id that each subscription removes.
type Entries<A> = Vec<(u64, Box<dyn FnOnce(A)>)>;

/// `base::OnceCallbackList<void(A)>`: each callback runs once, at the next
/// `notify`, and is then gone.
pub struct OnceCallbackList<A: Copy + 'static> {
    next: Cell<u64>,
    entries: Rc<RefCell<Entries<A>>>,
}

impl<A: Copy + 'static> Default for OnceCallbackList<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: Copy + 'static> OnceCallbackList<A> {
    /// An empty list.
    pub fn new() -> Self {
        Self {
            next: Cell::new(0),
            entries: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// `OnceCallbackList::Add()`. The callback is removed when the returned
    /// subscription is dropped, unless `notify` has run it already.
    pub fn add(&self, callback: impl FnOnce(A) + 'static) -> CallbackListSubscription {
        let id = self.next.get();
        self.next.set(id + 1);
        self.entries.borrow_mut().push((id, Box::new(callback)));
        let entries: Weak<RefCell<Entries<A>>> = Rc::downgrade(&self.entries);
        CallbackListSubscription::new(Box::new(move || {
            if let Some(entries) = entries.upgrade() {
                // Dropped after the borrow ends, since dropping can use the list.
                let removed: Entries<A> = {
                    let mut entries = entries.borrow_mut();
                    entries.extract_if(.., |entry| entry.0 == id).collect()
                };
                drop(removed);
            }
        }))
    }

    /// Whether no callback is waiting to run.
    pub fn is_empty(&self) -> bool {
        self.entries.borrow().is_empty()
    }

    /// `OnceCallbackList::Notify()`: runs the waiting callbacks in the order
    /// they were added, and removes them. The list is empty afterwards.
    pub fn notify(&self, argument: A) {
        let taken = self.take_all();
        for callback in taken {
            callback(argument);
        }
    }

    /// Takes the waiting callbacks out of the list, without running them.
    pub fn take_all(&self) -> Vec<Box<dyn FnOnce(A)>> {
        let taken: Entries<A> = std::mem::take(&mut *self.entries.borrow_mut());
        taken.into_iter().map(|(_, callback)| callback).collect()
    }
}
