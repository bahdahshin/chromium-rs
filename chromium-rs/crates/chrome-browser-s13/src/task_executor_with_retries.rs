// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/policy/scheduled_task_handler/task_executor_with_retries.{h,cc}`.
//!
//! The `OneShotTimer` of the C++ class is a `TaskId` on a `TaskQueue`. Dropping
//! the timer cancels its task, as stopping the timer does in C++.

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `TaskExecutorWithRetries::AsyncTask`.
pub type AsyncTask = Box<dyn FnOnce()>;

/// `TaskExecutorWithRetries::RetryFailureCb`.
pub type RetryFailureCb = Box<dyn FnOnce()>;

/// Runs a task and retries it a limited number of times, with a delay between
/// the retries.
pub struct TaskExecutorWithRetries {
    queue: TaskQueue,
    max_retries: i32,
    retry_time: TimeDelta,
    num_retries: i32,
    retry_failure_cb: Option<RetryFailureCb>,
    retry_timer: Option<TaskId>,
}

impl TaskExecutorWithRetries {
    /// `max_retries` is the number of retries after which the task is given up.
    /// `retry_time` is the time between two retries. The retries run on `queue`.
    pub fn new(queue: TaskQueue, max_retries: i32, retry_time: TimeDelta) -> Self {
        Self {
            queue,
            max_retries,
            retry_time,
            num_retries: 0,
            retry_failure_cb: None,
            retry_timer: None,
        }
    }

    /// Runs `task` now and keeps `retry_failure_cb`, which runs when the task
    /// has failed `max_retries` times. A later call replaces the state and the
    /// pending retries of the earlier call.
    pub fn start(&mut self, task: AsyncTask, retry_failure_cb: RetryFailureCb) {
        self.reset_state();
        self.retry_failure_cb = Some(retry_failure_cb);
        task();
    }

    /// Resets the state and stops all pending retries.
    pub fn stop(&mut self) {
        self.reset_state();
    }

    /// Cancels the pending retry, and schedules `task` to run after the retry
    /// time. When `max_retries` retries have been used, runs the failure
    /// callback of `start` and resets the state, without running `task`.
    pub fn schedule_retry(&mut self, task: AsyncTask) {
        // Retrying has a limit. Once it is reached, all state is reset. An update
        // check can then only happen when a new policy arrives or Chrome restarts.
        if self.num_retries >= self.max_retries {
            if let Some(retry_failure_cb) = self.retry_failure_cb.take() {
                retry_failure_cb();
            }
            self.reset_state();
            return;
        }
        self.num_retries += 1;
        if let Some(timer) = self.retry_timer.take() {
            self.queue.cancel(timer);
        }
        self.retry_timer = Some(self.queue.post_delayed(self.retry_time, task));
    }

    /// Resets the state, and stops all pending callbacks.
    fn reset_state(&mut self) {
        self.num_retries = 0;
        // Dropping the callback can run code, so it is taken out first.
        let dropped_cb = self.retry_failure_cb.take();
        if let Some(timer) = self.retry_timer.take() {
            self.queue.cancel(timer);
        }
        drop(dropped_cb);
    }
}

impl Drop for TaskExecutorWithRetries {
    /// The timer of the C++ class is destroyed with the object, and so is its
    /// pending task.
    fn drop(&mut self) {
        if let Some(timer) = self.retry_timer.take() {
            self.queue.cancel(timer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn counter() -> (Rc<Cell<u32>>, impl Fn() + Clone) {
        let count = Rc::new(Cell::new(0));
        let shared = Rc::clone(&count);
        (count, move || shared.set(shared.get() + 1))
    }

    #[test]
    fn start_runs_the_task_now() {
        let queue = TaskQueue::default();
        let mut executor = TaskExecutorWithRetries::new(queue, 2, TimeDelta::from_secs(1));
        let (task_runs, task) = counter();
        let (failures, failure) = counter();
        executor.start(Box::new(task), Box::new(failure));
        assert_eq!(1, task_runs.get());
        assert_eq!(0, failures.get());
    }

    #[test]
    fn retries_run_after_the_retry_time() {
        let queue = TaskQueue::default();
        let mut executor = TaskExecutorWithRetries::new(queue.clone(), 2, TimeDelta::from_secs(10));
        let (task_runs, task) = counter();
        let (_, failure) = counter();
        executor.start(Box::new(|| {}), Box::new(failure));
        let retry = task.clone();
        executor.schedule_retry(Box::new(retry));
        queue.run_until_idle();
        assert_eq!(0, task_runs.get());
        queue.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(1, task_runs.get());
    }

    #[test]
    fn failure_callback_runs_after_max_retries() {
        let queue = TaskQueue::default();
        let mut executor = TaskExecutorWithRetries::new(queue.clone(), 1, TimeDelta::from_secs(1));
        let (failures, failure) = counter();
        let (task_runs, task) = counter();
        executor.start(Box::new(|| {}), Box::new(failure));
        let first = task.clone();
        executor.schedule_retry(Box::new(first));
        assert_eq!(0, failures.get());
        // The second retry is over the limit: the failure callback runs and the
        // task is not scheduled.
        let second = task.clone();
        executor.schedule_retry(Box::new(second));
        assert_eq!(1, failures.get());
        queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(0, task_runs.get());
    }

    #[test]
    fn stop_cancels_the_pending_retry() {
        let queue = TaskQueue::default();
        let mut executor = TaskExecutorWithRetries::new(queue.clone(), 3, TimeDelta::from_secs(1));
        let (task_runs, task) = counter();
        let (failures, failure) = counter();
        executor.start(Box::new(|| {}), Box::new(failure));
        executor.schedule_retry(Box::new(task));
        executor.stop();
        queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(0, task_runs.get());
        assert_eq!(0, failures.get());
    }

    #[test]
    fn start_again_replaces_the_failure_callback_and_the_count() {
        let queue = TaskQueue::default();
        let mut executor = TaskExecutorWithRetries::new(queue.clone(), 1, TimeDelta::from_secs(1));
        let (old_failures, old_failure) = counter();
        let (new_failures, new_failure) = counter();
        executor.start(Box::new(|| {}), Box::new(old_failure));
        executor.schedule_retry(Box::new(|| {}));
        executor.start(Box::new(|| {}), Box::new(new_failure));
        // The count was reset, so one retry is allowed again.
        executor.schedule_retry(Box::new(|| {}));
        assert_eq!(0, new_failures.get());
        executor.schedule_retry(Box::new(|| {}));
        assert_eq!(1, new_failures.get());
        assert_eq!(0, old_failures.get());
    }
}
