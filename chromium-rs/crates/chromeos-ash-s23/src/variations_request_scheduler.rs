// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_request_scheduler.{h,cc}`, for
//! Linux and ChromeOS. The mobile subclass and `Create` on Android and iOS are
//! not ported; `Create` here is the desktop factory.
//!
//! The C++ timers are `base::RepeatingTimer` and `base::OneShotTimer`. They run
//! their task on the sequence of the scheduler, so here they are posted to a
//! [`TaskQueue`] that the caller gives.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

use crate::field_trial::get_field_trial_param_value;
use crate::process::command_line_for_current_process;
use components_variations_s1::variations_switches::VARIATIONS_SEED_FETCH_INTERVAL;

/// The shortest fetch period that the command line can give.
const VARIATIONS_SEED_FETCH_INTERVAL_MINIMUM: TimeDelta = TimeDelta::from_minutes(1);

/// The delay of a fetch that is made shortly after a failed one.
const FETCH_SHORTLY_DELAY: TimeDelta = TimeDelta::from_minutes(5);

/// The fetch period when neither the command line nor the field trial gives one.
const DEFAULT_FETCH_PERIOD: TimeDelta = TimeDelta::from_minutes(30);

/// The fetch period that the command line gives, at least one minute. `None`
/// when the switch is empty or is not an integer.
fn get_overridden_fetch_period() -> Option<TimeDelta> {
    let command_line = command_line_for_current_process();
    let switch_value = command_line.switch_value(VARIATIONS_SEED_FETCH_INTERVAL);
    if switch_value.is_empty() {
        return None;
    }
    // C++ logs a DFATAL for a malformed value; the log is left out.
    let overridden_period: i32 = chromium_base::strings::string_to_int(switch_value)?;
    Some(
        TimeDelta::from_minutes(i64::from(overridden_period))
            .max(VARIATIONS_SEED_FETCH_INTERVAL_MINIMUM),
    )
}

/// A timer that runs a task on a task queue. It is repeating, or one-shot.
struct Timer {
    queue: TaskQueue,
    task: Rc<dyn Fn()>,
    repeating: bool,
    delay: Cell<TimeDelta>,
    running: Cell<bool>,
    pending: Cell<Option<TaskId>>,
}

impl Timer {
    fn new(queue: TaskQueue, task: Rc<dyn Fn()>, repeating: bool) -> Rc<Self> {
        Rc::new(Self {
            queue,
            task,
            repeating,
            delay: Cell::new(TimeDelta::ZERO),
            running: Cell::new(false),
            pending: Cell::new(None),
        })
    }

    fn is_running(&self) -> bool {
        self.running.get()
    }

    /// Starts the timer. The task runs after `delay`.
    fn start(self: &Rc<Self>, delay: TimeDelta) {
        self.running.set(true);
        self.delay.set(delay);
        self.arm(delay);
    }

    /// Restarts a running repeating timer with its delay from now.
    fn reset(self: &Rc<Self>) {
        if self.is_running() {
            self.arm(self.delay.get());
        }
    }

    /// Stops the timer. The pending task is dropped without running.
    fn stop(&self) {
        self.running.set(false);
        self.cancel_pending();
    }

    fn cancel_pending(&self) {
        if let Some(id) = self.pending.take() {
            // The task is dropped by the queue after the cell is updated.
            self.queue.cancel(id);
        }
    }

    fn arm(self: &Rc<Self>, delay: TimeDelta) {
        self.cancel_pending();
        let weak: Weak<Timer> = Rc::downgrade(self);
        let id = self.queue.post_delayed(delay, move || {
            if let Some(timer) = weak.upgrade() {
                timer.fire();
            }
        });
        self.pending.set(Some(id));
    }

    fn fire(self: &Rc<Self>) {
        self.pending.set(None);
        if !self.repeating {
            self.running.set(false);
        }
        let task = Rc::clone(&self.task);
        // The task may stop or reset the timer, so no borrow is held here.
        task();
        // A repeating timer that is still running and was not restarted by the
        // task runs again after the same delay.
        if self.repeating && self.running.get() && self.pending.get().is_none() {
            self.arm(self.delay.get());
        }
    }
}

/// Schedules the fetches of the variations seed. The task runs at the start,
/// then every fetch period, and once more shortly after a failure.
pub struct VariationsRequestScheduler {
    task: Rc<dyn Fn()>,
    timer: Rc<Timer>,
    one_shot_timer: Rc<Timer>,
}

impl VariationsRequestScheduler {
    /// `task` is the closure to call when the scheduler deems it ready. The
    /// timers post to `queue`.
    pub fn new(task: Rc<dyn Fn()>, queue: TaskQueue) -> Self {
        let timer = Timer::new(queue.clone(), Rc::clone(&task), true);
        let one_shot_timer = Timer::new(queue, Rc::clone(&task), false);
        Self {
            task,
            timer,
            one_shot_timer,
        }
    }

    /// The factory of the desktop platforms: `Create` in the C++, without the
    /// `PrefService` that the desktop code does not use.
    pub fn create(task: Rc<dyn Fn()>, queue: TaskQueue) -> Self {
        Self::new(task, queue)
    }

    /// Runs the task now, and then every fetch period.
    pub fn start(&mut self) {
        (self.task)();
        self.timer.start(self.get_fetch_period());
    }

    /// Resets the scheduler if it is currently on a timer.
    pub fn reset(&mut self) {
        if self.timer.is_running() {
            self.timer.reset();
        }
        self.one_shot_timer.stop();
    }

    /// Schedules a fetch shortly, for example to retry the initial request
    /// that may have failed.
    pub fn schedule_fetch_shortly(&mut self) {
        // Reset the regular timer to avoid it triggering soon after.
        self.reset();
        // If the command line gives a shorter fetch interval, use that.
        let mut fetch_shortly_delay = FETCH_SHORTLY_DELAY;
        if let Some(overridden_period) = get_overridden_fetch_period() {
            fetch_shortly_delay = fetch_shortly_delay.min(overridden_period);
        }
        self.one_shot_timer.start(fetch_shortly_delay);
    }

    /// The C++ mobile subclass overrides this. The desktop scheduler must
    /// never get it; the C++ `NOTREACHED` ends the process, and so does a panic.
    pub fn on_app_enter_foreground(&self) {
        panic!("Attempted to OnAppEnterForeground on non-mobile device");
    }

    /// The time between variations seed fetches.
    pub fn get_fetch_period(&self) -> TimeDelta {
        // The command line overrides the period first.
        if let Some(overridden_period) = get_overridden_fetch_period() {
            return overridden_period;
        }
        // Then a variation parameter.
        let period_min_str =
            get_field_trial_param_value("VariationsServiceControl", "fetch_period_min");
        if let Ok(period_min) = period_min_str.parse::<usize>() {
            // The C++ converts the size_t to int64 without a check.
            return TimeDelta::from_minutes(period_min as i64);
        }
        DEFAULT_FETCH_PERIOD
    }

    /// The task that the scheduler runs.
    pub fn task(&self) -> Rc<dyn Fn()> {
        Rc::clone(&self.task)
    }

    /// Whether the one-shot timer is running. For tests.
    #[cfg(test)]
    pub(crate) fn one_shot_timer_is_running(&self) -> bool {
        self.one_shot_timer.is_running()
    }
}

impl Drop for VariationsRequestScheduler {
    /// The timers are cancelled with the scheduler, as the C++ members are.
    fn drop(&mut self) {
        self.timer.stop();
        self.one_shot_timer.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_fetch_shortly() {
        let queue = TaskQueue::default();
        let task: Rc<dyn Fn()> = Rc::new(|| {});
        let mut scheduler = VariationsRequestScheduler::new(task, queue.clone());
        assert!(!scheduler.one_shot_timer_is_running());

        scheduler.schedule_fetch_shortly();
        assert!(scheduler.one_shot_timer_is_running());
    }
}
