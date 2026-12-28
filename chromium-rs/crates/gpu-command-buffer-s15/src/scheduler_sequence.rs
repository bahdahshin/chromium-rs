// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/scheduler_sequence.h` and `.cc`.
//!
//! A `SchedulerSequence` runs its tasks on one sequence of the [`Scheduler`].
//!
//! Differences from the C++ code:
//!
//! - The C++ holds a `raw_ptr<Scheduler>`. Here the sequence holds an
//!   `Arc<Scheduler>`, so the scheduler lives as long as its sequences.
//! - The C++ `friend` declarations of `ScopedAllowScheduleGpuTask` name viz
//!   classes that are not in the workspace. Rust cannot name them here, so
//!   `ScopedAllowScheduleGpuTask::new` is public, and the check is only a
//!   `debug_assert!`, as in the C++ `DCHECK`.
//! - The C++ `DCHECK_IS_ON()` code is always compiled. Its flag is read only
//!   in `debug_assert!`.

use std::cell::Cell;
use std::sync::Arc;

use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};
use gpu_command_buffer_s1::constants::CommandBufferNamespace;
use gpu_command_buffer_s11::task_graph::ScopedSyncPointClientState;
use gpu_command_buffer_s11::task_graph::{OnceClosure, ReportingCallback, TaskCallback};
use gpu_command_buffer_s12::scheduler::{Scheduler, Task};
use gpu_command_buffer_s2::sequence_id::SequenceId;
use gpu_command_buffer_s3::scheduling_priority::SchedulingPriority;

use crate::single_task_sequence::SingleTaskSequence;

thread_local! {
    /// `schedule_task_disallowed`: set on the thread by
    /// `DefaultDisallowScheduleTaskOnCurrentThread`, and cleared by
    /// [`ScopedAllowScheduleGpuTask`].
    static SCHEDULE_TASK_DISALLOWED: Cell<bool> = const { Cell::new(false) };
}

/// `gpu::ScopedAllowScheduleGpuTask`: while it is alive, `ScheduleTask` is
/// allowed on this thread. It restores the old state when it is dropped.
#[must_use]
pub struct ScopedAllowScheduleGpuTask {
    /// The value to restore, from `base::AutoReset`.
    previous: bool,
}

impl ScopedAllowScheduleGpuTask {
    /// `ScopedAllowScheduleGpuTask()`.
    pub fn new() -> Self {
        let previous = SCHEDULE_TASK_DISALLOWED.with(|flag| flag.replace(false));
        Self { previous }
    }
}

impl Default for ScopedAllowScheduleGpuTask {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ScopedAllowScheduleGpuTask {
    /// `~ScopedAllowScheduleGpuTask()`.
    fn drop(&mut self) {
        let previous = self.previous;
        SCHEDULE_TASK_DISALLOWED.with(|flag| flag.set(previous));
    }
}

/// `gpu::SchedulerSequence`.
pub struct SchedulerSequence {
    scheduler: Arc<Scheduler>,
    sequence_id: SequenceId,
    target_thread_is_always_available: bool,
}

impl SchedulerSequence {
    /// `DefaultDisallowScheduleTaskOnCurrentThread()`: after this, `ScheduleTask`
    /// on this thread is only allowed inside a [`ScopedAllowScheduleGpuTask`].
    pub fn default_disallow_schedule_task_on_current_thread() {
        SCHEDULE_TASK_DISALLOWED.with(|flag| flag.set(true));
    }

    /// `SchedulerSequence(scheduler, task_runner, target_thread_is_always_available)`.
    /// The sequence has high priority.
    pub fn new(
        scheduler: Arc<Scheduler>,
        task_runner: Arc<dyn gpu_command_buffer_s12::scheduler::ThreadTaskRunner>,
        target_thread_is_always_available: bool,
    ) -> Self {
        let sequence_id = scheduler.create_sequence(SchedulingPriority::High, task_runner);
        Self {
            scheduler,
            sequence_id,
            target_thread_is_always_available,
        }
    }

    /// `ScheduleTaskImpl(task)`.
    fn schedule_task_impl(&self, task: Task) {
        // If your CL is failing this DCHECK, then that means you are probably
        // calling ScheduleGpuTask at a point that cannot be supported by Android
        // Webview.
        if !self.target_thread_is_always_available {
            debug_assert!(
                !SCHEDULE_TASK_DISALLOWED.with(Cell::get),
                "If your CL is failing this DCHECK, then that means you are \
                 probably calling ScheduleGpuTask at a point that cannot be \
                 supported by Android Webview. Consider using \
                 ScheduleOrRetainGpuTask, which will delay (not reorder) the \
                 task in Android Webview until the next DrawAndSwap."
            );
        }
        self.scheduler.schedule_task(task);
    }
}

impl Drop for SchedulerSequence {
    /// `~SchedulerSequence()`. It drops the tasks that have not run yet.
    fn drop(&mut self) {
        self.scheduler.destroy_sequence(self.sequence_id);
    }
}

impl SingleTaskSequence for SchedulerSequence {
    fn get_sequence_id(&self) -> SequenceId {
        self.sequence_id
    }

    fn should_yield(&self) -> bool {
        self.scheduler.should_yield(self.sequence_id)
    }

    fn schedule_task_callback(
        &self,
        task: TaskCallback,
        sync_token_fences: Vec<SyncToken>,
        release: &SyncToken,
        report_callback: Option<ReportingCallback>,
    ) {
        let task_info = Task::with_callback(
            self.sequence_id,
            task,
            sync_token_fences,
            *release,
            report_callback,
        );
        self.schedule_task_impl(task_info);
    }

    fn schedule_task(
        &self,
        task: OnceClosure,
        sync_token_fences: Vec<SyncToken>,
        release: &SyncToken,
        report_callback: Option<ReportingCallback>,
    ) {
        let task_info = Task::with_closure(
            self.sequence_id,
            task,
            sync_token_fences,
            *release,
            report_callback,
        );
        self.schedule_task_impl(task_info);
    }

    fn schedule_or_retain_task(
        &self,
        task: OnceClosure,
        sync_token_fences: Vec<SyncToken>,
        release: &SyncToken,
        report_callback: Option<ReportingCallback>,
    ) {
        // The task is not checked against the DCHECK: it is delayed, not refused.
        self.scheduler.schedule_task(Task::with_closure(
            self.sequence_id,
            task,
            sync_token_fences,
            *release,
            report_callback,
        ));
    }

    fn continue_task_callback(&self, task: TaskCallback) {
        self.scheduler.continue_task(self.sequence_id, task);
    }

    fn continue_task(&self, task: OnceClosure) {
        self.scheduler.continue_task_closure(self.sequence_id, task);
    }

    fn create_sync_point_client_state(
        &self,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> ScopedSyncPointClientState {
        self.scheduler.create_sync_point_client_state(
            self.sequence_id,
            namespace_id,
            command_buffer_id,
        )
    }
}
