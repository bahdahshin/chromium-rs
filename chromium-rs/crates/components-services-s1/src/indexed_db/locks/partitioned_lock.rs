// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/services/storage/indexed_db/locks/partitioned_lock.{h,cc}`.

use std::cmp::Ordering;
use std::fmt;

use super::partitioned_lock_id::PartitionedLockId;

/// Runs when a granted lock is released, with the id of the lock.
pub type LockReleasedCallback = Box<dyn FnOnce(PartitionedLockId)>;

/// A lock granted by a `PartitionedLockManager`. Dropping it releases the lock.
/// The default value holds nothing, and `is_locked` says whether it does.
#[derive(Default)]
pub struct PartitionedLock {
    lock_id: PartitionedLockId,
    /// Set while the lock is held. Taken when the lock is released.
    lock_released_callback: Option<LockReleasedCallback>,
}

impl PartitionedLock {
    /// `PartitionedLock(PartitionedLockId, LockReleasedCallback)`: a held lock.
    pub fn new_locked(
        lock_id: PartitionedLockId,
        lock_released_callback: LockReleasedCallback,
    ) -> Self {
        Self {
            lock_id,
            lock_released_callback: Some(lock_released_callback),
        }
    }

    /// Returns true if this object is holding a lock.
    pub fn is_locked(&self) -> bool {
        self.lock_released_callback.is_some()
    }

    /// Releases the lock. Does nothing if no lock is held, so it can be called
    /// more than once.
    pub fn release(&mut self) {
        if let Some(callback) = self.lock_released_callback.take() {
            callback(self.lock_id.clone());
        }
    }

    pub fn lock_id(&self) -> &PartitionedLockId {
        &self.lock_id
    }
}

impl Drop for PartitionedLock {
    fn drop(&mut self) {
        self.release();
    }
}

/// Equality ignores whether the lock is held: only the lock id counts.
impl PartialEq for PartitionedLock {
    fn eq(&self, other: &Self) -> bool {
        self.lock_id == other.lock_id
    }
}

impl Eq for PartitionedLock {}

/// Orders by lock id, for locking and unlocking order.
impl PartialOrd for PartitionedLock {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PartitionedLock {
    fn cmp(&self, other: &Self) -> Ordering {
        self.lock_id.cmp(&other.lock_id)
    }
}

impl fmt::Display for PartitionedLock {
    /// The C++ `operator<<`. The bool prints as 1 or 0, as `std::ostream` does by
    /// default.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "<PartitionedLock>{{is_locked_: {}, lock_id_: {}}}",
            u8::from(self.is_locked()),
            self.lock_id
        )
    }
}
