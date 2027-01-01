// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/locks/partitioned_lock.{h,cc}`.
//!
//! A moved `PartitionedLock` keeps its lock, as in the C++ move constructor:
//! in Rust the value itself moves, and the old place is not dropped.

use std::fmt;

use crate::location::Location;
use crate::partitioned_lock_id::PartitionedLockId;

/// `PartitionedLock::LockReleasedCallback`: run with the id of the released lock.
pub type LockReleasedCallback = Box<dyn FnOnce(PartitionedLockId)>;

/// A lock that a [`crate::partitioned_lock_holder::PartitionedLockHolder`] holds.
/// It is released when it is dropped, or by [`PartitionedLock::release`].
pub struct PartitionedLock {
    lock_id: PartitionedLockId,
    request_location: Location,
    /// Run when the lock is released. The lock is held while this is set.
    lock_released_callback: Option<LockReleasedCallback>,
}

impl PartitionedLock {
    /// `PartitionedLock(lock_id, request_location, lock_released_callback, PassKey)`.
    /// Only the lock manager creates locks, so the constructor is crate-private.
    pub(crate) fn new(
        lock_id: PartitionedLockId,
        request_location: Location,
        lock_released_callback: LockReleasedCallback,
    ) -> Self {
        Self {
            lock_id,
            request_location,
            lock_released_callback: Some(lock_released_callback),
        }
    }

    /// `is_locked()`: true if this object is holding a lock.
    pub fn is_locked(&self) -> bool {
        self.lock_released_callback.is_some()
    }

    /// `Release()`: releases the granted lock. Does nothing if there is no
    /// lock, so calling it twice is fine.
    pub fn release(&mut self) {
        if let Some(callback) = self.take_release_callback() {
            callback(self.lock_id.clone());
        }
    }

    /// `PartitionedLock::operator=(PartitionedLock&&)`: `self` takes the lock
    /// of `other`. `self` must not hold a lock (`DCHECK`). The callback that
    /// `self` held before is discarded without running, as the C++ overwrites
    /// it without running it.
    pub fn move_assign(&mut self, other: PartitionedLock) -> &mut Self {
        debug_assert!(!self.is_locked(), "Cannot move a lock onto an active lock");
        let mut replaced = std::mem::replace(self, other);
        drop(replaced.take_release_callback());
        self
    }

    /// Takes the release callback out, without running it. The caller runs it
    /// after it has released every borrow of the holder that owns this lock.
    pub(crate) fn take_release_callback(&mut self) -> Option<LockReleasedCallback> {
        self.lock_released_callback.take()
    }

    /// `lock_id()`.
    pub fn lock_id(&self) -> &PartitionedLockId {
        &self.lock_id
    }

    /// `request_location()`.
    pub fn request_location(&self) -> &Location {
        &self.request_location
    }
}

impl Drop for PartitionedLock {
    /// The destructor releases the lock.
    fn drop(&mut self) {
        self.release();
    }
}

impl fmt::Display for PartitionedLock {
    /// `operator<<(std::ostream&, const PartitionedLock&)`. The C++ writes the
    /// bool as 1 or 0, as an ostream does without `boolalpha`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "<PartitionedLock>{{is_locked_: {}, lock_id_: {}, request_location_: {}}}",
            u8::from(self.is_locked()),
            self.lock_id,
            self.request_location
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn lock_with_counter(released: &Rc<Cell<u32>>) -> PartitionedLock {
        let released = Rc::clone(released);
        PartitionedLock::new(
            PartitionedLockId {
                partition: 1,
                key: b"key".to_vec(),
            },
            crate::from_here!(),
            Box::new(move |_id| released.set(released.get() + 1)),
        )
    }

    #[test]
    fn release_runs_the_callback_once() {
        let released = Rc::new(Cell::new(0));
        let mut lock = lock_with_counter(&released);
        assert!(lock.is_locked());
        lock.release();
        assert!(!lock.is_locked());
        lock.release();
        assert_eq!(released.get(), 1);
    }

    #[test]
    fn dropping_a_locked_lock_releases_it() {
        let released = Rc::new(Cell::new(0));
        drop(lock_with_counter(&released));
        assert_eq!(released.get(), 1);
    }

    #[test]
    fn a_moved_lock_is_still_held() {
        let released = Rc::new(Cell::new(0));
        let lock = lock_with_counter(&released);
        let moved = lock;
        assert!(moved.is_locked());
        assert_eq!(released.get(), 0);
    }

    #[test]
    fn move_assign_takes_the_lock_of_the_other() {
        let released = Rc::new(Cell::new(0));
        let replaced = Rc::new(Cell::new(0));
        let mut target = lock_with_counter(&replaced);
        // Give up the lock of the target without running its callback.
        drop(target.take_release_callback());
        assert!(!target.is_locked());

        target.move_assign(lock_with_counter(&released));
        assert!(target.is_locked());
        assert_eq!(released.get(), 0);
        target.release();
        assert_eq!(released.get(), 1);
        assert_eq!(replaced.get(), 0);
    }
}
