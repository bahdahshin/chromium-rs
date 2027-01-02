// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/unexportable_keys/background_task.h`.
//!
//! The C++ `base::SequencedTaskRunner` is the [`SequencedTaskRunner`] trait
//! here. It has the one call that the tasks make, `PostTaskAndReplyWithResult`,
//! in the form that does not depend on the result type: the result is kept by
//! the task itself.

use chromium_base::time::TimeDelta;

use components_download_s1::background_task_type::BackgroundTaskType;
use components_prefs_s1::background_task_priority::BackgroundTaskPriority;

/// `unexportable_keys::BackgroundTask::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundTaskStatus {
    /// The task is waiting in a queue.
    Pending,
    /// The task has been canceled by the caller.
    Canceled,
    /// The task has been posted on the background thread.
    Posted,
}

/// The callback that `BackgroundTask::run` calls with the completed task.
pub type OnCompleteCallback = Box<dyn FnOnce(&dyn BackgroundTask)>;

/// The part of `base::SequencedTaskRunner` that the tasks use.
pub trait SequencedTaskRunner {
    /// `PostTaskAndReply`: runs `task` on the background sequence, then runs
    /// `reply` on the sequence that posted it. The `task` of the C++ is a
    /// closure that writes its result where `reply` can read it.
    fn post_task_and_reply(&self, task: Box<dyn FnOnce()>, reply: Box<dyn FnOnce()>);
}

/// `unexportable_keys::BackgroundTask`: a task that runs on a background
/// sequence, and replies with its result.
pub trait BackgroundTask {
    /// Runs the task on `background_task_runner`, and calls `on_complete` with
    /// this task on the posting sequence once the task completes.
    fn run(
        &self,
        background_task_runner: &dyn SequencedTaskRunner,
        on_complete_callback: OnCompleteCallback,
    );

    /// Invokes the reply callback, if any, with the result. Must be called once
    /// the task has completed, and at most once.
    fn reply_with_result(&self);

    /// Resets the task state before `run` can be called again.
    fn reset_state_before_retry(&self);

    /// The current status of the task.
    fn get_status(&self) -> BackgroundTaskStatus;

    /// The current priority of the task.
    fn get_priority(&self) -> BackgroundTaskPriority;

    /// The task type.
    fn get_type(&self) -> BackgroundTaskType;

    /// The time since the task was scheduled.
    fn get_elapsed_time_since_scheduled(&self) -> TimeDelta;

    /// The time since the task was run, or `None` if it has not been run yet.
    fn get_elapsed_time_since_run(&self) -> Option<TimeDelta>;

    /// The number of times this task was retried.
    fn get_retry_count(&self) -> usize;

    /// Whether the task should be retried. Must be called once the task has
    /// completed, and before `reply_with_result` or `reset_state_before_retry`.
    fn should_retry(&self) -> bool;
}
