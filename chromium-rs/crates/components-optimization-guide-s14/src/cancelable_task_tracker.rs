// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base::CancelableTaskTracker` that `ModelHandler` uses:
//! `PostTask`, `TryCancelAll` and `HasTrackedTasks`. No row of `INDEX.tsv` names
//! `base/task/cancelable_task_tracker.h`, so this crate has the part it needs.
//!
//! A posted task is wrapped with a flag. When the tracker cancels, the flag is
//! set, and the task does nothing when the queue runs it. A task that has run
//! is no longer tracked. As in C++, dropping the tracker cancels its tasks.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;

/// The state of one tracked task.
#[derive(Debug, Default)]
struct TaskFlags {
    /// Set by [`CancelableTaskTracker::try_cancel_all`]. The task then does not
    /// run.
    canceled: Cell<bool>,
    /// Set once the queue has run the task, whether or not it was canceled.
    ran: Cell<bool>,
}

/// `base::CancelableTaskTracker`.
#[derive(Debug, Default)]
pub struct CancelableTaskTracker {
    /// `task_flags_`: the tasks that are not canceled and have not run yet.
    tracked: RefCell<Vec<Rc<TaskFlags>>>,
}

impl CancelableTaskTracker {
    /// `PostTask(task_runner, from_here, task)`: posts `task` to `task_runner`.
    /// The task does not run if the tracker cancels it first.
    pub fn post_task(&self, task_runner: &TaskQueue, task: impl FnOnce() + 'static) {
        let flags = Rc::new(TaskFlags::default());
        // Forget the tasks that have run, so that a long-lived tracker does not
        // keep one entry for each task it has ever posted.
        let mut tracked = self.tracked.borrow_mut();
        tracked.retain(|flags| !flags.ran.get());
        tracked.push(Rc::clone(&flags));
        drop(tracked);
        task_runner.post(move || {
            if !flags.canceled.get() {
                task();
            }
            flags.ran.set(true);
        });
    }

    /// `TryCancelAll()`: the tasks that have not run do not run. Calling it again
    /// does nothing.
    pub fn try_cancel_all(&self) {
        for flags in self.tracked.borrow_mut().drain(..) {
            flags.canceled.set(true);
        }
    }

    /// `HasTrackedTasks()`: whether a task is posted and has not run yet.
    pub fn has_tracked_tasks(&self) -> bool {
        self.tracked.borrow().iter().any(|flags| !flags.ran.get())
    }
}

impl Drop for CancelableTaskTracker {
    /// `~CancelableTaskTracker()`: cancels the tasks that are still tracked.
    fn drop(&mut self) {
        self.try_cancel_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canceled_task_does_not_run() {
        let queue = TaskQueue::default();
        let tracker = CancelableTaskTracker::default();
        let ran = Rc::new(Cell::new(false));
        let flag = Rc::clone(&ran);
        tracker.post_task(&queue, move || flag.set(true));
        assert!(tracker.has_tracked_tasks());
        tracker.try_cancel_all();
        assert!(!tracker.has_tracked_tasks());
        queue.run_until_idle();
        assert!(!ran.get());
    }

    #[test]
    fn task_runs_and_is_untracked() {
        let queue = TaskQueue::default();
        let tracker = CancelableTaskTracker::default();
        let ran = Rc::new(Cell::new(false));
        let flag = Rc::clone(&ran);
        tracker.post_task(&queue, move || flag.set(true));
        queue.run_until_idle();
        assert!(ran.get());
        assert!(!tracker.has_tracked_tasks());
    }

    #[test]
    fn tasks_that_ran_are_not_kept() {
        let queue = TaskQueue::default();
        let tracker = CancelableTaskTracker::default();
        for _ in 0..3 {
            tracker.post_task(&queue, || {});
        }
        queue.run_until_idle();
        tracker.post_task(&queue, || {});
        assert_eq!(tracker.tracked.borrow().len(), 1);
        assert!(tracker.has_tracked_tasks());
    }

    #[test]
    fn dropping_the_tracker_cancels_its_tasks() {
        let queue = TaskQueue::default();
        let ran = Rc::new(Cell::new(false));
        {
            let tracker = CancelableTaskTracker::default();
            let flag = Rc::clone(&ran);
            tracker.post_task(&queue, move || flag.set(true));
        }
        queue.run_until_idle();
        assert!(!ran.get());
    }
}
