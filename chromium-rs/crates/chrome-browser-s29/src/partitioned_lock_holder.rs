// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/locks/partitioned_lock_holder.{h,cc}`.
//!
//! The C++ holder is owned by its user, and the lock manager keeps a
//! `base::WeakPtr` to it. Here the state is shared through an `Rc`, and the
//! manager keeps a `Weak` to it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::partitioned_lock::PartitionedLock;

/// The state that the lock manager changes through a [`WeakPartitionedLockHolder`].
#[derive(Default)]
pub(crate) struct HolderState {
    /// The locks that the holder has been granted, in the order of the grants.
    pub(crate) locks: Vec<PartitionedLock>,
    /// Whether all the locks that were asked for have been granted.
    pub(crate) is_locked: bool,
}

/// `PartitionedLockHolder`: the locks that one user holds.
pub struct PartitionedLockHolder {
    state: Rc<RefCell<HolderState>>,
}

/// `base::WeakPtr<PartitionedLockHolder>`: refers to a holder until it is
/// released.
#[derive(Clone, Default)]
pub struct WeakPartitionedLockHolder {
    state: Weak<RefCell<HolderState>>,
}

impl WeakPartitionedLockHolder {
    /// The state of the holder, if it is still there.
    pub(crate) fn upgrade(&self) -> Option<Rc<RefCell<HolderState>>> {
        self.state.upgrade()
    }
}

impl PartitionedLockHolder {
    /// `PartitionedLockHolder()`.
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(HolderState::default())),
        }
    }

    /// `AsWeakPtr()`.
    pub fn as_weak_ptr(&self) -> WeakPartitionedLockHolder {
        WeakPartitionedLockHolder {
            state: Rc::downgrade(&self.state),
        }
    }

    /// `is_locked()`: whether all locks have been granted to this holder.
    pub fn is_locked(&self) -> bool {
        self.state.borrow().is_locked
    }

    /// `Release()`: releases all locks held by this holder, and invalidates any
    /// pending lock requests. All weak pointers to this holder are invalidated.
    pub fn release(&mut self) {
        // The held locks run their callbacks when they are dropped, and those
        // may grant locks to other holders. The weak pointers are replaced
        // first, so that no grant can reach this holder while it is cleared.
        let old = std::mem::replace(
            &mut self.state,
            Rc::new(RefCell::new(HolderState::default())),
        );
        let locks = {
            let mut state = old.borrow_mut();
            state.is_locked = false;
            std::mem::take(&mut state.locks)
        };
        drop(locks);
    }

    /// The state of this holder.
    pub(crate) fn state(&self) -> &Rc<RefCell<HolderState>> {
        &self.state
    }
}

impl Default for PartitionedLockHolder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_holder_is_not_locked() {
        let holder = PartitionedLockHolder::new();
        assert!(!holder.is_locked());
    }

    #[test]
    fn release_invalidates_weak_pointers() {
        let mut holder = PartitionedLockHolder::new();
        let weak = holder.as_weak_ptr();
        assert!(weak.upgrade().is_some());
        holder.release();
        assert!(weak.upgrade().is_none());
        assert!(holder.as_weak_ptr().upgrade().is_some());
    }

    #[test]
    fn dropping_the_holder_invalidates_weak_pointers() {
        let weak = {
            let holder = PartitionedLockHolder::new();
            holder.as_weak_ptr()
        };
        assert!(weak.upgrade().is_none());
    }
}
