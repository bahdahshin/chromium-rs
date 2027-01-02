// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/raster/synchronous_task_graph_runner.{h,cc}`.
//!
//! The runner runs the tasks on the calling thread, when the caller asks for
//! it: in `wait_for_tasks_to_finish_running()`, or in `run_until_idle()`.

use std::cell::RefCell;
use std::sync::Arc;

use cc_raster_s1::task::{Task, TaskGraph, TaskVector};
use cc_raster_s1::task_graph_runner::{NamespaceToken, TaskGraphRunner};
use cc_raster_s1::task_graph_work_queue::TaskGraphWorkQueue;

/// `cc::SynchronousTaskGraphRunner`.
pub struct SynchronousTaskGraphRunner {
    /// Stores the actual tasks to be run, sorted by priority. The borrow is
    /// never held while a task runs, so a task may call back into the runner.
    work_queue: RefCell<TaskGraphWorkQueue>,
}

impl Default for SynchronousTaskGraphRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl SynchronousTaskGraphRunner {
    pub fn new() -> Self {
        Self {
            work_queue: RefCell::new(TaskGraphWorkQueue::new()),
        }
    }

    /// Runs all pending tasks from all namespaces.
    pub fn run_until_idle(&self) {
        while self.run_task() {}
    }

    /// For test use only. Runs one task, and returns false if there was none.
    pub fn run_single_task_for_testing(&self) -> bool {
        self.run_task()
    }

    /// Returns true if there was a task to run.
    fn run_task(&self) -> bool {
        // Find the first category with any tasks to run. This runner treats
        // categories as an additional priority.
        let prioritized_task = {
            let mut queue = self.work_queue.borrow_mut();
            let category = match queue
                .ready_to_run_namespaces()
                .iter()
                .find(|(_, namespaces)| !namespaces.is_empty())
            {
                Some((category, _)) => *category,
                None => return false,
            };
            queue.get_next_task_to_run(category)
        };

        prioritized_task.task.run_on_worker_thread();

        self.work_queue.borrow_mut().complete_task(prioritized_task);
        true
    }
}

impl Drop for SynchronousTaskGraphRunner {
    fn drop(&mut self) {
        debug_assert!(!self.work_queue.borrow().has_ready_to_run_tasks());
    }
}

impl TaskGraphRunner for SynchronousTaskGraphRunner {
    fn generate_namespace_token(&self) -> NamespaceToken {
        self.work_queue.borrow_mut().generate_namespace_token()
    }

    fn schedule_tasks(&self, token: NamespaceToken, graph: &mut TaskGraph) {
        debug_assert!(token.is_valid());
        debug_assert!(!TaskGraphWorkQueue::dependency_mismatch(graph));
        self.work_queue.borrow_mut().schedule_tasks(token, graph);
    }

    fn external_dependency_completed_for_task(&self, token: NamespaceToken, task: Arc<dyn Task>) {
        self.work_queue
            .borrow_mut()
            .external_dependency_completed_for_task(token, task);
    }

    fn wait_for_tasks_to_finish_running(&self, token: NamespaceToken) {
        debug_assert!(token.is_valid());
        loop {
            let finished = {
                let queue = self.work_queue.borrow();
                match queue.get_namespace_for_token(token) {
                    None => return,
                    Some(namespace) => {
                        TaskGraphWorkQueue::has_finished_running_tasks_in_namespace(namespace)
                    }
                }
            };
            if finished {
                return;
            }
            let succeeded = self.run_task();
            debug_assert!(succeeded);
            if !succeeded {
                // Nothing can run any more, so the namespace cannot finish.
                return;
            }
        }
    }

    fn collect_completed_tasks(&self, token: NamespaceToken, completed_tasks: &mut TaskVector) {
        debug_assert!(token.is_valid());
        self.work_queue
            .borrow_mut()
            .collect_completed_tasks(token, completed_tasks);
    }

    fn run_tasks_until_idle_for_test(&self) {
        self.run_until_idle();
    }
}

#[cfg(test)]
mod tests;
