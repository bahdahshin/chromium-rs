// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/blocking_sequence_runner.h` and `.cc`.
//!
//! The C++ class owns a `TaskGraph::Sequence`. Here the sequence is owned by the
//! task graph, as `TaskGraph::add_sequence` requires, and the runner keeps its
//! [`SequenceId`]. Each method takes the graph lock while it works on the
//! sequence, and dropping the runner destroys the sequence.
//!
//! `RunAllTasks` is not ported: see the crate documentation.

use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};
use gpu_command_buffer_s1::constants::CommandBufferNamespace;
use gpu_command_buffer_s11::task_graph::{
    ConcurrencyTracker, OnceClosure, ReportingCallback, ScopedSyncPointClientState, Sequence,
    TaskCallback, TaskGraph,
};
use gpu_command_buffer_s12::scheduler::Scheduler;
use gpu_command_buffer_s2::sequence_id::SequenceId;

/// `gpu::BlockingSequenceRunner`: owns a sequence of the task graph of a
/// scheduler and runs its tasks blockingly.
pub struct BlockingSequenceRunner<'a> {
    task_graph: &'a TaskGraph,
    sequence_id: SequenceId,
}

impl<'a> BlockingSequenceRunner<'a> {
    /// `BlockingSequenceRunner(scheduler)`. The sequence has no sync point
    /// client state, as the C++ sequence is made without a command buffer.
    pub fn new(scheduler: &'a Scheduler) -> Self {
        let task_graph = scheduler.task_graph();
        let sequence = Sequence::new(
            task_graph,
            None,
            CommandBufferNamespace::INVALID,
            CommandBufferId::default(),
        );
        let sequence_id = sequence.sequence_id();
        task_graph.add_sequence(sequence);
        Self {
            task_graph,
            sequence_id,
        }
    }

    /// `GetSequenceId()`.
    pub fn get_sequence_id(&self) -> SequenceId {
        self.sequence_id
    }

    /// Runs `f` on the sequence and the concurrency tracker, with the graph
    /// lock held.
    ///
    /// # Panics
    ///
    /// Panics if the graph does not have the sequence. The graph owns the
    /// sequence until this runner is dropped, so this does not happen; the C++
    /// code would dereference a null pointer.
    fn with_sequence<R>(&self, f: impl FnOnce(&mut Sequence, &mut ConcurrencyTracker) -> R) -> R {
        let mut state = self.task_graph.lock();
        match state.with_sequence(self.sequence_id, f) {
            Some(result) => result,
            None => {
                unreachable!("the task graph owns the sequence of a runner until it is dropped")
            }
        }
    }

    /// `HasTasks()`.
    pub fn has_tasks(&self) -> bool {
        self.with_sequence(|sequence, _| sequence.has_tasks())
    }

    /// `AddTask(task_callback, wait_fences, release, report_callback)`. Returns
    /// the order number of the task.
    pub fn add_task(
        &self,
        task_callback: TaskCallback,
        wait_fences: Vec<SyncToken>,
        release: &SyncToken,
        report_callback: Option<ReportingCallback>,
    ) -> u64 {
        let release = *release;
        self.with_sequence(|sequence, _| {
            sequence.add_task(task_callback, wait_fences, release, report_callback)
        })
    }

    /// `AddTask(task_closure, wait_fences, release, report_callback)`.
    pub fn add_task_closure(
        &self,
        task_closure: OnceClosure,
        wait_fences: Vec<SyncToken>,
        release: &SyncToken,
        report_callback: Option<ReportingCallback>,
    ) -> u64 {
        let release = *release;
        self.with_sequence(|sequence, _| {
            sequence.add_task_closure(task_closure, wait_fences, release, report_callback)
        })
    }

    /// `CreateSyncPointClientState(namespace_id, command_buffer_id)`.
    pub fn create_sync_point_client_state(
        &self,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> ScopedSyncPointClientState {
        self.with_sequence(|sequence, _| {
            sequence.create_sync_point_client_state(namespace_id, command_buffer_id)
        })
    }
}

impl Drop for BlockingSequenceRunner<'_> {
    /// `~BlockingSequenceRunner()`: destroys the sequence in the graph.
    fn drop(&mut self) {
        let _ = self.task_graph.destroy_sequence(self.sequence_id);
    }
}
