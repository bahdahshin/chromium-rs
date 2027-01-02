// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/common/download_task_runner.h`, with the
//! bodies of `components/download/internal/common/download_task_runner.cc`,
//! which holds the globals that the header declares.
//!
//! `base::SequencedTaskRunner` takes closures that are not `Send`. The runners
//! here run their tasks on a worker thread, and the replies of the background
//! file code come back to their owner, so the tasks are `Send`: the
//! [`SequencedTaskRunner`] trait posts `Send` closures. The runner of the
//! download code is a [`WorkerSequence`], which is created on first use, as the
//! C++ lazy thread pool runner is.

use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;

/// A task that runs on the thread of its runner. `Send`, since it is posted
/// from another thread.
pub type Task = Box<dyn FnOnce() + Send + 'static>;

/// `base::SequencedTaskRunner`: runs tasks one at a time, in the order they
/// were posted.
pub trait SequencedTaskRunner: Send + Sync {
    /// `PostTask`. Returns false, and drops the task, if the runner has
    /// stopped and cannot run it.
    fn post_task(&self, task: Task) -> bool;
}

/// `base::SingleThreadTaskRunner`: a sequence that runs on one thread.
pub trait SingleThreadTaskRunner: SequencedTaskRunner {}

/// A sequence on a worker thread. The thread runs the posted tasks in order,
/// until the last handle to the sequence is dropped and the queue is empty.
pub struct WorkerSequence {
    sender: Mutex<mpsc::Sender<Task>>,
}

impl WorkerSequence {
    /// Starts the worker thread. If the thread cannot be started, the runner
    /// refuses every task, as a stopped runner does.
    pub fn new() -> Arc<Self> {
        let (sender, receiver) = mpsc::channel::<Task>();
        // If the thread does not start, the closure is dropped with the
        // receiver, and `post_task` then fails.
        let _ = thread::Builder::new()
            .name("download-sequence".to_string())
            .spawn(move || {
                while let Ok(task) = receiver.recv() {
                    task();
                }
            });
        Arc::new(Self {
            sender: Mutex::new(sender),
        })
    }
}

impl SequencedTaskRunner for WorkerSequence {
    fn post_task(&self, task: Task) -> bool {
        lock(&self.sender).send(task).is_ok()
    }
}

impl SingleThreadTaskRunner for WorkerSequence {}

/// The lock of the globals. A poisoned lock is used as it is: the globals hold
/// plain values, which a panic cannot leave half-written.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `g_download_task_runner`: the lazily created runner of the download code.
static DOWNLOAD_TASK_RUNNER: OnceLock<Arc<WorkerSequence>> = OnceLock::new();

/// `g_io_task_runner`, with the lock of `GetIOTaskRunnerLock()`.
static IO_TASK_RUNNER: Mutex<Option<Arc<dyn SingleThreadTaskRunner>>> = Mutex::new(None);

/// `g_db_task_runner`.
static DB_TASK_RUNNER: Mutex<Option<Arc<dyn SequencedTaskRunner>>> = Mutex::new(None);

/// `GetDownloadTaskRunner()`: the runner used to save files and do other
/// blocking operations. The same runner is returned on every call.
pub fn get_download_task_runner() -> Arc<dyn SequencedTaskRunner> {
    let runner: Arc<WorkerSequence> = DOWNLOAD_TASK_RUNNER
        .get_or_init(WorkerSequence::new)
        .clone();
    runner
}

/// `SetIOTaskRunner()`: sets the runner used to perform network IO. Only the
/// first runner is kept: if one is already set, this does nothing.
pub fn set_io_task_runner(task_runner: Arc<dyn SingleThreadTaskRunner>) {
    let mut current = lock(&IO_TASK_RUNNER);
    if current.is_some() {
        return;
    }
    *current = Some(task_runner);
}

/// `GetIOTaskRunner()`: the runner used to perform network IO, if one is set.
pub fn get_io_task_runner() -> Option<Arc<dyn SingleThreadTaskRunner>> {
    lock(&IO_TASK_RUNNER).clone()
}

/// `ScopedIOTaskRunnerForTesting`: replaces the network IO runner for the
/// lifetime of this value, and restores the previous one (including none) on
/// drop.
pub struct ScopedIOTaskRunnerForTesting {
    previous_task_runner: Option<Arc<dyn SingleThreadTaskRunner>>,
}

impl ScopedIOTaskRunnerForTesting {
    /// Sets `task_runner`, which may be none, and keeps the previous runner.
    pub fn new(task_runner: Option<Arc<dyn SingleThreadTaskRunner>>) -> Self {
        let previous_task_runner = std::mem::replace(&mut *lock(&IO_TASK_RUNNER), task_runner);
        Self {
            previous_task_runner,
        }
    }
}

impl Drop for ScopedIOTaskRunnerForTesting {
    fn drop(&mut self) {
        let previous = self.previous_task_runner.take();
        // The runner that is replaced is dropped after the lock is released,
        // since its drop is code of the caller.
        let replaced = std::mem::replace(&mut *lock(&IO_TASK_RUNNER), previous);
        drop(replaced);
    }
}

/// `SetDownloadDBTaskRunnerForTesting()`: sets the runner of the download DB.
pub fn set_download_db_task_runner_for_testing(task_runner: Arc<dyn SequencedTaskRunner>) {
    let replaced = lock(&DB_TASK_RUNNER).replace(task_runner);
    drop(replaced);
}

/// `GetDownloadDBTaskRunnerForTesting()`: the runner of the download DB, if
/// one is set.
pub fn get_download_db_task_runner_for_testing() -> Option<Arc<dyn SequencedTaskRunner>> {
    lock(&DB_TASK_RUNNER).clone()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    /// The globals are process-wide, as in C++. The tests that use them take
    /// this lock, so that they do not see each other's runners.
    static GLOBALS_TEST_LOCK: Mutex<()> = Mutex::new(());

    const WAIT: Duration = Duration::from_secs(10);

    #[test]
    fn worker_sequence_runs_tasks_in_order() {
        let runner = WorkerSequence::new();
        let (sender, receiver) = channel();
        for value in 0..5 {
            let sender = sender.clone();
            assert!(runner.post_task(Box::new(move || {
                let _ = sender.send(value);
            })));
        }
        let received: Vec<i32> = (0..5)
            .map(|_| receiver.recv_timeout(WAIT).expect("task ran"))
            .collect();
        assert_eq!(received, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn download_task_runner_is_shared_and_runs_tasks() {
        let first = get_download_task_runner();
        let second = get_download_task_runner();
        assert!(Arc::ptr_eq(&first, &second));

        let (sender, receiver) = channel();
        assert!(first.post_task(Box::new(move || {
            let _ = sender.send(());
        })));
        receiver.recv_timeout(WAIT).expect("task ran");
    }

    #[test]
    fn set_io_task_runner_keeps_the_first_runner() {
        let _guard = lock(&GLOBALS_TEST_LOCK);
        // No runner is set at the start: this scope holds none, and the
        // runner that was set before is restored when the test ends.
        let _none = ScopedIOTaskRunnerForTesting::new(None);
        assert!(get_io_task_runner().is_none());

        let first: Arc<dyn SingleThreadTaskRunner> = WorkerSequence::new();
        let second: Arc<dyn SingleThreadTaskRunner> = WorkerSequence::new();
        set_io_task_runner(Arc::clone(&first));
        set_io_task_runner(Arc::clone(&second));

        let current = get_io_task_runner().expect("a runner is set");
        assert!(Arc::ptr_eq(&current, &first));
    }

    #[test]
    fn scoped_io_task_runner_restores_the_previous_runner() {
        let _guard = lock(&GLOBALS_TEST_LOCK);
        let outer: Arc<dyn SingleThreadTaskRunner> = WorkerSequence::new();
        let _outer_scope = ScopedIOTaskRunnerForTesting::new(Some(Arc::clone(&outer)));
        {
            let inner: Arc<dyn SingleThreadTaskRunner> = WorkerSequence::new();
            let _inner_scope = ScopedIOTaskRunnerForTesting::new(Some(Arc::clone(&inner)));
            let current = get_io_task_runner().expect("a runner is set");
            assert!(Arc::ptr_eq(&current, &inner));
        }
        let current = get_io_task_runner().expect("the outer runner is back");
        assert!(Arc::ptr_eq(&current, &outer));
    }

    #[test]
    fn download_db_task_runner_for_testing_round_trips() {
        let _guard = lock(&GLOBALS_TEST_LOCK);
        let runner: Arc<dyn SequencedTaskRunner> = WorkerSequence::new();
        set_download_db_task_runner_for_testing(Arc::clone(&runner));
        let current = get_download_db_task_runner_for_testing().expect("a runner is set");
        assert!(Arc::ptr_eq(&current, &runner));
    }
}
