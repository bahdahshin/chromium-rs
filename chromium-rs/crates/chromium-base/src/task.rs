// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A single-threaded task queue with its own time.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::time::{Clock, TestClock, Time, TimeDelta, TimeTicks};

type Task = Box<dyn FnOnce()>;

/// Identifies a posted task, so that it can be cancelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TaskId(TimeTicks, u64);

#[derive(Default)]
struct Inner {
    tasks: BTreeMap<TaskId, Task>,
    next: u64,
}

/// Runs posted closures in order of time, then of posting. Time only moves in
/// [`TaskQueue::fast_forward_by`]. Clones share the same queue.
///
/// Use this in place of `SequencedTaskRunner` and of timers: a timer is a posted
/// task whose [`TaskId`] is kept, and cancelled to stop it.
#[derive(Clone, Default)]
pub struct TaskQueue {
    clock: TestClock,
    inner: Rc<RefCell<Inner>>,
}

impl TaskQueue {
    pub fn post(&self, task: impl FnOnce() + 'static) -> TaskId {
        self.post_delayed(TimeDelta::ZERO, task)
    }

    pub fn post_delayed(&self, delay: TimeDelta, task: impl FnOnce() + 'static) -> TaskId {
        let due = self.now_ticks() + delay.max(TimeDelta::ZERO);
        let mut inner = self.inner.borrow_mut();
        let id = TaskId(due, inner.next);
        inner.next += 1;
        inner.tasks.insert(id, Box::new(task));
        id
    }

    /// Returns false if the task has already run or been cancelled.
    pub fn cancel(&self, id: TaskId) -> bool {
        // Dropped after the borrow ends, since dropping can use the queue.
        let task = self.inner.borrow_mut().tasks.remove(&id);
        task.is_some()
    }

    pub fn is_pending(&self, id: TaskId) -> bool {
        self.inner.borrow().tasks.contains_key(&id)
    }

    pub fn pending_count(&self) -> usize {
        self.inner.borrow().tasks.len()
    }

    /// Runs every task that is due now, including ones they post.
    pub fn run_until_idle(&self) {
        self.fast_forward_by(TimeDelta::ZERO);
    }

    /// Moves time forward, running tasks as they become due.
    pub fn fast_forward_by(&self, delta: TimeDelta) {
        let end = self.now_ticks() + delta;
        while let Some((id, task)) = self.pop_due(end) {
            if id.0 > self.now_ticks() {
                self.clock.advance(id.0 - self.now_ticks());
            }
            task();
        }
        if end > self.now_ticks() {
            self.clock.advance(end - self.now_ticks());
        }
    }

    fn pop_due(&self, end: TimeTicks) -> Option<(TaskId, Task)> {
        let mut inner = self.inner.borrow_mut();
        let first = inner.tasks.first_entry()?;
        (first.key().0 <= end).then(|| first.remove_entry())
    }
}

/// `base::RunLoop`: runs tasks until it is told to quit. Moves time forward when
/// only delayed tasks are left, like `TaskEnvironment` with `MOCK_TIME`.
#[derive(Clone, Default)]
pub struct RunLoop(Rc<Cell<bool>>);

impl RunLoop {
    /// `QuitClosure()`. May also be called before [`RunLoop::run`].
    pub fn quit_closure(&self) -> impl Fn() + 'static {
        let quit = self.0.clone();
        move || quit.set(true)
    }

    /// Returns false if no tasks are left and nothing asked to quit. In C++ this
    /// would wait forever.
    pub fn run(&self, queue: &TaskQueue) -> bool {
        while !self.0.get() {
            let Some((id, task)) = queue.pop_due(TimeTicks::MAX) else {
                return false;
            };
            if id.0 > queue.now_ticks() {
                queue.clock.advance(id.0 - queue.now_ticks());
            }
            task();
        }
        true
    }
}

impl Clock for TaskQueue {
    fn now(&self) -> Time {
        self.clock.now()
    }
    fn now_ticks(&self) -> TimeTicks {
        self.clock.now_ticks()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_in_time_order_and_cancels() {
        let queue = TaskQueue::default();
        let log = Rc::new(RefCell::new(Vec::new()));
        let add = |n: i32| {
            let log = log.clone();
            move || log.borrow_mut().push(n)
        };
        queue.post_delayed(TimeDelta::from_secs(2), add(3));
        queue.post(add(1));
        queue.post(add(2));
        let cancelled = queue.post_delayed(TimeDelta::from_secs(1), add(9));
        assert!(queue.cancel(cancelled));
        assert!(!queue.cancel(cancelled));
        queue.run_until_idle();
        assert_eq!(vec![1, 2], *log.borrow());
        queue.fast_forward_by(TimeDelta::from_secs(2));
        assert_eq!(vec![1, 2, 3], *log.borrow());
        assert_eq!(0, queue.pending_count());
    }

    #[test]
    fn tasks_can_post_tasks() {
        let queue = TaskQueue::default();
        let start = queue.now_ticks();
        let seen = Rc::new(RefCell::new(None));
        let (inner_queue, inner_seen) = (queue.clone(), seen.clone());
        queue.post_delayed(TimeDelta::from_secs(1), move || {
            let clock = inner_queue.clone();
            inner_queue.post_delayed(TimeDelta::from_secs(1), move || {
                *inner_seen.borrow_mut() = Some(clock.now_ticks());
            });
        });
        queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(Some(start + TimeDelta::from_secs(2)), *seen.borrow());
    }

    #[test]
    fn run_loop_stops_when_told() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        assert!(!run_loop.run(&queue));
        queue.post_delayed(TimeDelta::from_secs(9), run_loop.quit_closure());
        queue.post_delayed(TimeDelta::from_secs(10), || unreachable!());
        assert!(run_loop.run(&queue));
        assert_eq!(1, queue.pending_count());
    }
}
