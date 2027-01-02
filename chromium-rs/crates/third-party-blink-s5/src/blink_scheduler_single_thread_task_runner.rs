// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `platform/scheduler/common/blink_scheduler_single_thread_task_runner.h`
//! and `.cc`.
//!
//! `base::SingleThreadTaskRunner` and `base::Location` are not in any crate.
//! This file has the small parts that the wrapper needs: the trait with the
//! posting calls, a location, the delay policy and the handle of a cancelable
//! task. A posted task is a `Box<dyn FnOnce()>`. Dropping a task that was
//! never run drops what it captured, as destroying a `base::OnceClosure` does.

use std::rc::Rc;

use chromium_base::time::{TimeDelta, TimeTicks};

/// `base::Location`: where a task was posted from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub file_name: &'static str,
    pub line_number: u32,
}

impl Location {
    pub const fn new(file_name: &'static str, line_number: u32) -> Self {
        Self {
            file_name,
            line_number,
        }
    }
}

/// `FROM_HERE`: the location of the macro's call site.
#[macro_export]
macro_rules! from_here {
    () => {
        $crate::blink_scheduler_single_thread_task_runner::Location::new(file!(), line!())
    };
}

/// `base::subtle::DelayPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelayPolicy {
    FlexibleNoSooner,
    Precise,
}

/// `base::DelayedTaskHandle`: cancels a delayed task that has not run yet. The
/// runner that made the handle supplies the cancel function.
pub struct DelayedTaskHandle {
    cancel: Option<Box<dyn FnOnce() -> bool>>,
}

impl DelayedTaskHandle {
    /// Makes a handle from the runner's cancel function.
    pub fn new(cancel: Box<dyn FnOnce() -> bool>) -> Self {
        Self {
            cancel: Some(cancel),
        }
    }

    /// Whether the handle can still cancel its task.
    pub fn is_valid(&self) -> bool {
        self.cancel.is_some()
    }

    /// Cancels the task. Returns false when the handle has no task left.
    pub fn cancel_task(&mut self) -> bool {
        match self.cancel.take() {
            Some(cancel) => cancel(),
            None => false,
        }
    }
}

/// A task, as posted to a runner.
pub type Task = Box<dyn FnOnce()>;

/// The calls of `base::SingleThreadTaskRunner` that the wrapper uses.
pub trait SingleThreadTaskRunner {
    /// `PostDelayedTask`.
    fn post_delayed_task(&self, from_here: Location, task: Task, delay: TimeDelta) -> bool;

    /// `PostNonNestableDelayedTask`.
    fn post_non_nestable_delayed_task(
        &self,
        from_here: Location,
        task: Task,
        delay: TimeDelta,
    ) -> bool;

    /// `PostNonNestableTask`: a non-nestable task with no delay.
    fn post_non_nestable_task(&self, from_here: Location, task: Task) -> bool {
        self.post_non_nestable_delayed_task(from_here, task, TimeDelta::default())
    }

    /// `PostCancelableDelayedTask`.
    fn post_cancelable_delayed_task(
        &self,
        from_here: Location,
        task: Task,
        delay: TimeDelta,
    ) -> DelayedTaskHandle;

    /// `PostCancelableDelayedTaskAt`.
    fn post_cancelable_delayed_task_at(
        &self,
        from_here: Location,
        task: Task,
        delayed_run_time: TimeTicks,
        delay_policy: DelayPolicy,
    ) -> DelayedTaskHandle;

    /// `PostDelayedTaskAt`.
    fn post_delayed_task_at(
        &self,
        from_here: Location,
        task: Task,
        delayed_run_time: TimeTicks,
        delay_policy: DelayPolicy,
    ) -> bool;

    /// `RunsTasksInCurrentSequence`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `BelongsToCurrentThread`.
    fn belongs_to_current_thread(&self) -> bool;

    /// `DeleteOrReleaseSoonInternal`: runs `deleter` on this runner, later if
    /// possible. The deleter owns the object to delete.
    fn delete_or_release_soon_internal(&self, from_here: Location, deleter: Task) -> bool;

    /// `DeleteSoon`: deletes `object` on this runner. A null object has
    /// nothing to delete.
    fn delete_soon<T: 'static>(&self, from_here: Location, object: Option<Box<T>>) -> bool
    where
        Self: Sized,
    {
        match object {
            None => true,
            Some(object) => {
                self.delete_or_release_soon_internal(from_here, Box::new(move || drop(object)))
            }
        }
    }
}

/// `BlinkSchedulerSingleThreadTaskRunner`: a task runner that forwards all
/// posting to `outer`, and deletes objects on `outer`, or on the backup
/// runner when `outer` has shut down.
pub struct BlinkSchedulerSingleThreadTaskRunner {
    outer: Rc<dyn SingleThreadTaskRunner>,
    /// The backup for delete and release tasks, used when `outer`'s task
    /// queue has already shut down. It may be absent.
    thread_task_runner: Option<Rc<dyn SingleThreadTaskRunner>>,
}

impl BlinkSchedulerSingleThreadTaskRunner {
    /// `wrapped_task_runner` is the runner for all tasks.
    /// `thread_task_runner` is used to schedule deleter tasks if
    /// `wrapped_task_runner`'s task queue is already shut down.
    pub fn new(
        wrapped_task_runner: Rc<dyn SingleThreadTaskRunner>,
        thread_task_runner: Option<Rc<dyn SingleThreadTaskRunner>>,
    ) -> Self {
        Self {
            outer: wrapped_task_runner,
            thread_task_runner,
        }
    }
}

impl SingleThreadTaskRunner for BlinkSchedulerSingleThreadTaskRunner {
    fn post_delayed_task(&self, from_here: Location, task: Task, delay: TimeDelta) -> bool {
        self.outer.post_delayed_task(from_here, task, delay)
    }

    fn post_non_nestable_delayed_task(
        &self,
        from_here: Location,
        task: Task,
        delay: TimeDelta,
    ) -> bool {
        self.outer
            .post_non_nestable_delayed_task(from_here, task, delay)
    }

    fn post_cancelable_delayed_task(
        &self,
        from_here: Location,
        task: Task,
        delay: TimeDelta,
    ) -> DelayedTaskHandle {
        self.outer
            .post_cancelable_delayed_task(from_here, task, delay)
    }

    fn post_cancelable_delayed_task_at(
        &self,
        from_here: Location,
        task: Task,
        delayed_run_time: TimeTicks,
        delay_policy: DelayPolicy,
    ) -> DelayedTaskHandle {
        self.outer
            .post_cancelable_delayed_task_at(from_here, task, delayed_run_time, delay_policy)
    }

    fn post_delayed_task_at(
        &self,
        from_here: Location,
        task: Task,
        delayed_run_time: TimeTicks,
        delay_policy: DelayPolicy,
    ) -> bool {
        self.outer
            .post_delayed_task_at(from_here, task, delayed_run_time, delay_policy)
    }

    fn runs_tasks_in_current_sequence(&self) -> bool {
        self.outer.runs_tasks_in_current_sequence()
    }

    fn belongs_to_current_thread(&self) -> bool {
        self.outer.belongs_to_current_thread()
    }

    /// Always returns true, even if the object is leaked because the deleter
    /// task could not be posted.
    fn delete_or_release_soon_internal(&self, from_here: Location, deleter: Task) -> bool {
        delete_or_release_soon_impl(
            from_here,
            deleter,
            Rc::clone(&self.outer),
            self.thread_task_runner.clone(),
        );
        true
    }
}

/// `DeleteHelper`: holds the deleter of one object until it runs. If it is
/// destroyed without running, which happens when the task was dropped by a
/// shut-down queue or a failed post, it retries on the fallback runner, or
/// deletes now, or leaks the object.
struct DeleteHelper {
    from_here: Location,
    deleter: Option<Task>,
    preferred_task_runner: Rc<dyn SingleThreadTaskRunner>,
    fallback_task_runner: Option<Rc<dyn SingleThreadTaskRunner>>,
}

impl DeleteHelper {
    fn new(
        from_here: Location,
        deleter: Task,
        preferred_task_runner: Rc<dyn SingleThreadTaskRunner>,
        fallback_task_runner: Option<Rc<dyn SingleThreadTaskRunner>>,
    ) -> Self {
        Self {
            from_here,
            deleter: Some(deleter),
            preferred_task_runner,
            fallback_task_runner,
        }
    }

    /// `Delete`: deletes the object. Only the first call has an effect.
    fn run_delete(&mut self) {
        if let Some(deleter) = self.deleter.take() {
            deleter();
        }
    }
}

impl Drop for DeleteHelper {
    fn drop(&mut self) {
        // The deleter was not run. Without the deleter there is nothing to
        // run, so the object is kept or leaked, as in the C++.
        let Some(deleter) = self.deleter.take() else {
            return;
        };
        // The deleter task is being destroyed without running, which happens
        // if the task queue is shut down after queuing the task, or if posting
        // it failed. Use the fallback runner if there is one, otherwise delete
        // now if the preferred runner belongs to this thread.
        if let Some(fallback) = self.fallback_task_runner.take() {
            delete_or_release_soon_impl(self.from_here, deleter, fallback, None);
        } else if self.preferred_task_runner.belongs_to_current_thread() {
            deleter();
        } else {
            // The deleter task could not be posted to the intended thread, so
            // the only safe thing to do is to leak the object.
            std::mem::forget(deleter);
        }
    }
}

/// `DeleteOrReleaseSoonImpl`: posts a task that runs `deleter` on the
/// preferred runner.
fn delete_or_release_soon_impl(
    from_here: Location,
    deleter: Task,
    preferred_task_runner: Rc<dyn SingleThreadTaskRunner>,
    fallback_task_runner: Option<Rc<dyn SingleThreadTaskRunner>>,
) {
    let delete_helper = DeleteHelper::new(
        from_here,
        deleter,
        Rc::clone(&preferred_task_runner),
        fallback_task_runner,
    );
    // If the task is dropped without running, the helper is dropped with it.
    let task: Task = Box::new(move || {
        let mut delete_helper = delete_helper;
        delete_helper.run_delete();
    });
    preferred_task_runner.post_non_nestable_task(from_here, task);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    /// A task queue for the tests. Tasks run in `run_until_idle`. Delays are
    /// not modelled: every task is ready to run. Shutting the queue down drops
    /// the pending tasks and makes later posts fail, as a shut-down queue does.
    struct FakeTaskQueue {
        tasks: RefCell<VecDeque<Task>>,
        shut_down: Cell<bool>,
        on_current_thread: bool,
    }

    impl FakeTaskQueue {
        fn new(on_current_thread: bool) -> Rc<Self> {
            Rc::new(Self {
                tasks: RefCell::new(VecDeque::new()),
                shut_down: Cell::new(false),
                on_current_thread,
            })
        }

        fn shut_down(&self) {
            self.shut_down.set(true);
            // Drop the tasks outside the borrow: dropping a task can post.
            let pending = std::mem::take(&mut *self.tasks.borrow_mut());
            drop(pending);
        }

        fn run_until_idle(&self) {
            loop {
                let task = self.tasks.borrow_mut().pop_front();
                match task {
                    Some(task) => task(),
                    None => break,
                }
            }
        }

        fn post(&self, task: Task) -> bool {
            if self.shut_down.get() {
                // The task is dropped here, as a rejected post drops it.
                return false;
            }
            self.tasks.borrow_mut().push_back(task);
            true
        }
    }

    impl SingleThreadTaskRunner for FakeTaskQueue {
        fn post_delayed_task(&self, _from_here: Location, task: Task, _delay: TimeDelta) -> bool {
            self.post(task)
        }

        fn post_non_nestable_delayed_task(
            &self,
            _from_here: Location,
            task: Task,
            _delay: TimeDelta,
        ) -> bool {
            self.post(task)
        }

        fn post_cancelable_delayed_task(
            &self,
            _from_here: Location,
            task: Task,
            _delay: TimeDelta,
        ) -> DelayedTaskHandle {
            let posted = self.post(task);
            DelayedTaskHandle::new(Box::new(move || posted))
        }

        fn post_cancelable_delayed_task_at(
            &self,
            _from_here: Location,
            task: Task,
            _delayed_run_time: TimeTicks,
            _delay_policy: DelayPolicy,
        ) -> DelayedTaskHandle {
            let posted = self.post(task);
            DelayedTaskHandle::new(Box::new(move || posted))
        }

        fn post_delayed_task_at(
            &self,
            _from_here: Location,
            task: Task,
            _delayed_run_time: TimeTicks,
            _delay_policy: DelayPolicy,
        ) -> bool {
            self.post(task)
        }

        fn runs_tasks_in_current_sequence(&self) -> bool {
            self.on_current_thread
        }

        fn belongs_to_current_thread(&self) -> bool {
            self.on_current_thread
        }

        fn delete_or_release_soon_internal(&self, from_here: Location, deleter: Task) -> bool {
            self.post_non_nestable_task(from_here, deleter)
        }
    }

    /// A test object that counts its destruction.
    struct TestObject {
        counter: Rc<Cell<usize>>,
    }

    impl Drop for TestObject {
        fn drop(&mut self) {
            self.counter.set(self.counter.get() + 1);
        }
    }

    fn test_location() -> Location {
        from_here!()
    }

    /// The fixture: the test queue and the backup queue.
    struct Fixture {
        test_queue: Rc<FakeTaskQueue>,
        backup_queue: Rc<FakeTaskQueue>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                test_queue: FakeTaskQueue::new(true),
                backup_queue: FakeTaskQueue::new(true),
            }
        }

        fn test_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
            Rc::clone(&self.test_queue) as Rc<dyn SingleThreadTaskRunner>
        }

        fn backup_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
            Rc::clone(&self.backup_queue) as Rc<dyn SingleThreadTaskRunner>
        }
    }

    #[test]
    fn target_task_runner_only() {
        let fixture = Fixture::new();
        let task_runner = BlinkSchedulerSingleThreadTaskRunner::new(fixture.test_runner(), None);
        let counter = Rc::new(Cell::new(0));
        let test_object = Box::new(TestObject {
            counter: Rc::clone(&counter),
        });
        let result = task_runner.delete_soon(test_location(), Some(test_object));
        assert!(result);
        fixture.test_queue.run_until_idle();
        assert_eq!(counter.get(), 1);
    }

    #[test]
    fn target_task_runner_only_shut_down_after_posting() {
        let fixture = Fixture::new();
        let task_runner = BlinkSchedulerSingleThreadTaskRunner::new(fixture.test_runner(), None);
        let counter = Rc::new(Cell::new(0));
        let test_object = Box::new(TestObject {
            counter: Rc::clone(&counter),
        });
        let result = task_runner.delete_soon(test_location(), Some(test_object));
        assert!(result);
        fixture.test_queue.shut_down();
        assert_eq!(counter.get(), 1);
    }

    #[test]
    fn backup_task_runner() {
        let fixture = Fixture::new();
        let task_runner = BlinkSchedulerSingleThreadTaskRunner::new(
            fixture.test_runner(),
            Some(fixture.backup_runner()),
        );
        let counter = Rc::new(Cell::new(0));
        let test_object = Box::new(TestObject {
            counter: Rc::clone(&counter),
        });
        fixture.test_queue.shut_down();
        let result = task_runner.delete_soon(test_location(), Some(test_object));
        assert!(result);
        fixture.backup_queue.run_until_idle();
        assert_eq!(counter.get(), 1);
    }

    #[test]
    fn backup_task_runner_shut_down_after_posting() {
        let fixture = Fixture::new();
        let task_runner = BlinkSchedulerSingleThreadTaskRunner::new(
            fixture.test_runner(),
            Some(fixture.backup_runner()),
        );
        let counter = Rc::new(Cell::new(0));
        let test_object = Box::new(TestObject {
            counter: Rc::clone(&counter),
        });
        fixture.test_queue.shut_down();
        let result = task_runner.delete_soon(test_location(), Some(test_object));
        assert!(result);
        fixture.backup_queue.shut_down();
        assert_eq!(counter.get(), 1);
    }

    #[test]
    fn synchronous_delete_after_shutdown_on_same_thread() {
        let fixture = Fixture::new();
        let task_runner = BlinkSchedulerSingleThreadTaskRunner::new(
            fixture.test_runner(),
            Some(fixture.backup_runner()),
        );
        fixture.test_queue.shut_down();
        fixture.backup_queue.shut_down();
        let counter = Rc::new(Cell::new(0));
        let test_object = Box::new(TestObject {
            counter: Rc::clone(&counter),
        });
        let result = task_runner.delete_soon(test_location(), Some(test_object));
        assert!(result);
        assert_eq!(counter.get(), 1);
    }

    #[test]
    fn posting_to_shut_down_thread_leaks_object() {
        // The thread that the runner belongs to has gone, so the deleter can
        // neither run there nor be run here: the object is leaked.
        let thread_queue = FakeTaskQueue::new(false);
        let thread_task_runner = BlinkSchedulerSingleThreadTaskRunner::new(
            Rc::clone(&thread_queue) as Rc<dyn SingleThreadTaskRunner>,
            None,
        );
        thread_queue.shut_down();
        let counter = Rc::new(Cell::new(0));
        let test_object = Box::new(TestObject {
            counter: Rc::clone(&counter),
        });
        let result = thread_task_runner.delete_soon(test_location(), Some(test_object));
        // This should always return true.
        assert!(result);
        assert_eq!(counter.get(), 0);
    }

    #[test]
    fn delete_soon_of_null_object_does_nothing() {
        let fixture = Fixture::new();
        let task_runner = BlinkSchedulerSingleThreadTaskRunner::new(fixture.test_runner(), None);
        let none: Option<Box<TestObject>> = None;
        assert!(task_runner.delete_soon(test_location(), none));
        fixture.test_queue.run_until_idle();
    }
}
