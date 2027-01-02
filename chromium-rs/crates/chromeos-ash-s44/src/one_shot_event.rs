// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `base/one_shot_event.{h,cc}`. No crate had it, so it is here, with
//! the task runner replaced by a [`TaskQueue`], which is how the other ports
//! post tasks.

use std::cell::RefCell;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

/// A task that waits for the event, with the queue and delay it was posted with.
struct PendingTask {
    runner: TaskQueue,
    delay: TimeDelta,
    task: Box<dyn FnOnce()>,
}

/// `base::OneShotEvent`: tasks that run once the event is signaled, in the order
/// they were posted.
#[derive(Default)]
pub struct OneShotEvent {
    signaled: bool,
    tasks: RefCell<Vec<PendingTask>>,
}

impl OneShotEvent {
    /// `OneShotEvent()`: an event that is not signaled.
    pub fn new() -> Self {
        Self::default()
    }

    /// `OneShotEvent(bool signaled)`: an event that starts in the given state.
    pub fn with_signaled(signaled: bool) -> Self {
        Self {
            signaled,
            tasks: RefCell::new(Vec::new()),
        }
    }

    /// `is_signaled()`: true once `signal` has been called.
    pub fn is_signaled(&self) -> bool {
        self.signaled
    }

    /// `Signal()`: causes `is_signaled` to return true, and posts all the waiting
    /// tasks to their queues in FIFO order.
    ///
    /// # Panics
    ///
    /// Panics when it is called twice, as the C++ `CHECK` does.
    pub fn signal(&mut self) {
        assert!(!self.signaled, "Only call Signal once.");
        self.signaled = true;
        // Move the tasks out first, so that none is added while they are posted.
        let moved_tasks = std::mem::take(&mut *self.tasks.borrow_mut());
        for pending in moved_tasks {
            pending.runner.post_delayed(pending.delay, pending.task);
        }
    }

    /// `Post(from_here, task, runner)`: runs `task` on `runner` once the event is
    /// signaled, or at once if it already is.
    pub fn post(&self, runner: &TaskQueue, task: impl FnOnce() + 'static) {
        self.post_delayed(runner, TimeDelta::ZERO, task);
    }

    /// `PostDelayed(from_here, task, delay, runner)`. If the event is signaled,
    /// the task runs `delay` later. Otherwise it runs `delay` after the event is
    /// signaled.
    pub fn post_delayed(
        &self,
        runner: &TaskQueue,
        delay: TimeDelta,
        task: impl FnOnce() + 'static,
    ) {
        if self.is_signaled() {
            runner.post_delayed(delay, task);
        } else {
            self.tasks.borrow_mut().push(PendingTask {
                runner: runner.clone(),
                delay,
                task: Box::new(task),
            });
        }
    }
}
