// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/delayed_unique_notifier_unittest.cc`. The C++ tests take
//! the posted tasks from a `TestSimpleTaskRunner` and run them by hand. The
//! fake runner and the clock of the notifier do the same here.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

use super::DelayedUniqueNotifier;
use crate::task_runner::TaskRunner;

fn us(micros: i64) -> TimeDelta {
    TimeDelta::from_micros(micros)
}

/// A task that the runner has taken, with the time it was due.
struct TestPendingTask {
    handle: u64,
    time_to_run: TimeTicks,
    task: Box<dyn FnOnce()>,
}

/// `base::TestSimpleTaskRunner`: a posted task waits until the test takes it.
/// Its time to run is counted from the clock of the runner, which stays at
/// the start.
#[derive(Default)]
struct TestSimpleTaskRunner {
    pending: RefCell<Vec<TestPendingTask>>,
    next_handle: Cell<u64>,
}

impl TestSimpleTaskRunner {
    /// `TakePendingTasks()`: takes the tasks that were posted, in order.
    fn take_pending_tasks(&self) -> VecDeque<TestPendingTask> {
        std::mem::take(&mut *self.pending.borrow_mut()).into()
    }
}

impl TaskRunner for TestSimpleTaskRunner {
    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }

    fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) -> u64 {
        let handle = self.next_handle.get() + 1;
        self.next_handle.set(handle);
        self.pending.borrow_mut().push(TestPendingTask {
            handle,
            time_to_run: self.now_ticks() + delay,
            task,
        });
        handle
    }

    fn cancel(&self, handle: u64) -> bool {
        let mut pending = self.pending.borrow_mut();
        let index = pending.iter().position(|task| task.handle == handle);
        index.map(|index| pending.remove(index)).is_some()
    }
}

/// The clock of the notifier, which the test sets (`SetNow`).
#[derive(Default)]
struct TestNotifierClock {
    now: Cell<TimeTicks>,
}

impl TestNotifierClock {
    fn set_now(&self, now: TimeTicks) {
        self.now.set(now);
    }
}

impl Clock for TestNotifierClock {
    fn now(&self) -> Time {
        Time::default()
    }

    fn now_ticks(&self) -> TimeTicks {
        self.now.get()
    }
}

struct Fixture {
    runner: Rc<TestSimpleTaskRunner>,
    clock: Rc<TestNotifierClock>,
    notification_count: Rc<Cell<i32>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            runner: Rc::new(TestSimpleTaskRunner::default()),
            clock: Rc::new(TestNotifierClock::default()),
            notification_count: Rc::new(Cell::new(0)),
        }
    }

    fn notifier(&self, delay: TimeDelta) -> DelayedUniqueNotifier {
        let count = self.notification_count.clone();
        DelayedUniqueNotifier::new(
            self.runner.clone(),
            self.clock.clone(),
            move || count.set(count.get() + 1),
            delay,
        )
    }

    fn notification_count(&self) -> i32 {
        self.notification_count.get()
    }
}

/// Runs the first of `tasks`, as `std::move(tasks[0].task).Run()` does.
fn run_first(tasks: &mut VecDeque<TestPendingTask>) {
    let first = tasks.pop_front().expect("a pending task");
    (first.task)();
}

#[test]
fn small_delay() {
    let f = Fixture::new();
    let delay = us(20);
    let notifier = f.notifier(delay);
    assert_eq!(0, f.notification_count());

    // Basic schedule for |delay| from now (now: 30, run time: 50).
    let schedule_time = TimeTicks::default() + us(30);
    f.clock.set_now(schedule_time);
    notifier.schedule();
    let mut tasks = f.runner.take_pending_tasks();
    assert_eq!(1, tasks.len());
    assert_eq!(TimeTicks::default() + delay, tasks[0].time_to_run);

    // It's not yet time to run, so we expect no notifications.
    run_first(&mut tasks);
    assert_eq!(0, f.notification_count());
    tasks = f.runner.take_pending_tasks();
    assert_eq!(1, tasks.len());

    // Now the time should be delay minus whatever the value of now happens to be
    // (now: 30, run time: 50).
    let scheduled_run_time = f.clock.now_ticks() + delay;
    let scheduled_delay = TimeTicks::default() + (scheduled_run_time - f.clock.now_ticks());
    assert_eq!(scheduled_delay, tasks[0].time_to_run);

    // Move closer to the run time (time: 49, run time: 50).
    f.clock.set_now(f.clock.now_ticks() + us(19));

    // It's not yet time to run, so we expect no notifications.
    run_first(&mut tasks);
    assert_eq!(0, f.notification_count());
    tasks = f.runner.take_pending_tasks();
    assert_eq!(1, tasks.len());

    // Now the time should be delay minus whatever the value of now happens to be.
    let scheduled_delay = TimeTicks::default() + (scheduled_run_time - f.clock.now_ticks());
    assert_eq!(scheduled_delay, tasks[0].time_to_run);

    // Move to exactly the run time (time: 50, run time: 50).
    f.clock.set_now(f.clock.now_ticks() + us(1));

    // It's time to run!
    run_first(&mut tasks);
    assert_eq!(1, f.notification_count());
    tasks = f.runner.take_pending_tasks();
    assert_eq!(0, tasks.len());
}

#[test]
fn reschedule_delay() {
    let f = Fixture::new();
    let delay = us(20);
    let notifier = f.notifier(delay);

    // Move time 19 units forward and reschedule, expecting that we still need to
    // run in |delay| time and we don't get a notification.
    for _ in 0..10 {
        assert_eq!(0, f.notification_count());
        // Move time forward 19 units.
        let schedule_time = f.clock.now_ticks() + us(19);
        f.clock.set_now(schedule_time);
        notifier.schedule();
        let mut tasks = f.runner.take_pending_tasks();
        assert_eq!(1, tasks.len());
        assert_eq!(TimeTicks::default() + delay, tasks[0].time_to_run);

        // It's not yet time to run, so we expect no notifications.
        run_first(&mut tasks);
        assert_eq!(0, f.notification_count());
    }

    // Move time forward 20 units, expecting a notification.
    let schedule_time = f.clock.now_ticks() + us(20);
    f.clock.set_now(schedule_time);
    let mut tasks = f.runner.take_pending_tasks();
    assert_eq!(1, tasks.len());
    assert_eq!(TimeTicks::default() + delay, tasks[0].time_to_run);

    // Time to run!
    run_first(&mut tasks);
    assert_eq!(1, f.notification_count());
}

#[test]
fn cancel_and_has_pending_notification() {
    let f = Fixture::new();
    let delay = us(20);
    let notifier = f.notifier(delay);
    assert_eq!(0, f.notification_count());

    // Schedule for |delay| seconds from now.
    let schedule_time = f.clock.now_ticks() + us(10);
    f.clock.set_now(schedule_time);
    notifier.schedule();
    assert!(notifier.has_pending_notification());

    // Cancel the run.
    notifier.cancel();
    assert!(!notifier.has_pending_notification());
    let mut tasks = f.runner.take_pending_tasks();
    assert_eq!(1, tasks.len());
    assert_eq!(TimeTicks::default() + delay, tasks[0].time_to_run);

    // Time to run, but a canceled task!
    run_first(&mut tasks);
    assert_eq!(0, f.notification_count());
    assert!(!notifier.has_pending_notification());
    tasks = f.runner.take_pending_tasks();
    assert_eq!(0, tasks.len());

    notifier.schedule();
    assert!(notifier.has_pending_notification());
    tasks = f.runner.take_pending_tasks();
    assert_eq!(1, tasks.len());
    assert_eq!(TimeTicks::default() + delay, tasks[0].time_to_run);

    // Advance the time.
    f.clock.set_now(f.clock.now_ticks() + delay);

    // This should run since it wasn't canceled.
    run_first(&mut tasks);
    assert_eq!(1, f.notification_count());
    assert!(!notifier.has_pending_notification());

    for _ in 0..10 {
        notifier.schedule();
        assert!(notifier.has_pending_notification());
        notifier.cancel();
        assert!(!notifier.has_pending_notification());
    }
    tasks = f.runner.take_pending_tasks();
    assert_eq!(1, tasks.len());
    assert_eq!(TimeTicks::default() + delay, tasks[0].time_to_run);

    // Time to run, but a canceled task!
    f.clock.set_now(f.clock.now_ticks() + delay);
    run_first(&mut tasks);
    assert_eq!(1, f.notification_count());
    tasks = f.runner.take_pending_tasks();
    assert_eq!(0, tasks.len());
    assert!(!notifier.has_pending_notification());
}

#[test]
fn shutdown_with_scheduled_task() {
    let f = Fixture::new();
    let delay = us(20);
    let notifier = f.notifier(delay);
    assert_eq!(0, f.notification_count());

    // Schedule for |delay| seconds from now.
    let schedule_time = f.clock.now_ticks() + us(10);
    f.clock.set_now(schedule_time);
    notifier.schedule();
    assert!(notifier.has_pending_notification());

    // Shutdown the notifier.
    notifier.shutdown();

    // The task is still there, but...
    let mut tasks = f.runner.take_pending_tasks();
    assert_eq!(1, tasks.len());

    // Running the task after shutdown does nothing since it's cancelled.
    run_first(&mut tasks);
    assert_eq!(0, f.notification_count());
    tasks = f.runner.take_pending_tasks();
    assert_eq!(0, tasks.len());

    // We are no longer able to schedule tasks.
    notifier.schedule();
    tasks = f.runner.take_pending_tasks();
    assert_eq!(0, tasks.len());

    // Verify after the scheduled time happens there is still no task.
    f.clock.set_now(f.clock.now_ticks() + delay);
    tasks = f.runner.take_pending_tasks();
    assert_eq!(0, tasks.len());
}

#[test]
fn shutdown_prevents_schedule() {
    let f = Fixture::new();
    let delay = us(20);
    let notifier = f.notifier(delay);
    assert_eq!(0, f.notification_count());

    // Schedule for |delay| seconds from now.
    let schedule_time = f.clock.now_ticks() + us(10);
    f.clock.set_now(schedule_time);

    // Shutdown the notifier.
    notifier.shutdown();

    // Scheduling a task no longer does anything.
    notifier.schedule();
    let mut tasks = f.runner.take_pending_tasks();
    assert_eq!(0, tasks.len());

    // Verify after the scheduled time happens there is still no task.
    f.clock.set_now(f.clock.now_ticks() + delay);
    tasks = f.runner.take_pending_tasks();
    assert_eq!(0, tasks.len());
}
