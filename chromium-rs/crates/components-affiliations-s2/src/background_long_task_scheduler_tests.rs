// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `background_long_task_scheduler`, with the inputs and expected
//! values of `background_long_task_scheduler_unittest.cc`.
//!
//! The C++ fixture runs the background tasks on a thread pool with a mock
//! clock. Here the background runner is [`FakeRunner`]: its tasks run when the
//! test calls `run_until_idle` or `run_one`, in the order they were posted, and
//! the clock is a [`TestClock`] that the test advances.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use components_download_s1::background_task_type::{
    get_background_task_type_suffix_for_histograms, BackgroundTaskType,
};
use components_prefs_s1::background_task_priority::{
    get_background_task_priority_suffix_for_histograms, BackgroundTaskPriority,
};
use components_skills_s1::background_task::{BackgroundTask, SequencedTaskRunner};
use components_skills_s1::background_task_impl::{BackgroundTaskImpl, Reply};

use crate::background_long_task_scheduler::BackgroundLongTaskScheduler;

/// A posted task and its reply.
type PostedPair = (Box<dyn FnOnce()>, Box<dyn FnOnce()>);
/// The reply of a task: its callback and its cancellation check.
type ReplyParts = (Box<dyn FnOnce(usize)>, Box<dyn Fn() -> bool>);

/// The background runner of the tests: it keeps each posted task and its reply,
/// and runs them in order when the test asks.
#[derive(Default)]
struct FakeRunner {
    queue: RefCell<VecDeque<PostedPair>>,
}

impl FakeRunner {
    /// Runs the posted tasks, and the replies they post, until none is left.
    fn run_until_idle(&self) {
        while self.run_one() {}
    }

    /// Runs the next posted task and its reply. Returns false if none is left.
    fn run_one(&self) -> bool {
        let next = self.queue.borrow_mut().pop_front();
        let Some((task, reply)) = next else {
            return false;
        };
        task();
        reply();
        true
    }
}

impl SequencedTaskRunner for FakeRunner {
    fn post_task_and_reply(&self, task: Box<dyn FnOnce()>, reply: Box<dyn FnOnce()>) {
        self.queue.borrow_mut().push_back((task, reply));
    }
}

/// The result of a `base::test::TestFuture<size_t>`.
#[derive(Clone, Default)]
struct Future(Rc<RefCell<Option<usize>>>);

impl Future {
    /// The callback that sets the value of the future.
    fn callback(&self) -> Box<dyn FnOnce(usize)> {
        let slot = Rc::clone(&self.0);
        Box::new(move |value| *slot.borrow_mut() = Some(value))
    }

    fn is_ready(&self) -> bool {
        self.0.borrow().is_some()
    }

    /// The value, which must be set.
    fn get(&self) -> usize {
        self.0.borrow().expect("the future is ready")
    }
}

/// A `base::CancelableOnceCallback<void(size_t)>`: the callback runs only
/// until it is canceled.
struct Cancelable {
    future: Future,
    canceled: Rc<Cell<bool>>,
}

impl Cancelable {
    fn new(future: Future) -> Self {
        Self {
            future,
            canceled: Rc::new(Cell::new(false)),
        }
    }

    fn callback(&self) -> Box<dyn FnOnce(usize)> {
        let inner = self.future.callback();
        let canceled = Rc::clone(&self.canceled);
        Box::new(move |value| {
            if !canceled.get() {
                inner(value);
            }
        })
    }

    fn is_cancelled(&self) -> Box<dyn Fn() -> bool> {
        let canceled = Rc::clone(&self.canceled);
        Box::new(move || canceled.get())
    }

    fn cancel(&self) {
        self.canceled.set(true);
    }
}

/// `RetrySettings`.
#[derive(Clone, Copy, Default)]
struct RetrySettings {
    required_retries: usize,
    max_retries: usize,
}

/// The state of the background thread of the tests: the number of tasks run.
#[derive(Clone, Default)]
struct BackgroundThreadData {
    task_count: Rc<Cell<usize>>,
}

/// `FakeTask`: a task that returns the number of times it ran, and that asks
/// for a retry while the number of retries is below `required_retries`.
///
/// The C++ `ShouldRetryBasedOnResult` reads `GetRetryCount()`. Here the
/// closure counts its calls: `should_retry` calls it once for each completion
/// that is not canceled and has retries left, so the n-th call sees n retries.
fn fake_task(
    clock: Rc<dyn Clock>,
    background_data: &BackgroundThreadData,
    priority: BackgroundTaskPriority,
    reply: Option<ReplyParts>,
    retry_settings: RetrySettings,
    task_type: BackgroundTaskType,
) -> Box<dyn BackgroundTask> {
    let (callback, is_cancelled): ReplyParts =
        reply.unwrap_or_else(|| (Box::new(|_| {}), Box::new(|| false)));
    let count = Rc::clone(&background_data.task_count);
    let task: Rc<dyn Fn() -> usize> = Rc::new(move || {
        count.set(count.get() + 1);
        count.get()
    });
    let completions = Rc::new(Cell::new(0usize));
    let required_retries = retry_settings.required_retries;
    let task = BackgroundTaskImpl::new(
        clock,
        task,
        Reply {
            callback,
            is_cancelled,
        },
        None,
        priority,
        task_type,
        retry_settings.max_retries,
    )
    .with_should_retry_based_on_result(Box::new(move |_result: &usize| {
        let retries = completions.get();
        completions.set(retries + 1);
        retries < required_retries
    }));
    Box::new(task)
}

/// The test fixture: the scheduler on a fake background runner, with its clock
/// and histograms.
struct Fixture {
    clock: TestClock,
    runner: Rc<FakeRunner>,
    histograms: Histograms,
    background_data: BackgroundThreadData,
    scheduler: Rc<BackgroundLongTaskScheduler>,
}

impl Fixture {
    fn new() -> Self {
        let clock = TestClock::default();
        let runner = Rc::new(FakeRunner::default());
        let histograms = Histograms::default();
        let scheduler = BackgroundLongTaskScheduler::new(
            Rc::clone(&runner) as Rc<dyn SequencedTaskRunner>,
            histograms.clone(),
        );
        Self {
            clock,
            runner,
            histograms,
            background_data: BackgroundThreadData::default(),
            scheduler,
        }
    }

    /// A task with a future that receives the count of the task.
    fn post_with_future(&self, priority: BackgroundTaskPriority, future: &Future) {
        self.scheduler.post_task(self.task(
            priority,
            Some(future.callback()),
            RetrySettings::default(),
            BackgroundTaskType::Sign,
        ));
    }

    fn task(
        &self,
        priority: BackgroundTaskPriority,
        callback: Option<Box<dyn FnOnce(usize)>>,
        retry_settings: RetrySettings,
        task_type: BackgroundTaskType,
    ) -> Box<dyn BackgroundTask> {
        let reply =
            callback.map(|callback| (callback, Box::new(|| false) as Box<dyn Fn() -> bool>));
        fake_task(
            Rc::new(self.clock.clone()),
            &self.background_data,
            priority,
            reply,
            retry_settings,
            task_type,
        )
    }

    /// A task whose reply is the callback of `cancelable`.
    fn task_with_cancel(
        &self,
        priority: BackgroundTaskPriority,
        cancelable: &Cancelable,
    ) -> Box<dyn BackgroundTask> {
        fake_task(
            Rc::new(self.clock.clone()),
            &self.background_data,
            priority,
            Some((cancelable.callback(), cancelable.is_cancelled())),
            RetrySettings::default(),
            BackgroundTaskType::Sign,
        )
    }

    fn run_until_idle(&self) {
        self.runner.run_until_idle();
    }
}

const BASE_DURATION_HISTOGRAM: &str = "Crypto.UnexportableKeys.BackgroundTaskDuration";

#[test]
fn post_task() {
    let f = Fixture::new();
    let future = Future::default();
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kBestEffort,
        Some(future.callback()),
        RetrySettings::default(),
        BackgroundTaskType::Sign,
    ));
    assert!(!future.is_ready());
    f.run_until_idle();
    assert!(future.is_ready());
    assert_eq!(future.get(), 1);
}

#[test]
fn post_two_tasks() {
    let f = Fixture::new();
    let future = Future::default();
    let future2 = Future::default();
    // The first task is scheduled on the background thread immediately.
    f.post_with_future(BackgroundTaskPriority::kBestEffort, &future);
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kUserBlocking,
        Some(future2.callback()),
        RetrySettings::default(),
        BackgroundTaskType::Sign,
    ));
    f.run_until_idle();
    assert_eq!(future.get(), 1);
    assert_eq!(future2.get(), 2);
}

#[test]
fn post_two_tasks_sequentially() {
    let f = Fixture::new();
    let future = Future::default();
    f.post_with_future(BackgroundTaskPriority::kBestEffort, &future);
    f.run_until_idle();
    assert_eq!(future.get(), 1);
    let future2 = Future::default();
    f.post_with_future(BackgroundTaskPriority::kBestEffort, &future2);
    f.run_until_idle();
    assert_eq!(future2.get(), 2);
}

#[test]
fn post_task_from_callback() {
    let f = Fixture::new();
    let future = Future::default();
    let future_from_callback = Future::default();
    let scheduler = Rc::clone(&f.scheduler);
    let clock = f.clock.clone();
    let background_data = f.background_data.clone();
    let future_in_callback = future.clone();
    let from_callback = future_from_callback.clone();
    let inner_task = f.task(
        BackgroundTaskPriority::kBestEffort,
        Some(Box::new(move |count| {
            *future_in_callback.0.borrow_mut() = Some(count);
            scheduler.post_task(fake_task(
                Rc::new(clock.clone()),
                &background_data,
                BackgroundTaskPriority::kBestEffort,
                Some((from_callback.callback(), Box::new(|| false))),
                RetrySettings::default(),
                BackgroundTaskType::Sign,
            ));
        })),
        RetrySettings::default(),
        BackgroundTaskType::Sign,
    );
    f.scheduler.post_task(inner_task);
    // Post an extra task to make sure that the scheduling order is respected.
    let future2 = Future::default();
    f.post_with_future(BackgroundTaskPriority::kBestEffort, &future2);
    f.run_until_idle();
    assert_eq!(future.get(), 1);
    assert_eq!(future2.get(), 2);
    assert_eq!(future_from_callback.get(), 3);
}

#[test]
fn task_priority() {
    let f = Fixture::new();
    let future = Future::default();
    let future2 = Future::default();
    let future3 = Future::default();
    // The first task is scheduled on the background thread immediately.
    f.post_with_future(BackgroundTaskPriority::kBestEffort, &future);
    f.post_with_future(BackgroundTaskPriority::kUserVisible, &future2);
    // future3 has a higher priority than future2, so it runs before it, although
    // it was posted after.
    f.post_with_future(BackgroundTaskPriority::kUserBlocking, &future3);
    f.run_until_idle();
    assert_eq!(future.get(), 1);
    assert_eq!(future3.get(), 2);
    assert_eq!(future2.get(), 3);
}

#[test]
fn min_priority_runs_last() {
    let f = Fixture::new();
    let occupying_future = Future::default();
    let spare_key_pool_future = Future::default();
    let best_effort_future = Future::default();
    // The first task is dispatched to the background thread right away, so the
    // next two tasks wait in their queues.
    f.post_with_future(BackgroundTaskPriority::kUserBlocking, &occupying_future);
    // The spare key pool task is queued first but ranks below kBestEffort, so it
    // is drained last.
    f.post_with_future(
        BackgroundTaskPriority::kMinPriorityInternalUseOnly,
        &spare_key_pool_future,
    );
    f.post_with_future(BackgroundTaskPriority::kBestEffort, &best_effort_future);
    f.run_until_idle();
    assert_eq!(occupying_future.get(), 1);
    assert_eq!(best_effort_future.get(), 2);
    assert_eq!(spare_key_pool_future.get(), 3);
}

#[test]
fn cancel_pending_task() {
    let f = Fixture::new();
    let future = Future::default();
    let future3 = Future::default();
    let future2 = Future::default();
    let cancelable2 = Cancelable::new(future2.clone());
    // The first task is scheduled on the background thread immediately.
    f.post_with_future(BackgroundTaskPriority::kBestEffort, &future);
    f.scheduler
        .post_task(f.task_with_cancel(BackgroundTaskPriority::kBestEffort, &cancelable2));
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kBestEffort,
        Some(future3.callback()),
        RetrySettings::default(),
        BackgroundTaskType::Sign,
    ));
    cancelable2.cancel();
    f.run_until_idle();
    assert_eq!(future.get(), 1);
    // future2 did not run, since the task was canceled before it was scheduled.
    assert!(!future2.is_ready());
    assert_eq!(future3.get(), 2);
}

#[test]
fn cancel_running_task() {
    let f = Fixture::new();
    let future = Future::default();
    let cancelable = Cancelable::new(future.clone());
    f.scheduler
        .post_task(f.task_with_cancel(BackgroundTaskPriority::kBestEffort, &cancelable));
    cancelable.cancel();
    f.run_until_idle();
    // The main thread callback was not run, but the background task completed.
    assert!(!future.is_ready());
    // The background count was incremented, as another task shows.
    let future2 = Future::default();
    f.post_with_future(BackgroundTaskPriority::kBestEffort, &future2);
    f.run_until_idle();
    assert_eq!(future2.get(), 2);
}

#[test]
fn duration_histogram() {
    let f = Fixture::new();
    let base = BASE_DURATION_HISTOGRAM;
    // Execute a kBestEffort task.
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kBestEffort,
        None,
        RetrySettings::default(),
        BackgroundTaskType::Sign,
    ));
    f.run_until_idle();
    assert_eq!(f.histograms.total(base), 1);
    assert_eq!(f.histograms.total(&format!("{base}.BestEffort")), 1);

    // Execute a kUserVisible task.
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kUserVisible,
        None,
        RetrySettings::default(),
        BackgroundTaskType::Sign,
    ));
    f.run_until_idle();
    assert_eq!(f.histograms.total(base), 2);
    assert_eq!(f.histograms.total(&format!("{base}.UserVisible")), 1);

    // Execute a kUserBlocking task.
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kUserBlocking,
        None,
        RetrySettings::default(),
        BackgroundTaskType::Sign,
    ));
    f.run_until_idle();
    assert_eq!(f.histograms.total(base), 3);
    assert_eq!(f.histograms.total(&format!("{base}.UserBlocking")), 1);

    // Execute a kMinPriorityInternalUseOnly task.
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kMinPriorityInternalUseOnly,
        None,
        RetrySettings::default(),
        BackgroundTaskType::Sign,
    ));
    f.run_until_idle();
    assert_eq!(f.histograms.total(base), 4);
    assert_eq!(
        f.histograms
            .total(&format!("{base}.MinPriorityInternalUseOnly")),
        1
    );
}

#[test]
fn duration_histogram_with_canceled_tasks() {
    let f = Fixture::new();
    // The first task is scheduled on the background thread immediately.
    let future = Future::default();
    let cancelable = Cancelable::new(future.clone());
    f.scheduler
        .post_task(f.task_with_cancel(BackgroundTaskPriority::kBestEffort, &cancelable));
    // The second task is put into a task queue.
    let future2 = Future::default();
    let cancelable2 = Cancelable::new(future2.clone());
    f.scheduler
        .post_task(f.task_with_cancel(BackgroundTaskPriority::kUserVisible, &cancelable2));
    cancelable.cancel();
    cancelable2.cancel();
    f.run_until_idle();
    // The first task still ran, so it is recorded. The second task was canceled
    // before it ran, so it is not recorded.
    assert_eq!(f.histograms.total(BASE_DURATION_HISTOGRAM), 1);
    assert_eq!(
        f.histograms
            .total(&format!("{BASE_DURATION_HISTOGRAM}.BestEffort")),
        1
    );
}

#[test]
fn queue_wait_and_run_duration_histograms() {
    let f = Fixture::new();
    let queue_wait = "Crypto.UnexportableKeys.BackgroundTaskQueueWaitDuration";
    let run = "Crypto.UnexportableKeys.BackgroundTaskRunDuration";
    let total = BASE_DURATION_HISTOGRAM;
    // Non-overlapping parameters for two tasks, so that all metrics fall into
    // different histograms and histogram buckets.
    let first_priority = BackgroundTaskPriority::kBestEffort;
    let first_type = BackgroundTaskType::GenerateKey;
    let first_run_time = TimeDelta::from_secs(2);
    let second_priority = BackgroundTaskPriority::kUserVisible;
    let second_type = BackgroundTaskType::FromWrappedKey;
    let second_run_time = TimeDelta::from_secs(5);

    // The first task is scheduled on the background thread immediately.
    f.scheduler
        .post_task(f.task(first_priority, None, RetrySettings::default(), first_type));
    // Zero wait time, as the queue is empty when the first task is posted.
    assert_eq!(
        f.histograms.samples(&format!(
            "{queue_wait}{}",
            get_background_task_priority_suffix_for_histograms(first_priority)
        )),
        vec![0]
    );
    // The second task is scheduled right after the first one. Its wait time is
    // the run time of the first task.
    f.scheduler
        .post_task(f.task(second_priority, None, RetrySettings::default(), second_type));
    // Time passes before the background task runs, as in the C++ test.
    f.clock.advance(first_run_time);
    // Runs the first task only.
    assert!(f.runner.run_one());

    assert_eq!(
        f.histograms.samples(&format!(
            "{run}{}",
            get_background_task_type_suffix_for_histograms(first_type)
        )),
        vec![first_run_time.in_millis()]
    );
    assert_eq!(
        f.histograms.samples(&format!(
            "{total}{}",
            get_background_task_priority_suffix_for_histograms(first_priority)
        )),
        vec![first_run_time.in_millis()]
    );
    assert_eq!(
        f.histograms.samples(&format!(
            "{queue_wait}{}",
            get_background_task_priority_suffix_for_histograms(second_priority)
        )),
        vec![first_run_time.in_millis()]
    );

    f.clock.advance(second_run_time);
    f.run_until_idle();
    assert_eq!(
        f.histograms.samples(&format!(
            "{run}{}",
            get_background_task_type_suffix_for_histograms(second_type)
        )),
        vec![second_run_time.in_millis()]
    );
    // The total duration is the sum of the wait time and the run time.
    assert_eq!(
        f.histograms.samples(&format!(
            "{total}{}",
            get_background_task_priority_suffix_for_histograms(second_priority)
        )),
        vec![(first_run_time + second_run_time).in_millis()]
    );
    // The base histograms without suffixes were recorded for both tasks.
    assert_eq!(f.histograms.total(queue_wait), 2);
    assert_eq!(f.histograms.total(run), 2);
}

#[test]
fn retry_once() {
    let f = Fixture::new();
    let future = Future::default();
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kBestEffort,
        Some(future.callback()),
        RetrySettings {
            required_retries: 1,
            max_retries: 2,
        },
        BackgroundTaskType::Sign,
    ));
    f.run_until_idle();
    // It took two attempts to complete the task.
    assert_eq!(future.get(), 2);
}

#[test]
fn retry_twice() {
    let f = Fixture::new();
    let future = Future::default();
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kBestEffort,
        Some(future.callback()),
        RetrySettings {
            required_retries: 2,
            max_retries: 2,
        },
        BackgroundTaskType::Sign,
    ));
    f.run_until_idle();
    // It took three attempts to complete the task.
    assert_eq!(future.get(), 3);
}

#[test]
fn retry_reached_max() {
    let f = Fixture::new();
    let future = Future::default();
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kBestEffort,
        Some(future.callback()),
        RetrySettings {
            required_retries: 2,
            max_retries: 1,
        },
        BackgroundTaskType::Sign,
    ));
    f.run_until_idle();
    // Only one retry was allowed.
    assert_eq!(future.get(), 2);
}

#[test]
fn retry_with_non_empty_queue() {
    let f = Fixture::new();
    // taskA
    let future_a = Future::default();
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kBestEffort,
        Some(future_a.callback()),
        RetrySettings {
            required_retries: 1,
            max_retries: 2,
        },
        BackgroundTaskType::Sign,
    ));
    // taskB
    let future_b = Future::default();
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kBestEffort,
        Some(future_b.callback()),
        RetrySettings::default(),
        BackgroundTaskType::Sign,
    ));
    f.run_until_idle();
    // Expected sequence: taskA (failure), taskB (success), taskA (success).
    assert_eq!(future_a.get(), 3);
    assert_eq!(future_b.get(), 2);
}

#[test]
fn retry_with_higher_priority() {
    let f = Fixture::new();
    // taskA
    let future_a = Future::default();
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kUserBlocking,
        Some(future_a.callback()),
        RetrySettings {
            required_retries: 1,
            max_retries: 2,
        },
        BackgroundTaskType::Sign,
    ));
    // taskB
    let future_b = Future::default();
    f.scheduler.post_task(f.task(
        BackgroundTaskPriority::kBestEffort,
        Some(future_b.callback()),
        RetrySettings::default(),
        BackgroundTaskType::Sign,
    ));
    f.run_until_idle();
    // Expected sequence: taskA (failure), taskA (success), taskB (success).
    assert_eq!(future_a.get(), 2);
    assert_eq!(future_b.get(), 3);
}
