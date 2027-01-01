// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/extension_file_task_runner.{h,cc}`.
//!
//! The C++ runners are thread-pool task runners. Here each runner is one
//! background thread that runs its tasks one after another, in the order they
//! were posted. The thread is started when the runner is created. The runner
//! from [`get_extension_file_task_runner`] is created on first use.
//!
//! The priority passed to [`get_one_shot_file_task_runner`] is accepted and
//! not used: a background thread has no priority here.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;

/// `base::TaskPriority`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskPriority {
    BestEffort,
    UserVisible,
    UserBlocking,
}

type Task = Box<dyn FnOnce() + Send>;

/// A sequenced task runner that is backed by a background thread.
pub struct SequencedTaskRunner {
    sender: Mutex<Sender<Task>>,
}

impl SequencedTaskRunner {
    /// Starts the thread. The thread ends when the runner is dropped and its
    /// queue is empty.
    fn new() -> Option<Self> {
        let (sender, receiver): (Sender<Task>, Receiver<Task>) = mpsc::channel();
        thread::Builder::new()
            .name("extension-file-task-runner".to_string())
            .spawn(move || {
                for task in receiver {
                    task();
                }
            })
            .ok()?;
        Some(Self {
            sender: Mutex::new(sender),
        })
    }

    /// Posts `task` to run on the thread. Returns false if the thread has
    /// stopped.
    pub fn post_task(&self, task: impl FnOnce() + Send + 'static) -> bool {
        match self.sender.lock() {
            Ok(sender) => sender.send(Box::new(task)).is_ok(),
            Err(_) => false,
        }
    }
}

static EXTENSION_FILE_TASK_RUNNER: OnceLock<Option<SequencedTaskRunner>> = OnceLock::new();

/// Returns the singleton task runner for most extension tasks that read,
/// modify or delete files. All such tasks go to this runner, even when they
/// only read, since other tasks may be changing the file.
///
/// Returns `None` if the thread cannot be started.
pub fn get_extension_file_task_runner() -> Option<&'static SequencedTaskRunner> {
    EXTENSION_FILE_TASK_RUNNER
        .get_or_init(SequencedTaskRunner::new)
        .as_ref()
}

/// Returns a new task runner for tasks that touch files but do not race with
/// each other. It is used to unpack several extensions in parallel, each of
/// which touches a different set of files.
///
/// Returns `None` if the thread cannot be started.
pub fn get_one_shot_file_task_runner(priority: TaskPriority) -> Option<SequencedTaskRunner> {
    let _ = priority;
    SequencedTaskRunner::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn singleton_runs_tasks_in_posting_order() {
        let runner = get_extension_file_task_runner().expect("runner");
        let (done_sender, done_receiver) = channel();
        for i in 0..5 {
            let done = done_sender.clone();
            assert!(runner.post_task(move || {
                let _ = done.send(i);
            }));
        }
        let order: Vec<i32> = (0..5)
            .map(|_| {
                done_receiver
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap_or(-1)
            })
            .collect();
        assert_eq!(vec![0, 1, 2, 3, 4], order);
    }

    #[test]
    fn the_singleton_is_the_same_runner() {
        let first = get_extension_file_task_runner().map(|r| r as *const SequencedTaskRunner);
        let second = get_extension_file_task_runner().map(|r| r as *const SequencedTaskRunner);
        assert_eq!(first, second);
    }

    #[test]
    fn one_shot_runner_runs_a_task() {
        let runner = get_one_shot_file_task_runner(TaskPriority::UserVisible).expect("runner");
        let (done_sender, done_receiver) = channel();
        assert!(runner.post_task(move || {
            let _ = done_sender.send(7);
        }));
        assert_eq!(Ok(7), done_receiver.recv_timeout(Duration::from_secs(10)));
    }
}
