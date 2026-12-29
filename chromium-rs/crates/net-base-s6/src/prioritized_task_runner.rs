// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/prioritized_task_runner.h` and
//! `net/base/prioritized_task_runner.cc`.
//!
//! [`PrioritizedTaskRunner`] runs posted tasks in priority order (0 first),
//! and the replies of the tasks also in priority order. The C++ class posts to
//! `base::ThreadPool` sequences and to the sequence of the caller. Those are
//! the traits [`SequencedTaskRunner`] and [`ThreadPool`], which the caller
//! implements.
//!
//! The C++ `base::Location` is kept as a `&'static str`, which only documents
//! where the task was posted. The `base::TaskTraits` are the business of the
//! [`ThreadPool`] implementation.
//!
//! The job heap is a [`BinaryHeap`], not the `std::push_heap` of the C++. The
//! two give the same order while the 32-bit posting counter does not wrap. See
//! the crate documentation.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// `base::SequencedTaskRunner`, as this class uses it.
pub trait SequencedTaskRunner: Send + Sync {
    /// `PostTask`: `task` runs later, on the sequence of this runner.
    fn post_task(&self, task: Box<dyn FnOnce() + Send>);

    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;
}

/// `base::ThreadPool` and `base::SequencedTaskRunner::GetCurrentDefault()`.
pub trait ThreadPool: Send + Sync {
    /// `ThreadPool::CreateSequencedTaskRunner(task_traits)`. Each call gives
    /// a new sequence, as in the C++.
    fn create_sequenced_task_runner(&self) -> Arc<dyn SequencedTaskRunner>;

    /// `SequencedTaskRunner::GetCurrentDefault()`: the sequence that the
    /// calling code runs on.
    fn current_default(&self) -> Arc<dyn SequencedTaskRunner>;
}

/// `PrioritizedTaskRunner::Job`: one posted task and its reply.
struct Job {
    from_here: &'static str,
    task: Option<Box<dyn FnOnce() + Send>>,
    reply: Option<Box<dyn FnOnce() + Send>>,
    priority: u32,
    task_count: u32,
}

impl fmt::Debug for Job {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Job")
            .field("from_here", &self.from_here)
            .field("priority", &self.priority)
            .field("task_count", &self.task_count)
            .finish()
    }
}

impl PartialEq for Job {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.task_count == other.task_count
    }
}

impl Eq for Job {}

impl PartialOrd for Job {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Job {
    /// The greatest job of a [`BinaryHeap`] is the one that runs first: the
    /// lowest priority value, then the earliest posting. This is
    /// `JobComparer` of the C++, which orders the heap the same way.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .priority
            .cmp(&self.priority)
            .then_with(|| other.task_count.cmp(&self.task_count))
    }
}

/// `PrioritizedTaskRunner::JobPriorityQueue`: a heap of jobs, thread-safe.
#[derive(Debug, Default)]
struct JobPriorityQueue {
    heap: Mutex<BinaryHeap<Job>>,
}

impl JobPriorityQueue {
    fn lock(&self) -> MutexGuard<'_, BinaryHeap<Job>> {
        self.heap.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `Push`: adds a job to the heap.
    fn push(&self, job: Job) {
        self.lock().push(job);
    }

    /// `Pop`: returns the job that runs first and removes it from the heap.
    ///
    /// # Panics
    ///
    /// Panics if the heap is empty, as the C++ `CHECK` does. Each job is
    /// pushed before its own task is posted, so a pop always finds one.
    fn pop(&self) -> Job {
        match self.lock().pop() {
            Some(job) => job,
            None => panic!("PrioritizedTaskRunner: pop from an empty job heap"),
        }
    }
}

/// `net::PrioritizedTaskRunner`. It is shared with `Arc`, as the C++ is with
/// `scoped_refptr`, because the posted tasks refer back to it.
pub struct PrioritizedTaskRunner {
    thread_pool: Arc<dyn ThreadPool>,
    task_jobs: JobPriorityQueue,
    reply_jobs: JobPriorityQueue,
    task_runner_for_testing: Mutex<Option<Arc<dyn SequencedTaskRunner>>>,
    // Used to preserve the order of jobs of equal priority. It wraps around
    // like the C++ `uint32_t`.
    task_count: AtomicU32,
}

impl fmt::Debug for PrioritizedTaskRunner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrioritizedTaskRunner")
            .field("task_jobs", &self.task_jobs)
            .field("reply_jobs", &self.reply_jobs)
            .field("task_count", &self.task_count)
            .finish_non_exhaustive()
    }
}

impl PrioritizedTaskRunner {
    /// `PrioritizedTaskRunner(task_traits)`. The sequences come from
    /// `thread_pool`.
    pub fn new(thread_pool: Arc<dyn ThreadPool>) -> Arc<Self> {
        Arc::new(PrioritizedTaskRunner {
            thread_pool,
            task_jobs: JobPriorityQueue::default(),
            reply_jobs: JobPriorityQueue::default(),
            task_runner_for_testing: Mutex::new(None),
            task_count: AtomicU32::new(0),
        })
    }

    /// `PostTaskAndReply`: like `TaskRunner::PostTaskAndReply`, except that the
    /// task runs at `priority`. Priority 0 is the highest priority and runs
    /// before other values. Tasks with the same `priority` run in the order
    /// they were posted. The replies also run in priority order, on the
    /// sequence that posted the task.
    pub fn post_task_and_reply(
        self: &Arc<Self>,
        from_here: &'static str,
        task: Box<dyn FnOnce() + Send>,
        reply: Box<dyn FnOnce() + Send>,
        priority: u32,
    ) {
        let task_count = self.task_count.fetch_add(1, AtomicOrdering::Relaxed);
        self.task_jobs.push(Job {
            from_here,
            task: Some(task),
            reply: Some(reply),
            priority,
            task_count,
        });
        let task_runner = self.task_runner();
        let reply_runner = self.thread_pool.current_default();
        let this = Arc::clone(self);
        task_runner.post_task(Box::new(move || {
            this.run_task_and_post_reply(reply_runner);
        }));
    }

    /// `PostTaskAndReplyWithResult`: the result of `task` is given to `reply`.
    /// The result is `Default` until the task runs, as the C++ value is
    /// value-initialized.
    pub fn post_task_and_reply_with_result<R>(
        self: &Arc<Self>,
        from_here: &'static str,
        task: impl FnOnce() -> R + Send + 'static,
        reply: impl FnOnce(R) + Send + 'static,
        priority: u32,
    ) where
        R: Default + Send + 'static,
    {
        let result: Arc<Mutex<R>> = Arc::new(Mutex::new(R::default()));
        let task_result = Arc::clone(&result);
        let reply_result = result;
        self.post_task_and_reply(
            from_here,
            Box::new(move || {
                let value = task();
                *task_result.lock().unwrap_or_else(PoisonError::into_inner) = value;
            }),
            Box::new(move || {
                let value = std::mem::take(
                    &mut *reply_result.lock().unwrap_or_else(PoisonError::into_inner),
                );
                reply(value);
            }),
            priority,
        );
    }

    /// `SetTaskRunnerForTesting`: the tasks run on `task_runner` instead of a
    /// new sequence from the thread pool.
    pub fn set_task_runner_for_testing(&self, task_runner: Arc<dyn SequencedTaskRunner>) {
        *self
            .task_runner_for_testing
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(task_runner);
    }

    /// The sequence that runs the next task: the testing runner, or a new
    /// sequence from the thread pool.
    fn task_runner(&self) -> Arc<dyn SequencedTaskRunner> {
        let testing = self
            .task_runner_for_testing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        match testing {
            Some(task_runner) => task_runner,
            None => self.thread_pool.create_sequenced_task_runner(),
        }
    }

    /// `RunTaskAndPostReply`: runs the job with the highest priority, then
    /// posts its reply to `reply_runner`. The job moves to the reply heap.
    fn run_task_and_post_reply(self: &Arc<Self>, reply_runner: Arc<dyn SequencedTaskRunner>) {
        let mut job = self.task_jobs.pop();
        if let Some(task) = job.task.take() {
            task();
        }
        self.reply_jobs.push(job);
        let this = Arc::clone(self);
        reply_runner.post_task(Box::new(move || this.run_reply()));
    }

    /// `RunReply`: runs the reply with the highest priority.
    fn run_reply(&self) {
        let mut job = self.reply_jobs.pop();
        if let Some(reply) = job.reply.take() {
            reply();
        }
    }
}
