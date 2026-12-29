// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/policy_scheduler.{h,cc}`.
//!
//! The C++ class posts to the current sequence's task runner. Here the caller
//! passes the `TaskQueue` that it runs on. A `PolicyScheduler` is shared with
//! `Rc`, so the scheduled tasks hold a `Weak` back-reference, as the C++
//! `WeakPtr` does.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

/// `PolicyScheduler::TaskCallback`: the task reports success or failure.
pub type TaskCallback = Box<dyn FnOnce(bool)>;

/// `PolicyScheduler::Task`: the work that runs at each interval.
pub type Task = Rc<dyn Fn(TaskCallback)>;

/// `PolicyScheduler::SchedulerCallback`: receives the result of each task.
pub type SchedulerCallback = Rc<dyn Fn(bool)>;

#[derive(Default)]
struct State {
    /// Whether a task is in progress.
    task_in_progress: bool,
    /// Whether there had been an overlap of tasks, so the next task needs to
    /// be scheduled without delay.
    overlap: bool,
    /// End time of the previous task. Zero if no task has ended yet.
    last_task: TimeTicks,
    /// Last time refresh has been attempted.
    last_refresh_attempt: Time,
    /// The scheduled job, which is cancelled when a new one replaces it.
    job: Option<TaskId>,
}

/// `policy::PolicyScheduler`: runs a task at regular intervals.
pub struct PolicyScheduler {
    queue: TaskQueue,
    task: Task,
    callback: SchedulerCallback,
    /// Tasks run every `interval`. The interval is the time between the end of
    /// the previous task and the start of the next one.
    interval: TimeDelta,
    state: RefCell<State>,
    weak_self: Weak<PolicyScheduler>,
}

impl PolicyScheduler {
    /// Starts the loop: the first task is scheduled to run without delay.
    pub fn new(
        queue: TaskQueue,
        task: Task,
        callback: SchedulerCallback,
        interval: TimeDelta,
    ) -> Rc<Self> {
        let scheduler = Rc::new_cyclic(|weak| PolicyScheduler {
            queue,
            task,
            callback,
            interval,
            state: RefCell::new(State::default()),
            weak_self: weak.clone(),
        });
        scheduler.schedule_task_now();
        scheduler
    }

    /// Schedules a task to run immediately. Deletes any previously scheduled
    /// but not yet started task. If a task is running, the new task runs right
    /// after the end of the current one.
    pub fn schedule_task_now(&self) {
        self.schedule_delayed_task(TimeDelta::ZERO);
    }

    /// `PolicyScheduler::interval()`.
    pub fn interval(&self) -> TimeDelta {
        self.interval
    }

    /// `PolicyScheduler::last_refresh_attempt()`.
    pub fn last_refresh_attempt(&self) -> Time {
        self.state.borrow().last_refresh_attempt
    }

    /// Schedules the next task to run in `delay`. Deletes any previously
    /// scheduled task.
    fn schedule_delayed_task(&self, delay: TimeDelta) {
        // The previous job is taken out before it is cancelled, so no borrow of
        // the state is held while the queue is changed.
        let previous = self.state.borrow_mut().job.take();
        if let Some(id) = previous {
            self.queue.cancel(id);
        }
        let weak = self.weak_self.clone();
        let id = self.queue.post_delayed(delay, move || {
            if let Some(scheduler) = weak.upgrade() {
                scheduler.run_scheduled_task();
            }
        });
        self.state.borrow_mut().job = Some(id);
    }

    /// Schedules the next task to run in `interval`, or immediately if tasks
    /// overlapped. Deletes any previously scheduled task.
    fn schedule_next_task(&self) {
        let overlap = self.state.borrow().overlap;
        let interval = if overlap {
            TimeDelta::ZERO
        } else {
            self.interval
        };
        let now = self.queue.now_ticks();
        let last_task = self.state.borrow().last_task;
        // Time uses saturated arithmetic, so there is no overflow.
        let delay = last_task + interval - now;
        // Clamped to non-negative values, as in C++.
        self.schedule_delayed_task(delay.max(TimeDelta::ZERO));
    }

    /// Runs the scheduled task, or notes an overlap if one is in progress.
    fn run_scheduled_task(&self) {
        {
            let mut state = self.state.borrow_mut();
            if state.task_in_progress {
                state.overlap = true;
                return;
            }
            state.overlap = false;
            state.task_in_progress = true;
            state.last_refresh_attempt = self.queue.now();
        }
        let weak = self.weak_self.clone();
        // No borrow is held while the task runs, since it may call back in.
        (self.task)(Box::new(move |success| {
            if let Some(scheduler) = weak.upgrade() {
                scheduler.on_task_done(success);
            }
        }));
    }

    /// Reports back the result of the previous task and schedules the next one.
    fn on_task_done(&self, success: bool) {
        {
            let mut state = self.state.borrow_mut();
            state.task_in_progress = false;
            state.last_task = self.queue.now_ticks();
        }
        let callback = self.callback.clone();
        callback(success);
        self.schedule_next_task();
    }
}

impl Drop for PolicyScheduler {
    /// Cancels the scheduled job, as destroying the C++ cancelable closure does.
    fn drop(&mut self) {
        if let Some(id) = self.state.get_mut().job.take() {
            self.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Fixture {
        queue: TaskQueue,
        do_counter: Cell<i32>,
        done_counter: Cell<i32>,
        scheduler: RefCell<Option<Rc<PolicyScheduler>>>,
        slow_callback: RefCell<Option<TaskCallback>>,
    }

    impl Fixture {
        fn new() -> Rc<Self> {
            Rc::new(Fixture {
                queue: TaskQueue::default(),
                do_counter: Cell::new(0),
                done_counter: Cell::new(0),
                scheduler: RefCell::new(None),
                slow_callback: RefCell::new(None),
            })
        }

        /// `PolicySchedulerTest::Terminate`.
        fn terminate(&self) {
            *self.scheduler.borrow_mut() = None;
        }
    }

    /// `PolicySchedulerTest::DoTask`: reports success from a posted task.
    fn do_task(fixture: &Rc<Fixture>) -> Task {
        let fixture = fixture.clone();
        Rc::new(move |callback: TaskCallback| {
            fixture.do_counter.set(fixture.do_counter.get() + 1);
            fixture.queue.post(move || callback(true));
        })
    }

    /// `PolicySchedulerTest::OnTaskDone`: after five results, terminates the
    /// scheduler from a posted task.
    fn on_task_done(fixture: &Rc<Fixture>) -> SchedulerCallback {
        let fixture = fixture.clone();
        Rc::new(move |_success: bool| {
            fixture.done_counter.set(fixture.done_counter.get() + 1);
            if fixture.done_counter.get() >= 5 {
                let fixture = fixture.clone();
                fixture.queue.clone().post(move || fixture.terminate());
            }
        })
    }

    /// `PolicySchedulerTest::CaptureCallbackForSlowTask`: keeps the callback.
    fn capture_callback_for_slow_task(fixture: &Rc<Fixture>) -> Task {
        let fixture = fixture.clone();
        Rc::new(move |callback: TaskCallback| {
            fixture.do_counter.set(fixture.do_counter.get() + 1);
            *fixture.slow_callback.borrow_mut() = Some(callback);
        })
    }

    /// `PolicySchedulerTest::PostSlowTaskCallback`.
    fn post_slow_task_callback(fixture: &Rc<Fixture>) {
        if let Some(callback) = fixture.slow_callback.borrow_mut().take() {
            fixture.queue.post(move || callback(true));
        }
    }

    fn start(fixture: &Rc<Fixture>, task: Task, interval: TimeDelta) {
        let scheduler =
            PolicyScheduler::new(fixture.queue.clone(), task, on_task_done(fixture), interval);
        *fixture.scheduler.borrow_mut() = Some(scheduler);
    }

    #[test]
    fn run() {
        let fixture = Fixture::new();
        start(&fixture, do_task(&fixture), TimeDelta::MAX);
        fixture.queue.run_until_idle();
        assert_eq!(1, fixture.done_counter.get());
    }

    #[test]
    fn loop_runs_until_terminated() {
        let fixture = Fixture::new();
        start(&fixture, do_task(&fixture), TimeDelta::ZERO);
        fixture.queue.run_until_idle();
        assert_eq!(5, fixture.done_counter.get());
        assert!(fixture.scheduler.borrow().is_none());
    }

    #[test]
    fn reschedule() {
        let fixture = Fixture::new();
        start(&fixture, do_task(&fixture), TimeDelta::MAX);
        fixture.queue.run_until_idle();
        assert_eq!(1, fixture.done_counter.get());

        // Delayed action is not run.
        fixture.queue.run_until_idle();
        assert_eq!(1, fixture.done_counter.get());

        // Rescheduling with 0 delay causes it to run.
        if let Some(scheduler) = fixture.scheduler.borrow().clone() {
            scheduler.schedule_task_now();
        }
        fixture.queue.run_until_idle();
        assert_eq!(2, fixture.done_counter.get());
    }

    #[test]
    fn overlapping_tasks() {
        let fixture = Fixture::new();
        start(
            &fixture,
            capture_callback_for_slow_task(&fixture),
            TimeDelta::MAX,
        );
        fixture.queue.run_until_idle();
        assert_eq!(1, fixture.do_counter.get());
        assert_eq!(0, fixture.done_counter.get());

        // Second action doesn't start while first is still pending.
        if let Some(scheduler) = fixture.scheduler.borrow().clone() {
            scheduler.schedule_task_now();
        }
        fixture.queue.run_until_idle();
        assert_eq!(1, fixture.do_counter.get());
        assert_eq!(0, fixture.done_counter.get());

        // After first action has finished, the second is started.
        post_slow_task_callback(&fixture);
        fixture.queue.run_until_idle();
        assert_eq!(2, fixture.do_counter.get());
        assert_eq!(1, fixture.done_counter.get());

        // Let the second action finish.
        post_slow_task_callback(&fixture);
        fixture.queue.run_until_idle();
        assert_eq!(2, fixture.do_counter.get());
        assert_eq!(2, fixture.done_counter.get());
    }
}
