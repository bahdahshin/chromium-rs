// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/recursive_mutex.{h,cc}`.
//!
//! `base::Lock` is not recursive. The C++ class counts the acquisitions of the
//! owning thread, and takes the real lock on the first one only. The real lock
//! is the non-recursive [`chrome_services_s1`] `Mutex`, and the bookkeeping is
//! a standard mutex, held only briefly, never while the real lock is waited
//! for.
//!
//! The C++ `AssertAcquired()` calls are `debug_assert`s on the bookkeeping.

use std::sync::{Mutex as StdMutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};

use chrome_services_s1::sharing::nearby::platform::mutex::Mutex as RealLock;

/// The bookkeeping variables, guarded by `bookkeeping_lock_` in C++.
#[derive(Debug, Default)]
struct Bookkeeping {
    /// `owning_thread_id_`, or `None` for `kInvalidThreadId`.
    owning_thread_id: Option<ThreadId>,
    /// `num_acquisitions_`.
    num_acquisitions: usize,
}

/// `nearby::chrome::RecursiveMutex`.
#[derive(Debug, Default)]
pub struct RecursiveMutex {
    /// `real_lock_`: taken once per owning thread.
    real_lock: RealLock,
    /// `bookkeeping_lock_`, with the variables it guards.
    bookkeeping: StdMutex<Bookkeeping>,
}

impl RecursiveMutex {
    /// `RecursiveMutex()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Lock()`. Blocks until the current thread holds the lock. Calls may nest.
    pub fn lock(&self) {
        {
            let mut bookkeeping = self.bookkeeping();
            if bookkeeping.num_acquisitions > 0
                && bookkeeping.owning_thread_id == Some(thread::current().id())
            {
                bookkeeping.num_acquisitions += 1;
                return;
            }
        }
        // Either no thread holds `real_lock`, or another thread does and this
        // call waits. The bookkeeping lock is not held here, so that `unlock`
        // on the owning thread can run.
        self.real_lock.lock();
        let mut bookkeeping = self.bookkeeping();
        debug_assert_eq!(bookkeeping.num_acquisitions, 0);
        bookkeeping.owning_thread_id = Some(thread::current().id());
        bookkeeping.num_acquisitions = 1;
    }

    /// `Unlock()`. Must be called by the owning thread. The real lock is
    /// released when the last nested acquisition is undone.
    pub fn unlock(&self) {
        let mut bookkeeping = self.bookkeeping();
        debug_assert!(bookkeeping.num_acquisitions > 0, "Unlock before any Lock");
        debug_assert_eq!(
            bookkeeping.owning_thread_id,
            Some(thread::current().id()),
            "Unlock from a thread that does not own the lock"
        );
        bookkeeping.num_acquisitions = bookkeeping.num_acquisitions.saturating_sub(1);
        if bookkeeping.num_acquisitions == 0 {
            bookkeeping.owning_thread_id = None;
            self.real_lock.unlock();
        }
    }

    /// The bookkeeping, even if an earlier holder panicked.
    fn bookkeeping(&self) -> MutexGuard<'_, Bookkeeping> {
        self.bookkeeping
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for RecursiveMutex {
    /// The C++ destructor checks, under DCHECK, that the lock is not held.
    fn drop(&mut self) {
        let bookkeeping = self.bookkeeping();
        debug_assert_eq!(bookkeeping.num_acquisitions, 0);
        debug_assert_eq!(bookkeeping.owning_thread_id, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::mpsc;
    use std::sync::Arc;

    /// Starts a thread that locks and unlocks `mutex`, and reports its
    /// attempt id once the lock is held. Returns the thread and a channel that
    /// is told when the thread has started its attempt.
    fn attempt_from_another_thread(
        mutex: Arc<RecursiveMutex>,
        attempt_id: u32,
        successes: Arc<StdMutex<BTreeSet<u32>>>,
    ) -> (thread::JoinHandle<()>, mpsc::Receiver<()>) {
        let (started_tx, started_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            // Tell the test that the attempt has begun.
            let _ = started_tx.send(());
            mutex.lock();
            successes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(attempt_id);
            mutex.unlock();
        });
        (handle, started_rx)
    }

    fn successful(successes: &Arc<StdMutex<BTreeSet<u32>>>, attempt_id: u32) -> bool {
        successes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&attempt_id)
    }

    /// Waits until the attempt thread has started, then gives it time to block.
    fn wait_for_attempt(started: &mpsc::Receiver<()>) {
        let _ = started.recv();
        thread::sleep(std::time::Duration::from_millis(20));
    }

    #[test]
    fn lock_once_unlock_once() {
        let mutex = RecursiveMutex::new();
        mutex.lock();
        mutex.unlock();
    }

    #[test]
    fn lock_thrice_unlock_thrice() {
        let mutex = RecursiveMutex::new();
        mutex.lock();
        mutex.lock();
        mutex.lock();
        mutex.unlock();
        mutex.unlock();
        mutex.unlock();
    }

    #[test]
    fn lock_once_disallow_relocking_from_different_thread_until_current_thread_unlocks() {
        let mutex = Arc::new(RecursiveMutex::new());
        let successes = Arc::new(StdMutex::new(BTreeSet::new()));
        // Lock on the current thread.
        mutex.lock();
        // Try to lock again from a different thread.
        let (handle, started) =
            attempt_from_another_thread(Arc::clone(&mutex), 1, Arc::clone(&successes));
        wait_for_attempt(&started);
        assert!(!successful(&successes, 1));
        // The outstanding attempt succeeds after this thread unlocks.
        mutex.unlock();
        assert!(handle.join().is_ok());
        assert!(successful(&successes, 1));
    }

    #[test]
    fn lock_thrice_disallow_relocking_from_different_thread_until_current_thread_unlocks() {
        let mutex = Arc::new(RecursiveMutex::new());
        let successes = Arc::new(StdMutex::new(BTreeSet::new()));
        mutex.lock();
        mutex.lock();
        mutex.lock();
        let (handle, started) =
            attempt_from_another_thread(Arc::clone(&mutex), 1, Arc::clone(&successes));
        wait_for_attempt(&started);
        assert!(!successful(&successes, 1));
        mutex.unlock();
        mutex.unlock();
        mutex.unlock();
        assert!(handle.join().is_ok());
        assert!(successful(&successes, 1));
    }

    #[test]
    fn interweaved_locking() {
        let mutex = Arc::new(RecursiveMutex::new());
        let successes = Arc::new(StdMutex::new(BTreeSet::new()));
        mutex.lock();
        let (handle_1, started_1) =
            attempt_from_another_thread(Arc::clone(&mutex), 1, Arc::clone(&successes));
        wait_for_attempt(&started_1);
        assert!(!successful(&successes, 1));
        mutex.lock();
        let (handle_2, started_2) =
            attempt_from_another_thread(Arc::clone(&mutex), 2, Arc::clone(&successes));
        wait_for_attempt(&started_2);
        assert!(!successful(&successes, 2));
        mutex.lock();
        let (handle_3, started_3) =
            attempt_from_another_thread(Arc::clone(&mutex), 3, Arc::clone(&successes));
        wait_for_attempt(&started_3);
        assert!(!successful(&successes, 3));
        mutex.unlock();
        mutex.unlock();
        mutex.unlock();
        assert!(handle_1.join().is_ok());
        assert!(handle_2.join().is_ok());
        assert!(handle_3.join().is_ok());
        assert!(successful(&successes, 1));
        assert!(successful(&successes, 2));
        assert!(successful(&successes, 3));
    }

    /// `EXPECT_DCHECK_DEATH(mutex().Unlock())`. The check is a `debug_assert`.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn cannot_unlock_before_any_locks() {
        let mutex = RecursiveMutex::new();
        mutex.unlock();
    }
}
