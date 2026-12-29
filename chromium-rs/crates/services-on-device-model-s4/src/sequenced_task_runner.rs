// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::SequencedTaskRunner`, as the classes of this crate need it.
//!
//! The C++ classes run work on a task runner and check the sequence they are
//! on. The Rust values here are `Rc`-based, so a runner is a single thread's
//! queue. [`TaskQueue`] is such a queue.

use chromium_base::task::TaskQueue;

/// The part of `base::SequencedTaskRunner` that the classes of this crate use.
pub trait SequencedTaskRunner {
    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;
    /// `PostTask`: the task runs later, on the sequence of this runner.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

impl SequencedTaskRunner for TaskQueue {
    /// A `TaskQueue` is `Rc`-based, so it is only used on its own thread.
    fn runs_tasks_in_current_sequence(&self) -> bool {
        true
    }

    fn post_task(&self, task: Box<dyn FnOnce()>) {
        // The task id is not needed: these tasks are never cancelled.
        let _ = self.post(task);
    }
}
