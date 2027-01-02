// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/base/unique_notifier.{h,cc}`.
//!
//! The notifier is used on one thread only: the one that runs its
//! [`TaskQueue`]. The C++ lock is therefore not needed and the state is kept
//! in `Cell`s.

use chromium_base::task::TaskQueue;
use std::cell::Cell;
use std::rc::{Rc, Weak};

/// Runs a closure at most once for each run of [`UniqueNotifier::schedule`]
/// calls: when several schedules are pending, one notification runs.
///
/// Dropping the notifier stops the notifications: a task that is still queued
/// finds that the notifier is gone and does nothing.
pub struct UniqueNotifier {
    task_runner: TaskQueue,
    closure: Box<dyn Fn()>,
    notification_pending: Cell<bool>,
    // The posted tasks hold this, so that they do not keep the notifier alive.
    weak_self: Weak<UniqueNotifier>,
}

impl UniqueNotifier {
    /// Configures a notifier that runs `closure` when it is scheduled. The
    /// notifier is shared because posted tasks refer to it weakly.
    pub fn new(task_runner: TaskQueue, closure: Box<dyn Fn()>) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            task_runner,
            closure,
            notification_pending: Cell::new(false),
            weak_self: weak_self.clone(),
        })
    }

    /// Schedules a notification. If one is already pending, nothing more is
    /// posted.
    pub fn schedule(&self) {
        if self.notification_pending.get() {
            return;
        }
        let weak = self.weak_self.clone();
        let _ = self.task_runner.post(move || {
            if let Some(notifier) = weak.upgrade() {
                notifier.notify();
            }
        });
        self.notification_pending.set(true);
    }

    /// Cancels a pending notification, if one was scheduled. A task that is
    /// already queued does nothing when it runs.
    pub fn cancel(&self) {
        self.notification_pending.set(false);
    }

    fn notify(&self) {
        if !self.notification_pending.get() {
            return;
        }
        // The order matters in case the closure schedules another run.
        self.notification_pending.set(false);
        (self.closure)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule() {
        let queue = TaskQueue::default();
        let count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&count);
        let notifier = UniqueNotifier::new(
            queue.clone(),
            Box::new(move || counter.set(counter.get() + 1)),
        );
        assert_eq!(0, count.get());

        // A basic schedule results in a run.
        notifier.schedule();
        queue.run_until_idle();
        assert_eq!(1, count.get());

        // Multiple schedules result in one run.
        for _ in 0..5 {
            notifier.schedule();
        }
        queue.run_until_idle();
        assert_eq!(2, count.get());

        // Schedule and cancel.
        notifier.schedule();
        notifier.cancel();
        queue.run_until_idle();
        assert_eq!(2, count.get());

        notifier.schedule();
        notifier.cancel();
        notifier.schedule();
        queue.run_until_idle();
        assert_eq!(3, count.get());

        // A schedule that is still pending when the notifier goes away does
        // not notify.
        notifier.schedule();
        drop(notifier);
        queue.run_until_idle();
        assert_eq!(3, count.get());
    }
}
