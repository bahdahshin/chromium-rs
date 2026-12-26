// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The sequenced task runner that the store uses.
//!
//! Port of the parts of `base::SequencedTaskRunner` that this slice calls:
//! `RunsTasksInCurrentSequence()`, `PostTask()`, `DeleteSoon()` and, for
//! tests, waiting until the posted tasks have run.

use chromium_base::task::TaskQueue;
use std::cell::RefCell;
use std::rc::Rc;

/// `base::SequencedTaskRunner`.
pub trait SequencedTaskRunner {
    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `PostTask()`: runs `task` later, on this runner.
    fn post_task(&self, task: Box<dyn FnOnce()>);

    /// Runs the tasks posted so far, as `ClearAndWaitForTesting` does by
    /// posting a quit closure and running a `RunLoop` until it runs.
    fn flush_for_testing(&self);
}

impl SequencedTaskRunner for TaskQueue {
    /// A `TaskQueue` is not `Send`, so every caller runs on its own thread,
    /// which is the sequence of the queue.
    fn runs_tasks_in_current_sequence(&self) -> bool {
        true
    }

    fn post_task(&self, task: Box<dyn FnOnce()>) {
        let _task_id = self.post(task);
    }

    fn flush_for_testing(&self) {
        self.run_until_idle();
    }
}

thread_local! {
    static CURRENT_DEFAULT: RefCell<Option<Rc<dyn SequencedTaskRunner>>> = const { RefCell::new(None) };
}

/// `SequencedTaskRunner::GetCurrentDefault()`: the runner of this thread. It is
/// created on first use.
pub fn current_default() -> Rc<dyn SequencedTaskRunner> {
    CURRENT_DEFAULT.with(|current| {
        current
            .borrow_mut()
            .get_or_insert_with(|| Rc::new(TaskQueue::default()))
            .clone()
    })
}
