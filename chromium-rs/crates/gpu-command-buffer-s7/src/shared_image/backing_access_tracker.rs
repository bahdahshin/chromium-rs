// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/shared_image/backing_access_tracker.h` and `.cc`.
//!
//! Counts the reads and writes that are in progress on a shared image backing,
//! and refuses an access that the mode does not allow. The C++ `LOG(ERROR)`
//! messages are left out.

/// `BackingAccessTracker::Mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Access is not tracked and all concurrent access is allowed.
    Disabled,
    /// Multiple concurrent reads are allowed, but writes are exclusive (no
    /// concurrent write/write or read/write access).
    #[default]
    ExclusiveWrite,
    /// Multiple concurrent reads and concurrent read/write access are allowed,
    /// but concurrent write/write access is rejected.
    AllowConcurrentReadWrite,
}

/// `gpu::BackingAccessTracker`.
#[derive(Debug)]
pub struct BackingAccessTracker {
    mode: Mode,
    is_write_in_progress: bool,
    reads_in_progress: u32,
}

impl Default for BackingAccessTracker {
    /// `BackingAccessTracker(Mode mode = Mode::kExclusiveWrite)`.
    fn default() -> Self {
        Self::new(Mode::ExclusiveWrite)
    }
}

impl BackingAccessTracker {
    /// `BackingAccessTracker(Mode mode)`.
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            is_write_in_progress: false,
            reads_in_progress: 0,
        }
    }

    /// Attempts to begin a read or write access. Returns true if access is
    /// allowed, or false if a conflicting access is already in progress. Every
    /// call that returns true must be paired with a matching
    /// [`BackingAccessTracker::end_access`] call.
    pub fn begin_access(&mut self, readonly: bool) -> bool {
        if self.mode == Mode::Disabled {
            return true;
        }
        if self.is_write_in_progress && (!readonly || self.mode == Mode::ExclusiveWrite) {
            return false;
        }
        if !readonly && self.reads_in_progress != 0 && self.mode == Mode::ExclusiveWrite {
            return false;
        }
        if readonly {
            // The C++ counter is unsigned and wraps, so the same is done here.
            self.reads_in_progress = self.reads_in_progress.wrapping_add(1);
        } else {
            self.is_write_in_progress = true;
        }
        true
    }

    /// Ends an access that [`BackingAccessTracker::begin_access`] allowed.
    ///
    /// # Panics
    ///
    /// Panics if no read access (when `readonly`) or no write access is in
    /// progress, as the C++ `CHECK` does. A disabled tracker never panics.
    pub fn end_access(&mut self, readonly: bool) {
        if self.mode == Mode::Disabled {
            return;
        }
        if readonly {
            assert!(self.reads_in_progress > 0, "no read access is in progress");
            self.reads_in_progress -= 1;
        } else {
            assert!(self.is_write_in_progress, "no write access is in progress");
            self.is_write_in_progress = false;
        }
    }
}

impl Drop for BackingAccessTracker {
    /// `~BackingAccessTracker()`: checks that every access has ended.
    fn drop(&mut self) {
        debug_assert!(!self.is_write_in_progress);
        debug_assert_eq!(self.reads_in_progress, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusive_write_access() {
        let mut tracker = BackingAccessTracker::new(Mode::ExclusiveWrite);
        assert!(tracker.begin_access(false));
        // Concurrent write and read must fail while a write is active.
        assert!(!tracker.begin_access(false));
        assert!(!tracker.begin_access(true));
        tracker.end_access(false);
        // Subsequent write succeeds after write ends.
        assert!(tracker.begin_access(false));
        tracker.end_access(false);
    }

    #[test]
    fn concurrent_read_access_blocks_write() {
        let mut tracker = BackingAccessTracker::new(Mode::ExclusiveWrite);
        assert!(tracker.begin_access(true));
        assert!(tracker.begin_access(true));
        // Write must fail while readers are active.
        assert!(!tracker.begin_access(false));
        tracker.end_access(true);
        // Still one active reader, so write must still fail.
        assert!(!tracker.begin_access(false));
        tracker.end_access(true);
        // All readers finished; write must now succeed.
        assert!(tracker.begin_access(false));
        tracker.end_access(false);
    }

    #[test]
    fn allow_concurrent_read_write() {
        let mut tracker = BackingAccessTracker::new(Mode::AllowConcurrentReadWrite);
        // Start a write access; concurrent reads are allowed, concurrent writes
        // fail.
        assert!(tracker.begin_access(false));
        assert!(!tracker.begin_access(false));
        assert!(tracker.begin_access(true));
        assert!(tracker.begin_access(true));
        assert!(!tracker.begin_access(false));
        // Ending write while readers remain active allows starting a new write.
        tracker.end_access(false);
        assert!(tracker.begin_access(false));
        assert!(!tracker.begin_access(false));
        // End all remaining accesses in interleaved order.
        tracker.end_access(true);
        tracker.end_access(false);
        tracker.end_access(true);
    }

    #[test]
    fn disabled_allows_concurrent_access() {
        let mut tracker = BackingAccessTracker::new(Mode::Disabled);
        assert!(tracker.begin_access(false));
        assert!(tracker.begin_access(false));
        assert!(tracker.begin_access(true));
        tracker.end_access(true);
        tracker.end_access(true);
        tracker.end_access(false);
    }
}
