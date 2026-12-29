// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/persistent_repeating_timer.{h,cc}`.
//!
//! The timer stores the time of its last run in a pref, so that the schedule
//! survives a restart. The C++ `base::WallClockTimer` is a one-shot task posted
//! to the [`TaskQueue`] that the timer is given, kept as a [`TaskId`]. The
//! delay is the wall clock time left, read from `clock`. Without a clock, the
//! queue's own clock is used.
//!
//! The C++ `base::WallClockTimer` reschedules itself when the device resumes
//! from a suspend, by observing `base::PowerMonitor`. chromium-base has no power
//! monitor, so the owner of the timer calls [`PersistentRepeatingTimer::on_resume`]
//! at that point instead. The queue's clock and the wall clock can then differ,
//! as they do across a suspend.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};
use components_prefs_s2::pref_service::PrefService;

/// `signin::PersistentRepeatingTimer`: runs a task every `delay`, across
/// application restarts.
///
/// The task is due `delay` after the time at which it last actually ran. If
/// the pref was never set, it runs as soon as [`PersistentRepeatingTimer::start`]
/// is called. Missed runs are not caught up: the task runs once, however many
/// periods were missed.
pub struct PersistentRepeatingTimer {
    prefs: Rc<PrefService>,
    last_fired_pref_name: String,
    delay: TimeDelta,
    user_task: Rc<dyn Fn()>,
    /// Gives the wall clock time, which the C++ `clock_` gives.
    clock: Rc<dyn Clock>,
    queue: TaskQueue,
    /// The pending wall-clock job, if any.
    job: Cell<Option<TaskId>>,
    /// The wall clock time at which the pending job is due.
    desired_run_time: Cell<Option<Time>>,
    weak_self: RefCell<Weak<PersistentRepeatingTimer>>,
}

impl PersistentRepeatingTimer {
    /// Creates the timer. It is not started. `prefs` is shared with the caller,
    /// which must keep it alive while the timer runs. `clock` gives the wall
    /// clock time, or `None` to use the queue's clock.
    pub fn new(
        prefs: Rc<PrefService>,
        timer_last_update_pref_name: &str,
        delay: TimeDelta,
        task: Rc<dyn Fn()>,
        queue: TaskQueue,
        clock: Option<Rc<dyn Clock>>,
    ) -> Rc<Self> {
        let clock: Rc<dyn Clock> = match clock {
            Some(clock) => clock,
            None => Rc::new(queue.clone()),
        };
        let timer = Rc::new(Self {
            prefs,
            last_fired_pref_name: timer_last_update_pref_name.to_owned(),
            delay,
            user_task: task,
            clock,
            queue,
            job: Cell::new(None),
            desired_run_time: Cell::new(None),
            weak_self: RefCell::new(Weak::new()),
        });
        *timer.weak_self.borrow_mut() = Rc::downgrade(&timer);
        timer
    }

    /// Starts the timer. Has no effect if it is running. If the task is already
    /// due, it runs at once, before this returns.
    pub fn start(&self) {
        if self.is_running() {
            return; // Already started.
        }
        let desired_run_time = self.get_last_fired() + self.delay;
        if desired_run_time <= self.clock.now() {
            self.on_timer_fired();
        } else {
            self.schedule_wall_timer(desired_run_time);
        }
        debug_assert!(self.is_running());
    }

    fn is_running(&self) -> bool {
        self.job.get().is_some_and(|id| self.queue.is_pending(id))
    }

    /// Called when the device resumes from a suspend. This is the
    /// `base::PowerMonitor` observer of the C++ `WallClockTimer`. If the timer
    /// is running, its job is posted again for the same wall clock time. A time
    /// that has passed during the suspend gives a zero delay, so the task runs
    /// at once. Does nothing if the timer is not running.
    pub fn on_resume(&self) {
        let Some(id) = self.job.get() else {
            return;
        };
        if !self.queue.cancel(id) {
            return; // The job has already run, or was never started.
        }
        self.job.set(None);
        if let Some(desired_run_time) = self.desired_run_time.get() {
            self.schedule_wall_timer(desired_run_time);
        }
    }

    /// `WallClockTimer::Start`: runs `on_timer_fired` at `desired_run_time`.
    fn schedule_wall_timer(&self, desired_run_time: Time) {
        let delay = desired_run_time - self.clock.now();
        let timer = self.weak_self.borrow().clone();
        let id = self.queue.post_delayed(delay, move || {
            if let Some(timer) = timer.upgrade() {
                timer.on_timer_fired();
            }
        });
        self.job.set(Some(id));
        self.desired_run_time.set(Some(desired_run_time));
    }

    /// Reads the date of the last run from the pref.
    fn get_last_fired(&self) -> Time {
        self.prefs.get_time(&self.last_fired_pref_name)
    }

    /// Updates the pref with the current time.
    fn set_last_fired_now(&self) {
        self.prefs
            .set_time(&self.last_fired_pref_name, self.clock.now());
    }

    /// Called when the wall timer fires: runs the task, then schedules the next.
    fn on_timer_fired(&self) {
        debug_assert!(!self.is_running());
        self.set_last_fired_now();
        (self.user_task)();
        self.start();
    }
}

impl Drop for PersistentRepeatingTimer {
    fn drop(&mut self) {
        // The wall timer is destroyed with the timer, so it stops.
        if let Some(id) = self.job.take() {
            self.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::memory_pref_service;
    use chromium_base::time::{TestClock, TimeDelta};
    use components_prefs_s1::pref_registry::RegisteredPrefType;
    use components_prefs_s2::value_conv::time_to_value;
    use std::cell::Cell;

    const LAST_UPDATED_TIME_PREF: &str = "test.last_updated_time";
    const TEST_DELAY: TimeDelta = TimeDelta::from_hours(2);

    /// The fixture of the C++ tests: a mock-time queue, and a pref service with
    /// the time pref registered.
    struct Fixture {
        queue: TaskQueue,
        prefs: Rc<PrefService>,
        call_count: Rc<Cell<i32>>,
    }

    impl Fixture {
        fn new() -> Self {
            let (prefs, _store) = memory_pref_service(|registry| {
                registry.register_preference(
                    LAST_UPDATED_TIME_PREF,
                    time_to_value(Time::default()),
                    0,
                    RegisteredPrefType::Time,
                );
            });
            Self {
                queue: TaskQueue::default(),
                prefs,
                call_count: Rc::new(Cell::new(0)),
            }
        }

        fn timer(&self) -> Rc<PersistentRepeatingTimer> {
            let call_count = self.call_count.clone();
            PersistentRepeatingTimer::new(
                self.prefs.clone(),
                LAST_UPDATED_TIME_PREF,
                TEST_DELAY,
                Rc::new(move || call_count.set(call_count.get() + 1)),
                self.queue.clone(),
                None,
            )
        }

        fn calls(&self) -> i32 {
            self.call_count.get()
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }
    }

    #[test]
    fn missing_pref() {
        let fixture = Fixture::new();
        let timer = fixture.timer();
        assert_eq!(0, fixture.calls());

        // The task is run immediately on start.
        timer.start();
        assert_eq!(1, fixture.calls());

        fixture.fast_forward_by(TimeDelta::from_minutes(1));
        assert_eq!(1, fixture.calls());

        // And after the delay.
        fixture.fast_forward_by(TEST_DELAY);
        assert_eq!(2, fixture.calls());
    }

    #[test]
    fn multiple_starts() {
        let fixture = Fixture::new();
        let timer = fixture.timer();
        assert_eq!(0, fixture.calls());

        // The task is run immediately on start.
        timer.start();
        assert_eq!(1, fixture.calls());

        timer.start();
        assert_eq!(1, fixture.calls());

        fixture.fast_forward_by(TimeDelta::from_minutes(1));
        assert_eq!(1, fixture.calls());

        fixture.fast_forward_by(TimeDelta::from_minutes(1));
        timer.start();
        assert_eq!(1, fixture.calls());

        // And after the delay.
        fixture.fast_forward_by(TEST_DELAY);
        assert_eq!(2, fixture.calls());

        timer.start();
        assert_eq!(2, fixture.calls());
    }

    #[test]
    fn recent_pref() {
        let fixture = Fixture::new();
        let last_run = fixture.queue.now() - TimeDelta::from_hours(1);
        fixture.prefs.set_time(LAST_UPDATED_TIME_PREF, last_run);
        let timer = fixture.timer();
        assert_eq!(0, fixture.calls());

        // The task is NOT run immediately on start.
        timer.start();
        assert_eq!(0, fixture.calls());

        fixture.fast_forward_by(TimeDelta::from_minutes(1));
        assert_eq!(0, fixture.calls());

        // It is run after the delay.
        fixture.fast_forward_by(TimeDelta::from_hours(1));
        assert_eq!(1, fixture.calls());

        fixture.fast_forward_by(TimeDelta::from_hours(1));
        assert_eq!(1, fixture.calls());

        fixture.fast_forward_by(TimeDelta::from_hours(1));
        assert_eq!(2, fixture.calls());
    }

    #[test]
    fn old_pref() {
        let fixture = Fixture::new();
        let last_run = fixture.queue.now() - TimeDelta::from_hours(10);
        fixture.prefs.set_time(LAST_UPDATED_TIME_PREF, last_run);
        let timer = fixture.timer();
        assert_eq!(0, fixture.calls());

        // The task is run immediately on start.
        timer.start();
        assert_eq!(1, fixture.calls());

        fixture.fast_forward_by(TimeDelta::from_minutes(1));
        assert_eq!(1, fixture.calls());

        // And after the delay.
        fixture.fast_forward_by(TEST_DELAY);
        assert_eq!(2, fixture.calls());
    }

    /// `PersistentRepeatingTimerStandaloneTest.SuspendAndResume`. The wall clock
    /// moves across the suspend, and the queue's clock does not, as the C++ test
    /// does with its mock clock and tick clock. The C++ test suspends through
    /// `base::PowerMonitor`; here the suspend is the wall clock moving alone, and
    /// the resume is the [`PersistentRepeatingTimer::on_resume`] call.
    #[test]
    fn suspend_and_resume() {
        let queue = TaskQueue::default();
        let wall = TestClock::default();
        let (prefs, _store) = memory_pref_service(|registry| {
            registry.register_preference(
                LAST_UPDATED_TIME_PREF,
                time_to_value(Time::default()),
                0,
                RegisteredPrefType::Time,
            );
        });
        prefs.set_time(
            LAST_UPDATED_TIME_PREF,
            wall.now() - TimeDelta::from_hours(1),
        );
        let call_count = Rc::new(Cell::new(0_i32));
        let counter = call_count.clone();
        let timer = PersistentRepeatingTimer::new(
            prefs.clone(),
            LAST_UPDATED_TIME_PREF,
            TEST_DELAY,
            Rc::new(move || counter.set(counter.get() + 1)),
            queue.clone(),
            Some(Rc::new(wall.clone())),
        );

        // The timer runs for a minute before the device is suspended.
        timer.start();
        queue.fast_forward_by(TimeDelta::from_minutes(1));
        wall.advance(TimeDelta::from_minutes(1));
        assert_eq!(0, call_count.get());

        // The device is suspended across the trigger time, so the wall clock
        // moves an hour and the queue's clock does not.
        wall.advance(TimeDelta::from_hours(1));
        queue.run_until_idle();
        assert_eq!(0, call_count.get());

        // On resume the task is due at once.
        timer.on_resume();
        queue.run_until_idle();
        assert_eq!(1, call_count.get());
    }

    #[test]
    fn last_run_time_is_saved_in_the_pref() {
        let fixture = Fixture::new();
        let timer = fixture.timer();
        let before = fixture.queue.now();
        timer.start();
        assert_eq!(1, fixture.calls());
        assert!(fixture.prefs.get_time(LAST_UPDATED_TIME_PREF) >= before);
    }
}
