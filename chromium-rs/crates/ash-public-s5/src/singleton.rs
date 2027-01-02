// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The per-thread singletons of the ash public interfaces.
//!
//! The C++ classes register `this` in a global pointer in their constructor
//! and clear it in their destructor. Here the object is an `Rc` of a trait
//! object, which is registered with [`register`]; the registration is the
//! returned [`Registration`], and dropping it clears the slot again. The slot
//! holds a `Weak`, so it never keeps the object alive.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::thread::LocalKey;

/// The slot of one singleton of one thread, declared with `thread_local!`.
pub type Slot<T> = LocalKey<RefCell<Option<Weak<T>>>>;

/// Returns the singleton of this thread, if one is registered and alive.
pub fn current<T: ?Sized>(slot: &'static Slot<T>) -> Option<Rc<T>> {
    slot.with(|s| s.borrow().as_ref().and_then(Weak::upgrade))
}

/// Registers `instance` as the singleton of this thread.
///
/// # Panics
///
/// Panics if another instance is registered and still alive, as the C++
/// `CHECK(!g_instance)` does.
pub fn register<T: ?Sized>(slot: &'static Slot<T>, instance: &Rc<T>) -> Registration<T> {
    let weak = Rc::downgrade(instance);
    slot.with(|s| {
        let mut s = s.borrow_mut();
        assert!(
            s.as_ref().and_then(Weak::upgrade).is_none(),
            "a singleton of this type is already registered"
        );
        *s = Some(weak.clone());
    });
    Registration { slot, weak }
}

/// The registration of a singleton. Dropping it clears the slot, as the C++
/// destructor does.
#[must_use]
pub struct Registration<T: ?Sized + 'static> {
    slot: &'static Slot<T>,
    weak: Weak<T>,
}

impl<T: ?Sized> Drop for Registration<T> {
    fn drop(&mut self) {
        self.slot.with(|s| {
            let mut s = s.borrow_mut();
            if s.as_ref().is_some_and(|w| Weak::ptr_eq(w, &self.weak)) {
                *s = None;
            }
        });
    }
}
