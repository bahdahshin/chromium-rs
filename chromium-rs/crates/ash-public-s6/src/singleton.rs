// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The global instance of a C++ interface class (`g_instance`, set by its
//! constructor and cleared by its destructor).
//!
//! The slot holds a `Weak`, so the instance is owned by its creator and the
//! slot is cleared when the instance is dropped. The C++ global is one per
//! process; the slots here are per thread, because `Rc` cannot be shared
//! between threads. Each slot is declared with `thread_local!` in the module
//! of its class.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::thread::LocalKey;

/// A slot that holds the global instance of a class.
pub type Slot<T> = LocalKey<RefCell<Option<Weak<T>>>>;

/// Makes `instance` the global one. Returns `false`, and keeps the previous
/// instance, when another instance is still alive. The C++ constructors check
/// this with `DCHECK` or `CHECK`.
pub fn register<T: ?Sized>(slot: &'static Slot<T>, instance: &Rc<T>) -> bool {
    slot.with(|cell| {
        let mut current = cell.borrow_mut();
        if current.as_ref().and_then(Weak::upgrade).is_some() {
            return false;
        }
        *current = Some(Rc::downgrade(instance));
        true
    })
}

/// `g_instance`: the global instance, or `None` when there is none.
pub fn get<T: ?Sized>(slot: &'static Slot<T>) -> Option<Rc<T>> {
    slot.with(|cell| cell.borrow().as_ref().and_then(Weak::upgrade))
}

#[cfg(test)]
mod tests {
    use super::*;

    trait Named {
        fn name(&self) -> &'static str;
    }

    struct A;
    impl Named for A {
        fn name(&self) -> &'static str {
            "a"
        }
    }

    thread_local! {
        static SLOT: RefCell<Option<Weak<dyn Named>>> = const { RefCell::new(None) };
    }

    #[test]
    fn register_and_get() {
        assert!(get(&SLOT).is_none());
        let first: Rc<dyn Named> = Rc::new(A);
        assert!(register(&SLOT, &first));
        assert_eq!(get(&SLOT).map(|i| i.name()), Some("a"));
        let second: Rc<dyn Named> = Rc::new(A);
        assert!(!register(&SLOT, &second));
        drop(first);
        assert!(get(&SLOT).is_none());
        assert!(register(&SLOT, &second));
        assert!(get(&SLOT).is_some());
    }
}
