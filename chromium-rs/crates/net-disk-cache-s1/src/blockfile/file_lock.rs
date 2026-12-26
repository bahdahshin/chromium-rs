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

    /// `Lock()`: acquires the lock again, unless it is already acquired.
    pub fn lock(&mut self) {
        if self.acquired {
            return;
        }
        self.updating.set(self.updating.get().wrapping_add(1));
        barrier();
        self.acquired = true;
    }

    /// `Unlock()`: releases the lock, unless it is not acquired.
    pub fn unlock(&mut self) {
        if !self.acquired {
            return;
        }
        barrier();
        self.updating.set(self.updating.get().wrapping_sub(1));
        self.acquired = false;
    }
}

impl Drop for FileLock<'_> {
    /// `~FileLock()`: calls `Unlock()`.
    fn drop(&mut self) {
        self.unlock();
    }
}
