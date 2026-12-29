// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/metrics_scheduler.{h,cc}`.
//!
//! The C++ class is a base class with a `TriggerTask()` that a subclass can
//! override. Here `MetricsScheduler` is shared with `Rc`, and a subclass
//! supplies a [`TriggerGate`] instead: the gate decides whether a trigger goes
//! through, and the base then does what the C++ `TriggerTask()` does.
//!
//! The one-shot `base::OneShotTimer` is a task posted to the [`TaskQueue`] that
//! the scheduler was given, and kept as a [`TaskId`]. The C++ `timer_` is
//! destroyed with the object, which cancels the task.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// The delay, in seconds, after startup before sending the first log message.
/// Android and iOS use 15 seconds, which is not ported.
const INITIAL_INTERVAL_SECONDS: i32 = 60;

/// Decides whether a trigger of the scheduler runs its task. It stands for the
/// override of the C++ virtual `MetricsScheduler::TriggerTask()`. When it
/// returns false, the trigger does nothing, as the C++ override returns early.
pub trait TriggerGate {
    fn should_trigger(&self) -> bool;
}

/// `metrics::MetricsScheduler`: runs a task at intervals, as a one-shot timer
/// that is started again after each task is done.
pub struct MetricsScheduler {
    queue: TaskQueue,
    /// The method to call when task should happen.
    task_callback: Rc<dyn Fn()>,
    /// The method to call when the task has finished running.
    done_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    /// The pending one-shot timer, if any.
    timer: Cell<Option<TaskId>>,
    /// The interval between being told a task is done and starting the next.
    interval: Cell<TimeDelta>,
    /// Whether Start has been called more recently than Stop.
    running: Cell<bool>,
    /// Whether the last triggered task has not resolved yet.
    callback_pending: Cell<bool>,
    gate: Option<Rc<dyn TriggerGate>>,
    weak_self: Weak<MetricsScheduler>,
}

impl MetricsScheduler {
    /// Creates a scheduler that calls `task_callback` when a task should
    /// happen. The first task runs after 60 seconds, or at once when
    /// `fast_startup` is true.
    pub fn new(queue: TaskQueue, task_callback: Rc<dyn Fn()>, fast_startup: bool) -> Rc<Self> {
        Self::build(queue, task_callback, fast_startup, None)
    }

    /// Creates a scheduler whose triggers first ask `gate`. See [`TriggerGate`].
    pub fn with_gate(
        queue: TaskQueue,
        task_callback: Rc<dyn Fn()>,
        fast_startup: bool,
        gate: Rc<dyn TriggerGate>,
    ) -> Rc<Self> {
        Self::build(queue, task_callback, fast_startup, Some(gate))
    }

    fn build(
        queue: TaskQueue,
        task_callback: Rc<dyn Fn()>,
        fast_startup: bool,
        gate: Option<Rc<dyn TriggerGate>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| MetricsScheduler {
            queue,
            task_callback,
            done_callback: RefCell::new(None),
            timer: Cell::new(None),
            interval: Cell::new(TimeDelta::from_secs(if fast_startup {
                0
            } else {
                i64::from(INITIAL_INTERVAL_SECONDS)
            })),
            running: Cell::new(false),
            callback_pending: Cell::new(false),
            gate,
            weak_self: weak.clone(),
        })
    }

    /// `MetricsScheduler::Start`: starts scheduling uploads. A no-op if the
    /// scheduler is already running, so it is safe to call more than once.
    pub fn start(&self) {
        self.running.set(true);
        self.schedule_next_task();
    }

    /// `MetricsScheduler::Stop`: stops scheduling uploads.
    pub fn stop(&self) {
        self.running.set(false);
        if let Some(id) = self.timer.take() {
            self.queue.cancel(id);
        }
    }

    /// `MetricsScheduler::SetDoneCallback`: sets the callback to run when the
    /// current task has finished running.
    ///
    /// # Panics
    ///
    /// Panics if a done callback is already set, or if no task is running, as
    /// the C++ `CHECK`s do.
    pub fn set_done_callback(&self, done_callback: Box<dyn FnOnce()>) {
        assert!(
            self.done_callback.borrow().is_none(),
            "SetDoneCallback called with a callback already set"
        );
        assert!(
            self.callback_pending.get(),
            "SetDoneCallback called when no task is running"
        );
        *self.done_callback.borrow_mut() = Some(done_callback);
    }

    /// Whether the scheduler is running.
    pub fn is_running(&self) -> bool {
        self.running.get()
    }

    /// Whether a callback is pending: the trigger ran, and its task is not done.
    pub fn is_callback_pending(&self) -> bool {
        self.callback_pending.get()
    }

    /// The interval for the currently scheduled task.
    pub fn get_interval_for_testing(&self) -> TimeDelta {
        self.interval.get()
    }

    /// The initial delay, in seconds, before the task first runs.
    pub fn get_initial_interval_seconds() -> i32 {
        INITIAL_INTERVAL_SECONDS
    }

    /// `MetricsScheduler::TaskDone`: called when the triggered task has been
    /// completed or cancelled, so that the next one can be scheduled.
    ///
    /// # Panics
    ///
    /// In debug builds only, panics if no callback is pending.
    pub fn task_done(&self, next_interval: TimeDelta) {
        debug_assert!(self.callback_pending.get());
        self.callback_pending.set(false);
        self.set_interval(next_interval);
        if self.running.get() {
            self.schedule_next_task();
        }
        // Taken out so that the callback runs with no borrow held.
        let done = self.done_callback.borrow_mut().take();
        if let Some(done) = done {
            done();
        }
    }

    /// `MetricsScheduler::TriggerTask`, called when the timer fires. It goes
    /// through the gate first, if there is one.
    pub fn trigger_task(&self) {
        if let Some(gate) = &self.gate {
            if !gate.should_trigger() {
                return;
            }
        }
        self.trigger_base_task();
    }

    /// The base `TriggerTask()`, without a gate.
    fn trigger_base_task(&self) {
        // This can happen in tests which set a very small timer interval.
        if self.callback_pending.get() {
            return;
        }
        self.callback_pending.set(true);
        (self.task_callback)();
    }

    /// `MetricsScheduler::SetInterval`: sets the interval for the next task.
    fn set_interval(&self, interval: TimeDelta) {
        self.interval.set(interval);
    }

    fn timer_is_running(&self) -> bool {
        self.timer.get().is_some_and(|id| self.queue.is_pending(id))
    }

    /// `MetricsScheduler::ScheduleNextTask`: schedules a call to `trigger_task`
    /// if one is not already pending.
    ///
    /// # Panics
    ///
    /// In debug builds only, panics if the scheduler is not running.
    fn schedule_next_task(&self) {
        debug_assert!(self.running.get());
        if self.timer_is_running() || self.callback_pending.get() {
            return;
        }
        let scheduler = self.weak_self.clone();
        let id = self.queue.post_delayed(self.interval.get(), move || {
            if let Some(scheduler) = scheduler.upgrade() {
                // The one-shot timer is no longer running when it fires.
                scheduler.timer.set(None);
                scheduler.trigger_task();
            }
        });
        self.timer.set(Some(id));
    }
}

impl Drop for MetricsScheduler {
    fn drop(&mut self) {
        // The timer is destroyed with the scheduler, so it stops.
        if let Some(id) = self.timer.take() {
            self.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn counting_task() -> (Rc<dyn Fn()>, Rc<Cell<i32>>) {
        let count = Rc::new(Cell::new(0));
        let task_count = count.clone();
        (Rc::new(move || task_count.set(task_count.get() + 1)), count)
    }

    #[test]
    fn first_task_runs_after_the_initial_interval() {
        let queue = TaskQueue::default();
        let (task, count) = counting_task();
        let scheduler = MetricsScheduler::new(queue.clone(), task, false);
        assert_eq!(60, MetricsScheduler::get_initial_interval_seconds());

        scheduler.start();
        assert!(scheduler.is_running());
        queue.fast_forward_by(TimeDelta::from_secs(59));
        assert_eq!(0, count.get());
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(1, count.get());
        assert!(scheduler.is_callback_pending());

        // The next task is scheduled once the first one is done.
        scheduler.task_done(TimeDelta::from_secs(10));
        assert!(!scheduler.is_callback_pending());
        assert_eq!(
            TimeDelta::from_secs(10),
            scheduler.get_interval_for_testing()
        );
        queue.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(2, count.get());
    }

    #[test]
    fn fast_startup_runs_the_first_task_at_once() {
        let queue = TaskQueue::default();
        let (task, count) = counting_task();
        let scheduler = MetricsScheduler::new(queue.clone(), task, true);
        scheduler.start();
        queue.run_until_idle();
        assert_eq!(1, count.get());
    }

    #[test]
    fn stop_cancels_the_pending_task() {
        let queue = TaskQueue::default();
        let (task, count) = counting_task();
        let scheduler = MetricsScheduler::new(queue.clone(), task, false);
        scheduler.start();
        scheduler.stop();
        assert!(!scheduler.is_running());
        queue.fast_forward_by(TimeDelta::from_minutes(2));
        assert_eq!(0, count.get());
    }

    #[test]
    fn done_callback_runs_after_the_task_is_done() {
        let queue = TaskQueue::default();
        let (task, _count) = counting_task();
        let scheduler = MetricsScheduler::new(queue.clone(), task, true);
        scheduler.start();
        queue.run_until_idle();
        let done = Rc::new(Cell::new(false));
        let done_flag = done.clone();
        scheduler.set_done_callback(Box::new(move || done_flag.set(true)));
        assert!(!done.get());
        scheduler.task_done(TimeDelta::from_secs(1));
        assert!(done.get());
    }
}
