// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/prioritized_task_runner_unittest.cc`: the eight `TEST_F`
//! cases.
//!
//! The C++ tests run on a real thread pool and wait for it. Here a
//! deterministic scheduler runs the sequences on the test thread. A blocked
//! sequence (`BlockTaskRunner`) is paused, and `ReleaseTaskRunner` resumes it.
//! The order of the tasks of each sequence is the posting order, as in C++.

use crate::prioritized_task_runner::*;
use std::cell::Cell;
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const FROM_HERE: &str = "net/base/prioritized_task_runner_unittest.cc";

/// The sequence of the test thread. The C++ main thread is sequence 0.
const MAIN: usize = 0;

thread_local! {
    /// The sequence that runs the task on this thread.
    static CURRENT: Cell<usize> = const { Cell::new(MAIN) };
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A task that is queued on a sequence.
type QueuedTask = (usize, Box<dyn FnOnce() + Send>);

/// Runs the posted tasks in order. Tasks of a paused sequence wait.
#[derive(Default)]
struct Scheduler {
    queue: Mutex<VecDeque<QueuedTask>>,
    paused: Mutex<HashSet<usize>>,
    last_sequence: Mutex<usize>,
}

impl Scheduler {
    fn post(&self, sequence: usize, task: Box<dyn FnOnce() + Send>) {
        lock(&self.queue).push_back((sequence, task));
    }

    fn new_sequence(&self) -> usize {
        let mut last = lock(&self.last_sequence);
        *last += 1;
        *last
    }

    fn pause(&self, sequence: usize) {
        lock(&self.paused).insert(sequence);
    }

    fn resume(&self, sequence: usize) {
        lock(&self.paused).remove(&sequence);
    }

    /// Runs the first runnable task, in posting order, and returns whether
    /// there was one. With `only`, only the tasks of that sequence run.
    fn run_one(&self, only: Option<usize>) -> bool {
        let next = {
            let paused = lock(&self.paused);
            let mut queue = lock(&self.queue);
            let index = queue.iter().position(|(sequence, _)| {
                !paused.contains(sequence)
                    && match only {
                        Some(wanted) => wanted == *sequence,
                        None => true,
                    }
            });
            index.and_then(|i| queue.remove(i))
        };
        let Some((sequence, task)) = next else {
            return false;
        };
        let previous = CURRENT.with(|current| current.replace(sequence));
        task();
        CURRENT.with(|current| current.set(previous));
        true
    }

    fn run_until_idle(&self) {
        while self.run_one(None) {}
    }

    fn run_sequence_until_idle(&self, sequence: usize) {
        while self.run_one(Some(sequence)) {}
    }
}

/// A sequence of the scheduler.
struct FakeSequence {
    scheduler: Arc<Scheduler>,
    sequence: usize,
}

impl SequencedTaskRunner for FakeSequence {
    fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
        self.scheduler.post(self.sequence, task);
    }

    fn runs_tasks_in_current_sequence(&self) -> bool {
        CURRENT.with(|current| current.get()) == self.sequence
    }
}

struct FakeThreadPool {
    scheduler: Arc<Scheduler>,
}

impl ThreadPool for FakeThreadPool {
    fn create_sequenced_task_runner(&self) -> Arc<dyn SequencedTaskRunner> {
        Arc::new(FakeSequence {
            scheduler: Arc::clone(&self.scheduler),
            sequence: self.scheduler.new_sequence(),
        })
    }

    fn current_default(&self) -> Arc<dyn SequencedTaskRunner> {
        Arc::new(FakeSequence {
            scheduler: Arc::clone(&self.scheduler),
            sequence: CURRENT.with(|current| current.get()),
        })
    }
}

/// The fixture `PrioritizedTaskRunnerTest`.
struct Fixture {
    scheduler: Arc<Scheduler>,
    pool: Arc<FakeThreadPool>,
    callback_names: Arc<Mutex<Vec<String>>>,
}

impl Fixture {
    fn new() -> Self {
        let scheduler = Arc::new(Scheduler::default());
        Fixture {
            pool: Arc::new(FakeThreadPool {
                scheduler: Arc::clone(&scheduler),
            }),
            scheduler,
            callback_names: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn sequence(&self, sequence: usize) -> Arc<FakeSequence> {
        Arc::new(FakeSequence {
            scheduler: Arc::clone(&self.scheduler),
            sequence,
        })
    }

    /// `base::ThreadPool::CreateSequencedTaskRunner({})`.
    fn create_task_runner(&self) -> Arc<FakeSequence> {
        self.sequence(self.scheduler.new_sequence())
    }

    fn main_thread_task_runner(&self) -> Arc<FakeSequence> {
        self.sequence(MAIN)
    }

    fn prioritized_task_runner(&self) -> Arc<PrioritizedTaskRunner> {
        PrioritizedTaskRunner::new(self.pool.clone())
    }

    /// `PushName`, as a task or a reply.
    fn push_name(&self, task_name: &str) -> Box<dyn FnOnce() + Send> {
        let names = Arc::clone(&self.callback_names);
        let task_name = task_name.to_string();
        Box::new(move || lock(&names).push(task_name))
    }

    /// `BlockTaskRunner`: the tasks posted to `sequence` wait until
    /// `release_task_runner`.
    fn block_task_runner(&self, sequence: &FakeSequence) {
        self.scheduler.pause(sequence.sequence);
    }

    /// `ReleaseTaskRunner`.
    fn release_task_runner(&self, sequence: &FakeSequence) {
        self.scheduler.resume(sequence.sequence);
    }

    /// `ProcessTaskRunner`: runs the tasks that are queued on `sequence`.
    fn process_task_runner(&self, sequence: &FakeSequence) {
        self.scheduler.run_sequence_until_idle(sequence.sequence);
    }

    fn names(&self) -> Vec<String> {
        lock(&self.callback_names).clone()
    }

    fn task_order(&self) -> Vec<String> {
        self.names()
            .into_iter()
            .filter(|name| name.starts_with("Task"))
            .collect()
    }

    fn reply_order(&self) -> Vec<String> {
        self.names()
            .into_iter()
            .filter(|name| name.starts_with("Reply"))
            .collect()
    }
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

#[test]
fn post_task_and_reply_thread_check() {
    let fixture = Fixture::new();
    let task_runner = fixture.create_task_runner();
    let prioritized_task_runner = fixture.prioritized_task_runner();
    prioritized_task_runner.set_task_runner_for_testing(task_runner.clone());
    let replied = Arc::new(Mutex::new(false));

    let expected_task_runner: Arc<dyn SequencedTaskRunner> = task_runner.clone();
    let main_thread: Arc<dyn SequencedTaskRunner> = fixture.main_thread_task_runner();
    let replied_flag = Arc::clone(&replied);
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        Box::new(move || {
            assert!(expected_task_runner.runs_tasks_in_current_sequence());
        }),
        Box::new(move || {
            assert!(main_thread.runs_tasks_in_current_sequence());
            *lock(&replied_flag) = true;
        }),
        0,
    );
    fixture.scheduler.run_until_idle();
    assert!(*lock(&replied));
}

#[test]
fn post_task_and_reply_runs_both_tasks() {
    let fixture = Fixture::new();
    let task_runner = fixture.create_task_runner();
    let prioritized_task_runner = fixture.prioritized_task_runner();
    prioritized_task_runner.set_task_runner_for_testing(task_runner);
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        fixture.push_name("Task"),
        fixture.push_name("Reply"),
        0,
    );
    // Run the TaskRunner and both the Task and Reply should run.
    fixture.scheduler.run_until_idle();
    assert_eq!(fixture.names(), strings(&["Task", "Reply"]));
}

#[test]
fn post_task_and_reply_test_priority() {
    let fixture = Fixture::new();
    let task_runner = fixture.create_task_runner();
    let prioritized_task_runner = fixture.prioritized_task_runner();
    prioritized_task_runner.set_task_runner_for_testing(task_runner.clone());
    fixture.block_task_runner(&task_runner);
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        fixture.push_name("Task5"),
        fixture.push_name("Reply5"),
        5,
    );
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        fixture.push_name("Task0"),
        fixture.push_name("Reply0"),
        0,
    );
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        fixture.push_name("Task7"),
        fixture.push_name("Reply7"),
        7,
    );
    fixture.release_task_runner(&task_runner);
    // Run the TaskRunner and all of the tasks and replies should have run, in
    // priority order.
    fixture.scheduler.run_until_idle();
    assert_eq!(fixture.task_order(), strings(&["Task0", "Task5", "Task7"]));
    assert_eq!(
        fixture.reply_order(),
        strings(&["Reply0", "Reply5", "Reply7"])
    );
}

// Ensure that replies are run in priority order.
#[test]
fn post_task_and_reply_test_reply_priority() {
    let fixture = Fixture::new();
    let task_runner = fixture.create_task_runner();
    let prioritized_task_runner = fixture.prioritized_task_runner();
    prioritized_task_runner.set_task_runner_for_testing(task_runner.clone());
    // Add a couple of tasks to run right away, but don't run their replies yet.
    fixture.block_task_runner(&task_runner);
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        fixture.push_name("Task2"),
        fixture.push_name("Reply2"),
        2,
    );
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        fixture.push_name("Task1"),
        fixture.push_name("Reply1"),
        1,
    );
    fixture.release_task_runner(&task_runner);
    // Run the current tasks (but not their replies).
    fixture.process_task_runner(&task_runner);
    // Now post task 0 (highest priority) and run it. None of the replies have
    // been processed yet, so its reply should skip to the head of the queue.
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        fixture.push_name("Task0"),
        fixture.push_name("Reply0"),
        0,
    );
    fixture.process_task_runner(&task_runner);
    // Run the replies.
    fixture.scheduler.run_until_idle();
    assert_eq!(fixture.task_order(), strings(&["Task1", "Task2", "Task0"]));
    assert_eq!(
        fixture.reply_order(),
        strings(&["Reply0", "Reply1", "Reply2"])
    );
}

#[test]
fn priority_overflow() {
    let fixture = Fixture::new();
    let task_runner = fixture.create_task_runner();
    let prioritized_task_runner = fixture.prioritized_task_runner();
    prioritized_task_runner.set_task_runner_for_testing(task_runner.clone());
    let max_priority = u32::MAX;
    fixture.block_task_runner(&task_runner);
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        fixture.push_name("TaskMinus1"),
        fixture.push_name("ReplyMinus1"),
        max_priority - 1,
    );
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        fixture.push_name("TaskMax"),
        fixture.push_name("ReplyMax"),
        max_priority,
    );
    // kMaxPriority + 1 wraps to 0 in uint32_t.
    prioritized_task_runner.post_task_and_reply(
        FROM_HERE,
        fixture.push_name("TaskMaxPlus1"),
        fixture.push_name("ReplyMaxPlus1"),
        max_priority.wrapping_add(1),
    );
    fixture.release_task_runner(&task_runner);
    // Run the TaskRunner and all of the tasks and replies should have run, in
    // priority order.
    fixture.scheduler.run_until_idle();
    assert_eq!(
        fixture.task_order(),
        strings(&["TaskMaxPlus1", "TaskMinus1", "TaskMax"])
    );
    assert_eq!(
        fixture.reply_order(),
        strings(&["ReplyMaxPlus1", "ReplyMinus1", "ReplyMax"])
    );
}

#[test]
fn post_task_and_reply_with_result_runs_both_tasks() {
    let fixture = Fixture::new();
    let task_runner = fixture.create_task_runner();
    let prioritized_task_runner = fixture.prioritized_task_runner();
    prioritized_task_runner.set_task_runner_for_testing(task_runner);
    let names = Arc::clone(&fixture.callback_names);
    let task_names = Arc::clone(&fixture.callback_names);
    prioritized_task_runner.post_task_and_reply_with_result(
        FROM_HERE,
        move || {
            lock(&task_names).push("Task".to_string());
            "Reply".to_string()
        },
        move |name: String| lock(&names).push(name),
        0,
    );
    // Run the TaskRunner and both the Task and Reply should run.
    fixture.scheduler.run_until_idle();
    assert_eq!(fixture.names(), strings(&["Task", "Reply"]));
}

#[test]
fn post_task_and_reply_with_result_test_priority() {
    let fixture = Fixture::new();
    let task_runner = fixture.create_task_runner();
    let prioritized_task_runner = fixture.prioritized_task_runner();
    prioritized_task_runner.set_task_runner_for_testing(task_runner.clone());
    fixture.block_task_runner(&task_runner);
    for (task_name, priority) in [("Task0", 0), ("Task7", 7), ("Task3", 3)] {
        let shared = Arc::clone(&fixture.callback_names);
        let reply_names = Arc::clone(&fixture.callback_names);
        let task_text = task_name.to_string();
        prioritized_task_runner.post_task_and_reply_with_result(
            FROM_HERE,
            move || {
                lock(&shared).push(task_text.clone());
                task_text.replace("Task", "Reply")
            },
            move |name: String| lock(&reply_names).push(name),
            priority,
        );
    }
    fixture.release_task_runner(&task_runner);
    // Run the TaskRunner and both the Task and Reply should run.
    fixture.scheduler.run_until_idle();
    assert_eq!(fixture.task_order(), strings(&["Task0", "Task3", "Task7"]));
    assert_eq!(
        fixture.reply_order(),
        strings(&["Reply0", "Reply3", "Reply7"])
    );
}

#[test]
fn order_same_priority_by_post_order() {
    let fixture = Fixture::new();
    let task_runner = fixture.create_task_runner();
    let prioritized_task_runner = fixture.prioritized_task_runner();
    prioritized_task_runner.set_task_runner_for_testing(task_runner.clone());
    let mut expected: Vec<u32> = Vec::new();
    // Create 1000 tasks with pseudo-random priorities between 0 and 2. Those
    // that have the same priorities should run in posting order. The C++
    // test draws the priorities with base::RandIntInclusive.
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next_random = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as u32
    };
    fixture.block_task_runner(&task_runner);
    for i in 0..1000u32 {
        let priority = next_random() % 3;
        let id = priority * 1000 + i;
        expected.push(id);
        prioritized_task_runner.post_task_and_reply(
            FROM_HERE,
            fixture.push_name(&id.to_string()),
            Box::new(|| {}),
            priority,
        );
    }
    fixture.release_task_runner(&task_runner);
    // This is the order the tasks should run on the queue.
    expected.sort_unstable();
    fixture.scheduler.run_until_idle();
    // This is the order that the tasks ran on the queue.
    let results: Vec<u32> = fixture
        .names()
        .iter()
        .map(|name| name.parse::<u32>().unwrap_or(u32::MAX))
        .collect();
    assert_eq!(expected, results);
}
