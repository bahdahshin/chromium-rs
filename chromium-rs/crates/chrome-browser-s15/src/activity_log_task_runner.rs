// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/activity_log/activity_log_task_runner.{h,cc}`.
//!
//! The C++ default is a lazily created runner that is shared by the process and
//! runs on a thread pool. Here it is a background thread with its own
//! [`TaskQueue`], created on the first call. The thread lives until the process
//! ends, as the shared C++ runner does.
//!
//! The C++ test override is a process global. Here it is per thread, so tests
//! that run in parallel do not see each other's override.

use std::cell::RefCell;
use std::sync::mpsc;
use std::sync::OnceLock;
use std::time::Duration;

use chromium_base::task::{RemotePoster, TaskQueue};

/// How long the thread waits for a task before it waits again.
const WAIT_SLICE: Duration = Duration::from_secs(60);

/// A handle that posts tasks to a single thread, in order. It stands for
/// `scoped_refptr<base::SingleThreadTaskRunner>`.
#[derive(Clone)]
pub struct ActivityLogTaskRunner {
    poster: RemotePoster,
}

impl ActivityLogTaskRunner {
    /// Wraps a poster of a [`TaskQueue`] that some thread runs.
    pub fn new(poster: RemotePoster) -> Self {
        Self { poster }
    }

    /// Posts `task` to run on the runner's thread. Returns false, and drops the
    /// task, if that thread has gone.
    pub fn post_task(&self, task: impl FnOnce() + Send + 'static) -> bool {
        self.poster.post(task)
    }
}

static SHARED_TASK_RUNNER: OnceLock<ActivityLogTaskRunner> = OnceLock::new();

thread_local! {
    /// `g_task_runner_for_testing`, kept per thread.
    static TASK_RUNNER_FOR_TESTING: RefCell<Option<ActivityLogTaskRunner>> =
        const { RefCell::new(None) };
}

/// `GetActivityLogTaskRunner`: the override of this thread if one is set,
/// otherwise the shared runner.
///
/// # Panics
///
/// Panics if the operating system cannot start the thread of the shared runner.
pub fn get_activity_log_task_runner() -> ActivityLogTaskRunner {
    let overridden = TASK_RUNNER_FOR_TESTING.with(|slot| slot.borrow().clone());
    if let Some(runner) = overridden {
        return runner;
    }
    SHARED_TASK_RUNNER
        .get_or_init(create_shared_task_runner)
        .clone()
}

/// `SetActivityLogTaskRunnerForTesting`: sets the runner of this thread, or
/// removes it with `None`.
pub fn set_activity_log_task_runner_for_testing(task_runner: Option<ActivityLogTaskRunner>) {
    TASK_RUNNER_FOR_TESTING.with(|slot| *slot.borrow_mut() = task_runner);
}

/// Starts the thread that runs the shared runner. The thread creates its queue
/// and sends back the poster before it waits for tasks.
///
/// # Panics
///
/// Panics if the thread cannot be started, or if it ends before it sends its
/// poster.
fn create_shared_task_runner() -> ActivityLogTaskRunner {
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("ActivityLogTaskRunner".to_string())
        .spawn(move || {
            let queue = TaskQueue::default();
            let _ = sender.send(queue.remote_poster());
            loop {
                queue.run_until_remote_task(WAIT_SLICE);
            }
        });
    if let Err(error) = spawned {
        panic!("cannot start the activity log thread: {error}");
    }
    match receiver.recv() {
        Ok(poster) => ActivityLogTaskRunner::new(poster),
        Err(_) => panic!("the activity log thread ended before it started"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn shared_runner_runs_tasks_on_another_thread() {
        set_activity_log_task_runner_for_testing(None);
        let (sender, receiver) = channel();
        let caller = std::thread::current().id();
        let posted = get_activity_log_task_runner().post_task(move || {
            let _ = sender.send(std::thread::current().id());
        });
        assert!(posted);
        let ran_on = receiver.recv_timeout(Duration::from_secs(10));
        assert!(ran_on.is_ok());
        if let Ok(id) = ran_on {
            assert_ne!(caller, id);
        }
    }

    #[test]
    fn shared_runner_is_the_same_for_every_call() {
        set_activity_log_task_runner_for_testing(None);
        let first = get_activity_log_task_runner();
        let second = get_activity_log_task_runner();
        let (sender, receiver) = channel();
        let (sender2, receiver2) = channel();
        assert!(first.post_task(move || {
            let _ = sender.send(1);
        }));
        assert!(second.post_task(move || {
            let _ = sender2.send(2);
        }));
        assert_eq!(Ok(1), receiver.recv_timeout(Duration::from_secs(10)));
        assert_eq!(Ok(2), receiver2.recv_timeout(Duration::from_secs(10)));
    }

    #[test]
    fn override_replaces_the_shared_runner_until_it_is_removed() {
        let queue = TaskQueue::default();
        set_activity_log_task_runner_for_testing(Some(ActivityLogTaskRunner::new(
            queue.remote_poster(),
        )));
        let (sender, receiver) = channel();
        let posted = get_activity_log_task_runner().post_task(move || {
            let _ = sender.send(());
        });
        assert!(posted);
        queue.run_until_idle();
        assert_eq!(Ok(()), receiver.recv_timeout(Duration::from_secs(10)));

        set_activity_log_task_runner_for_testing(None);
        let (sender, receiver) = channel();
        let shared = get_activity_log_task_runner().post_task(move || {
            let _ = sender.send(());
        });
        assert!(shared);
        assert_eq!(Ok(()), receiver.recv_timeout(Duration::from_secs(10)));
    }
}
