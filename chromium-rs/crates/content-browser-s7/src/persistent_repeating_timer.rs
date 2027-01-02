// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/btm/persistent_repeating_timer.{h,cc}`.
//!
//! The C++ `PersistentRepeatingTimer::Storage` is a nested class. Here it is
//! [`PersistentRepeatingTimerStorage`]. The timer runs on the task queue that
//! is given to [`PersistentRepeatingTimer::new`], in place of the current
//! sequence of the C++ code, and `base::RetainingOneShotTimer` is a posted task
//! whose id is kept.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskId;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};

/// `PersistentRepeatingTimer::Storage::TimeCallback`.
pub type TimeCallback = Box<dyn FnOnce(Option<Time>)>;

/// `PersistentRepeatingTimer::Storage`: stores and retrieves the last time
/// that the timer fired. The client provides the implementation. Both methods
/// take `&self`, so that the timer never holds a borrow of the storage while
/// it calls it: an implementation that needs to change its state uses interior
/// mutability.
pub trait PersistentRepeatingTimerStorage {
    /// `GetLastFired`. The callback is called with the stored time, or `None`
    /// if there is none.
    fn get_last_fired(&self, callback: TimeCallback);

    /// `SetLastFired`.
    fn set_last_fired(&self, time: Time);
}

/// The state that the posted tasks reach through a weak reference, as the
/// `WeakPtr` of the C++ code does.
struct Shared {
    queue: TaskQueue,
    storage: Box<dyn PersistentRepeatingTimerStorage>,
    delay: TimeDelta,
    user_task: Box<dyn Fn()>,
    /// The posted task of the one-shot timer, while it is running.
    timer: Cell<Option<TaskId>>,
    /// Set when the owner is dropped, so that a running task does not restart
    /// the timer.
    destroyed: Cell<bool>,
}

impl Shared {
    /// `IsRunning` of `timer_`.
    fn is_timer_running(&self) -> bool {
        self.timer.get().is_some_and(|id| self.queue.is_pending(id))
    }

    /// `OnTimerFired`.
    fn on_timer_fired(self: &Rc<Self>) {
        assert!(!self.is_timer_running());
        let now = self.queue.now();
        self.storage.set_last_fired(now);
        // The user task may drop the owner. Nothing is scheduled in that case.
        (self.user_task)();
        if self.destroyed.get() {
            return;
        }
        self.start_with_last_fired(Some(now));
    }

    /// `StartWithLastFired`.
    fn start_with_last_fired(self: &Rc<Self>, last_fired: Option<Time>) {
        if self.is_timer_running() {
            return; // Already started.
        }

        let time_since_update = self.queue.now() - last_fired.unwrap_or_default();
        if time_since_update >= self.delay {
            self.on_timer_fired();
        } else {
            let weak: Weak<Shared> = Rc::downgrade(self);
            let id = self
                .queue
                .post_delayed(self.delay - time_since_update, move || {
                    let Some(shared) = weak.upgrade() else {
                        return;
                    };
                    shared.timer.set(None);
                    shared.on_timer_fired();
                });
            self.timer.set(Some(id));
        }
        assert!(self.is_timer_running());
    }
}

/// `content::PersistentRepeatingTimer`: a repeating timer whose last run is
/// stored, so that a run that was due while the browser was not running is
/// done at the next start.
pub struct PersistentRepeatingTimer {
    shared: Rc<Shared>,
}

impl PersistentRepeatingTimer {
    /// `PersistentRepeatingTimer(storage, delay, task)`. The timer is not
    /// started at creation.
    pub fn new(
        timer_storage: Box<dyn PersistentRepeatingTimerStorage>,
        delay: TimeDelta,
        task: Box<dyn Fn()>,
        queue: TaskQueue,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                queue,
                storage: timer_storage,
                delay,
                user_task: task,
                timer: Cell::new(None),
                destroyed: Cell::new(false),
            }),
        }
    }

    /// `Start`. Calling it while the timer is running has no effect.
    pub fn start(&self) {
        if self.shared.is_timer_running() {
            return; // Already started.
        }

        let weak = Rc::downgrade(&self.shared);
        self.shared
            .storage
            .get_last_fired(Box::new(move |last_fired| {
                if let Some(shared) = weak.upgrade() {
                    shared.start_with_last_fired(last_fired);
                }
            }));
    }

    /// Whether the one-shot timer is running. Used by the tests.
    pub fn is_running_for_testing(&self) -> bool {
        self.shared.is_timer_running()
    }
}

impl Drop for PersistentRepeatingTimer {
    fn drop(&mut self) {
        self.shared.destroyed.set(true);
        if let Some(id) = self.shared.timer.take() {
            self.shared.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// How long the storage calls take.
    const STORAGE_DELAY_SECS: i64 = 60;
    /// The delay between executions of the timer: 2 hours.
    const TIMER_DELAY_SECS: i64 = 2 * 60 * 60;

    fn storage_delay() -> TimeDelta {
        TimeDelta::from_secs(STORAGE_DELAY_SECS)
    }

    fn timer_delay() -> TimeDelta {
        TimeDelta::from_secs(TIMER_DELAY_SECS)
    }

    /// Storage that takes `storage_delay()` for reads and writes to happen.
    struct SlowStorage {
        queue: TaskQueue,
        time: Rc<Cell<Option<Time>>>,
    }

    impl PersistentRepeatingTimerStorage for SlowStorage {
        fn get_last_fired(&self, callback: TimeCallback) {
            let time = Rc::clone(&self.time);
            self.queue.post_delayed(storage_delay(), move || {
                callback(time.get());
            });
        }

        fn set_last_fired(&self, time: Time) {
            let shared = Rc::clone(&self.time);
            self.queue.post_delayed(storage_delay(), move || {
                shared.set(Some(time));
            });
        }
    }

    struct Fixture {
        queue: TaskQueue,
        call_count: Rc<Cell<i32>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                call_count: Rc::new(Cell::new(0)),
            }
        }

        fn timer(&self, last_fired: Option<Time>) -> PersistentRepeatingTimer {
            let count = Rc::clone(&self.call_count);
            PersistentRepeatingTimer::new(
                Box::new(SlowStorage {
                    queue: self.queue.clone(),
                    time: Rc::new(Cell::new(last_fired)),
                }),
                timer_delay(),
                Box::new(move || count.set(count.get() + 1)),
                self.queue.clone(),
            )
        }

        fn forward(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        fn check_call_count(&self, call_count: i32) {
            self.queue.run_until_idle();
            assert_eq!(call_count, self.call_count.get());
        }
    }

    fn minutes(n: i64) -> TimeDelta {
        TimeDelta::from_secs(60 * n)
    }

    fn hours(n: i64) -> TimeDelta {
        TimeDelta::from_secs(3600 * n)
    }

    #[test]
    fn missing_pref() {
        // The missing pref is treated like an old one.
        let f = Fixture::new();
        let timer = f.timer(None);
        f.check_call_count(0);
        // The task is run immediately on start, after the storage read.
        timer.start();
        f.check_call_count(0);
        f.forward(storage_delay());
        f.check_call_count(1);
        f.forward(minutes(1));
        f.check_call_count(1);
        // And after the delay.
        f.forward(timer_delay());
        f.check_call_count(2);
    }

    #[test]
    fn multiple_starts() {
        // Spurious calls to Start() have no effect.
        let f = Fixture::new();
        let timer = f.timer(None);
        f.check_call_count(0);
        timer.start();
        f.check_call_count(0);
        timer.start();
        f.check_call_count(0);
        f.forward(storage_delay());
        f.check_call_count(1);
        f.forward(minutes(1));
        f.check_call_count(1);
        f.forward(minutes(1));
        timer.start();
        f.check_call_count(1);
        // And after the delay.
        f.forward(timer_delay());
        f.check_call_count(2);
        timer.start();
        f.check_call_count(2);
    }

    #[test]
    fn recent_pref() {
        // A last run one hour ago: the task is not run immediately on start.
        let f = Fixture::new();
        let timer = f.timer(Some(f.queue.now() - hours(1)));
        f.check_call_count(0);
        timer.start();
        f.check_call_count(0);
        f.forward(storage_delay());
        f.check_call_count(0);
        f.forward(minutes(1));
        f.check_call_count(0);
        // It is run after the delay.
        f.forward(hours(1));
        f.check_call_count(1);
        f.forward(hours(1));
        f.check_call_count(1);
        f.forward(hours(1));
        f.check_call_count(2);
    }

    #[test]
    fn old_pref() {
        // A last run ten hours ago: the task is run on start.
        let f = Fixture::new();
        let timer = f.timer(Some(f.queue.now() - hours(10)));
        f.check_call_count(0);
        timer.start();
        f.check_call_count(0);
        f.forward(storage_delay());
        f.check_call_count(1);
        f.forward(minutes(1));
        f.check_call_count(1);
        // And after the delay.
        f.forward(timer_delay());
        f.check_call_count(2);
    }

    #[test]
    fn dropping_the_timer_cancels_the_pending_run() {
        let f = Fixture::new();
        let timer = f.timer(Some(f.queue.now() - hours(1)));
        timer.start();
        f.forward(storage_delay());
        assert!(timer.is_running_for_testing());
        drop(timer);
        f.forward(hours(5));
        f.check_call_count(0);
    }
}
