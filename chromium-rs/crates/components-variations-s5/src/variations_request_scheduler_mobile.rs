// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_request_scheduler_mobile.{h,cc}`.
//!
//! The C++ class derives from `VariationsRequestScheduler` and uses the
//! current time from `base::Time::Now()`. Here the base is the
//! [`VariationsRequestScheduler`] of `chromeos-ash-s23`, which gives the fetch
//! period, and the time comes from a [`Clock`] that the caller supplies. The
//! one-shot timer is a task posted to the [`TaskQueue`] that the caller
//! supplies, as the C++ timer runs on the scheduler's sequence.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromeos_ash_s23::process::command_line_for_current_process;
use chromeos_ash_s23::variations_request_scheduler::VariationsRequestScheduler;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};
use components_prefs_s2::pref_service::PrefService;
use components_variations_s1::pref_names::VARIATIONS_LAST_FETCH_TIME;
use components_variations_s1::variations_switches::DISABLE_VARIATIONS_SEED_FETCH_THROTTLING;

/// Time before attempting a seed fetch after a `schedule_fetch`, in seconds.
const SCHEDULE_FETCH_DELAY_SECONDS: i64 = 5;

/// The state that the delayed timer task also uses.
struct Shared {
    /// Provides the task and the fetch period.
    base: VariationsRequestScheduler,
    /// The local state that provides the last fetch time.
    local_state: Rc<PrefService>,
    /// The time that the caller provides as "now".
    clock: Rc<dyn Clock>,
    /// The queue that the delayed fetch is posted to.
    queue: TaskQueue,
    /// The pending task of the one-shot timer, if it is running.
    schedule_fetch_pending: Cell<Option<TaskId>>,
    /// The wall-clock time the last seed request was initiated. It is a time
    /// and not a tick count, because ticks pause during suspend on Android.
    last_request_time: Cell<Time>,
}

impl Shared {
    /// `VariationsRequestSchedulerMobile::Start`: fetches the seed if the last
    /// fetch is old enough. No later fetch is scheduled.
    fn start(&self) {
        let last_fetch_time = self.local_state.get_time(VARIATIONS_LAST_FETCH_TIME);
        if self.should_fetch_seed(last_fetch_time) {
            self.last_request_time.set(self.clock.now());
            let task = self.base.task();
            task();
        }
    }

    /// `ShouldFetchSeed`: true if the fetch period has passed since
    /// `last_fetch_time`, or if the clock went backward. Always true with the
    /// command line switch that disables the throttling.
    fn should_fetch_seed(&self, last_fetch_time: Time) -> bool {
        if command_line_for_current_process().has_switch(DISABLE_VARIATIONS_SEED_FETCH_THROTTLING) {
            return true;
        }
        let now = self.clock.now();
        // Also fetch if the clock jumped backward, so that a future timestamp
        // cannot starve seed fetches.
        now < last_fetch_time || now > last_fetch_time + self.base.get_fetch_period()
    }

    /// Starts the one-shot timer. A running timer is restarted.
    fn start_schedule_fetch_timer(self: &Rc<Self>) {
        self.cancel_schedule_fetch_timer();
        let weak: Weak<Shared> = Rc::downgrade(self);
        let id = self.queue.post_delayed(
            TimeDelta::from_secs(SCHEDULE_FETCH_DELAY_SECONDS),
            move || {
                if let Some(shared) = weak.upgrade() {
                    // The one-shot timer has fired, so it is not running any more.
                    shared.schedule_fetch_pending.set(None);
                    shared.start();
                }
            },
        );
        self.schedule_fetch_pending.set(Some(id));
    }

    /// Stops the one-shot timer, if it is running.
    fn cancel_schedule_fetch_timer(&self) {
        if let Some(id) = self.schedule_fetch_pending.take() {
            self.queue.cancel(id);
        }
    }
}

/// A `VariationsRequestScheduler` that manages the request cycles of the
/// variations seed on mobile platforms. It fetches the seed when the app comes
/// to the foreground, if the last fetch is old enough.
pub struct VariationsRequestSchedulerMobile {
    shared: Rc<Shared>,
}

impl VariationsRequestSchedulerMobile {
    /// `task` is the closure to run when the scheduler deems that a fetch is
    /// needed. `local_state` holds the time of the last fetch.
    pub fn new(
        task: Rc<dyn Fn()>,
        local_state: Rc<PrefService>,
        queue: TaskQueue,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let base = VariationsRequestScheduler::new(task, queue.clone());
        Self {
            shared: Rc::new(Shared {
                base,
                local_state,
                clock,
                queue,
                schedule_fetch_pending: Cell::new(None),
                last_request_time: Cell::new(Time::default()),
            }),
        }
    }

    /// `VariationsRequestScheduler::Create` for mobile platforms.
    pub fn create(
        task: Rc<dyn Fn()>,
        local_state: Rc<PrefService>,
        queue: TaskQueue,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self::new(task, local_state, queue, clock)
    }

    /// Checks whether a fetch is due, and runs the task if it is.
    pub fn start(&self) {
        self.shared.start();
    }

    /// Does nothing on mobile: the scheduler has no timers of its own to reset.
    pub fn reset(&self) {}

    /// Schedules a fetch shortly after the app comes to the foreground, unless
    /// a request was made so recently that the seed should not be fetched.
    pub fn on_app_enter_foreground(&self) {
        // Verify that no fetch was just attempted (and not completed yet). This
        // keeps a second fetch from running right after startup.
        if !self
            .shared
            .should_fetch_seed(self.shared.last_request_time.get())
        {
            return;
        }
        // `start()` checks whether the seed needs a refresh, so this does not
        // check again.
        self.shared.start_schedule_fetch_timer();
    }

    /// Returns the fetch period of the base scheduler.
    pub fn get_fetch_period(&self) -> TimeDelta {
        self.shared.base.get_fetch_period()
    }

    /// Returns true if the one-shot fetch timer is running.
    pub fn schedule_fetch_timer_is_running(&self) -> bool {
        self.shared.schedule_fetch_pending.get().is_some()
    }

    /// Returns the wall-clock time of the last request that `start()` made.
    pub fn last_request_time(&self) -> Time {
        self.shared.last_request_time.get()
    }

    /// Sets the wall-clock time of the last request, for tests.
    pub fn set_last_request_time_for_testing(&self, time: Time) {
        self.shared.last_request_time.set(time);
    }

    /// Returns the queue of the one-shot timer, for tests.
    pub fn queue_for_testing(&self) -> &TaskQueue {
        &self.shared.queue
    }
}

impl Drop for VariationsRequestSchedulerMobile {
    fn drop(&mut self) {
        // Stopping the one-shot timer drops its task, as the C++ timer does.
        self.shared.cancel_schedule_fetch_timer();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::time::TestClock;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };

    use super::*;
    use crate::test_prefs::make_service;

    /// Registers the last fetch time with `last_fetch_time` as its default.
    fn make_prefs(last_fetch_time: Time) -> Rc<PrefService> {
        make_service(|registry: &PrefRegistry| {
            registry.register_preference(
                VARIATIONS_LAST_FETCH_TIME,
                Value::String(last_fetch_time.since_origin().in_micros().to_string()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Time,
            );
        })
    }

    /// A task that counts its runs.
    fn counting_task() -> (Rc<dyn Fn()>, Rc<Cell<i32>>) {
        let executed = Rc::new(Cell::new(0));
        let counter = Rc::clone(&executed);
        (Rc::new(move || counter.set(counter.get() + 1)), executed)
    }

    fn make_scheduler(
        task: Rc<dyn Fn()>,
        prefs: Rc<PrefService>,
        queue: &TaskQueue,
        clock: &TestClock,
    ) -> VariationsRequestSchedulerMobile {
        VariationsRequestSchedulerMobile::new(task, prefs, queue.clone(), Rc::new(clock.clone()))
    }

    fn hours(n: i64) -> TimeDelta {
        TimeDelta::from_hours(n)
    }

    #[test]
    fn start_no_run() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        // Initialized as if it was just fetched, so the task must not run.
        let prefs = make_prefs(clock.now());
        let (task, executed) = counting_task();
        let scheduler = make_scheduler(task, prefs, &queue, &clock);
        scheduler.start();
        assert_eq!(0, executed.get());
    }

    #[test]
    fn start_run() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        // The last fetch was more than a day ago.
        let prefs = make_prefs(clock.now() - hours(24));
        let (task, executed) = counting_task();
        let scheduler = make_scheduler(task, prefs, &queue, &clock);
        scheduler.start();
        assert_eq!(1, executed.get());
    }

    #[test]
    fn on_app_enter_foreground_no_run() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        let prefs = make_prefs(clock.now());
        let (task, executed) = counting_task();
        let scheduler = make_scheduler(task, prefs, &queue, &clock);
        assert!(!scheduler.schedule_fetch_timer_is_running());
        scheduler.on_app_enter_foreground();
        assert!(scheduler.schedule_fetch_timer_is_running());
        // Run the timer now. The seed was fetched too recently, so nothing runs.
        queue.fast_forward_by(TimeDelta::from_secs(SCHEDULE_FETCH_DELAY_SECONDS));
        assert_eq!(0, executed.get());
    }

    #[test]
    fn on_app_enter_foreground_run() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        let prefs = make_prefs(clock.now() - hours(24));
        let (task, executed) = counting_task();
        let scheduler = make_scheduler(task, prefs, &queue, &clock);
        assert!(!scheduler.schedule_fetch_timer_is_running());
        scheduler.on_app_enter_foreground();
        assert!(scheduler.schedule_fetch_timer_is_running());
        queue.fast_forward_by(TimeDelta::from_secs(SCHEDULE_FETCH_DELAY_SECONDS));
        assert_eq!(1, executed.get());
    }

    #[test]
    fn on_app_enter_foreground_on_startup() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        let prefs = make_prefs(clock.now() - hours(24));
        let (task, executed) = counting_task();
        let scheduler = make_scheduler(task, Rc::clone(&prefs), &queue, &clock);
        scheduler.start();
        assert_eq!(1, executed.get());
        scheduler.on_app_enter_foreground();
        assert!(!scheduler.schedule_fetch_timer_is_running());
        // The task does not run again after the start.
        assert_eq!(1, executed.get());

        // Time passes: the stored fetch time and the last request are a day older.
        let last_fetch_time = prefs.get_time(VARIATIONS_LAST_FETCH_TIME);
        prefs.set_time(VARIATIONS_LAST_FETCH_TIME, last_fetch_time - hours(24));
        scheduler.set_last_request_time_for_testing(scheduler.last_request_time() - hours(24));
        scheduler.on_app_enter_foreground();
        assert!(scheduler.schedule_fetch_timer_is_running());
        queue.fast_forward_by(TimeDelta::from_secs(SCHEDULE_FETCH_DELAY_SECONDS));
        assert_eq!(2, executed.get());
    }

    #[test]
    fn start_run_when_last_fetch_time_in_future() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        // A backward clock jump leaves the stored fetch time in the future.
        let prefs = make_prefs(clock.now() + TimeDelta::from_days(30));
        let (task, executed) = counting_task();
        let scheduler = make_scheduler(task, prefs, &queue, &clock);
        scheduler.start();
        assert_eq!(1, executed.get());
    }

    #[test]
    fn on_app_enter_foreground_after_backward_clock_jump() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        let mock_now = clock.now();
        let prefs = make_prefs(mock_now - hours(24));
        let (task, executed) = counting_task();
        let scheduler = make_scheduler(task, Rc::clone(&prefs), &queue, &clock);

        // The initial start runs, and records the last request time.
        scheduler.start();
        assert_eq!(1, executed.get());

        // The fetch completes and saves the time.
        prefs.set_time(VARIATIONS_LAST_FETCH_TIME, mock_now);

        // Foregrounding right away, with no clock jump, is throttled.
        scheduler.on_app_enter_foreground();
        assert!(!scheduler.schedule_fetch_timer_is_running());
        assert_eq!(1, executed.get());

        // The clock jumps backward by two hours. The last request and the last
        // fetch are now in the future, so a new fetch runs instead of starving.
        clock.set_now(mock_now - hours(2));
        scheduler.on_app_enter_foreground();
        assert!(scheduler.schedule_fetch_timer_is_running());
        queue.fast_forward_by(TimeDelta::from_secs(SCHEDULE_FETCH_DELAY_SECONDS));
        assert_eq!(2, executed.get());
    }
}
