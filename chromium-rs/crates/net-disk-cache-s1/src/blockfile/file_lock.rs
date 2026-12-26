// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/file_lock.{h,cc}`.
//!
//! A `FileLock` is not a thread lock. It detects corruption of a memory mapped
//! file when the process crashes in the middle of an update: the `updating`
//! counter of the header is odd while an update is in progress.

use std::cell::Cell;
use std::sync::atomic::{fence, Ordering};

/// `FileLock`. The lock is acquired in the constructor and released in `Drop`.
///
/// ```text
/// {
///     let lock = FileLock::new(&header.updating);
///     header.max_entries = num_entries;
/// } // The lock is released here.
/// ```
///
/// The C++ class takes the `BlockFileHeader` pointer. Here it borrows only the
/// `updating` cell, so the other header fields can be changed while the lock is
/// held.
#[derive(Debug)]
pub struct FileLock<'a> {
    acquired: bool,
    updating: &'a Cell<i32>,
}

/// `Barrier()`: a sequentially consistent memory fence.
fn barrier() {
    fence(Ordering::SeqCst);
}

impl<'a> FileLock<'a> {
    /// `FileLock(BlockFileHeader*)`: increments the `updating` counter and
    /// marks the lock as acquired.
    pub fn new(updating: &'a Cell<i32>) -> Self {
        updating.set(updating.get().wrapping_add(1));
        barrier();
        Self {
            acquired: true,
            updating,
        }
    }

    /// `Lock()`: increments the counter, unless `acquired` is set.
    ///
    /// As in C++, `acquired` is set only by the constructor and never cleared,
    /// so this does nothing, and [`FileLock::unlock`] always decrements the
    /// counter, also when it is called again or from `Drop`.
    pub fn lock(&mut self) {
        if self.acquired {
            return;
        }
        self.updating.set(self.updating.get().wrapping_add(1));
        barrier();
    }

    /// `Unlock()`: decrements the counter, unless `acquired` is not set. See
    /// [`FileLock::lock`] for why `acquired` is not changed here.
    pub fn unlock(&mut self) {
        if !self.acquired {
            return;
        }
        barrier();
        self.updating.set(self.updating.get().wrapping_sub(1));
    }
}

impl Drop for FileLock<'_> {
    /// `~FileLock()`: calls `Unlock()`.
    fn drop(&mut self) {
        self.unlock();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::FileLock;

    // The expected values follow the C++ code: the constructor sets `acquired_`,
    // `Lock()` does nothing while it is set, and `Unlock()` always decrements.
    #[test]
    fn constructor_increments_and_drop_decrements() {
        let updating = Cell::new(0);
        {
            let _lock = FileLock::new(&updating);
            assert_eq!(updating.get(), 1);
        }
        assert_eq!(updating.get(), 0);
    }

    #[test]
    fn lock_does_nothing_after_construction() {
        let updating = Cell::new(0);
        {
            let mut lock = FileLock::new(&updating);
            lock.lock();
            assert_eq!(updating.get(), 1);
        }
        assert_eq!(updating.get(), 0);
    }

    #[test]
    fn unlock_then_drop_decrements_twice() {
        let updating = Cell::new(0);
        {
            let mut lock = FileLock::new(&updating);
            lock.unlock();
            assert_eq!(updating.get(), 0);
        }
        assert_eq!(updating.get(), -1);
    }
}
