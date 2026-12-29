// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A task runner that runs a stop task when its last reference is dropped.
//! Ports `remoting/base/auto_thread_task_runner.{h,cc}`.

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

/// Wraps a task runner and posts `stop_task` to it when the last reference to
/// this wrapper is dropped. Use it in an `Rc`, in place of `scoped_refptr`.
///
/// The port runs on one thread: `TaskQueue` is not `Send`, so every user is on
/// the thread of the queue, and `runs_tasks_in_current_sequence` is always true.
pub struct AutoThreadTaskRunner {
    /// Posted to `task_runner` when the wrapper is dropped. Absent for the
    /// ChromeOS constructor, whose thread is not owned.
    stop_task: Option<Box<dyn FnOnce()>>,
    /// The wrapped task runner.
    task_runner: TaskQueue,
}

impl AutoThreadTaskRunner {
    /// Wraps `task_runner` without a stop task. Used on ChromeOS when the thread
    /// is not owned, such as a browser thread.
    pub fn new(task_runner: TaskQueue) -> Self {
        Self {
            stop_task: None,
            task_runner,
        }
    }

    /// Wraps `task_runner`. `stop_task` is posted to it when the last reference
    /// is dropped.
    pub fn with_stop_task(task_runner: TaskQueue, stop_task: Box<dyn FnOnce()>) -> Self {
        Self {
            stop_task: Some(stop_task),
            task_runner,
        }
    }

    /// Posts `task` to the wrapped runner after `delay`. Always returns true,
    /// since the wrapped runner cannot refuse a task here.
    pub fn post_delayed_task(&self, task: Box<dyn FnOnce()>, delay: TimeDelta) -> bool {
        self.task_runner.post_delayed(delay, task);
        true
    }

    /// The same as `post_delayed_task`. `TaskQueue` has no non-nestable tasks,
    /// so the two are alike here.
    pub fn post_non_nestable_delayed_task(
        &self,
        task: Box<dyn FnOnce()>,
        delay: TimeDelta,
    ) -> bool {
        self.post_delayed_task(task, delay)
    }

    /// Always true: see the type's documentation.
    pub fn runs_tasks_in_current_sequence(&self) -> bool {
        true
    }

    /// The wrapped task runner.
    pub fn task_runner(&self) -> &TaskQueue {
        &self.task_runner
    }
}

impl Drop for AutoThreadTaskRunner {
    fn drop(&mut self) {
        // The ChromeOS wrapper has no stop task, and then nothing is posted.
        if let Some(stop_task) = self.stop_task.take() {
            self.task_runner.post(stop_task);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    fn set_flag_task(flag: Rc<Cell<bool>>) -> Box<dyn FnOnce()> {
        Box::new(move || flag.set(true))
    }

    #[test]
    fn start_and_stop() {
        // Create a task runner.
        let queue = TaskQueue::default();
        let stopped = Rc::new(Cell::new(false));
        let runner = Rc::new(AutoThreadTaskRunner::with_stop_task(
            queue.clone(),
            set_flag_task(stopped.clone()),
        ));

        // Post a task to make sure it is executed.
        let success = Rc::new(Cell::new(false));
        queue.post(set_flag_task(success.clone()));
        drop(runner);
        queue.run_until_idle();
        assert!(success.get());
        assert!(stopped.get());
    }
}
