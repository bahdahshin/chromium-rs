// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/scheduler.h` and `.cc`: `gpu::Scheduler`, the
//! scheduler of the GPU command buffers, and `gpu::SchedulerImpl`, its only
//! implementation.
//!
//! The C++ has a base class `Scheduler` with virtual methods and a subclass
//! `SchedulerImpl`. Here they are one type, [`Scheduler`], and
//! [`SchedulerImpl`] is a name for it. The base class's `Sequence` and the
//! subclass's `Sequence` are one per-sequence state, [`SequenceState`], kept
//! beside the sequences of the task graph.
//!
//! Locking follows the C++. One lock guards the scheduler. Here it is the lock
//! of the task graph, together with the scheduler's own mutex. A caller always
//! takes the graph lock first, then the scheduler mutex. The only hook that
//! runs under the graph lock, `on_front_task_unblocked`, takes the scheduler
//! mutex, so no code holds the scheduler mutex while it calls into the graph
//! in a way that can run a hook.
//!
//! The scheduler does not depend on the thread that calls it. A task runs on
//! the task runner of its sequence, through [`ThreadTaskRunner::post_task`], so
//! the tasks and runners are `Send`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use chromium_base::time::{TimeDelta, TimeTicks};
use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};
use gpu_command_buffer_s1::constants::CommandBufferNamespace;
use gpu_command_buffer_s11::sync_point_manager::{ReleaseCause, SyncPointManager};
use gpu_command_buffer_s11::task_graph::{
    GraphState, OnceClosure, ReportingCallback, ScopedSyncPointClientState, Sequence,
    SequenceHooks, TaskCallback, TaskGraph, TaskGraphClock, ValidationRunner,
};
use gpu_command_buffer_s2::sequence_id::{SequenceId, WaitSequenceId};
use gpu_command_buffer_s3::scheduling_priority::{
    scheduling_priority_to_string, SchedulingPriority,
};
use gpu_command_buffer_s7::retaining_one_shot_timer_holder::{
    RetainingOneShotTimer, SingleThreadTaskRunner,
};

use crate::scheduler_task_runner::{ScheduleTaskSink, SchedulerTaskRunner, SendOnceClosure};

/// A runner of one thread's tasks, with the timers that the task graph makes
/// for validation. It is `base::SingleThreadTaskRunner` as the scheduler uses
/// it.
pub trait ThreadTaskRunner: SingleThreadTaskRunner {
    /// Makes a one-shot timer on this runner. It runs `callback` on the runner
    /// once the delay has passed, after it is reset.
    fn make_timer(
        &self,
        delay: TimeDelta,
        callback: Box<dyn Fn() + Send + Sync>,
    ) -> Box<dyn RetainingOneShotTimer>;
}

/// The UMA histograms of the scheduler, and the sampling decision that
/// `base::ShouldRecordSubsampledMetric` makes.
pub trait SchedulerHistograms: Send + Sync {
    /// `base::ShouldRecordSubsampledMetric(rate)`.
    fn should_record_subsampled(&self, rate: f64) -> bool;

    /// `base::UmaHistogramCustomMicrosecondsTimes(name, sample, min, max,
    /// buckets)`. The sample is a duration.
    fn record_time(
        &self,
        name: &str,
        sample: TimeDelta,
        min: TimeDelta,
        max: TimeDelta,
        buckets: usize,
    );

    /// `base::UmaHistogramPercentage(name, sample)`.
    fn record_percentage(&self, name: &str, sample: i32);
}

/// Records nothing, and never samples.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoSchedulerHistograms;

impl SchedulerHistograms for NoSchedulerHistograms {
    fn should_record_subsampled(&self, _rate: f64) -> bool {
        false
    }

    fn record_time(
        &self,
        _name: &str,
        _sample: TimeDelta,
        _min: TimeDelta,
        _max: TimeDelta,
        _buckets: usize,
    ) {
    }

    fn record_percentage(&self, _name: &str, _sample: i32) {}
}

/// `gpu::Scheduler::Task`: a task of a sequence, with the sync tokens that it
/// waits for and the one that it releases.
///
/// The C++ has two fields for the work, and only one is used. Here
/// `task_callback` is used when it is set, as in `ScheduleTaskLocked`.
pub struct Task {
    /// The sequence that runs the task.
    pub sequence_id: SequenceId,
    /// The task, if it takes the release delegate of the sequence.
    pub task_callback: Option<TaskCallback>,
    /// The task, if it does not take the release delegate.
    pub task_closure: Option<OnceClosure>,
    /// The sync tokens that the task waits for.
    pub sync_token_fences: Vec<SyncToken>,
    /// The sync token that is released after the task runs.
    pub release: SyncToken,
    /// Called when the task starts running, with the time it became ready.
    pub report_callback: Option<ReportingCallback>,
}

impl Task {
    /// `Task(sequence_id, task_callback, sync_token_fences, release,
    /// report_callback)`.
    pub fn with_callback(
        sequence_id: SequenceId,
        task_callback: TaskCallback,
        sync_token_fences: Vec<SyncToken>,
        release: SyncToken,
        report_callback: Option<ReportingCallback>,
    ) -> Self {
        Self {
            sequence_id,
            task_callback: Some(task_callback),
            task_closure: None,
            sync_token_fences,
            release,
            report_callback,
        }
    }

    /// `Task(sequence_id, task_closure, sync_token_fences, release,
    /// report_callback)`. Pass `SyncToken::default()` for `release` when the
    /// task releases nothing.
    pub fn with_closure(
        sequence_id: SequenceId,
        task_closure: OnceClosure,
        sync_token_fences: Vec<SyncToken>,
        release: SyncToken,
        report_callback: Option<ReportingCallback>,
    ) -> Self {
        Self {
            sequence_id,
            task_callback: None,
            task_closure: Some(task_closure),
            sync_token_fences,
            release,
            report_callback,
        }
    }
}

/// `gpu::Scheduler::ScopedSetSequencePriority`: sets the priority of a
/// sequence, and sets its default priority again when it is dropped.
pub struct ScopedSetSequencePriority<'a> {
    scheduler: &'a Scheduler,
    sequence_id: SequenceId,
}

impl<'a> ScopedSetSequencePriority<'a> {
    /// Sets `sequence_id` to `priority` until this object is dropped.
    pub fn new(
        scheduler: &'a Scheduler,
        sequence_id: SequenceId,
        priority: SchedulingPriority,
    ) -> Self {
        scheduler.set_sequence_priority(sequence_id, priority);
        Self {
            scheduler,
            sequence_id,
        }
    }
}

impl Drop for ScopedSetSequencePriority<'_> {
    fn drop(&mut self) {
        let default = self
            .scheduler
            .get_sequence_default_priority(self.sequence_id);
        self.scheduler
            .set_sequence_priority(self.sequence_id, default);
    }
}

/// `SchedulerImpl::SchedulingState`: the order in which a runnable sequence is
/// picked. Lower priorities and lower order numbers run first.
#[derive(Clone, Copy, Debug)]
struct SchedulingState {
    sequence_id: SequenceId,
    priority: SchedulingPriority,
    order_num: u64,
}

impl SchedulingState {
    /// `SchedulingState::RunsBefore`.
    fn runs_before(lhs: &Self, rhs: &Self) -> bool {
        (lhs.priority, lhs.order_num) < (rhs.priority, rhs.order_num)
    }
}

/// `SchedulerImpl::Sequence::RunningState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunningState {
    Idle,
    Scheduled,
    Running,
}

/// The scheduler's state of one sequence. The task graph keeps the tasks.
struct SequenceState {
    task_runner: Arc<dyn ThreadTaskRunner>,
    default_priority: SchedulingPriority,
    current_priority: SchedulingPriority,
    enabled: bool,
    running_state: RunningState,
    scheduling_state: SchedulingState,
    /// `scheduler_task_runner_`: made by the first `GetTaskRunner` call, and
    /// kept so that later calls return the same runner.
    scheduler_task_runner: Option<Arc<SchedulerTaskRunner>>,
}

impl SequenceState {
    fn new(task_runner: Arc<dyn ThreadTaskRunner>, priority: SchedulingPriority) -> Self {
        Self {
            task_runner,
            default_priority: priority,
            current_priority: priority,
            // Sequences start off as enabled.
            enabled: true,
            running_state: RunningState::Idle,
            scheduling_state: SchedulingState {
                sequence_id: SequenceId::from_unsafe_value(0),
                priority: SchedulingPriority::Low,
                order_num: 0,
            },
            scheduler_task_runner: None,
        }
    }
}

/// `SchedulerImpl::PerThreadState`: the state of one task runner.
#[derive(Default)]
struct PerThreadState {
    /// The number of sequences that post tasks to this runner. The entry is
    /// removed when it reaches zero.
    num_sequences: usize,
    /// Whether `run_next_task` is posted or running on this runner.
    running: bool,
    /// When the next `run_next_task` was posted.
    run_next_task_scheduled: TimeTicks,
}

/// The state that the scheduler's mutex guards.
#[derive(Default)]
struct SchedulerState {
    /// `scheduler_sequence_map_`, by sequence ID.
    sequences: BTreeMap<u32, SequenceState>,
    /// `per_thread_state_map_`, by the key of the runner. See [`runner_key`].
    per_thread: BTreeMap<usize, PerThreadState>,
}

impl SchedulerState {
    fn sequence(&self, id: SequenceId) -> Option<&SequenceState> {
        self.sequences.get(&id.get_unsafe_value())
    }

    fn sequence_mut(&mut self, id: SequenceId) -> Option<&mut SequenceState> {
        self.sequences.get_mut(&id.get_unsafe_value())
    }

    /// `GetThreadState(task_runner)`.
    ///
    /// # Panics
    /// Panics if the runner has no sequences, as the C++ `CHECK` does.
    fn thread(&mut self, key: usize) -> &mut PerThreadState {
        assert!(
            self.per_thread.contains_key(&key),
            "the task runner has no sequences"
        );
        self.per_thread.entry(key).or_default()
    }
}

/// The key of a runner in the per-thread map. It is the address of the runner.
fn runner_key(runner: &Arc<dyn ThreadTaskRunner>) -> usize {
    Arc::as_ptr(runner) as *const () as usize
}

/// Locks a mutex, and goes on if another thread panicked while it was held.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `GetTaskFlowId`: the ID of the trace flow of a task. The XOR mask reduces the
/// chance that it collides with the flows of other tasks.
pub fn get_task_flow_id(sequence_id: u32, order_num: u64) -> u64 {
    // First 64 bits of SHA256("gpu::Scheduler"), as a big-endian integer.
    const MASK: u64 = 0x03af_6247_0b04_0902;
    MASK ^ (u64::from(sequence_id) << 32) ^ order_num
}

/// `RecordSchedulerTimeHistogram`: the histogram, and the one for the priority.
/// The buckets are the C++ `kMin` (10 us), `kMax` (30 s) and `kBuckets` (100).
fn record_scheduler_time_histogram(
    histograms: &dyn SchedulerHistograms,
    histogram_name: &str,
    priority_str: &str,
    sample: TimeDelta,
) {
    const MIN: TimeDelta = TimeDelta::from_micros(10);
    const MAX: TimeDelta = TimeDelta::from_secs(30);
    const BUCKETS: usize = 100;
    histograms.record_time(histogram_name, sample, MIN, MAX, BUCKETS);
    histograms.record_time(
        &format!("{histogram_name}.{priority_str}Priority"),
        sample,
        MIN,
        MAX,
        BUCKETS,
    );
}

/// `RecordSchedulerPercentageHistogram`: the histogram, and the one for the
/// priority.
fn record_scheduler_percentage_histogram(
    histograms: &dyn SchedulerHistograms,
    histogram_name: &str,
    priority_str: &str,
    sample: i32,
) {
    histograms.record_percentage(histogram_name, sample);
    histograms.record_percentage(&format!("{histogram_name}.{priority_str}Priority"), sample);
}

/// `RunTaskWithOrderNumber`: runs `task` under `order_num`. If the task finishes
/// (it did not pause with `ContinueTask`), releases `release` if it has data,
/// finishes processing `order_num`, and returns true. Must be called without
/// the scheduler's locks, because begin and finish can call back into the
/// scheduler through enable and disable.
fn run_task_with_order_number(
    sync_point_manager: &SyncPointManager,
    order_data: Arc<gpu_command_buffer_s11::sync_point_manager::SyncPointOrderData>,
    order_num: u64,
    release: &SyncToken,
    task: OnceClosure,
) -> bool {
    order_data.begin_processing_order_number(order_num);
    task();
    if !order_data.is_processing_order_number() {
        return false;
    }
    if release.has_data() {
        sync_point_manager.ensure_fence_sync_released(release, ReleaseCause::TaskCompletionRelease);
    }
    order_data.finish_processing_order_number(order_num);
    true
}

/// `ToWaitSequenceId`.
fn to_wait_sequence_id(id: SequenceId) -> WaitSequenceId {
    WaitSequenceId::from_unsafe_value(id.get_unsafe_value())
}

/// `FromWaitSequenceId`.
fn from_wait_sequence_id(id: WaitSequenceId) -> SequenceId {
    SequenceId::from_unsafe_value(id.get_unsafe_value())
}

/// `base::Clock` of the task graph: `base::TimeTicks::Now()`, from the moment
/// the scheduler was made.
struct SystemClock {
    origin: std::time::Instant,
}

impl TaskGraphClock for SystemClock {
    fn now(&self) -> TimeTicks {
        // The origin is one second after zero, so that no time is null.
        let micros = i64::try_from(self.origin.elapsed().as_micros()).unwrap_or(i64::MAX / 2);
        TimeTicks::from_origin(TimeDelta::from_micros(micros.saturating_add(1_000_000)))
    }
}

/// The overrides of `SchedulerImpl::Sequence`. The graph calls them with the
/// graph locked. Only `OnFrontTaskUnblocked` is overridden in the C++ code that
/// does work here; the begin, finish and continue steps are done by the
/// scheduler itself, under the same lock.
struct SchedulerHooks {
    scheduler: Weak<Scheduler>,
}

impl SequenceHooks for SchedulerHooks {
    /// `SchedulerImpl::Sequence::OnFrontTaskUnblocked`: `TryScheduleSequence`.
    fn on_front_task_unblocked(
        &self,
        graph: &mut GraphState,
        sequence_id: SequenceId,
        _order_num: u64,
    ) {
        let Some(scheduler) = self.scheduler.upgrade() else {
            return;
        };
        let mut state = lock(&scheduler.state);
        scheduler.try_schedule_sequence(graph, &mut state, sequence_id);
    }
}

/// `gpu::Scheduler` and `gpu::SchedulerImpl`.
pub struct Scheduler {
    /// The scheduler itself, for the posted tasks and the hooks.
    me: Weak<Scheduler>,
    task_graph: TaskGraph,
    histograms: Arc<dyn SchedulerHistograms>,
    hooks: Arc<SchedulerHooks>,
    state: Mutex<SchedulerState>,
}

/// `gpu::SchedulerImpl`: the name of [`Scheduler`], which is the only
/// implementation.
pub type SchedulerImpl = Scheduler;

impl Drop for Scheduler {
    /// `~Scheduler`: `DCHECK(scheduler_sequence_map_.empty())`.
    fn drop(&mut self) {
        debug_assert!(
            lock(&self.state).sequences.is_empty(),
            "the scheduler was dropped with sequences"
        );
    }
}

/// The calls that a [`SchedulerTaskRunner`] makes on the scheduler.
impl ScheduleTaskSink for Scheduler {
    /// `Scheduler::ScheduleTask(sequence_id, task_closure)`. The name of the
    /// inherent `schedule_task` is taken by the `Task` version, so this calls
    /// [`Scheduler::schedule_task_closure`].
    fn schedule_task(&self, sequence_id: SequenceId, task: SendOnceClosure) {
        self.schedule_task_closure(sequence_id, task);
    }
}

impl Scheduler {
    /// `Scheduler::Create(sync_point_manager)`. The clock is the system clock,
    /// and no histograms are recorded.
    pub fn create(sync_point_manager: Arc<SyncPointManager>) -> Arc<Self> {
        let clock = SystemClock {
            origin: std::time::Instant::now(),
        };
        Self::with_clock_and_histograms(
            sync_point_manager,
            Arc::new(clock),
            Arc::new(NoSchedulerHistograms),
        )
    }

    /// `Scheduler::Create(sync_point_manager)` with the clock that the task graph
    /// reads, and the histograms that the scheduler records.
    pub fn with_clock_and_histograms(
        sync_point_manager: Arc<SyncPointManager>,
        clock: Arc<dyn TaskGraphClock>,
        histograms: Arc<dyn SchedulerHistograms>,
    ) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            task_graph: TaskGraph::new(sync_point_manager, clock),
            histograms,
            hooks: Arc::new(SchedulerHooks {
                scheduler: me.clone(),
            }),
            state: Mutex::new(SchedulerState::default()),
        })
    }

    /// `graph_validation_enabled()`.
    pub fn graph_validation_enabled(&self) -> bool {
        self.task_graph.graph_validation_enabled()
    }

    /// `task_graph()`.
    pub fn task_graph(&self) -> &TaskGraph {
        &self.task_graph
    }

    /// `CreateSequence(priority, task_runner)`: a sequence with no namespace.
    pub fn create_sequence(
        &self,
        priority: SchedulingPriority,
        task_runner: Arc<dyn ThreadTaskRunner>,
    ) -> SequenceId {
        self.create_sequence_with_namespace(
            priority,
            task_runner,
            CommandBufferNamespace::INVALID,
            CommandBufferId::default(),
        )
    }

    /// `CreateSequence(priority, task_runner, namespace_id, command_buffer_id)`.
    /// The sequence starts enabled. If `namespace_id` is valid, the sequence
    /// also gets a sync point client state for the command buffer.
    pub fn create_sequence_with_namespace(
        &self,
        priority: SchedulingPriority,
        task_runner: Arc<dyn ThreadTaskRunner>,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> SequenceId {
        let timer_runner = Arc::clone(&task_runner);
        let validation = ValidationRunner {
            task_runner: task_runner.clone(),
            make_timer: Box::new(move |delay, callback| timer_runner.make_timer(delay, callback)),
        };
        let mut sequence = Sequence::new(
            &self.task_graph,
            Some(validation),
            namespace_id,
            command_buffer_id,
        );
        let id = sequence.sequence_id();
        let hooks: Arc<dyn SequenceHooks> = self.hooks.clone();
        sequence.set_hooks(hooks);
        self.task_graph.add_sequence(sequence);

        let (_graph, mut state) = self.lock_both();
        let key = runner_key(&task_runner);
        state.sequences.insert(
            id.get_unsafe_value(),
            SequenceState::new(task_runner, priority),
        );
        state.per_thread.entry(key).or_default().num_sequences += 1;
        id
    }

    /// `CreateSyncPointClientState(sequence_id, namespace_id, command_buffer_id)`.
    /// If the sequence does not exist, the returned state is invalid.
    pub fn create_sync_point_client_state(
        &self,
        sequence_id: SequenceId,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> ScopedSyncPointClientState {
        self.task_graph
            .create_sync_point_client_state(sequence_id, namespace_id, command_buffer_id)
            .unwrap_or_else(ScopedSyncPointClientState::invalid)
    }

    /// `EnableSequence(sequence_id)`.
    pub fn enable_sequence(&self, sequence_id: SequenceId) {
        self.set_enabled(sequence_id, true);
    }

    /// `DisableSequence(sequence_id)`.
    pub fn disable_sequence(&self, sequence_id: SequenceId) {
        self.set_enabled(sequence_id, false);
    }

    /// `GetSequenceDefaultPriority(sequence_id)`. Normal if there is no such
    /// sequence.
    pub fn get_sequence_default_priority(&self, sequence_id: SequenceId) -> SchedulingPriority {
        let state = lock(&self.state);
        state
            .sequence(sequence_id)
            .map_or(SchedulingPriority::Normal, |sequence| {
                sequence.default_priority
            })
    }

    /// `GetSequencePriority(sequence_id)`. Normal if there is no such sequence.
    pub fn get_sequence_priority(&self, sequence_id: SequenceId) -> SchedulingPriority {
        let state = lock(&self.state);
        state
            .sequence(sequence_id)
            .map_or(SchedulingPriority::Normal, |sequence| {
                sequence.current_priority
            })
    }

    /// `SetSequencePriority(sequence_id, priority)`.
    pub fn set_sequence_priority(&self, sequence_id: SequenceId, priority: SchedulingPriority) {
        let mut state = lock(&self.state);
        if let Some(sequence) = state.sequence_mut(sequence_id) {
            sequence.current_priority = priority;
        }
    }

    /// `GetTaskRunner(sequence_id)`: the runner of the sequence. The first call
    /// makes it, and later calls return the same runner.
    ///
    /// # Panics
    /// Panics if the sequence does not exist, as the C++ `CHECK` does.
    pub fn get_task_runner(self: &Arc<Self>, sequence_id: SequenceId) -> Arc<SchedulerTaskRunner> {
        let mut state = lock(&self.state);
        let sink: Arc<dyn ScheduleTaskSink> = self.clone();
        let Some(sequence) = state.sequence_mut(sequence_id) else {
            panic!("GetTaskRunner of a sequence that does not exist");
        };
        if let Some(runner) = &sequence.scheduler_task_runner {
            return Arc::clone(runner);
        }
        let runner = SchedulerTaskRunner::new(&sink, sequence_id);
        sequence.scheduler_task_runner = Some(Arc::clone(&runner));
        runner
    }

    /// `ScheduleTask(task)`.
    pub fn schedule_task(&self, task: Task) {
        let (mut graph, mut state) = self.lock_both();
        self.schedule_task_locked(&mut graph, &mut state, task);
    }

    /// `ScheduleTask(sequence_id, task_closure)`.
    pub fn schedule_task_closure(&self, sequence_id: SequenceId, task_closure: OnceClosure) {
        self.schedule_task(Task::with_closure(
            sequence_id,
            task_closure,
            Vec::new(),
            SyncToken::default(),
            None,
        ));
    }

    /// `ScheduleTasks(tasks)`: all of them, under one lock.
    pub fn schedule_tasks(&self, tasks: Vec<Task>) {
        let (mut graph, mut state) = self.lock_both();
        for task in tasks {
            self.schedule_task_locked(&mut graph, &mut state, task);
        }
    }

    /// `ContinueTask(sequence_id, task_callback)`. Must be called while running
    /// a task of the sequence.
    pub fn continue_task(&self, sequence_id: SequenceId, task_callback: TaskCallback) {
        let mut graph = self.task_graph.lock();
        graph.with_sequence(sequence_id, |sequence, _| {
            sequence.continue_task(task_callback)
        });
    }

    /// `ContinueTask(sequence_id, task_closure)`.
    pub fn continue_task_closure(&self, sequence_id: SequenceId, task_closure: OnceClosure) {
        let mut graph = self.task_graph.lock();
        graph.with_sequence(sequence_id, |sequence, _| {
            sequence.continue_task_closure(task_closure)
        });
    }

    /// `CreateWaitSequence(priority, task_runner)`.
    pub fn create_wait_sequence(
        &self,
        priority: SchedulingPriority,
        task_runner: Arc<dyn ThreadTaskRunner>,
    ) -> WaitSequenceId {
        to_wait_sequence_id(self.create_sequence(priority, task_runner))
    }

    /// `DestroyWaitSequence(wait_sequence_id)`.
    ///
    /// # Panics
    /// Panics if the wait sequence does not exist, or if it is not destroyed on
    /// its task runner's thread, as the C++ `CHECK`s do.
    pub fn destroy_wait_sequence(&self, wait_sequence_id: WaitSequenceId) {
        let sequence_id = from_wait_sequence_id(wait_sequence_id);
        {
            let (_graph, state) = self.lock_both();
            let sequence = state.sequence(sequence_id);
            assert!(
                sequence.is_some(),
                "DestroyWaitSequence of a sequence that does not exist"
            );
            assert!(
                sequence.is_some_and(|sequence| sequence.task_runner.belongs_to_current_thread()),
                "DestroyWaitSequence is not on the task runner of the sequence"
            );
        }
        self.destroy_sequence(sequence_id);
    }

    /// `WaitForSyncTokens(wait_sequence_id, sync_token_fences, callback)`.
    pub fn wait_for_sync_tokens(
        &self,
        wait_sequence_id: WaitSequenceId,
        sync_token_fences: Vec<SyncToken>,
        callback: OnceClosure,
    ) {
        self.schedule_task(Task::with_closure(
            from_wait_sequence_id(wait_sequence_id),
            callback,
            sync_token_fences,
            SyncToken::default(),
            None,
        ));
    }

    /// `DestroySequence(sequence_id)`. Drops the sequence and any task of it
    /// that has not run.
    ///
    /// # Panics
    /// Panics if the sequence does not exist, as the C++ `CHECK` does.
    pub fn destroy_sequence(&self, sequence_id: SequenceId) {
        // The C++ calls `ShutDown()` on the runner with the lock released, since
        // the runner takes its own lock. The runner stays in the sequence until
        // it is removed, so a concurrent `GetTaskRunner` gets it back shut down.
        let runner = {
            let state = lock(&self.state);
            assert!(
                state.sequence(sequence_id).is_some(),
                "DestroySequence of a sequence that does not exist"
            );
            state
                .sequence(sequence_id)
                .and_then(|sequence| sequence.scheduler_task_runner.clone())
        };
        if let Some(runner) = runner {
            runner.shut_down();
        }
        {
            let (mut graph, mut state) = self.lock_both();
            assert!(
                state.sequence(sequence_id).is_some(),
                "DestroySequence of a sequence that does not exist"
            );
            let key = state
                .sequence(sequence_id)
                .map(|sequence| runner_key(&sequence.task_runner));
            // The sequences that this one waits for. The C++ destructor
            // schedules them again.
            let releases: Vec<SequenceId> = graph
                .get_sequence(sequence_id)
                .map(|sequence| {
                    sequence
                        .wait_fences_for_scheduler()
                        .into_iter()
                        .map(|(_, release)| release)
                        .collect()
                })
                .unwrap_or_default();
            if let Some(key) = key {
                let thread = state.thread(key);
                thread.num_sequences = thread.num_sequences.saturating_sub(1);
                if thread.num_sequences == 0 {
                    state.per_thread.remove(&key);
                }
            }
            state.sequences.remove(&sequence_id.get_unsafe_value());
            for release in releases {
                if state.sequence(release).is_some() {
                    self.try_schedule_sequence(&mut graph, &mut state, release);
                }
            }
        }
        self.task_graph.destroy_sequence(sequence_id);
    }

    /// `ShouldYield(sequence_id)`: whether the running sequence should yield to
    /// a sequence that runs first on its runner.
    pub fn should_yield(&self, sequence_id: SequenceId) -> bool {
        let (mut graph, mut state) = self.lock_both();
        let Some(running) = state.sequence(sequence_id) else {
            return false;
        };
        let key = runner_key(&running.task_runner);
        // FindNextTask looks at the runner of the running sequence, which is
        // the current thread in the C++.
        let Some(next) = find_next_task(&mut graph, &mut state, key) else {
            return false;
        };
        should_yield_to(&state, sequence_id, next)
    }

    /// Takes the graph lock, then the scheduler mutex.
    fn lock_both(&self) -> (MutexGuard<'_, GraphState>, MutexGuard<'_, SchedulerState>) {
        let graph = self.task_graph.lock();
        let state = lock(&self.state);
        (graph, state)
    }

    /// `SetEnabled` and `OnSequenceEnabledChanged`.
    fn set_enabled(&self, sequence_id: SequenceId, enabled: bool) {
        let (mut graph, mut state) = self.lock_both();
        let changed = match state.sequence_mut(sequence_id) {
            Some(sequence) if sequence.enabled != enabled => {
                sequence.enabled = enabled;
                true
            }
            _ => false,
        };
        if changed {
            self.try_schedule_sequence(&mut graph, &mut state, sequence_id);
        }
    }

    /// `ScheduleTaskLocked(task)`. A task of a sequence that does not exist is
    /// dropped.
    fn schedule_task_locked(&self, graph: &mut GraphState, state: &mut SchedulerState, task: Task) {
        let sequence_id = task.sequence_id;
        if state.sequence(sequence_id).is_none() {
            return;
        }
        let Task {
            task_callback,
            task_closure,
            sync_token_fences,
            release,
            report_callback,
            ..
        } = task;
        let added = match task_callback {
            Some(callback) => graph.with_sequence(sequence_id, |sequence, _| {
                sequence.add_task(callback, sync_token_fences, release, report_callback)
            }),
            None => {
                let closure: OnceClosure = task_closure.unwrap_or_else(|| Box::new(|| {}));
                graph.with_sequence(sequence_id, |sequence, _| {
                    sequence.add_task_closure(closure, sync_token_fences, release, report_callback)
                })
            }
        };
        if added.is_some() {
            self.try_schedule_sequence(graph, state, sequence_id);
        }
    }

    /// `TryScheduleSequence(sequence)`: puts a sequence into the scheduling
    /// order, or updates its priority if it is running, and wakes up the runner
    /// if it has work to do.
    fn try_schedule_sequence(
        &self,
        graph: &mut GraphState,
        state: &mut SchedulerState,
        sequence_id: SequenceId,
    ) {
        let Some(sequence) = state.sequence(sequence_id) else {
            return;
        };
        let runner = Arc::clone(&sequence.task_runner);
        let key = runner_key(&runner);
        if sequence.running_state == RunningState::Running {
            // Update the priority of the running sequence, because of sync token
            // releases.
            let priority = sequence.current_priority;
            if let Some(running) = state.sequence_mut(sequence_id) {
                running.scheduling_state.priority = priority;
            }
            debug_assert!(state.thread(key).running);
            return;
        }
        // Insert into the scheduling order, if the sequence is not there yet.
        if sequence.running_state != RunningState::Scheduled
            && has_tasks_and_enabled(graph, state, sequence_id)
        {
            set_scheduled(graph, state, sequence_id);
        }
        // Wake up RunNextTask if the sequence has work to do. If the thread is
        // not running, all other sequences were empty, or waiting for another
        // thread.
        if !state.thread(key).running && has_any_unblocked_tasks_on_runner(graph, state, key) {
            let now = runner.now_ticks();
            let thread = state.thread(key);
            thread.running = true;
            thread.run_next_task_scheduled = now;
            self.post_run_next_task(runner);
        }
    }

    /// Posts `RunNextTask` on `runner`. The task holds the scheduler weakly.
    fn post_run_next_task(&self, runner: Arc<dyn ThreadTaskRunner>) {
        let scheduler = self.me.clone();
        let task_runner = Arc::clone(&runner);
        runner.post_task(Box::new(move || {
            if let Some(scheduler) = scheduler.upgrade() {
                scheduler.run_next_task(task_runner);
            }
        }));
    }

    /// `RunNextTask()`: runs one task of the runner, then posts the next call if
    /// there is more to do. Each step takes the locks for itself, and the task
    /// runs without them.
    fn run_next_task(&self, runner: Arc<dyn ThreadTaskRunner>) {
        let key = runner_key(&runner);
        {
            let (mut graph, mut state) = self.lock_both();
            if !state.per_thread.contains_key(&key) {
                // The thread has no sequences.
                return;
            }
            let Some(sequence_id) = find_next_task(&mut graph, &mut state, key) else {
                // There is no runnable sequence, so the thread goes to sleep.
                state.thread(key).running = false;
                return;
            };
            // The lock is released while the task runs, inside execute_sequence.
            let _ = self.execute_sequence(graph, state, sequence_id, &runner);
        }
        {
            let (mut graph, mut state) = self.lock_both();
            if !state.per_thread.contains_key(&key) {
                return;
            }
            if !has_any_unblocked_tasks_on_runner(&mut graph, &state, key) {
                state.thread(key).running = false;
                return;
            }
            let now = runner.now_ticks();
            state.thread(key).run_next_task_scheduled = now;
            self.post_run_next_task(runner);
        }
    }

    /// `ExecuteSequence(sequence_id)`: runs the first task of the sequence. The
    /// locks are given in, released while the task runs, and taken again before
    /// the function returns.
    fn execute_sequence<'a>(
        &'a self,
        mut graph: MutexGuard<'a, GraphState>,
        mut state: MutexGuard<'a, SchedulerState>,
        sequence_id: SequenceId,
        runner: &Arc<dyn ThreadTaskRunner>,
    ) -> (MutexGuard<'a, GraphState>, MutexGuard<'a, SchedulerState>) {
        let key = runner_key(runner);
        let run_scheduled = state.thread(key).run_next_task_scheduled;
        let Some(default_priority) = state
            .sequence(sequence_id)
            .map(|sequence| sequence.default_priority)
        else {
            return (graph, state);
        };
        let priority_str = scheduling_priority_to_string(default_priority);
        // Subsampling these metrics reduced CPU utilization (crbug.com/1295441).
        let log_histograms = self.histograms.should_record_subsampled(0.001);
        if log_histograms {
            let now = runner.now_ticks();
            let times = graph
                .get_sequence(sequence_id)
                .and_then(|sequence| sequence.front_task_times());
            let waiting = graph
                .get_sequence(sequence_id)
                .map(|sequence| sequence.front_task_waiting_dependency_delta());
            let histograms = self.histograms.as_ref();
            record_scheduler_time_histogram(
                histograms,
                "GPU.Scheduler.ThreadSuspendedTime",
                priority_str,
                now - run_scheduled,
            );
            if let Some(waiting) = waiting {
                record_scheduler_time_histogram(
                    histograms,
                    "GPU.Scheduler.TaskDependencyTime",
                    priority_str,
                    waiting,
                );
            }
            if let Some((registration, running_ready)) = times {
                // The delay between when the front task was ready to run (no more
                // dependencies) and now.
                record_scheduler_time_histogram(
                    histograms,
                    "GPU.Scheduler.TaskSchedulingDelayTime",
                    priority_str,
                    now - running_ready,
                );
                // The delay between when the front task was registered and now.
                record_scheduler_time_histogram(
                    histograms,
                    "GPU.Scheduler.TaskTotalDelayTime",
                    priority_str,
                    now - registration,
                );
            }
        }

        // BeginTask of SchedulerImpl::Sequence: the sequence is running before
        // the task starts.
        if let Some(sequence) = state.sequence_mut(sequence_id) {
            debug_assert_eq!(sequence.running_state, RunningState::Scheduled);
            sequence.running_state = RunningState::Running;
        }
        let Some((order_num, task_closure)) = graph
            .with_sequence(sequence_id, |sequence, concurrency| {
                sequence.begin_task(concurrency)
            })
        else {
            return (graph, state);
        };
        let release = graph
            .get_sequence(sequence_id)
            .map(|sequence| *sequence.current_task_release())
            .unwrap_or_default();
        let order_data = graph
            .get_sequence(sequence_id)
            .map(|sequence| Arc::clone(sequence.order_data()));
        // Begin and finish of the order number can call back into the scheduler
        // through enable and disable, so the locks are released here.
        drop(state);
        drop(graph);
        if let Some(order_data) = order_data {
            run_task_with_order_number(
                self.task_graph.sync_point_manager(),
                order_data,
                order_num,
                &release,
                task_closure,
            );
        }

        let mut graph = self.task_graph.lock();
        let mut state = lock(&self.state);
        // The C++ does the rest only if the sequence still exists. Then
        // FinishTask of SchedulerImpl::Sequence: the sequence is scheduled again.
        let ratio = match state.sequence_mut(sequence_id) {
            Some(sequence) => {
                sequence.running_state = RunningState::Scheduled;
                graph.with_sequence(sequence_id, |sequence, concurrency| {
                    sequence.finish_task(concurrency);
                    sequence.last_task_concurrency_ratio()
                })
            }
            None => None,
        };
        if let (true, Some(ratio)) = (log_histograms, ratio) {
            // `std::round` and then the conversion to int, as in the C++.
            let percent = (ratio * 100.0).round() as i32;
            record_scheduler_percentage_histogram(
                self.histograms.as_ref(),
                "GPU.Scheduler.PercentConcurrentTaskExecution",
                priority_str,
                percent,
            );
        }
        (graph, state)
    }
}

/// `SchedulerImpl::Sequence::IsRunnable()`: enabled, not running, and with
/// tasks. This does not mean that the front task is unblocked.
fn is_runnable(graph: &mut GraphState, state: &SchedulerState, sequence_id: SequenceId) -> bool {
    state.sequence(sequence_id).is_some_and(|sequence| {
        sequence.enabled
            && sequence.running_state != RunningState::Running
            && graph
                .get_sequence(sequence_id)
                .is_some_and(|tasks| tasks.has_tasks())
    })
}

/// `HasTasksAndEnabled()`.
fn has_tasks_and_enabled(
    graph: &mut GraphState,
    state: &SchedulerState,
    sequence_id: SequenceId,
) -> bool {
    state
        .sequence(sequence_id)
        .is_some_and(|sequence| sequence.enabled)
        && graph
            .get_sequence(sequence_id)
            .is_some_and(|tasks| tasks.has_tasks())
}

/// `SetScheduled()`: marks the sequence as scheduled, and returns the state
/// that orders it. The sequence must have tasks and be enabled.
fn set_scheduled(
    graph: &mut GraphState,
    state: &mut SchedulerState,
    sequence_id: SequenceId,
) -> Option<SchedulingState> {
    let order_num = graph.get_sequence(sequence_id)?.front_task_order_num()?;
    let sequence = state.sequence_mut(sequence_id)?;
    sequence.running_state = RunningState::Scheduled;
    sequence.scheduling_state = SchedulingState {
        sequence_id,
        priority: sequence.current_priority,
        order_num,
    };
    Some(sequence.scheduling_state)
}

/// `ShouldYieldTo`: whether `running` should yield to `other`.
fn should_yield_to(state: &SchedulerState, running: SequenceId, other: SequenceId) -> bool {
    let (Some(running), Some(other)) = (state.sequence(running), state.sequence(other)) else {
        return false;
    };
    if runner_key(&running.task_runner) != runner_key(&other.task_runner) {
        return false;
    }
    if running.running_state != RunningState::Running {
        return false;
    }
    SchedulingState::runs_before(&other.scheduling_state, &running.scheduling_state)
}

/// `HasAnyUnblockedTasksOnRunner(task_runner)`: whether any enabled sequence of
/// the runner has an unblocked front task.
fn has_any_unblocked_tasks_on_runner(
    graph: &mut GraphState,
    state: &SchedulerState,
    key: usize,
) -> bool {
    state.sequences.iter().any(|(id, sequence)| {
        runner_key(&sequence.task_runner) == key
            && sequence.enabled
            && graph
                .get_sequence(SequenceId::from_unsafe_value(*id))
                .is_some_and(|tasks| tasks.is_front_task_unblocked())
    })
}

/// `GetSortedRunnableSequences`: the runnable sequences, highest priority and
/// lowest order number first. Each one is marked as scheduled.
fn get_sorted_runnable_sequences(
    graph: &mut GraphState,
    state: &mut SchedulerState,
) -> Vec<SchedulingState> {
    let ids: Vec<SequenceId> = state
        .sequences
        .keys()
        .map(|id| SequenceId::from_unsafe_value(*id))
        .collect();
    let mut sorted = Vec::new();
    for id in ids {
        if is_runnable(graph, state, id) {
            if let Some(scheduling_state) = set_scheduled(graph, state, id) {
                sorted.push(scheduling_state);
            }
        }
    }
    // A stable sort, as the C++ `std::stable_sort`.
    sorted.sort_by_key(|entry| (entry.priority, entry.order_num));
    sorted
}

/// `FindNextTaskFromRoot(root_sequence)`: the sequence of the next task that can
/// run under the root's dependencies, on the runner `key`. The dependencies are
/// visited in order of their order numbers. A dependency on a sequence of another
/// runner is visited, but its task is not run here.
fn find_next_task_from_root(
    graph: &mut GraphState,
    state: &SchedulerState,
    root: Option<SequenceId>,
    key: usize,
) -> Option<SequenceId> {
    let root = root?;
    state.sequence(root)?;
    // Do not look at disabled sequences, sequences without tasks, and running
    // sequences. A running sequence's order number is updated before it finishes,
    // which can make the dependencies look circular.
    if !is_runnable(graph, state, root) {
        return None;
    }
    let first_task_order_num = graph.get_sequence(root)?.front_task_order_num()?;
    let fences = graph.get_sequence(root)?.wait_fences_for_scheduler();
    // First, recurse into any dependency that must run before the first task of
    // the root.
    for (fence_order_num, release_sequence_id) in fences.iter().copied() {
        if fence_order_num > first_task_order_num {
            break;
        }
        // The dependency may be the sequence that is running now, with its
        // release not done yet. Skip it when its front task is already ahead.
        if state.sequence(release_sequence_id).is_some()
            && has_tasks_and_enabled(graph, state, release_sequence_id)
            && graph
                .get_sequence(release_sequence_id)
                .and_then(|sequence| sequence.front_task_order_num())
                .is_some_and(|order| order >= fence_order_num)
        {
            continue;
        }
        if let Some(found) = find_next_task_from_root(graph, state, Some(release_sequence_id), key)
        {
            return Some(found);
        }
    }
    // The root's dependencies may all be on another thread. Return the root only
    // if its dependencies are done, and it runs on this thread.
    let are_dependencies_done = fences
        .first()
        .is_none_or(|(order_num, _)| *order_num > first_task_order_num);
    let on_this_runner = state
        .sequence(root)
        .is_some_and(|sequence| runner_key(&sequence.task_runner) == key);
    (are_dependencies_done && on_this_runner).then_some(root)
}

/// `FindNextTask()`: the next task of the runner `key`, from the sorted runnable
/// sequences.
fn find_next_task(
    graph: &mut GraphState,
    state: &mut SchedulerState,
    key: usize,
) -> Option<SequenceId> {
    let sorted = get_sorted_runnable_sequences(graph, state);
    for scheduling_state in sorted {
        if let Some(sequence_id) =
            find_next_task_from_root(graph, state, Some(scheduling_state.sequence_id), key)
        {
            return Some(sequence_id);
        }
    }
    None
}
