// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Sequenced task runners and the thread pool of the C++ code.
//!
//! `base::ThreadPool::CreateSequencedTaskRunner` gives a queue of tasks that
//! run one after another, on any thread. [`SequencedTaskRunner`] is that queue
//! with its own thread. `base::ThreadPool::PostTask` runs a task on some thread
//! of the pool: [`post_to_thread_pool`] starts one thread for each task.

use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// A task that a runner executes.
pub type Task = Box<dyn FnOnce() + Send + 'static>;

/// `base::SequencedTaskRunner` created by `ThreadPool::CreateSequencedTaskRunner`.
///
/// Tasks run in the order they were posted, one at a time, on a thread of
/// their own. The thread ends when the runner is dropped and its queue is
/// empty.
#[derive(Debug)]
pub struct SequencedTaskRunner {
    sender: Sender<Task>,
}

impl SequencedTaskRunner {
    /// Starts the thread of a new sequence.
    ///
    /// # Panics
    ///
    /// Panics if the operating system refuses to start a thread.
    pub fn new() -> Self {
        let (sender, receiver) = channel::<Task>();
        thread::spawn(move || {
            for task in receiver {
                task();
            }
        });
        Self { sender }
    }

    /// `PostTask`: queues `task` after the tasks that are already queued.
    /// The task is dropped if the sequence has stopped, which happens only
    /// after a task of it panicked.
    pub fn post_task(&self, task: impl FnOnce() + Send + 'static) {
        let _ = self.sender.send(Box::new(task));
    }
}

impl SequencedTaskRunner {
    /// `PostDelayedTask`: queues `task` on the sequence after `delay`. A
    /// thread of the pool waits for the delay, then posts the task.
    pub fn post_delayed_task(
        self: &Arc<Self>,
        delay: Duration,
        task: impl FnOnce() + Send + 'static,
    ) {
        let runner = Arc::clone(self);
        post_to_thread_pool(move || {
            thread::sleep(delay);
            runner.post_task(task);
        });
    }
}

impl Default for SequencedTaskRunner {
    fn default() -> Self {
        Self::new()
    }
}

/// `base::ThreadPool::PostTask`: runs `task` on a thread of its own.
///
/// # Panics
///
/// Panics if the operating system refuses to start a thread.
pub fn post_to_thread_pool(task: impl FnOnce() + Send + 'static) {
    thread::spawn(task);
}
