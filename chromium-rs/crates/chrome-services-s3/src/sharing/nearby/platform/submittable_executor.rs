// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/submittable_executor.{h,cc}`.
//!
//! The executor posts runnables to a task runner, and counts the ones that are
//! not complete. The destructor waits until all of them are complete.
//!
//! The C++ `scoped_refptr<base::TaskRunner>` is the [`TaskRunner`] trait, which
//! the caller supplies. `PostTask` returns whether the task was accepted.
//!
//! `ScopedBlockingCall` and `ScopedAllowBaseSyncPrimitives` are scheduling
//! hints of Chromium's thread pool, and they are not ported.
//!
//! The C++ posts `base::Unretained(this)`. Here the posted task holds an `Arc`
//! to the state shared with the executor, so the task never refers to a freed
//! object. The destructor waits for the tasks anyway.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// `api::SubmittableExecutor::Runnable`.
pub type Runnable = Box<dyn FnOnce() + Send + 'static>;

/// `base::TaskRunner`: the one call that this class makes.
pub trait TaskRunner: Send + Sync {
    /// `PostTask(FROM_HERE, task)`. Returns false when the task was not
    /// accepted.
    fn post_task(&self, task: Box<dyn FnOnce() + Send + 'static>) -> bool;
}

/// The variables that `lock_` guards in C++, and the event that replaces
/// `last_task_completed_`.
#[derive(Debug, Default)]
struct State {
    /// `num_incomplete_tasks_`: tasks that were posted and have not finished.
    num_incomplete_tasks: i32,
    /// `is_shut_down_`.
    is_shut_down: bool,
    /// Set when the last task has completed after shutdown, or when the
    /// destructor finds no task pending. The C++ WaitableEvent stays signaled.
    last_task_completed: bool,
}

/// State shared with the posted tasks.
#[derive(Debug, Default)]
struct Shared {
    /// `lock_` with its variables.
    state: Mutex<State>,
    /// Signalled with `last_task_completed`.
    completed: Condvar,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `nearby::chrome::SubmittableExecutor`.
pub struct SubmittableExecutor {
    /// The state that the posted tasks use.
    shared: Arc<Shared>,
    /// `task_runner_`.
    task_runner: Arc<dyn TaskRunner>,
}

impl SubmittableExecutor {
    /// `SubmittableExecutor(task_runner)`.
    pub fn new(task_runner: Arc<dyn TaskRunner>) -> Self {
        Self {
            shared: Arc::new(Shared::default()),
            task_runner,
        }
    }

    /// `DoSubmit()`. Posts `runnable` and returns true at once. Returns false,
    /// without posting, once `shutdown` has been called.
    pub fn do_submit(&self, runnable: Runnable) -> bool {
        let mut state = self.shared.state();
        if state.is_shut_down {
            return false;
        }
        state.num_incomplete_tasks += 1;
        // As in C++, the count is not reduced when the runner refuses the task.
        self.task_runner.post_task(self.task(runnable))
    }

    /// `Execute()`. Posts `runnable` and returns at once. Does nothing once
    /// `shutdown` has been called.
    pub fn execute(&self, runnable: Runnable) {
        let mut state = self.shared.state();
        if state.is_shut_down {
            return;
        }
        state.num_incomplete_tasks += 1;
        self.task_runner.post_task(self.task(runnable));
    }

    /// `Shutdown()`. Stops `do_submit` and `execute` from posting new tasks.
    /// Tasks that were already posted complete normally.
    pub fn shutdown(&self) {
        self.shared.state().is_shut_down = true;
    }

    /// The task that runs `runnable`, then reports its completion.
    fn task(&self, runnable: Runnable) -> Box<dyn FnOnce() + Send + 'static> {
        let shared = Arc::clone(&self.shared);
        Box::new(move || run_task(&shared, runnable))
    }
}

/// `RunTask()`: runs `runnable`, outside the lock, then reports its completion.
fn run_task(shared: &Shared, runnable: Runnable) {
    runnable();
    let mut state = shared.state();
    assert!(
        state.num_incomplete_tasks >= 1,
        "CHECK_GE(num_incomplete_tasks_, 1)"
    );
    state.num_incomplete_tasks -= 1;
    if state.num_incomplete_tasks == 0 && state.is_shut_down {
        state.last_task_completed = true;
        shared.completed.notify_all();
    }
}

impl Drop for SubmittableExecutor {
    /// Waits until all the posted tasks have completed.
    fn drop(&mut self) {
        {
            let mut state = self.shared.state();
            state.is_shut_down = true;
            if state.num_incomplete_tasks == 0 {
                state.last_task_completed = true;
            }
        }
        // Block until all pending tasks are finished.
        let mut state = self.shared.state();
        while !state.last_task_completed {
            state = self
                .shared
                .completed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        // The count is checked with the lock held, so that `run_task` has
        // returned.
        assert_eq!(
            state.num_incomplete_tasks, 0,
            "CHECK_EQ(num_incomplete_tasks_, 0)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::thread;

    /// A task runner that runs each task on a new thread, or refuses tasks.
    struct ThreadRunner {
        accept: bool,
        posted: AtomicUsize,
    }

    impl TaskRunner for ThreadRunner {
        fn post_task(&self, task: Box<dyn FnOnce() + Send + 'static>) -> bool {
            self.posted.fetch_add(1, Ordering::SeqCst);
            if self.accept {
                thread::spawn(task);
            }
            self.accept
        }
    }

    fn runner(accept: bool) -> Arc<ThreadRunner> {
        Arc::new(ThreadRunner {
            accept,
            posted: AtomicUsize::new(0),
        })
    }

    #[test]
    fn execute_runs_the_task_and_drop_waits_for_it() {
        let (tx, rx) = mpsc::channel();
        let executor = SubmittableExecutor::new(runner(true));
        executor.execute(Box::new(move || {
            thread::sleep(std::time::Duration::from_millis(20));
            let _ = tx.send(7);
        }));
        drop(executor);
        // The destructor waited, so the task has sent its value.
        assert_eq!(rx.try_recv(), Ok(7));
    }

    #[test]
    fn do_submit_returns_false_after_shutdown() {
        let task_runner = runner(true);
        let executor = SubmittableExecutor::new(Arc::clone(&task_runner) as Arc<dyn TaskRunner>);
        executor.shutdown();
        assert!(!executor.do_submit(Box::new(|| {})));
        executor.execute(Box::new(|| {}));
        assert_eq!(task_runner.posted.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn do_submit_returns_the_result_of_the_runner() {
        let task_runner = runner(true);
        let executor = SubmittableExecutor::new(Arc::clone(&task_runner) as Arc<dyn TaskRunner>);
        assert!(executor.do_submit(Box::new(|| {})));
        assert_eq!(task_runner.posted.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn drop_with_no_tasks_returns_at_once() {
        let executor = SubmittableExecutor::new(runner(true));
        drop(executor);
    }
}
