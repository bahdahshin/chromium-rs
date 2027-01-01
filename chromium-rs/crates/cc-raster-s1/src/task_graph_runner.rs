// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/raster/task_graph_runner.h`.

use std::sync::Arc;

use crate::task::{Task, TaskGraph, TaskVector};

/// `cc::NamespaceToken`: identifies the task namespace of one client. Valid
/// tokens are never zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NamespaceToken {
    id: i32,
}

impl NamespaceToken {
    /// `NamespaceToken(int id)`, used by the work queue only.
    pub(crate) fn new(id: i32) -> Self {
        Self { id }
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.id != 0
    }
}

/// `cc::TaskGraphRunner`: runs the tasks of task graphs.
///
/// The methods take `&self`: every implementation holds its own lock.
pub trait TaskGraphRunner {
    /// Returns a unique token for a client. Valid tokens are always nonzero.
    fn generate_namespace_token(&self) -> NamespaceToken;

    /// Schedules the tasks in `graph`. Tasks that were scheduled before and are
    /// no longer needed are canceled unless they are already running. Canceled
    /// tasks move to the completed tasks without running.
    fn schedule_tasks(&self, token: NamespaceToken, graph: &mut TaskGraph);

    /// Signals that an external dependency of `task` has completed.
    fn external_dependency_completed_for_task(&self, token: NamespaceToken, task: Arc<dyn Task>);

    /// Waits for all scheduled tasks to finish running.
    fn wait_for_tasks_to_finish_running(&self, token: NamespaceToken);

    /// Collects the completed tasks into `completed_tasks`, which must be empty.
    fn collect_completed_tasks(&self, token: NamespaceToken, completed_tasks: &mut TaskVector);

    /// Runs the tasks until none is ready.
    fn run_tasks_until_idle_for_test(&self);
}
