// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The delayed tasks and the clock that the timers of this crate use.
//!
//! `base::OneShotTimer` posts to a task runner and reads its clock. Here those
//! are the [`TaskRunner`] trait. [`TaskQueueRunner`] runs the tasks on a
//! [`TaskQueue`] of `chromium-base`. The tests use a fake that can move the
//! clock without running the tasks that became due, which a `TaskQueue` cannot
//! do.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// A task runner with delayed tasks and a clock: the calls that a
/// `base::OneShotTimer` or a `base::DelayTimer` makes.
pub trait TaskRunner {
    /// `base::TimeTicks::Now()` as seen by this runner.
    fn now_ticks(&self) -> TimeTicks;

    /// `PostDelayedTask(delay, task)`. Returns a handle that
    /// [`TaskRunner::cancel`] takes.
    fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) -> u64;

    /// Cancels a task that has not run yet. Returns false if it already ran or
    /// was cancelled.
    fn cancel(&self, handle: u64) -> bool;
}

/// A [`TaskRunner`] on a [`TaskQueue`].
pub struct TaskQueueRunner {
    queue: TaskQueue,
    /// The queue's ids of the tasks that have not run, by handle.
    ids: Rc<RefCell<HashMap<u64, TaskId>>>,
    next_handle: Cell<u64>,
}

impl TaskQueueRunner {
    /// Runs the tasks on `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            ids: Rc::new(RefCell::new(HashMap::new())),
            next_handle: Cell::new(1),
        }
    }
}

impl TaskRunner for TaskQueueRunner {
    fn now_ticks(&self) -> TimeTicks {
        Clock::now_ticks(&self.queue)
    }

    fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) -> u64 {
        let handle = self.next_handle.get();
        self.next_handle.set(handle + 1);
        let ids = self.ids.clone();
        let id = self.queue.post_delayed(delay, move || {
            // Forget the id before the task runs: it is no longer pending.
            ids.borrow_mut().remove(&handle);
            task();
        });
        self.ids.borrow_mut().insert(handle, id);
        handle
    }

    fn cancel(&self, handle: u64) -> bool {
        let id = self.ids.borrow_mut().remove(&handle);
        match id {
            Some(id) => self.queue.cancel(id),
            None => false,
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    //! A runner whose clock moves only when a test says so.

    use super::*;

    /// Tasks run in the order of their due time, then of posting, as in a
    /// `TaskEnvironment` with mock time.
    pub(crate) struct FakeTaskRunner {
        now: Cell<TimeTicks>,
        next_handle: Cell<u64>,
        tasks: RefCell<Vec<PendingTask>>,
    }

    struct PendingTask {
        handle: u64,
        due: TimeTicks,
        task: Box<dyn FnOnce()>,
    }

    impl FakeTaskRunner {
        pub(crate) fn new() -> Self {
            Self {
                now: Cell::new(TimeTicks::default() + TimeDelta::from_days(1)),
                next_handle: Cell::new(1),
                tasks: RefCell::new(Vec::new()),
            }
        }

        /// `FastForwardBy(delta)`: runs the tasks that become due before the
        /// end, and then moves the clock to the end.
        pub(crate) fn fast_forward_by(&self, delta: TimeDelta) {
            let end = self.now.get() + delta;
            while let Some(task) = self.pop_due(end) {
                if task.due > self.now.get() {
                    self.now.set(task.due);
                }
                (task.task)();
            }
            if end > self.now.get() {
                self.now.set(end);
            }
        }

        /// `AdvanceClock(delta)`: moves the clock without running any task.
        pub(crate) fn advance_clock(&self, delta: TimeDelta) {
            self.now.set(self.now.get() + delta);
        }

        /// `RunUntilIdle()`: runs the tasks that are due now, and the ones they
        /// post with no delay.
        pub(crate) fn run_until_idle(&self) {
            self.fast_forward_by(TimeDelta::ZERO);
        }

        /// Removes the task that is due first, if one is due by `end`.
        fn pop_due(&self, end: TimeTicks) -> Option<PendingTask> {
            let mut tasks = self.tasks.borrow_mut();
            // The first task in posting order among those due first.
            let mut best: Option<usize> = None;
            for (index, task) in tasks.iter().enumerate() {
                if task.due > end {
                    continue;
                }
                match best {
                    Some(b) if tasks[b].due <= task.due => {}
                    _ => best = Some(index),
                }
            }
            best.map(|index| tasks.remove(index))
        }
    }

    impl TaskRunner for FakeTaskRunner {
        fn now_ticks(&self) -> TimeTicks {
            self.now.get()
        }

        fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) -> u64 {
            let handle = self.next_handle.get();
            self.next_handle.set(handle + 1);
            let due = self.now.get() + delay.max(TimeDelta::ZERO);
            self.tasks
                .borrow_mut()
                .push(PendingTask { handle, due, task });
            handle
        }

        fn cancel(&self, handle: u64) -> bool {
            // Dropped after the borrow ends, as the task may own the last reference.
            let removed = {
                let mut tasks = self.tasks.borrow_mut();
                tasks
                    .iter()
                    .position(|task| task.handle == handle)
                    .map(|index| tasks.remove(index))
            };
            removed.is_some()
        }
    }
}
