// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/condition_variable.{h,cc}`.

use std::ops::Deref;
use std::sync::{Condvar, Mutex as StdMutex};
use std::time::{Duration, Instant};

use chromium_base::time::TimeDelta;

use super::mutex::Mutex;
use super::Exception;

/// `nearby::chrome::ConditionVariable`, which waits on a [`Mutex`]. The mutex
/// is borrowed, or shared with `Arc` when the owner must also hold it.
#[derive(Debug)]
pub struct ConditionVariable<M: Deref<Target = Mutex>> {
    /// `mutex_`: the mutex that `wait` releases and takes again.
    mutex: M,
    /// The number of `notify` calls so far. A waiter wakes when this changes.
    notifications: StdMutex<u64>,
    notified: Condvar,
}

impl<M: Deref<Target = Mutex>> ConditionVariable<M> {
    /// `ConditionVariable(mutex)`.
    pub fn new(mutex: M) -> Self {
        Self {
            mutex,
            notifications: StdMutex::new(0),
            notified: Condvar::new(),
        }
    }

    /// The mutex that this condition variable waits on.
    pub fn mutex(&self) -> &Mutex {
        &self.mutex
    }

    /// `Wait()`: releases the mutex, waits for a `notify`, and takes the mutex
    /// again. The mutex must be held by the caller.
    pub fn wait(&self) -> Exception {
        self.wait_until(None);
        Exception::Success
    }

    /// `Wait(timeout)`. `timeout_micros` is `absl::ToInt64Microseconds` of the
    /// Nearby timeout, since `absl::Duration` is not in any crate. A timeout of
    /// zero or less returns after the mutex is released and taken again.
    pub fn wait_with_timeout(&self, timeout_micros: i64) -> Exception {
        let timeout = TimeDelta::from_micros(timeout_micros);
        let duration = if timeout.in_micros() <= 0 {
            Duration::ZERO
        } else {
            Duration::from_micros(timeout.in_micros().unsigned_abs())
        };
        // A deadline that the clock cannot represent waits without one.
        self.wait_until(Instant::now().checked_add(duration));
        Exception::Success
    }

    /// `Notify()`: wakes every waiter (`base::ConditionVariable::Broadcast`).
    pub fn notify(&self) {
        let mut count = self
            .notifications
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *count = count.wrapping_add(1);
        self.notified.notify_all();
    }

    /// Releases the mutex, waits until a `notify` or `deadline`, and takes the
    /// mutex again. The count is read before the mutex is released, so a
    /// notify after that point is not missed.
    fn wait_until(&self, deadline: Option<Instant>) {
        let seen = *self
            .notifications
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.mutex().unlock();
        {
            let mut count = self
                .notifications
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            while *count == seen {
                match deadline {
                    None => {
                        count = self
                            .notified
                            .wait(count)
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                    }
                    Some(deadline) => {
                        let now = Instant::now();
                        if now >= deadline {
                            break;
                        }
                        count = self
                            .notified
                            .wait_timeout(count, deadline - now)
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .0;
                    }
                }
            }
        }
        self.mutex().lock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn single_sequence_blocks_on_wait_and_unblocks_on_notify() {
        let mutex = Mutex::new();
        let condition_variable = ConditionVariable::new(&mutex);
        let started = AtomicBool::new(false);
        let finished = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                mutex.lock();
                started.store(true, Ordering::SeqCst);
                assert_eq!(condition_variable.wait(), Exception::Success);
                mutex.unlock();
                finished.store(true, Ordering::SeqCst);
            });
            while !started.load(Ordering::SeqCst) {
                std::hint::spin_loop();
            }
            // The waiter has released the mutex, so this lock is available.
            mutex.lock();
            assert!(!finished.load(Ordering::SeqCst));
            // Should unblock after notify().
            condition_variable.notify();
            mutex.unlock();
            handle.join().expect("waiter thread");
        });
        assert!(finished.load(Ordering::SeqCst));
    }

    #[test]
    fn wait_with_timeout_returns_without_notify() {
        let mutex = Mutex::new();
        let condition_variable = ConditionVariable::new(&mutex);
        mutex.lock();
        assert_eq!(
            condition_variable.wait_with_timeout(1_000),
            Exception::Success
        );
        // The mutex is held again after the wait.
        mutex.unlock();
    }

    #[test]
    fn wait_with_non_positive_timeout_returns_at_once() {
        let mutex = Mutex::new();
        let condition_variable = ConditionVariable::new(&mutex);
        mutex.lock();
        assert_eq!(condition_variable.wait_with_timeout(0), Exception::Success);
        assert_eq!(condition_variable.wait_with_timeout(-5), Exception::Success);
        mutex.unlock();
    }
}
