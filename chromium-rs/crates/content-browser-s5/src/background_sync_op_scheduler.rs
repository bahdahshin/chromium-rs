// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/background_sync/background_sync_op_scheduler`: runs the
//! operations of the Background Sync code one after another. An operation
//! starts when the previous one calls `complete_operation_and_run_next`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

/// One scheduled operation: the closure that the operation runs, once.
struct Operation {
    closure: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl Operation {
    /// `Operation::Run()`: runs the closure, if it has not run yet. The borrow is
    /// released before the closure runs, since the closure may call back.
    fn run(&self) {
        let closure = self.closure.borrow_mut().take();
        if let Some(closure) = closure {
            closure();
        }
    }
}

/// `content::BackgroundSyncOpScheduler`. It is kept in an `Rc`, since the
/// callbacks that it wraps hold a `Weak` reference to it.
pub struct BackgroundSyncOpScheduler {
    /// The queue that runs the operations, the C++ `task_runner_`.
    queue: TaskQueue,
    /// `pending_operations_`.
    pending_operations: RefCell<VecDeque<Rc<Operation>>>,
    /// `running_operation_`.
    running_operation: RefCell<Option<Rc<Operation>>>,
    /// The `DoneStartingAvailableOperations` of a test subclass, if one is set.
    done_starting_available_operations: RefCell<Option<Rc<dyn Fn()>>>,
}

impl BackgroundSyncOpScheduler {
    /// `BackgroundSyncOpScheduler(task_runner)`: the operations run on `queue`.
    pub fn new(queue: &TaskQueue) -> Rc<Self> {
        Rc::new(Self {
            queue: queue.clone(),
            pending_operations: RefCell::new(VecDeque::new()),
            running_operation: RefCell::new(None),
            done_starting_available_operations: RefCell::new(None),
        })
    }

    /// Sets the hook that `DoneStartingAvailableOperations` calls. The C++ method
    /// is virtual, for the tests, and the default does nothing.
    pub fn set_done_starting_available_operations(&self, hook: impl Fn() + 'static) {
        *self.done_starting_available_operations.borrow_mut() = Some(Rc::new(hook));
    }

    /// `ScheduleOperation(closure)`: adds the operation to the tail of the queue,
    /// and starts it if it can.
    pub fn schedule_operation(&self, closure: impl FnOnce() + 'static) {
        let operation = Rc::new(Operation {
            closure: RefCell::new(Some(Box::new(closure))),
        });
        self.pending_operations.borrow_mut().push_back(operation);
        self.maybe_run_operation();
    }

    /// `CompleteOperationAndRunNext()`: called after each operation completes. It
    /// removes the running operation, and may start the next one.
    ///
    /// # Panics
    ///
    /// Panics when no operation is running, as the C++ `CHECK` does.
    pub fn complete_operation_and_run_next(&self) {
        // The operation is dropped after the borrow is released, since dropping
        // its closure may call back.
        let finished = self.running_operation.borrow_mut().take();
        assert!(finished.is_some(), "no operation is running");
        drop(finished);
        self.maybe_run_operation();
    }

    /// `ScheduledOperations()`: whether an operation is running or waiting.
    pub fn scheduled_operations(&self) -> bool {
        self.running_operation.borrow().is_some() || !self.pending_operations.borrow().is_empty()
    }

    /// `WrapCallbackToRunNext`: wraps `callback` so that, after it runs, the
    /// scheduler completes the operation and runs the next one. The arguments of
    /// the C++ callback are one argument here, a tuple if there are several.
    pub fn wrap_callback_to_run_next<Args: 'static>(
        self: &Rc<Self>,
        callback: impl FnOnce(Args) + 'static,
    ) -> impl FnOnce(Args) + 'static {
        let scheduler: Weak<Self> = Rc::downgrade(self);
        move |args: Args| {
            callback(args);
            // Checked after the callback, since the scheduler may have gone.
            if let Some(scheduler) = scheduler.upgrade() {
                scheduler.complete_operation_and_run_next();
            }
        }
    }

    /// `MaybeRunOperation()`: starts the next operation, if nothing is running.
    fn maybe_run_operation(&self) {
        let next = if self.running_operation.borrow().is_some() {
            None
        } else {
            self.pending_operations.borrow_mut().pop_front()
        };
        if let Some(operation) = next {
            let weak = Rc::downgrade(&operation);
            *self.running_operation.borrow_mut() = Some(operation);
            // The operation runs only if it is still the running one when the
            // task runs, since it may have been completed in the meantime.
            self.queue.post(move || {
                if let Some(operation) = weak.upgrade() {
                    operation.run();
                }
            });
        }
        self.done_starting_available_operations();
    }

    /// Calls the hook of `DoneStartingAvailableOperations`, if one is set.
    fn done_starting_available_operations(&self) {
        // The borrow ends before the hook runs, since the hook may call back.
        let hook = self.done_starting_available_operations.borrow().clone();
        if let Some(hook) = hook {
            hook();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// `TestTask`: counts the runs of one operation, and completes it.
    struct TestTask {
        scheduler: Rc<BackgroundSyncOpScheduler>,
        callback_count: Rc<Cell<i32>>,
    }

    impl TestTask {
        fn new(scheduler: &Rc<BackgroundSyncOpScheduler>) -> Self {
            Self {
                scheduler: scheduler.clone(),
                callback_count: Rc::new(Cell::new(0)),
            }
        }

        /// The operation that the scheduler runs: `TestTask::Run`.
        fn operation(&self) -> impl FnOnce() + 'static {
            let count = self.callback_count.clone();
            move || count.set(count.get() + 1)
        }

        /// `TestTask::Done`.
        fn done(&self) {
            self.scheduler.complete_operation_and_run_next();
        }

        fn callback_count(&self) -> i32 {
            self.callback_count.get()
        }
    }

    fn fixture() -> (TaskQueue, Rc<BackgroundSyncOpScheduler>) {
        let queue = TaskQueue::default();
        let scheduler = BackgroundSyncOpScheduler::new(&queue);
        (queue, scheduler)
    }

    #[test]
    fn schedule_one() {
        let (queue, scheduler) = fixture();
        let task1 = TestTask::new(&scheduler);
        scheduler.schedule_operation(task1.operation());
        queue.run_until_idle();
        assert_eq!(1, task1.callback_count());
    }

    #[test]
    fn scheduled_operations() {
        let (queue, scheduler) = fixture();
        let task1 = TestTask::new(&scheduler);
        scheduler.schedule_operation(task1.operation());
        assert!(scheduler.scheduled_operations());
        queue.run_until_idle();
        assert_eq!(1, task1.callback_count());
        assert!(scheduler.scheduled_operations());
        task1.done();
        assert!(!scheduler.scheduled_operations());
    }

    #[test]
    fn schedule_two_exclusive() {
        let (queue, scheduler) = fixture();
        let task1 = TestTask::new(&scheduler);
        let task2 = TestTask::new(&scheduler);
        scheduler.schedule_operation(task1.operation());
        scheduler.schedule_operation(task2.operation());
        // Should only run the first exclusive op.
        queue.run_until_idle();
        assert_eq!(1, task1.callback_count());
        assert_eq!(0, task2.callback_count());
        // Should run the second exclusive op after the first completes.
        task1.done();
        assert!(scheduler.scheduled_operations());
        queue.run_until_idle();
        assert_eq!(1, task1.callback_count());
        assert_eq!(1, task2.callback_count());
    }
}
