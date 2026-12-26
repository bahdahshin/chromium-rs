// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/quota/quota_task.h` and `quota_task.cc`.
//!
//! In C++ a `QuotaTask` is deleted by `DeleteSoon`, and an observer aborts the
//! tasks that are still running when it is destroyed. Here a task is an `Rc`.
//! The observer keeps `Weak` references to its running tasks, and each task
//! keeps a `Weak` reference to its observer. The task that `delete_soon` posts
//! holds an `Rc` until it runs.
//!
//! The C++ subclass is the type parameter `B`, a [`QuotaTaskBehavior`] that is
//! kept in the task.
//!
//! The C++ "current default" task runner is passed to [`QuotaTask::new`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::task::TaskQueue;

/// The part of `base::SingleThreadTaskRunner` that the quota tasks use.
pub trait SingleThreadTaskRunner {
    /// `BelongsToCurrentThread`.
    fn belongs_to_current_thread(&self) -> bool;

    /// `PostTask`: runs `task` later, on this runner.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

impl SingleThreadTaskRunner for TaskQueue {
    /// A `TaskQueue` is not `Send`, so it only runs on the thread that made it.
    fn belongs_to_current_thread(&self) -> bool {
        true
    }

    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.post(task);
    }
}

/// The virtual methods of `storage::QuotaTask` that a subclass gives.
pub trait QuotaTaskBehavior: Sized {
    /// `Run`: the task body. It is called by [`QuotaTask::start`], and may call
    /// [`QuotaTask::call_completed`] at once.
    fn run(&self, task: &QuotaTask<Self>);

    /// `Completed`: called on the original task runner, when the task is complete.
    fn completed(&self);

    /// `Aborted`: called when the observer goes away while the task runs.
    fn aborted(&self) {}
}

/// What an observer needs from a running task, to abort it.
pub trait AbortableQuotaTask {
    /// `Abort`: forgets the observer, and calls `Aborted`.
    fn abort(&self);
}

/// Unique IDs of the tasks, so that the observer can find each one.
static NEXT_TASK_ID: AtomicU64 = AtomicU64::new(1);

/// `storage::QuotaTask`: a task that runs with an observer, and that is complete
/// when it calls [`QuotaTask::call_completed`].
pub struct QuotaTask<B: QuotaTaskBehavior> {
    id: u64,
    observer: RefCell<Option<Weak<QuotaTaskObserver>>>,
    original_task_runner: Rc<dyn SingleThreadTaskRunner>,
    delete_scheduled: Cell<bool>,
    behavior: B,
}

impl<B: QuotaTaskBehavior + 'static> QuotaTask<B> {
    /// `QuotaTask(observer)`: a task of `observer`, that runs on
    /// `original_task_runner`. The C++ `CHECK` that the observer is not null is not
    /// needed, because `observer` is a reference.
    pub fn new(
        observer: &Rc<QuotaTaskObserver>,
        original_task_runner: Rc<dyn SingleThreadTaskRunner>,
        behavior: B,
    ) -> Rc<Self> {
        Rc::new(Self {
            id: NEXT_TASK_ID.fetch_add(1, Ordering::Relaxed),
            observer: RefCell::new(Some(Rc::downgrade(observer))),
            original_task_runner,
            delete_scheduled: Cell::new(false),
            behavior,
        })
    }

    /// `observer()`: the observer, or `None` after the task was aborted.
    pub fn observer(&self) -> Option<Rc<QuotaTaskObserver>> {
        self.observer.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `Start`: registers the task with its observer, and runs it.
    ///
    /// # Panics
    ///
    /// If the task was aborted. This is a `CHECK` in C++.
    pub fn start(self: &Rc<Self>) {
        let Some(observer) = self.observer() else {
            panic!("QuotaTask started after it was aborted");
        };
        let this: Weak<Self> = Rc::downgrade(self);
        let task: Weak<dyn AbortableQuotaTask> = this;
        observer.register_task(self.id, task);
        self.behavior.run(self);
    }

    /// `CallCompleted`: unregisters the task and calls `Completed`. Does nothing
    /// if the task was aborted.
    ///
    /// # Panics
    ///
    /// If the observer does not have the task. This is a `CHECK` in C++.
    pub fn call_completed(&self) {
        debug_assert!(self.original_task_runner.belongs_to_current_thread());
        if let Some(observer) = self.observer() {
            observer.unregister_task(self.id);
            self.behavior.completed();
        }
    }

    /// `DeleteSoon`: keeps the task until the runner runs a task that drops it.
    /// Calling this again does nothing.
    pub fn delete_soon(self: &Rc<Self>) {
        debug_assert!(self.original_task_runner.belongs_to_current_thread());
        if self.delete_scheduled.replace(true) {
            return;
        }
        let keep_alive = Rc::clone(self);
        self.original_task_runner
            .post_task(Box::new(move || drop(keep_alive)));
    }
}

impl<B: QuotaTaskBehavior + 'static> AbortableQuotaTask for QuotaTask<B> {
    /// `Abort`: forgets the observer, and calls `Aborted`.
    fn abort(&self) {
        debug_assert!(self.original_task_runner.belongs_to_current_thread());
        *self.observer.borrow_mut() = None;
        self.behavior.aborted();
    }
}

/// `storage::QuotaTaskObserver`: the observer of quota tasks. When it is dropped,
/// the tasks that are still running are aborted.
#[derive(Default)]
pub struct QuotaTaskObserver {
    running_quota_tasks: RefCell<BTreeMap<u64, Weak<dyn AbortableQuotaTask>>>,
}

impl QuotaTaskObserver {
    /// `RegisterTask`: adds `task`, which has the ID `id`, to the running tasks.
    pub fn register_task(&self, id: u64, task: Weak<dyn AbortableQuotaTask>) {
        self.running_quota_tasks.borrow_mut().insert(id, task);
    }

    /// `UnregisterTask`: removes the task with the ID `id`.
    ///
    /// # Panics
    ///
    /// If the task is not running. This is a `CHECK` in C++.
    pub fn unregister_task(&self, id: u64) {
        let removed = self.running_quota_tasks.borrow_mut().remove(&id);
        assert!(removed.is_some(), "UnregisterTask: the task is not running");
    }
}

impl Drop for QuotaTaskObserver {
    /// `~QuotaTaskObserver`: aborts the tasks that are still running. The map is
    /// taken out first, so that no borrow is held while a task's `Aborted` runs.
    fn drop(&mut self) {
        let tasks = std::mem::take(self.running_quota_tasks.get_mut());
        for task in tasks.into_values() {
            if let Some(task) = task.upgrade() {
                task.abort();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keeps the posted tasks until the test runs them.
    #[derive(Default)]
    struct FakeRunner {
        tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl SingleThreadTaskRunner for FakeRunner {
        fn belongs_to_current_thread(&self) -> bool {
            true
        }

        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push(task);
        }
    }

    impl FakeRunner {
        fn pending(&self) -> usize {
            self.tasks.borrow().len()
        }

        fn run_all(&self) {
            loop {
                let task = self.tasks.borrow_mut().pop();
                match task {
                    Some(task) => task(),
                    None => break,
                }
            }
        }
    }

    /// Records what happens to the task in `log`.
    struct Recorder {
        log: Rc<RefCell<Vec<&'static str>>>,
        complete_in_run: bool,
    }

    impl QuotaTaskBehavior for Recorder {
        fn run(&self, task: &QuotaTask<Self>) {
            self.log.borrow_mut().push("run");
            if self.complete_in_run {
                task.call_completed();
            }
        }

        fn completed(&self) {
            self.log.borrow_mut().push("completed");
        }

        fn aborted(&self) {
            self.log.borrow_mut().push("aborted");
        }
    }

    fn recorder(log: &Rc<RefCell<Vec<&'static str>>>, complete_in_run: bool) -> Recorder {
        Recorder {
            log: Rc::clone(log),
            complete_in_run,
        }
    }

    #[test]
    fn start_runs_the_body_and_completion_is_reported() {
        let observer = Rc::new(QuotaTaskObserver::default());
        let runner: Rc<dyn SingleThreadTaskRunner> = Rc::new(FakeRunner::default());
        let log = Rc::new(RefCell::new(Vec::new()));
        let task = QuotaTask::new(&observer, runner, recorder(&log, false));
        task.start();
        assert_eq!(log.borrow().as_slice(), ["run"]);
        task.call_completed();
        assert_eq!(log.borrow().as_slice(), ["run", "completed"]);
        assert!(task.observer().is_some());
    }

    #[test]
    fn completing_in_run_is_allowed() {
        let observer = Rc::new(QuotaTaskObserver::default());
        let runner: Rc<dyn SingleThreadTaskRunner> = Rc::new(FakeRunner::default());
        let log = Rc::new(RefCell::new(Vec::new()));
        let task = QuotaTask::new(&observer, runner, recorder(&log, true));
        task.start();
        assert_eq!(log.borrow().as_slice(), ["run", "completed"]);
        // The task is no longer running, so dropping the observer aborts nothing.
        drop(observer);
        assert_eq!(log.borrow().as_slice(), ["run", "completed"]);
    }

    #[test]
    fn dropping_the_observer_aborts_running_tasks() {
        let observer = Rc::new(QuotaTaskObserver::default());
        let runner: Rc<dyn SingleThreadTaskRunner> = Rc::new(FakeRunner::default());
        let log = Rc::new(RefCell::new(Vec::new()));
        let task = QuotaTask::new(&observer, runner, recorder(&log, false));
        task.start();
        drop(observer);
        assert_eq!(log.borrow().as_slice(), ["run", "aborted"]);
        assert!(task.observer().is_none());
        // Completing an aborted task does nothing.
        task.call_completed();
        assert_eq!(log.borrow().as_slice(), ["run", "aborted"]);
    }

    #[test]
    #[should_panic(expected = "QuotaTask started after it was aborted")]
    fn start_after_abort_panics() {
        let observer = Rc::new(QuotaTaskObserver::default());
        let runner: Rc<dyn SingleThreadTaskRunner> = Rc::new(FakeRunner::default());
        let log = Rc::new(RefCell::new(Vec::new()));
        let task = QuotaTask::new(&observer, runner, recorder(&log, false));
        drop(observer);
        task.start();
    }

    #[test]
    fn delete_soon_posts_once_and_keeps_the_task_alive() {
        let observer = Rc::new(QuotaTaskObserver::default());
        let runner = Rc::new(FakeRunner::default());
        let log = Rc::new(RefCell::new(Vec::new()));
        let task = QuotaTask::new(
            &observer,
            Rc::clone(&runner) as Rc<dyn SingleThreadTaskRunner>,
            recorder(&log, false),
        );
        let weak = Rc::downgrade(&task);
        task.delete_soon();
        task.delete_soon();
        assert_eq!(runner.pending(), 1);
        drop(task);
        assert!(weak.upgrade().is_some());
        runner.run_all();
        assert!(weak.upgrade().is_none());
    }

    #[test]
    #[should_panic(expected = "UnregisterTask: the task is not running")]
    fn unregister_unknown_task_panics() {
        let observer = QuotaTaskObserver::default();
        observer.unregister_task(42);
    }
}
