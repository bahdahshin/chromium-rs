// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/mutex.{h,cc}`.
//!
//! `Lock` and `Unlock` are separate calls, as in the Nearby API, so the lock
//! is a flag guarded by a standard mutex. A thread that calls `lock` while the
//! flag is set waits until `unlock` clears it. `unlock` may be called from any
//! thread, unlike `base::Lock`.

use std::sync::{Condvar, Mutex as StdMutex, MutexGuard};

/// `nearby::chrome::Mutex`.
#[derive(Debug, Default)]
pub struct Mutex {
    /// Whether the lock is held.
    locked: StdMutex<bool>,
    /// Signalled when `locked` is cleared.
    unlocked: Condvar,
}

impl Mutex {
    /// `Mutex()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Lock()`: blocks until the lock is free, then takes it.
    pub fn lock(&self) {
        let mut locked = self.state();
        while *locked {
            locked = self
                .unlocked
                .wait(locked)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        *locked = true;
    }

    /// `Unlock()`. Releases the lock. Unlocking a lock that is not held is a
    /// DCHECK failure in `base::Lock`; here it only has effect in debug builds.
    pub fn unlock(&self) {
        let mut locked = self.state();
        debug_assert!(*locked, "Unlock called on a lock that is not held");
        *locked = false;
        self.unlocked.notify_one();
    }

    /// The flag, even if an earlier holder panicked.
    fn state(&self) -> MutexGuard<'_, bool> {
        self.locked
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn lock_once_unlock_once() {
        let mutex = Mutex::new();
        mutex.lock();
        mutex.unlock();
    }

    /// The C++ check is a DCHECK under `EXPENSIVE_DCHECKS`. Here it is the
    /// `debug_assert` in `unlock`, so it is tested in debug builds.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn cannot_unlock_before_any_locks() {
        let mutex = Mutex::new();
        mutex.unlock();
    }

    #[test]
    fn disallow_relocking_from_different_thread_until_current_thread_unlocks() {
        let mutex = Mutex::new();
        let started = AtomicBool::new(false);
        let acquired = AtomicBool::new(false);
        mutex.lock();
        std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                started.store(true, Ordering::SeqCst);
                mutex.lock();
                acquired.store(true, Ordering::SeqCst);
                mutex.unlock();
            });
            while !started.load(Ordering::SeqCst) {
                std::hint::spin_loop();
            }
            // Give the other thread a chance to take the lock. It must not.
            std::thread::yield_now();
            assert!(!acquired.load(Ordering::SeqCst));
            // The outstanding attempt succeeds after this thread unlocks.
            mutex.unlock();
            handle.join().expect("lock thread");
        });
        assert!(acquired.load(Ordering::SeqCst));
    }
}
