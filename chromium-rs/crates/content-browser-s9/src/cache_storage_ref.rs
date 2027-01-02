// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/cache_storage/cache_storage_ref.h`.
//!
//! `CacheStorageRef` keeps a handle reference on a target object while it
//! lives. The target is held through a `Weak` pointer, as the C++ holds a
//! `base::WeakPtr`, and the handle count is changed through the trait
//! [`CacheStorageRefTarget`].
//!
//! A target that is already gone gives an empty reference, and no count is
//! changed. A clone of an empty reference is empty.

use std::rc::{Rc, Weak};

/// The methods of the target that the reference calls.
pub trait CacheStorageRefTarget {
    /// `AddHandleRef()`.
    fn add_handle_ref(&self);

    /// `DropHandleRef()`.
    fn drop_handle_ref(&self);
}

/// `content::CacheStorageRef<TargetType>`.
pub struct CacheStorageRef<T: CacheStorageRefTarget + ?Sized> {
    target: Option<Weak<T>>,
}

impl<T: CacheStorageRefTarget + ?Sized> Default for CacheStorageRef<T> {
    /// The default constructor: an empty reference.
    fn default() -> Self {
        CacheStorageRef { target: None }
    }
}

impl<T: CacheStorageRefTarget + ?Sized> CacheStorageRef<T> {
    /// `explicit CacheStorageRef(base::WeakPtr<TargetType> target)`: holds a
    /// handle reference on `target`.
    pub fn new(target: Weak<T>) -> Self {
        match target.upgrade() {
            Some(alive) => {
                alive.add_handle_ref();
                CacheStorageRef {
                    target: Some(target),
                }
            }
            None => CacheStorageRef::default(),
        }
    }

    /// `value()`: the target, or `None` when the C++ pointer is null or the
    /// target is gone.
    pub fn value(&self) -> Option<Rc<T>> {
        self.target.as_ref().and_then(Weak::upgrade)
    }

    /// `Clone()`: a new reference on the same target.
    pub fn clone_ref(&self) -> Self {
        match self.target.as_ref() {
            Some(target) => CacheStorageRef::new(target.clone()),
            None => CacheStorageRef::default(),
        }
    }
}

impl<T: CacheStorageRefTarget + ?Sized> Drop for CacheStorageRef<T> {
    /// `~CacheStorageRef()`: drops the handle reference, if the target lives.
    fn drop(&mut self) {
        if let Some(alive) = self.target.as_ref().and_then(Weak::upgrade) {
            alive.drop_handle_ref();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Target {
        refs: Cell<i32>,
    }

    impl CacheStorageRefTarget for Target {
        fn add_handle_ref(&self) {
            self.refs.set(self.refs.get() + 1);
        }

        fn drop_handle_ref(&self) {
            self.refs.set(self.refs.get() - 1);
        }
    }

    #[test]
    fn a_reference_counts_on_the_target_until_dropped() {
        let target = Rc::new(Target::default());
        let handle = CacheStorageRef::new(Rc::downgrade(&target));
        assert_eq!(target.refs.get(), 1);
        assert!(handle
            .value()
            .is_some_and(|value| Rc::ptr_eq(&value, &target)));
        drop(handle);
        assert_eq!(target.refs.get(), 0);
    }

    #[test]
    fn clone_adds_a_reference() {
        let target = Rc::new(Target::default());
        let handle = CacheStorageRef::new(Rc::downgrade(&target));
        let copy = handle.clone_ref();
        assert_eq!(target.refs.get(), 2);
        drop(copy);
        assert_eq!(target.refs.get(), 1);
        drop(handle);
        assert_eq!(target.refs.get(), 0);
    }

    #[test]
    fn move_keeps_one_reference() {
        let target = Rc::new(Target::default());
        let handle = CacheStorageRef::new(Rc::downgrade(&target));
        let moved = handle;
        assert_eq!(target.refs.get(), 1);
        drop(moved);
        assert_eq!(target.refs.get(), 0);
    }

    #[test]
    fn move_assignment_drops_the_old_reference() {
        let first = Rc::new(Target::default());
        let second = Rc::new(Target::default());
        let mut handle = CacheStorageRef::new(Rc::downgrade(&first));
        assert!(handle.value().is_some());
        handle = CacheStorageRef::new(Rc::downgrade(&second));
        assert_eq!(first.refs.get(), 0);
        assert_eq!(second.refs.get(), 1);
        drop(handle);
        assert_eq!(second.refs.get(), 0);
    }

    #[test]
    fn a_default_or_expired_reference_is_empty() {
        let default: CacheStorageRef<Target> = CacheStorageRef::default();
        assert!(default.value().is_none());
        let target = Rc::new(Target::default());
        let expired = CacheStorageRef::new(Rc::downgrade(&target));
        drop(target);
        assert!(expired.value().is_none());
    }
}
