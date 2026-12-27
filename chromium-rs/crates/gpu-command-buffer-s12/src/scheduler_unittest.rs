// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/scheduler_unittest.cc`: the scheduler tests.
//!
//! Each C++ `TEST_P` is a `#[test]`. The C++ runs it once for each value of
//! the graph validation feature, and that is what the test body does here.
//! `SchedulerGraphValidationTest` only runs with validation on.
//!
//! The C++ uses `base::test::SingleThreadTaskEnvironment` with mock time. It is
//! replaced by [`MockEnv`]: a queue of tasks and a clock that only moves when a
//! test moves it. A `RunLoop` runs the queue until a quit closure runs, and when
//! only delayed tasks are left it moves the clock to the next one, as the C++
//! does. The sequence timers of the task graph are [`MockTimer`]s on the queue.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::{self, ThreadId};

use chromium_base::time::{TimeDelta, TimeTicks};
use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};
use gpu_command_buffer_s1::constants::CommandBufferNamespace;
use gpu_command_buffer_s11::sync_point_manager::{
    ReleaseCause, SyncPointClientState, SyncPointManager, SyncPointOrderData,
};
use gpu_command_buffer_s11::task_graph::{
    FenceSyncReleaseDelegate, OnceClosure, TaskCallback, TaskGraph, TaskGraphClock,
};
use gpu_command_buffer_s2::sequence_id::SequenceId;
use gpu_command_buffer_s3::scheduling_priority::SchedulingPriority;
use gpu_command_buffer_s7::retaining_one_shot_timer_holder::{
    RetainingOneShotTimer, SingleThreadTaskRunner,
};

use crate::scheduler::{Scheduler, SchedulerHistograms, Task, ThreadTaskRunner};

/// A task of the mock queue.
type Job = Box<dyn FnOnce() + Send>;

/// The key of a queued task: its due time, then its posting order.
type TaskKey = (TimeTicks, u64);

/// Locks a mutex, and goes on if another thread panicked while it was held.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The queue and the clock of a test. Clones share them.
#[derive(Clone)]
struct MockEnv {
    queue: Arc<Mutex<Queue>>,
}

struct Queue {
    now: TimeTicks,
    next: u64,
    tasks: BTreeMap<TaskKey, Job>,
}

impl MockEnv {
    fn new() -> Self {
        Self {
            queue: Arc::new(Mutex::new(Queue {
                // Mock time starts at a time that is not null.
                now: TimeTicks::from_origin(TimeDelta::from_secs(1000)),
                next: 0,
                tasks: BTreeMap::new(),
            })),
        }
    }

    fn now(&self) -> TimeTicks {
        lock(&self.queue).now
    }

    /// Queues `job` to run at `due`.
    fn post_at(&self, due: TimeTicks, job: Job) -> TaskKey {
        let mut queue = lock(&self.queue);
        let key = (due, queue.next);
        queue.next += 1;
        queue.tasks.insert(key, job);
        key
    }

    /// Removes a queued task that has not run. The job is dropped after the
    /// queue is unlocked, since dropping it can use the queue.
    fn cancel(&self, key: TaskKey) {
        let job = lock(&self.queue).tasks.remove(&key);
        drop(job);
    }

    /// Takes the next task that is due by `end`, and moves the clock to its due
    /// time, if that is later.
    fn pop_due(&self, end: TimeTicks) -> Option<Job> {
        let mut queue = lock(&self.queue);
        let (due, _) = *queue.tasks.first_key_value()?.0;
        if due > end {
            return None;
        }
        let (_, job) = queue.tasks.pop_first()?;
        if due > queue.now {
            queue.now = due;
        }
        Some(job)
    }

    /// `FastForwardBy(delta)`: runs the tasks due in the next `delta`, then moves
    /// the clock to the end of it.
    fn fast_forward_by(&self, delta: TimeDelta) {
        let end = self.now() + delta;
        while let Some(job) = self.pop_due(end) {
            job();
        }
        let mut queue = lock(&self.queue);
        if queue.now < end {
            queue.now = end;
        }
    }
}

/// `RunLoop::Run()` until the quit closure has run. It returns false if the
/// queue is empty first, where the C++ would wait for ever.
fn run_until_quit(env: &MockEnv, quit: &AtomicBool) -> bool {
    while !quit.load(Ordering::SeqCst) {
        let Some(job) = env.pop_due(TimeTicks::MAX) else {
            return false;
        };
        job();
    }
    true
}

/// The clock that the task graph reads.
struct MockClock(MockEnv);

impl TaskGraphClock for MockClock {
    fn now(&self) -> TimeTicks {
        self.0.now()
    }
}

/// `base::SingleThreadTaskRunner` of the test thread.
struct MockRunner {
    env: MockEnv,
    thread: ThreadId,
}

impl SingleThreadTaskRunner for MockRunner {
    fn belongs_to_current_thread(&self) -> bool {
        thread::current().id() == self.thread
    }

    fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
        self.env.post_at(self.env.now(), task);
    }

    fn now_ticks(&self) -> TimeTicks {
        self.env.now()
    }
}

impl ThreadTaskRunner for MockRunner {
    fn make_timer(
        &self,
        delay: TimeDelta,
        callback: Box<dyn Fn() + Send + Sync>,
    ) -> Box<dyn RetainingOneShotTimer> {
        Box::new(MockTimer {
            env: self.env.clone(),
            delay,
            callback: Arc::from(callback),
            state: Arc::new(Mutex::new(TimerState::default())),
        })
    }
}

#[derive(Default)]
struct TimerState {
    /// When the timer fires, if it is running.
    desired: Option<TimeTicks>,
    /// The queued task that fires the timer.
    key: Option<TaskKey>,
}

/// A one-shot timer on the mock queue.
struct MockTimer {
    env: MockEnv,
    delay: TimeDelta,
    callback: Arc<dyn Fn() + Send + Sync>,
    state: Arc<Mutex<TimerState>>,
}

impl RetainingOneShotTimer for MockTimer {
    fn is_running(&self) -> bool {
        lock(&self.state).desired.is_some()
    }

    fn desired_run_time(&self) -> TimeTicks {
        lock(&self.state).desired.unwrap_or_default()
    }

    fn reset(&mut self) {
        let desired = self.env.now() + self.delay;
        let previous = lock(&self.state).key.take();
        if let Some(key) = previous {
            self.env.cancel(key);
        }
        let shared = Arc::clone(&self.state);
        let callback = Arc::clone(&self.callback);
        let key = self.env.post_at(
            desired,
            Box::new(move || {
                {
                    let mut state = lock(&shared);
                    state.desired = None;
                    state.key = None;
                }
                callback();
            }),
        );
        let mut state = lock(&self.state);
        state.desired = Some(desired);
        state.key = Some(key);
    }
}

impl Drop for MockTimer {
    fn drop(&mut self) {
        let key = lock(&self.state).key.take();
        if let Some(key) = key {
            self.env.cancel(key);
        }
    }
}

/// The UMA histograms of the scheduler, as sample counts by name.
#[derive(Default)]
struct TestHistograms {
    counts: Mutex<BTreeMap<String, usize>>,
    /// The bucket settings of the time histograms, as (min, max, buckets) in
    /// microseconds.
    time_bounds: Mutex<BTreeSet<(i64, i64, usize)>>,
}

impl TestHistograms {
    /// `HistogramTester::ExpectTotalCount` reads this.
    fn total(&self, name: &str) -> usize {
        lock(&self.counts).get(name).copied().unwrap_or(0)
    }

    fn add(&self, name: &str) {
        *lock(&self.counts).entry(name.to_owned()).or_default() += 1;
    }
}

impl SchedulerHistograms for TestHistograms {
    /// `ScopedAlwaysSampleForTesting`.
    fn should_record_subsampled(&self, _rate: f64) -> bool {
        true
    }

    fn record_time(
        &self,
        name: &str,
        _sample: TimeDelta,
        min: TimeDelta,
        max: TimeDelta,
        buckets: usize,
    ) {
        lock(&self.time_bounds).insert((min.in_micros(), max.in_micros(), buckets));
        self.add(name);
    }

    fn record_percentage(&self, name: &str, _sample: i32) {
        self.add(name);
    }
}

/// `SchedulerTest`: the scheduler, its sync point manager and the mock task
/// environment, for one value of the graph validation feature.
struct SchedulerFixture {
    env: MockEnv,
    task_runner: Arc<dyn ThreadTaskRunner>,
    sync_point_manager: Arc<SyncPointManager>,
    scheduler: Arc<Scheduler>,
    histograms: Arc<TestHistograms>,
}

impl SchedulerFixture {
    fn new(graph_validation_enabled: bool) -> Self {
        let env = MockEnv::new();
        let task_runner: Arc<dyn ThreadTaskRunner> = Arc::new(MockRunner {
            env: env.clone(),
            thread: thread::current().id(),
        });
        let sync_point_manager = SyncPointManager::new(graph_validation_enabled);
        let histograms = Arc::new(TestHistograms::default());
        let scheduler = Scheduler::with_clock_and_histograms(
            Arc::clone(&sync_point_manager),
            Arc::new(MockClock(env.clone())),
            Arc::clone(&histograms) as Arc<dyn SchedulerHistograms>,
        );
        Self {
            env,
            task_runner,
            sync_point_manager,
            scheduler,
            histograms,
        }
    }

    /// `RunAllPendingTasks()`: runs the tasks that are scheduled now, by
    /// scheduling a quit closure on a new sequence and running until it runs.
    fn run_all_pending_tasks(&self) {
        let quit = Arc::new(AtomicBool::new(false));
        let sequence_id = self
            .scheduler
            .create_sequence(SchedulingPriority::Low, Arc::clone(&self.task_runner));
        self.scheduler
            .schedule_task_closure(sequence_id, quit_closure(&quit));
        assert!(run_until_quit(&self.env, &quit), "the queue ran out");
        self.scheduler.destroy_sequence(sequence_id);
    }
}

/// A closure that sets `quit`, as `RunLoop::QuitClosure()`.
fn quit_closure(quit: &Arc<AtomicBool>) -> OnceClosure {
    let quit = Arc::clone(quit);
    Box::new(move || quit.store(true, Ordering::SeqCst))
}

/// `GetClosure` of the C++ tests that count runs: `ran = ++count`.
fn count_run(count: &Arc<AtomicI32>, ran: &Arc<AtomicI32>) -> OnceClosure {
    let count = Arc::clone(count);
    let ran = Arc::clone(ran);
    Box::new(move || {
        let n = count.fetch_add(1, Ordering::SeqCst) + 1;
        ran.store(n, Ordering::SeqCst);
    })
}

fn int_cell(value: i32) -> Arc<AtomicI32> {
    Arc::new(AtomicI32::new(value))
}

/// Runs `body` for each value of the graph validation feature, as the C++
/// `INSTANTIATE_TEST_SUITE_P(All, ..., testing::Values(false, true))` does.
fn for_each_validation(body: impl Fn(bool)) {
    body(false);
    body(true);
}

/// A namespace and command buffer for the tests that use sync tokens.
const NAMESPACE: CommandBufferNamespace = CommandBufferNamespace::GPU_IO;

#[test]
fn scheduled_tasks_run_in_order() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let sequence_id = f
            .scheduler
            .create_sequence(SchedulingPriority::Normal, Arc::clone(&f.task_runner));
        let count = int_cell(0);
        let ran1 = int_cell(0);
        f.scheduler
            .schedule_task_closure(sequence_id, count_run(&count, &ran1));
        let ran2 = int_cell(0);
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id,
            count_run(&count, &ran2),
            Vec::new(),
            SyncToken::default(),
            None,
        ));
        let quit = Arc::new(AtomicBool::new(false));
        f.scheduler
            .schedule_task_closure(sequence_id, quit_closure(&quit));
        assert!(run_until_quit(&f.env, &quit));
        assert_eq!(ran1.load(Ordering::SeqCst), 1);
        assert_eq!(ran2.load(Ordering::SeqCst), 2);
        f.scheduler.destroy_sequence(sequence_id);
    });
}

#[test]
fn scheduled_tasks_run_after_reporting() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let sequence_id = f
            .scheduler
            .create_sequence(SchedulingPriority::Normal, Arc::clone(&f.task_runner));
        let ran = Arc::new(AtomicBool::new(false));
        let reported = Arc::new(AtomicBool::new(false));
        let ran_in_task = Arc::clone(&ran);
        let reported_in_task = Arc::clone(&reported);
        let reported_by_report = Arc::clone(&reported);
        let ran_by_report = Arc::clone(&ran);
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id,
            Box::new(move || {
                assert!(reported_in_task.load(Ordering::SeqCst));
                ran_in_task.store(true, Ordering::SeqCst);
            }),
            Vec::new(),
            SyncToken::default(),
            Some(Box::new(move |_: TimeTicks| {
                assert!(!ran_by_report.load(Ordering::SeqCst));
                reported_by_report.store(true, Ordering::SeqCst);
            })),
        ));
        let quit = Arc::new(AtomicBool::new(false));
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id,
            quit_closure(&quit),
            Vec::new(),
            SyncToken::default(),
            None,
        ));
        assert!(run_until_quit(&f.env, &quit));
        assert!(ran.load(Ordering::SeqCst));
        f.scheduler.destroy_sequence(sequence_id);
    });
}

#[test]
fn continued_tasks_run_first() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let sequence_id = f
            .scheduler
            .create_sequence(SchedulingPriority::Normal, Arc::clone(&f.task_runner));
        let count = int_cell(0);
        let ran1 = int_cell(0);
        let continued1 = int_cell(0);
        let scheduler = Arc::clone(&f.scheduler);
        let count_in_task = Arc::clone(&count);
        let ran1_in_task = Arc::clone(&ran1);
        let continued_closure = count_run(&count, &continued1);
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id,
            Box::new(move || {
                scheduler.continue_task_closure(sequence_id, continued_closure);
                let n = count_in_task.fetch_add(1, Ordering::SeqCst) + 1;
                ran1_in_task.store(n, Ordering::SeqCst);
            }),
            Vec::new(),
            SyncToken::default(),
            None,
        ));
        let ran2 = int_cell(0);
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id,
            count_run(&count, &ran2),
            Vec::new(),
            SyncToken::default(),
            None,
        ));
        let quit = Arc::new(AtomicBool::new(false));
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id,
            quit_closure(&quit),
            Vec::new(),
            SyncToken::default(),
            None,
        ));
        assert!(run_until_quit(&f.env, &quit));
        assert_eq!(ran1.load(Ordering::SeqCst), 1);
        assert_eq!(continued1.load(Ordering::SeqCst), 2);
        assert_eq!(ran2.load(Ordering::SeqCst), 3);
        f.scheduler.destroy_sequence(sequence_id);
    });
}

#[test]
fn records_scheduler_histograms() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let command_buffer_id = CommandBufferId::from_unsafe_value(1);
        let sequence_id = f.scheduler.create_sequence_with_namespace(
            SchedulingPriority::High,
            Arc::clone(&f.task_runner),
            NAMESPACE,
            command_buffer_id,
        );
        let quit = Arc::new(AtomicBool::new(false));
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id,
            quit_closure(&quit),
            Vec::new(),
            SyncToken::new(NAMESPACE, command_buffer_id, 1),
            None,
        ));
        assert!(run_until_quit(&f.env, &quit));
        for name in [
            "GPU.Scheduler.ThreadSuspendedTime",
            "GPU.Scheduler.TaskDependencyTime",
            "GPU.Scheduler.TaskSchedulingDelayTime",
            "GPU.Scheduler.TaskTotalDelayTime",
        ] {
            assert_eq!(f.histograms.total(name), 1, "{name}");
            assert_eq!(f.histograms.total(&format!("{name}.HighPriority")), 1);
        }
        assert_eq!(
            f.histograms
                .total("GPU.Scheduler.PercentConcurrentTaskExecution"),
            1
        );
        assert_eq!(
            f.histograms
                .total("GPU.Scheduler.PercentConcurrentTaskExecution.HighPriority"),
            1
        );
        // The time histograms use the C++ buckets: 10 us to 30 s, 100 buckets.
        assert_eq!(
            *lock(&f.histograms.time_bounds),
            BTreeSet::from([(10, 30_000_000, 100)])
        );
        f.scheduler.destroy_sequence(sequence_id);
    });
}

/// `SchedulerTaskRunOrderTest`: sequences by key, tasks that record their
/// order, and external sequences that run outside the scheduler.
struct TaskRunOrder {
    base: SchedulerFixture,
    sequence_info: BTreeMap<i32, SequenceInfo>,
    sync_tokens: BTreeMap<i32, SyncToken>,
    num_tasks_scheduled: i32,
    tasks_executed: Arc<Mutex<Vec<i32>>>,
}

struct SequenceInfo {
    sequence_id: SequenceId,
    command_buffer_id: CommandBufferId,
    /// Set only for external sequences, whose tasks run outside the scheduler.
    external: Option<ExternalSequence>,
}

struct ExternalSequence {
    order_data: Arc<SyncPointOrderData>,
    release_state: Arc<SyncPointClientState>,
}

impl TaskRunOrder {
    fn new(validation: bool) -> Self {
        Self {
            base: SchedulerFixture::new(validation),
            sequence_info: BTreeMap::new(),
            sync_tokens: BTreeMap::new(),
            num_tasks_scheduled: 0,
            tasks_executed: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn create_sequence(&mut self, sequence_key: i32, priority: SchedulingPriority) {
        let command_buffer_id = CommandBufferId::from_unsafe_value(sequence_key as u64);
        let sequence_id = self.base.scheduler.create_sequence_with_namespace(
            priority,
            Arc::clone(&self.base.task_runner),
            NAMESPACE,
            command_buffer_id,
        );
        self.sequence_info.insert(
            sequence_key,
            SequenceInfo {
                sequence_id,
                command_buffer_id,
                external: None,
            },
        );
    }

    fn create_external_sequence(&mut self, sequence_key: i32) {
        let order_data = self.base.sync_point_manager.create_sync_point_order_data();
        let command_buffer_id = CommandBufferId::from_unsafe_value(sequence_key as u64);
        let release_state = self.base.sync_point_manager.create_sync_point_client_state(
            NAMESPACE,
            command_buffer_id,
            order_data.sequence_id(),
        );
        self.sequence_info.insert(
            sequence_key,
            SequenceInfo {
                sequence_id: order_data.sequence_id(),
                command_buffer_id,
                external: Some(ExternalSequence {
                    order_data,
                    release_state,
                }),
            },
        );
    }

    fn destroy_sequence(&mut self, sequence_key: i32) {
        let info = self
            .sequence_info
            .remove(&sequence_key)
            .expect("destroy of a sequence that was not created");
        match info.external {
            Some(external) => {
                external.release_state.destroy();
                external.order_data.destroy();
            }
            None => self.base.scheduler.destroy_sequence(info.sequence_id),
        }
    }

    fn create_sync_token(&mut self, sequence_key: i32, release_sync: i32) {
        let command_buffer_id = self
            .sequence_info
            .get(&sequence_key)
            .expect("sequence was not created")
            .command_buffer_id;
        let release = u64::try_from(release_sync).unwrap_or(0) + 1;
        self.sync_tokens
            .entry(release_sync)
            .or_insert(SyncToken::new(NAMESPACE, command_buffer_id, release));
    }

    fn take_task_id(&mut self) -> i32 {
        let task_id = self.num_tasks_scheduled;
        self.num_tasks_scheduled += 1;
        task_id
    }

    fn get_task_callback(&mut self, sequence_key: i32, release_sync: i32) -> TaskCallback {
        let task_id = self.take_task_id();
        if release_sync >= 0 {
            self.create_sync_token(sequence_key, release_sync);
        }
        assert!(self.sequence_info.contains_key(&sequence_key));
        let executed = Arc::clone(&self.tasks_executed);
        Box::new(move |release_delegate: &mut FenceSyncReleaseDelegate| {
            release_delegate.release();
            lock(&executed).push(task_id);
        })
    }

    fn get_external_task_closure(&mut self, sequence_key: i32, release_sync: i32) -> OnceClosure {
        let task_id = self.take_task_id();
        if release_sync >= 0 {
            self.create_sync_token(sequence_key, release_sync);
        }
        let order_data = self
            .sequence_info
            .get(&sequence_key)
            .and_then(|info| info.external.as_ref())
            .map(|external| Arc::clone(&external.order_data))
            .expect("the sequence is not external");
        // Simulate an external sequence, whose tasks run outside this scheduler.
        let order_num = order_data.generate_unprocessed_order_number();
        let release = if release_sync >= 0 {
            self.sync_tokens.get(&release_sync).copied()
        } else {
            None
        };
        let sync_point_manager = Arc::clone(&self.base.sync_point_manager);
        let executed = Arc::clone(&self.tasks_executed);
        Box::new(move || {
            order_data.begin_processing_order_number(order_num);
            if let Some(release) = release {
                sync_point_manager
                    .ensure_fence_sync_released(&release, ReleaseCause::ExplicitClientRelease);
            }
            lock(&executed).push(task_id);
            order_data.finish_processing_order_number(order_num);
        })
    }

    /// `ScheduleTask(sequence_key, wait_syncs, release_sync)`. A wait of -1 is
    /// no wait.
    fn schedule_task(&mut self, sequence_key: i32, wait_syncs: &[i32], release_sync: i32) {
        let callback = self.get_task_callback(sequence_key, release_sync);
        let sequence_id = self
            .sequence_info
            .get(&sequence_key)
            .expect("sequence was not created")
            .sequence_id;
        let waits: Vec<SyncToken> = wait_syncs
            .iter()
            .filter(|wait| **wait >= 0)
            .map(|wait| self.sync_tokens.get(wait).copied().unwrap_or_default())
            .collect();
        let release = if release_sync >= 0 {
            self.sync_tokens
                .get(&release_sync)
                .copied()
                .unwrap_or_default()
        } else {
            SyncToken::default()
        };
        self.base.scheduler.schedule_task(Task::with_callback(
            sequence_id,
            callback,
            waits,
            release,
            None,
        ));
    }

    fn run_all_pending_tasks(&self) {
        self.base.run_all_pending_tasks();
    }

    fn tasks_executed(&self) -> Vec<i32> {
        lock(&self.tasks_executed).clone()
    }
}

impl Drop for TaskRunOrder {
    fn drop(&mut self) {
        while let Some(sequence_key) = self.sequence_info.keys().next().copied() {
            self.destroy_sequence(sequence_key);
        }
    }
}

#[test]
fn sequences_run_in_priority_order() {
    for_each_validation(|validation| {
        let mut t = TaskRunOrder::new(validation);
        t.create_sequence(0, SchedulingPriority::Low);
        t.create_sequence(1, SchedulingPriority::Normal);
        t.create_sequence(2, SchedulingPriority::High);
        t.schedule_task(0, &[-1], -1); // task 0: seq 0, no wait, no release
        t.schedule_task(1, &[-1], -1); // task 1: seq 1, no wait, no release
        t.schedule_task(2, &[-1], -1); // task 2: seq 2, no wait, no release
        t.run_all_pending_tasks();
        assert_eq!(t.tasks_executed(), [2, 1, 0]);
    });
}

#[test]
fn sequences_of_same_priority_run_in_order() {
    for_each_validation(|validation| {
        let mut t = TaskRunOrder::new(validation);
        t.create_sequence(0, SchedulingPriority::Normal);
        t.create_sequence(1, SchedulingPriority::Normal);
        t.create_sequence(2, SchedulingPriority::Normal);
        t.create_sequence(3, SchedulingPriority::Normal);
        t.schedule_task(0, &[-1], -1); // task 0: seq 0, no wait, no release
        t.schedule_task(1, &[-1], -1); // task 1: seq 1, no wait, no release
        t.schedule_task(2, &[-1], -1); // task 2: seq 2, no wait, no release
        t.schedule_task(3, &[-1], -1); // task 3: seq 3, no wait, no release
        t.run_all_pending_tasks();
        assert_eq!(t.tasks_executed(), [0, 1, 2, 3]);
    });
}

#[test]
fn sequence_waits_for_fence() {
    for_each_validation(|validation| {
        let mut t = TaskRunOrder::new(validation);
        t.create_sequence(0, SchedulingPriority::High);
        t.create_sequence(1, SchedulingPriority::Normal);
        t.schedule_task(1, &[-1], 0); // task 0: seq 1, no wait, release 0
        t.schedule_task(0, &[0], -1); // task 1: seq 0, wait 0, no release
        t.run_all_pending_tasks();
        assert_eq!(t.tasks_executed(), [0, 1]);
    });
}

#[test]
fn sequence_waits_for_fence_external() {
    for_each_validation(|validation| {
        let mut t = TaskRunOrder::new(validation);
        t.create_sequence(0, SchedulingPriority::High);
        t.create_external_sequence(1);
        // Create task 0 on seq 1 that will release 0, but don't post it.
        let external_task = t.get_external_task_closure(1, 0);
        t.schedule_task(0, &[0], -1); // task 1: seq 0, wait 0, no release
        t.base.env.post_at(t.base.env.now(), external_task);
        t.run_all_pending_tasks();
        assert_eq!(t.tasks_executed(), [0, 1]);
    });
}

#[test]
fn wait_order_num_smaller_than_release_order_num() {
    for_each_validation(|validation| {
        let mut t = TaskRunOrder::new(validation);
        t.create_sequence(0, SchedulingPriority::Normal);
        t.create_sequence(1, SchedulingPriority::Normal);
        t.create_sync_token(1, 0); // declare sync_token 0 on seq 1
        t.schedule_task(0, &[0], -1); // task 0: seq 0, wait 0, no release
        t.schedule_task(1, &[-1], 0); // task 1: seq 1, no wait, release 0
        t.run_all_pending_tasks();
        let expected = if validation {
            // Graph validation has no requirement that the wait order number is
            // larger than the release. Task 0 waits for task 1.
            vec![1, 0]
        } else {
            // The wait order number must be larger than the release. The wait of
            // task 0 is invalid, and task 0 does not wait for sync token 0.
            vec![0, 1]
        };
        assert_eq!(t.tasks_executed(), expected);
    });
}

#[test]
fn scheduling_queue_contains_blocked_sequences() {
    for_each_validation(|validation| {
        let mut t = TaskRunOrder::new(validation);
        t.create_sequence(0, SchedulingPriority::Normal);
        t.create_sequence(1, SchedulingPriority::Low);
        t.create_sequence(2, SchedulingPriority::High);
        t.schedule_task(0, &[-1], -1); // task 0: seq 0, no wait, no release
        t.schedule_task(1, &[-1], 0); // task 1: seq 1, no wait, release 0
        t.schedule_task(2, &[0], -1); // task 2: seq 2, wait 0, no release
        t.run_all_pending_tasks();
        assert_eq!(t.tasks_executed(), [1, 2, 0]);
    });
}

#[test]
fn release_sequence_has_priority_of_waiter() {
    for_each_validation(|validation| {
        let mut t = TaskRunOrder::new(validation);
        t.create_sequence(0, SchedulingPriority::Low);
        t.create_sequence(1, SchedulingPriority::Normal);
        t.create_sequence(2, SchedulingPriority::High);
        t.schedule_task(0, &[-1], 0); // task 0: seq 0, no wait, release 0
        t.schedule_task(1, &[0], -1); // task 1: seq 1, wait 0, no release
        t.schedule_task(2, &[-1], -1); // task 2: seq 2, no wait, no release
        t.run_all_pending_tasks();
        assert_eq!(t.tasks_executed(), [2, 0, 1]);
    });
}

#[test]
fn release_sequence_reverts_to_default_priority() {
    for_each_validation(|validation| {
        let mut t = TaskRunOrder::new(validation);
        t.create_sequence(0, SchedulingPriority::Normal);
        t.create_sequence(1, SchedulingPriority::Low);
        t.create_sequence(2, SchedulingPriority::High);
        t.schedule_task(0, &[-1], -1); // task 0: seq 0, no wait, no release
        t.schedule_task(1, &[-1], 0); // task 1: seq 1, no wait, release 0
        t.schedule_task(2, &[0], -1); // task 2: seq 2, wait 0, no release
        t.destroy_sequence(2);
        t.run_all_pending_tasks();
        assert_eq!(t.tasks_executed(), [0, 1]);
    });
}

#[test]
fn release_sequence_circular_release() {
    for_each_validation(|validation| {
        let mut t = TaskRunOrder::new(validation);
        t.create_sequence(0, SchedulingPriority::Low);
        t.create_sequence(1, SchedulingPriority::Normal);
        t.create_sequence(2, SchedulingPriority::High);
        t.schedule_task(0, &[-1], -1); // task 0: seq 0, no wait, no release
        t.schedule_task(1, &[-1], -1); // task 1: seq 1, no wait, no release
        t.schedule_task(2, &[-1], -1); // task 2: seq 2, no wait, no release
        t.schedule_task(0, &[-1], 0); // task 3: seq 0, no wait, release 0
        t.schedule_task(0, &[-1], -1); // task 4: seq 0, no wait, no release
        t.schedule_task(1, &[0], 1); // task 5: seq 1, wait 0, release 1
        t.schedule_task(1, &[-1], -1); // task 6: seq 1, no wait, no release
        t.schedule_task(2, &[1], 2); // task 7: seq 2, wait 1, release 2
        t.schedule_task(2, &[-1], -1); // task 8: seq 2, no wait, no release
        t.schedule_task(0, &[2], 3); // task 9: seq 0, wait 2, releases 3
        t.schedule_task(1, &[3], 4); // task 10: seq 1, wait 3, releases 4
        t.schedule_task(2, &[4], -1); // task 11: seq 2, wait 4, no release
        t.schedule_task(0, &[-1], -1); // task 12: seq 0, no wait, no release
        t.schedule_task(1, &[-1], -1); // task 13: seq 1, no wait, no release
        t.schedule_task(2, &[-1], -1); // task 14: seq 2, no wait, no release
        t.run_all_pending_tasks();
        // The traversal of the job graph is a DFS that visits, at each node,
        // the highest dependency whose own dependencies are done.
        assert_eq!(
            t.tasks_executed(),
            [2, 1, 0, 3, 5, 7, 8, 6, 4, 9, 10, 11, 14, 13, 12]
        );
    });
}

#[test]
fn wait_on_self_should_not_block_sequence() {
    for_each_validation(|validation| {
        let mut t = TaskRunOrder::new(validation);
        t.create_sequence(0, SchedulingPriority::High);
        t.create_sync_token(0, 0); // declare sync_token 0 on seq 0
                                   // Dummy order number to avoid the wait_order_num <= processed_order_num
                                   // + 1 check in SyncPointOrderData::ValidateReleaseOrderNum.
        t.base.sync_point_manager.generate_order_number();
        t.schedule_task(0, &[0], -1); // task 0: seq 0, wait 0, no release
        t.run_all_pending_tasks();
        assert_eq!(t.tasks_executed(), [0]);
    });
}

#[test]
fn should_not_yield_when_no_tasks_to_run() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let command_buffer_id = CommandBufferId::from_unsafe_value(1);
        let sequence_id1 = f.scheduler.create_sequence_with_namespace(
            SchedulingPriority::Normal,
            Arc::clone(&f.task_runner),
            NAMESPACE,
            command_buffer_id,
        );
        let sync_token = SyncToken::new(NAMESPACE, command_buffer_id, 1);
        let scheduler = Arc::clone(&f.scheduler);
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id1,
            Box::new(move || assert!(!scheduler.should_yield(sequence_id1))),
            Vec::new(),
            sync_token,
            None,
        ));
        // Schedule a task on another sequence that depends on the above task.
        // should_yield is false, because the sequence below is not runnable until
        // the above task completes.
        let sequence_id2 = f
            .scheduler
            .create_sequence(SchedulingPriority::Normal, Arc::clone(&f.task_runner));
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id2,
            Box::new(|| {}),
            vec![sync_token],
            SyncToken::default(),
            None,
        ));
        f.run_all_pending_tasks();
        f.scheduler.destroy_sequence(sequence_id1);
        f.scheduler.destroy_sequence(sequence_id2);
    });
}

#[test]
fn release_sequence_should_yield() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let command_buffer_id = CommandBufferId::from_unsafe_value(1);
        let sequence_id1 = f.scheduler.create_sequence_with_namespace(
            SchedulingPriority::Low,
            Arc::clone(&f.task_runner),
            NAMESPACE,
            command_buffer_id,
        );
        let sync_token = SyncToken::new(NAMESPACE, command_buffer_id, 1);
        let count = int_cell(0);
        let ran1 = int_cell(0);
        let scheduler = Arc::clone(&f.scheduler);
        let count_in_task = Arc::clone(&count);
        let ran1_in_task = Arc::clone(&ran1);
        f.scheduler.schedule_task(Task::with_callback(
            sequence_id1,
            Box::new(move |release_delegate: &mut FenceSyncReleaseDelegate| {
                assert!(!scheduler.should_yield(sequence_id1));
                release_delegate.release();
                assert!(scheduler.should_yield(sequence_id1));
                let n = count_in_task.fetch_add(1, Ordering::SeqCst) + 1;
                ran1_in_task.store(n, Ordering::SeqCst);
            }),
            Vec::new(),
            sync_token,
            None,
        ));
        let ran2 = int_cell(0);
        let sequence_id2 = f
            .scheduler
            .create_sequence(SchedulingPriority::High, Arc::clone(&f.task_runner));
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id2,
            count_run(&count, &ran2),
            vec![sync_token],
            SyncToken::default(),
            None,
        ));
        f.run_all_pending_tasks();
        assert_eq!(ran1.load(Ordering::SeqCst), 1);
        assert_eq!(ran2.load(Ordering::SeqCst), 2);
        assert!(f.sync_point_manager.is_sync_token_released(&sync_token));
        f.scheduler.destroy_sequence(sequence_id1);
        f.scheduler.destroy_sequence(sequence_id2);
    });
}

/// A sequence's wait fence has an order number below its first order number,
/// because the sequence is running and called should_yield before it released
/// the fence.
#[test]
fn should_yield_is_valid_when_sequence_release_is_pending() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let command_buffer_id1 = CommandBufferId::from_unsafe_value(1);
        let sequence_id1 = f.scheduler.create_sequence_with_namespace(
            SchedulingPriority::High,
            Arc::clone(&f.task_runner),
            NAMESPACE,
            command_buffer_id1,
        );
        let command_buffer_id2 = CommandBufferId::from_unsafe_value(2);
        let sequence_id2 = f.scheduler.create_sequence_with_namespace(
            SchedulingPriority::Normal,
            Arc::clone(&f.task_runner),
            NAMESPACE,
            command_buffer_id2,
        );
        let sync_token1 = SyncToken::new(NAMESPACE, command_buffer_id1, 1);
        let sync_token2 = SyncToken::new(NAMESPACE, command_buffer_id2, 2);
        // Job 1.1 does not depend on anything.
        let scheduler = Arc::clone(&f.scheduler);
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id1,
            Box::new(move || assert!(!scheduler.should_yield(sequence_id1))),
            Vec::new(),
            sync_token1,
            None,
        ));
        // Job 2.1 depends on Job 1.1.
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id2,
            Box::new(|| {}),
            vec![sync_token1],
            sync_token2,
            None,
        ));
        // Job 1.2 depends on Job 2.1.
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id1,
            Box::new(|| {}),
            vec![sync_token2],
            SyncToken::default(),
            None,
        ));
        f.run_all_pending_tasks();
        f.scheduler.destroy_sequence(sequence_id1);
        f.scheduler.destroy_sequence(sequence_id2);
    });
}

#[test]
fn reentrant_enable_sequence_should_not_deadlock() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let sequence_id1 = f
            .scheduler
            .create_sequence(SchedulingPriority::High, Arc::clone(&f.task_runner));
        let command_buffer_id1 = CommandBufferId::from_unsafe_value(1);
        let release_state1 = f.sync_point_manager.create_sync_point_client_state(
            NAMESPACE,
            command_buffer_id1,
            sequence_id1,
        );
        let sequence_id2 = f
            .scheduler
            .create_sequence(SchedulingPriority::Normal, Arc::clone(&f.task_runner));
        let command_buffer_id2 = CommandBufferId::from_unsafe_value(2);
        let mut scoped_release_state2 =
            f.scheduler
                .create_sync_point_client_state(sequence_id2, NAMESPACE, command_buffer_id2);
        let sync_token = SyncToken::new(NAMESPACE, command_buffer_id2, 1);
        let count = int_cell(0);
        let ran1 = int_cell(0);
        let ran2 = int_cell(0);
        // Schedule the task on sequence 2 first, so that the sync token wait is
        // not a no-op. BeginProcessingOrderNumber for this task runs the
        // EnableSequence callback. This must not deadlock.
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id2,
            count_run(&count, &ran2),
            Vec::new(),
            SyncToken::default(),
            None,
        ));
        // This runs first, because of the higher priority and no sync token
        // dependencies.
        let scheduler = Arc::downgrade(&f.scheduler);
        let sync_point_manager = Arc::clone(&f.sync_point_manager);
        let count_in_task = Arc::clone(&count);
        let ran1_in_task = Arc::clone(&ran1);
        f.scheduler.schedule_task(Task::with_closure(
            sequence_id1,
            Box::new(move || {
                let n = count_in_task.fetch_add(1, Ordering::SeqCst) + 1;
                ran1_in_task.store(n, Ordering::SeqCst);
                let enable_scheduler: Weak<Scheduler> = scheduler.clone();
                let order = sync_point_manager.generate_order_number();
                sync_point_manager.wait(
                    &sync_token,
                    sequence_id1,
                    order,
                    Box::new(move || {
                        if let Some(scheduler) = enable_scheduler.upgrade() {
                            scheduler.enable_sequence(sequence_id1);
                        }
                    }),
                );
                if let Some(scheduler) = scheduler.upgrade() {
                    scheduler.disable_sequence(sequence_id1);
                }
            }),
            Vec::new(),
            SyncToken::default(),
            None,
        ));
        f.run_all_pending_tasks();
        assert_eq!(ran1.load(Ordering::SeqCst), 1);
        assert_eq!(ran2.load(Ordering::SeqCst), 2);
        assert!(!f.sync_point_manager.is_sync_token_released(&sync_token));
        release_state1.destroy();
        scoped_release_state2.reset();
        f.scheduler.destroy_sequence(sequence_id1);
        f.scheduler.destroy_sequence(sequence_id2);
    });
}

#[test]
fn can_set_sequence_priority() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let sequence_id1 = f
            .scheduler
            .create_sequence(SchedulingPriority::Normal, Arc::clone(&f.task_runner));
        let sequence_id2 = f
            .scheduler
            .create_sequence(SchedulingPriority::Low, Arc::clone(&f.task_runner));
        let sequence_id3 = f
            .scheduler
            .create_sequence(SchedulingPriority::High, Arc::clone(&f.task_runner));
        let count = int_cell(0);
        let ran1 = int_cell(0);
        let ran2 = int_cell(0);
        let ran3 = int_cell(0);
        f.scheduler
            .schedule_task_closure(sequence_id1, count_run(&count, &ran1));
        f.scheduler
            .schedule_task_closure(sequence_id2, count_run(&count, &ran2));
        f.scheduler
            .schedule_task_closure(sequence_id3, count_run(&count, &ran3));
        f.scheduler
            .set_sequence_priority(sequence_id2, SchedulingPriority::High);
        f.run_all_pending_tasks();
        assert_eq!(ran2.load(Ordering::SeqCst), 1);
        assert_eq!(ran3.load(Ordering::SeqCst), 2);
        assert_eq!(ran1.load(Ordering::SeqCst), 3);

        ran1.store(0, Ordering::SeqCst);
        ran2.store(0, Ordering::SeqCst);
        ran3.store(0, Ordering::SeqCst);
        f.scheduler
            .schedule_task_closure(sequence_id1, count_run(&count, &ran1));
        f.scheduler
            .schedule_task_closure(sequence_id2, count_run(&count, &ran2));
        f.scheduler
            .schedule_task_closure(sequence_id3, count_run(&count, &ran3));
        f.scheduler.set_sequence_priority(
            sequence_id2,
            f.scheduler.get_sequence_default_priority(sequence_id2),
        );
        f.run_all_pending_tasks();
        assert_eq!(ran3.load(Ordering::SeqCst), 4);
        assert_eq!(ran1.load(Ordering::SeqCst), 5);
        assert_eq!(ran2.load(Ordering::SeqCst), 6);
        f.scheduler.destroy_sequence(sequence_id1);
        f.scheduler.destroy_sequence(sequence_id2);
        f.scheduler.destroy_sequence(sequence_id3);
    });
}

#[test]
fn stream_priorities() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let seq_id1 = f
            .scheduler
            .create_sequence(SchedulingPriority::Low, Arc::clone(&f.task_runner));
        let seq_id2 = f
            .scheduler
            .create_sequence(SchedulingPriority::Normal, Arc::clone(&f.task_runner));
        let seq_id3 = f
            .scheduler
            .create_sequence(SchedulingPriority::High, Arc::clone(&f.task_runner));
        let command_buffer_id1 = CommandBufferId::from_unsafe_value(1);
        let command_buffer_id2 = CommandBufferId::from_unsafe_value(2);
        // The C++ adds null closures here, which never run. Rust has no null
        // closure, so no-op closures are added; they are dropped with the
        // sequences.
        {
            let mut graph = f.scheduler.task_graph().lock();
            // Initial priorities.
            assert_eq!(
                f.scheduler.get_sequence_priority(seq_id1),
                SchedulingPriority::Low
            );
            assert_eq!(
                f.scheduler.get_sequence_priority(seq_id2),
                SchedulingPriority::Normal
            );
            assert_eq!(
                f.scheduler.get_sequence_priority(seq_id3),
                SchedulingPriority::High
            );
            let sync_token1 = SyncToken::new(NAMESPACE, command_buffer_id1, 1);
            let sync_token2 = SyncToken::new(NAMESPACE, command_buffer_id2, 1);
            // Waiting for fences does not change the sequence priorities.
            graph.with_sequence(seq_id2, |sequence, _| {
                sequence.add_task_closure(
                    Box::new(|| {}),
                    vec![sync_token1],
                    SyncToken::default(),
                    None,
                )
            });
            graph.with_sequence(seq_id3, |sequence, _| {
                sequence.add_task_closure(
                    Box::new(|| {}),
                    vec![sync_token2],
                    SyncToken::default(),
                    None,
                )
            });
            assert_eq!(
                f.scheduler.get_sequence_priority(seq_id1),
                SchedulingPriority::Low
            );
            assert_eq!(
                f.scheduler.get_sequence_priority(seq_id2),
                SchedulingPriority::Normal
            );
            assert_eq!(
                f.scheduler.get_sequence_priority(seq_id3),
                SchedulingPriority::High
            );
        }
        f.scheduler.destroy_sequence(seq_id1);
        f.scheduler.destroy_sequence(seq_id2);
        f.scheduler.destroy_sequence(seq_id3);
    });
}

/// `SchedulerGraphValidationTest`: validation is on. The tests check that the
/// scheduler and the task graph work together, and the graph's own tests cover
/// the validation in detail.
#[test]
fn validation_wait_without_release() {
    let mut t = TaskRunOrder::new(true);
    // Two tasks on the same sequence wait for unreleased fences.
    t.create_sequence(0, SchedulingPriority::Normal);
    t.create_sequence(1, SchedulingPriority::Normal);
    t.create_sequence(2, SchedulingPriority::Normal);
    t.create_sync_token(1, 0); // declare sync_token 0 on seq 1
    t.create_sync_token(1, 1); // declare sync_token 1 on seq 1
    t.create_sync_token(2, 2); // declare sync_token 2 on seq 2
    t.create_sync_token(2, 3); // declare sync_token 3 on seq 2
    t.schedule_task(0, &[0, 3], -1); // task 0: seq 0, wait {0,3}, no release
    t.run_all_pending_tasks();
    assert!(t.tasks_executed().is_empty());

    // Submit a task close to the time when the validation timer fires.
    t.base.env.fast_forward_by(
        TaskGraph::MAX_VALIDATION_DELAY - TaskGraph::MIN_VALIDATION_DELAY + TimeDelta::from_secs(1),
    );
    t.schedule_task(0, &[1, 2], -1); // task 1: seq 0, wait {1,2}, no release
                                     // Cause the validation timer to fire.
    t.base.env.fast_forward_by(TaskGraph::MIN_VALIDATION_DELAY);
    t.run_all_pending_tasks();

    // Only task 0 runs. Task 1 waits for sync token 1, which is not released,
    // and it is too new to be validated.
    assert_eq!(t.tasks_executed(), [0]);

    // The validation timer fires again and resolves the invalid wait of task 1.
    t.base
        .env
        .fast_forward_by(TaskGraph::MAX_VALIDATION_DELAY + TimeDelta::from_secs(1));
    t.run_all_pending_tasks();
    assert_eq!(t.tasks_executed(), [0, 1]);
}

#[test]
fn validation_circular_waits() {
    let mut t = TaskRunOrder::new(true);
    // Task 0 waits for task 1, while task 1 waits for task 2:
    //
    //   seq 0           seq 1
    // |        |     |        |
    // |(task 0)|---->|(task 1)|
    // |        |    /|        |
    // |(task 2)|<--/ |        |
    // |        |     |        |
    t.create_sequence(0, SchedulingPriority::Normal);
    t.create_sequence(1, SchedulingPriority::Normal);
    t.create_sync_token(1, 0); // declare sync_token 0 on seq 1
    t.create_sync_token(0, 1); // declare sync_token 1 on seq 0
    t.schedule_task(0, &[0], -1); // task 0: seq 0, wait 0, no release

    // Submit task 1 on sequence 1 later. Validation on sequence 0 is triggered
    // first.
    t.base
        .env
        .fast_forward_by(TaskGraph::MAX_VALIDATION_DELAY - TimeDelta::from_secs(1));
    t.schedule_task(1, &[1], 0); // task 1: seq 1, wait 1, release 0
    t.schedule_task(0, &[-1], 1); // task 2: seq 0, no wait, release 1
    t.run_all_pending_tasks();
    assert!(t.tasks_executed().is_empty());

    // Trigger validation on sequence 0.
    t.base.env.fast_forward_by(TimeDelta::from_secs(2));
    t.run_all_pending_tasks();
    assert_eq!(t.tasks_executed(), [1, 0, 2]);
}

/// `GetTaskFlowId` is not tested in the C++ file. The expected values are the
/// mask, and the sequence ID in the high 32 bits, XORed with the order number.
#[test]
fn get_task_flow_id() {
    const MASK: u64 = 0x03af_6247_0b04_0902;
    assert_eq!(crate::scheduler::get_task_flow_id(0, 0), MASK);
    assert_eq!(crate::scheduler::get_task_flow_id(0, 2), MASK ^ 2);
    assert_eq!(
        crate::scheduler::get_task_flow_id(1, 2),
        MASK ^ (1 << 32) ^ 2
    );
    assert_eq!(
        crate::scheduler::get_task_flow_id(u32::MAX, u64::MAX),
        MASK ^ 0xffff_ffff
    );
}

#[test]
fn get_task_runner_returns_the_same_runner_and_runs_its_tasks_in_order() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let sequence_id = f
            .scheduler
            .create_sequence(SchedulingPriority::Normal, Arc::clone(&f.task_runner));
        let runner = f.scheduler.get_task_runner(sequence_id);
        let again = f.scheduler.get_task_runner(sequence_id);
        assert!(Arc::ptr_eq(&runner, &again));

        let order = Arc::new(Mutex::new(Vec::new()));
        for i in 1..=3 {
            let order = Arc::clone(&order);
            assert!(runner.post_task(
                std::panic::Location::caller(),
                Box::new(move || lock(&order).push(i)),
            ));
        }
        let quit = Arc::new(AtomicBool::new(false));
        let quit_in_task = Arc::clone(&quit);
        assert!(runner.post_task(
            std::panic::Location::caller(),
            Box::new(move || quit_in_task.store(true, Ordering::SeqCst)),
        ));
        assert!(run_until_quit(&f.env, &quit));
        assert_eq!(*lock(&order), vec![1, 2, 3]);
        f.scheduler.destroy_sequence(sequence_id);
    });
}

#[test]
fn destroy_sequence_shuts_down_the_task_runner() {
    for_each_validation(|validation| {
        let f = SchedulerFixture::new(validation);
        let sequence_id = f
            .scheduler
            .create_sequence(SchedulingPriority::Normal, Arc::clone(&f.task_runner));
        let runner = f.scheduler.get_task_runner(sequence_id);
        f.scheduler.destroy_sequence(sequence_id);
        assert!(!runner.post_task(std::panic::Location::caller(), Box::new(|| {})));
    });
}
