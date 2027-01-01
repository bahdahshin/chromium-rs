// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/quick_pair/quick_pair_process_shutdown_controller.{h,cc}`.
//!
//! The C++ `base::OneShotTimer` is a task posted on a task queue, which is kept
//! by its id. The queue is passed to the constructor, since the C++ timer uses
//! the task runner of the current sequence.

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `kProcessShutdownTimeout`: five seconds.
const PROCESS_SHUTDOWN_TIMEOUT: TimeDelta = TimeDelta::from_secs(5);

/// `ash::quick_pair::QuickPairProcessShutdownController`: controls the shutdown
/// logic for the Quick Pair utility process once it is no longer being used.
pub struct QuickPairProcessShutdownController {
    queue: TaskQueue,
    /// The pending shutdown, as the `OneShotTimer` of the C++ class has it.
    timer: Option<TaskId>,
}

impl QuickPairProcessShutdownController {
    /// Creates a controller whose timer runs on `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self { queue, timer: None }
    }

    /// Starts the shutdown process. `callback` runs once the timeout has passed,
    /// unless [`Self::stop`] is called first. A second start replaces the first.
    pub fn start(&mut self, callback: impl FnOnce() + 'static) {
        self.stop();
        self.timer = Some(self.queue.post_delayed(PROCESS_SHUTDOWN_TIMEOUT, callback));
    }

    /// Stops the shutdown process. Call this when a new reference to the process
    /// is created.
    pub fn stop(&mut self) {
        if let Some(id) = self.timer.take() {
            self.queue.cancel(id);
        }
    }
}

impl Drop for QuickPairProcessShutdownController {
    /// The C++ `OneShotTimer` stops when it is destroyed.
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct Fixture {
        queue: TaskQueue,
        start: Rc<Cell<bool>>,
        shutdown_controller: QuickPairProcessShutdownController,
    }

    /// `SetUp`: a controller on a queue whose time is moved by the test.
    fn fixture() -> Fixture {
        let queue = TaskQueue::default();
        Fixture {
            shutdown_controller: QuickPairProcessShutdownController::new(queue.clone()),
            queue,
            start: Rc::new(Cell::new(false)),
        }
    }

    impl Fixture {
        fn start(&mut self) {
            let start = Rc::clone(&self.start);
            self.shutdown_controller.start(move || start.set(true));
        }
    }

    #[test]
    fn start() {
        let mut fixture = fixture();
        assert!(!fixture.start.get());
        fixture.start();
        fixture.queue.fast_forward_by(TimeDelta::from_secs(5));
        fixture.queue.run_until_idle();
        assert!(fixture.start.get());
    }

    #[test]
    fn stop() {
        let mut fixture = fixture();
        assert!(!fixture.start.get());
        fixture.start();
        fixture.shutdown_controller.stop();
        fixture.queue.run_until_idle();
        assert!(!fixture.start.get());
    }
}
