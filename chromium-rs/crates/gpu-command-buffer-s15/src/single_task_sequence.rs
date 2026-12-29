// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/single_task_sequence.h`. The header has
//! no `.cc` file: the class is an interface, and the implementations are
//! [`crate::scheduler_sequence::SchedulerSequence`] and the classes of the
//! other slices.
//!
//! The C++ methods that return a `ReportingCallback` default to none. The
//! Rust methods take an `Option`.

use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};
use gpu_command_buffer_s1::constants::CommandBufferNamespace;
use gpu_command_buffer_s11::task_graph::ScopedSyncPointClientState;
use gpu_command_buffer_s11::task_graph::{OnceClosure, ReportingCallback, TaskCallback};
use gpu_command_buffer_s2::sequence_id::SequenceId;

/// `gpu::SingleTaskSequence`: a sequence that runs its tasks one after another.
pub trait SingleTaskSequence {
    /// `GetSequenceId()`: identifies the sequence in sync tokens and scheduling.
    fn get_sequence_id(&self) -> SequenceId;

    /// `ShouldYield()`: true if the sequence should yield while it runs its
    /// current task.
    fn should_yield(&self) -> bool;

    /// `ScheduleTask(task, sync_token_fences, release, report_callback)` for a
    /// task that takes the release delegate.
    fn schedule_task_callback(
        &self,
        task: TaskCallback,
        sync_token_fences: Vec<SyncToken>,
        release: &SyncToken,
        report_callback: Option<ReportingCallback>,
    );

    /// `ScheduleTask(task, sync_token_fences, release, report_callback)` for a
    /// closure.
    fn schedule_task(
        &self,
        task: OnceClosure,
        sync_token_fences: Vec<SyncToken>,
        release: &SyncToken,
        report_callback: Option<ReportingCallback>,
    );

    /// `ScheduleOrRetainTask(task, sync_token_fences, release, report_callback)`.
    fn schedule_or_retain_task(
        &self,
        task: OnceClosure,
        sync_token_fences: Vec<SyncToken>,
        release: &SyncToken,
        report_callback: Option<ReportingCallback>,
    );

    /// `ContinueTask(task)` for a task that takes the release delegate.
    fn continue_task_callback(&self, task: TaskCallback);

    /// `ContinueTask(task)` for a closure.
    fn continue_task(&self, task: OnceClosure);

    /// `CreateSyncPointClientState(namespace_id, command_buffer_id)`.
    #[must_use]
    fn create_sync_point_client_state(
        &self,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> ScopedSyncPointClientState;
}
