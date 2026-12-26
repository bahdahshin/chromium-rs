// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/update_service_internal_impl_inactive.h` and `.cc`.
//!
//! `base::SequencedTaskRunner::GetCurrentDefault()` is passed in as
//! `task_runner`, because Rust has no current task runner.

use std::rc::Rc;

use chromium_base::task::TaskQueue;

use crate::update_service_internal::UpdateServiceInternal;

/// `UpdateServiceInternalImplInactive`: runs each callback as a task, and does
/// nothing else.
struct UpdateServiceInternalImplInactive {
    task_runner: TaskQueue,
}

impl UpdateServiceInternal for UpdateServiceInternalImplInactive {
    fn run(&self, callback: Box<dyn FnOnce()>) {
        self.task_runner.post(callback);
    }

    fn hello(&self, callback: Box<dyn FnOnce()>) {
        self.task_runner.post(callback);
    }
}

/// `MakeInactiveUpdateServiceInternal()`.
pub fn make_inactive_update_service_internal(
    task_runner: TaskQueue,
) -> Rc<dyn UpdateServiceInternal> {
    Rc::new(UpdateServiceInternalImplInactive { task_runner })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn run_and_hello_post_the_callback() {
        let queue = TaskQueue::default();
        let service = make_inactive_update_service_internal(queue.clone());
        let ran = Rc::new(Cell::new(0));
        let first = ran.clone();
        service.run(Box::new(move || first.set(first.get() + 1)));
        assert_eq!(ran.get(), 0);
        let second = ran.clone();
        service.hello(Box::new(move || second.set(second.get() + 10)));
        queue.run_until_idle();
        assert_eq!(ran.get(), 11);
    }
}
