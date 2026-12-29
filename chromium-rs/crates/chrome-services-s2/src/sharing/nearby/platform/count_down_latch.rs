// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/count_down_latch.{h,cc}`.
//!
//! `base::WaitableEvent` is a manual-reset event here: a mutex-guarded flag and
//! a condition variable. The C++ `base::AtomicRefCount` is an atomic counter.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

use chrome_services_s1::sharing::nearby::platform::Exception;

/// `base::WaitableEvent` with `ResetPolicy::MANUAL`.
#[derive(Debug)]
struct WaitableEvent {
    /// Whether the event is signaled.
    signaled: Mutex<bool>,
    /// Signalled when `signaled` becomes true.
    signal_changed: Condvar,
}

impl WaitableEvent {
    /// `WaitableEvent(MANUAL, initial_state)`.
    fn new(signaled: bool) -> Self {
        Self {
            signaled: Mutex::new(signaled),
            signal_changed: Condvar::new(),
        }
    }

    /// The flag, even if an earlier holder panicked.
    fn state(&self) -> MutexGuard<'_, bool> {
        self.signaled
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `Wait()`: blocks until the event is signaled.
    fn wait(&self) {
        let mut signaled = self.state();
        while !*signaled {
            signaled = self
                .signal_changed
                .wait(signaled)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    /// `TimedWait(timeout)`: returns true if the event is signaled before the
    /// timeout. A timeout that is not positive only checks the state.
    fn timed_wait(&self, timeout_micros: i64) -> bool {
        let signaled = self.state();
        if *signaled {
            return true;
        }
        let timeout = Duration::from_micros(u64::try_from(timeout_micros).unwrap_or(0));
        let (signaled, _) = self
            .signal_changed
            .wait_timeout_while(signaled, timeout, |signaled| !*signaled)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *signaled
    }

    /// `Signal()`.
    fn signal(&self) {
        *self.state() = true;
        self.signal_changed.notify_all();
    }
}

/// `nearby::chrome::CountDownLatch`.
#[derive(Debug)]
pub struct CountDownLatch {
    /// `count_`: the count that is left.
    count: AtomicI64,
    /// `count_waitable_event_`: signaled once the count reaches zero.
    count_waitable_event: WaitableEvent,
}

impl CountDownLatch {
    /// `CountDownLatch(count)`. `count` must not be negative.
    pub fn new(count: i32) -> Self {
        debug_assert!(count >= 0, "count must not be negative");
        let count = AtomicI64::new(i64::from(count));
        let signaled = count.load(Ordering::SeqCst) == 0;
        Self {
            count,
            count_waitable_event: WaitableEvent::new(signaled),
        }
    }

    /// `Await()`: blocks until the count reaches zero.
    pub fn r#await(&self) -> Exception {
        self.count_waitable_event.wait();
        Exception::Success
    }

    /// `Await(timeout)`: returns true if the count reaches zero before the
    /// timeout, and false if the timeout passes first. The timeout is in
    /// microseconds.
    pub fn await_with_timeout(&self, timeout_micros: i64) -> Result<bool, Exception> {
        Ok(self.count_waitable_event.timed_wait(timeout_micros))
    }

    /// `CountDown()`. Signals the event once, when the count reaches zero. Later
    /// calls do nothing.
    pub fn count_down(&self) {
        // Decrement() returns true unless the new value is zero, so the event is
        // signaled only at the one call that reaches zero.
        let new_value = self.count.fetch_sub(1, Ordering::SeqCst).wrapping_sub(1);
        if new_value == 0 {
            self.count_waitable_event.signal();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn initialize_count0_await_timed_does_not_block() {
        let latch = CountDownLatch::new(0);
        assert_eq!(latch.await_with_timeout(1_000_000), Ok(true));
    }

    #[test]
    fn initialize_count0_await_inf_does_not_block() {
        let latch = CountDownLatch::new(0);
        assert_eq!(latch.r#await(), Exception::Success);
    }

    #[test]
    fn initialize_count2_blocks_unless_count_is_zero() {
        let latch = CountDownLatch::new(2);
        let (tx, rx) = mpsc::channel();
        std::thread::scope(|s| {
            s.spawn(|| {
                tx.send(latch.r#await()).ok();
            });
            // The waiter is still blocked: no result yet.
            assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
            latch.count_down();
            assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
            latch.count_down();
            assert_eq!(rx.recv().ok(), Some(Exception::Success));
        });
        // Further count-downs are ignored.
        latch.count_down();
        assert_eq!(latch.await_with_timeout(0), Ok(true));
    }

    #[test]
    fn initialize_count2_unblocks_all_blocked_threads_when_count_is_zero() {
        let latch = CountDownLatch::new(2);
        let (tx, rx) = mpsc::channel();
        std::thread::scope(|s| {
            for _ in 0..3 {
                let tx = tx.clone();
                let latch = &latch;
                s.spawn(move || {
                    tx.send(latch.r#await()).ok();
                });
            }
            assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
            latch.count_down();
            assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
            latch.count_down();
            for _ in 0..3 {
                assert_eq!(rx.recv().ok(), Some(Exception::Success));
            }
        });
    }

    #[test]
    fn initialize_count2_timed_await_times_out() {
        let latch = CountDownLatch::new(2);
        assert_eq!(latch.await_with_timeout(1_000_000), Ok(false));
    }

    #[test]
    fn initialize_count2_longer_timed_await_does_not_time_out() {
        let latch = CountDownLatch::new(2);
        let long_finished = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            let short = s.spawn(|| latch.await_with_timeout(100_000));
            assert_eq!(short.join().ok(), Some(Ok(false)));
            let long = s.spawn(|| {
                let result = latch.await_with_timeout(1_000_000);
                long_finished.store(true, std::sync::atomic::Ordering::SeqCst);
                result
            });
            // One CountDown leaves the count at 1, so the long waiter must
            // still be blocked, as the C++ `ASSERT_EQ(1u, MapSize())` checks.
            latch.count_down();
            assert!(!long_finished.load(std::sync::atomic::Ordering::SeqCst));
            latch.count_down();
            assert_eq!(long.join().ok(), Some(Ok(true)));
        });
        assert!(long_finished.load(std::sync::atomic::Ordering::SeqCst));
    }
}
