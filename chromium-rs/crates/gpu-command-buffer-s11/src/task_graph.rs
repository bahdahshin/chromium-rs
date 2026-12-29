// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/task_graph.h` and `.cc`.
//!
//! A [`TaskGraph`] keeps [`Sequence`]s of tasks. A task can wait for sync
//! tokens that other sequences release, and the graph runs the task when the
//! waits are over. The sequences are stored in the graph, and the graph is
//! guarded by one lock, the C++ `lock_`: [`TaskGraph::lock`] returns the guard,
//! and [`GraphState`] is what the guard protects.
//!
//! Differences from the C++:
//! - The lock is a `Mutex` around [`GraphState`]. The C++ methods that need
//!   `lock_` take the guard instead. The `EXCLUSIVE_LOCKS_REQUIRED` methods are
//!   methods of [`Sequence`] or [`GraphState`], which are only reachable through
//!   the guard.
//! - `base::TimeTicks::Now()` is read from a [`TaskGraphClock`], and the
//!   validation timer is a [`RetainingOneShotTimerHolder`] built on the traits
//!   of `gpu_command_buffer_s7`.
//! - Tasks are closures that take a [`FenceSyncReleaseDelegate`] when they run.
//!   The delegate is copied when the task begins, which gives the same release
//!   bound as the C++ `release_delegate_`, since that is reset only in
//!   `BeginTask()`.
//! - The sequences of the C++ `TaskGraph` pointer are `Weak` pointers here, and
//!   a callback that runs after the graph is gone does nothing.
//! - `OnFrontTaskUnblocked()` is a method with the empty C++ base body. The
//!   subclasses that override it are not in this file.
//! - `DCHECK`, `LOG(DFATAL)` and `DVLOG` are `debug_assert!` or left out, and
//!   `LOG(ERROR)` for wait-without-release and circular waits is left out. The
//!   `CHECK` calls are `assert!`s with a `# Panics` note.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use chromium_base::time::{TimeDelta, TimeTicks};
use gpu_command_buffer_client_s1::sync_token::{
    reduce_sync_tokens, CommandBufferId, SyncPointClientId, SyncToken,
};
use gpu_command_buffer_s1::constants::CommandBufferNamespace;
use gpu_command_buffer_s2::sequence_id::SequenceId;
use gpu_command_buffer_s7::retaining_one_shot_timer_holder::{
    RetainingOneShotTimerHolder, SingleThreadTaskRunner, TimerFactory,
};

use crate::sync_point_manager::{
    ReleaseCause, ReleaseClosure, SyncPointClientState, SyncPointManager, SyncPointOrderData,
};

/// A closure that runs once, `base::OnceClosure`.
pub type OnceClosure = Box<dyn FnOnce() + Send>;

/// `gpu::TaskCallback`: a task that gets the release delegate when it runs.
pub type TaskCallback = Box<dyn FnOnce(&mut FenceSyncReleaseDelegate) + Send>;

/// `gpu::ReportingCallback`: told when the task is ready to run.
pub type ReportingCallback = Box<dyn FnOnce(TimeTicks) + Send>;

/// The clock for `base::TimeTicks::Now()`. The graph reads it under its lock,
/// on any thread.
pub trait TaskGraphClock: Send + Sync {
    /// `base::TimeTicks::Now()`.
    fn now(&self) -> TimeTicks;
}

/// Locks a mutex, and goes on if another thread panicked while it was held.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `UpdateReleaseCount`: keeps the larger release count of a client.
fn update_release_count(
    release_map: &mut BTreeMap<SyncPointClientId, u64>,
    client_id: SyncPointClientId,
    release: u64,
) {
    match release_map.get_mut(&client_id) {
        Some(current) => {
            if *current < release {
                *current = release;
            }
        }
        None => {
            release_map.insert(client_id, release);
        }
    }
}

/// `gpu::FenceSyncReleaseDelegate`: releases fence syncs during a task.
pub struct FenceSyncReleaseDelegate {
    sync_point_manager: Arc<SyncPointManager>,
    release_upperbound: SyncToken,
}

impl FenceSyncReleaseDelegate {
    /// `FenceSyncReleaseDelegate(sync_point_manager)`.
    pub fn new(sync_point_manager: Arc<SyncPointManager>) -> Self {
        Self {
            sync_point_manager,
            release_upperbound: SyncToken::default(),
        }
    }

    /// `Release()`: releases the fence sync with the release count given at
    /// task registration.
    pub fn release(&self) {
        self.sync_point_manager.ensure_fence_sync_released(
            &self.release_upperbound,
            ReleaseCause::ExplicitClientRelease,
        );
    }

    /// `Release(release)`: releases the fence sync with the count `release`,
    /// which should be no greater than the count given at task registration.
    /// A larger count is changed to the registered count.
    ///
    /// # Panics
    /// Debug builds panic on a larger count, as the C++ `LOG(DFATAL)` does.
    pub fn release_up_to(&self, release: u64) {
        let registered = self.release_upperbound.release_count();
        debug_assert!(
            release <= registered,
            "Attempt to release fence sync with a release count larger than what was specified at task registration."
        );
        let release = release.min(registered);
        let request = SyncToken::new(
            self.release_upperbound.namespace_id(),
            self.release_upperbound.command_buffer_id(),
            release,
        );
        self.sync_point_manager
            .ensure_fence_sync_released(&request, ReleaseCause::ExplicitClientRelease);
    }

    /// `Reset(release_upperbound)`. Used by the sequence when a task begins.
    pub fn reset(&mut self, release_upperbound: SyncToken) {
        self.release_upperbound = release_upperbound;
    }
}

/// `gpu::ScopedSyncPointClientState`: destroys the sync point client state
/// when it is dropped or reset. It is move-only.
///
/// The graph is held through a `Weak` pointer, so that this object does not
/// keep the graph alive. If the graph is gone, a reset does nothing.
pub struct ScopedSyncPointClientState {
    task_graph: Option<Weak<Mutex<GraphState>>>,
    sequence_id: SequenceId,
    namespace_id: CommandBufferNamespace,
    command_buffer_id: CommandBufferId,
}

impl ScopedSyncPointClientState {
    /// The state that is not valid: `ScopedSyncPointClientState()`.
    pub fn invalid() -> Self {
        Self {
            task_graph: None,
            sequence_id: SequenceId::from_unsafe_value(0),
            namespace_id: CommandBufferNamespace::INVALID,
            command_buffer_id: CommandBufferId::default(),
        }
    }

    /// `explicit operator bool`: true if this object will destroy a state.
    pub fn is_valid(&self) -> bool {
        self.task_graph.is_some()
    }

    /// `Reset()`: destroys the corresponding sync point client state, if this
    /// object is valid.
    pub fn reset(&mut self) {
        let Some(task_graph) = self.task_graph.take() else {
            return;
        };
        if let Some(state) = task_graph.upgrade() {
            destroy_sync_point_client_state(
                &state,
                self.sequence_id,
                self.namespace_id,
                self.command_buffer_id,
            );
        }
    }
}

impl Drop for ScopedSyncPointClientState {
    /// `~ScopedSyncPointClientState()`.
    fn drop(&mut self) {
        self.reset();
    }
}

/// `TaskGraph::Sequence::WaitFence`: a wait on `sync_token` that blocks the
/// tasks with an order number of at most `order_num`.
#[derive(Clone)]
struct WaitFence {
    sync_token: SyncToken,
    order_num: u64,
    release_sequence_id: SequenceId,
}

impl WaitFence {
    /// The fields in the order of the C++ `std::tie`.
    fn key(&self) -> (u64, u32, SyncToken) {
        (
            self.order_num,
            self.release_sequence_id.get_unsafe_value(),
            self.sync_token,
        )
    }
}

impl PartialEq for WaitFence {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for WaitFence {}

impl PartialOrd for WaitFence {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for WaitFence {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

/// `TaskGraph::Sequence::Task`.
struct Task {
    /// Always a closure: a `TaskCallback` is bound with the release delegate.
    task_closure: TaskCallback,
    order_num: u64,
    release: SyncToken,
    report_callback: Option<ReportingCallback>,
    /// Only correct once the last fence has been removed, since it is
    /// updated for all fences.
    running_ready: TimeTicks,
    first_dependency_added: TimeTicks,
    registration: TimeTicks,
    /// Whether this task has been validated. Used when graph validation is on.
    validated: bool,
}

impl Task {
    /// `Task(task_closure, order_num, release, report_callback)`.
    fn new(
        task_closure: TaskCallback,
        order_num: u64,
        release: SyncToken,
        report_callback: Option<ReportingCallback>,
        now: TimeTicks,
    ) -> Self {
        Self {
            task_closure,
            order_num,
            release,
            report_callback,
            running_ready: now,
            first_dependency_added: TimeTicks::default(),
            registration: now,
            validated: false,
        }
    }
}

/// The time that the running sequences spent with other running sequences.
///
/// In the C++ this is `running_sequences_`, `last_concurrency_update_time_`
/// and the `current_task_concurrent_time_` of each running sequence. A sequence
/// keeps its entry only while it is running, and its entry is read only then.
#[derive(Default)]
pub struct ConcurrencyTracker {
    last_update: TimeTicks,
    running: BTreeMap<u32, TimeDelta>,
}

impl ConcurrencyTracker {
    /// `UpdateConcurrencyMetrics(now)`.
    fn update(&mut self, now: TimeTicks) {
        if !self.last_update.is_null() {
            let delta = now - self.last_update;
            if delta > TimeDelta::ZERO && self.running.len() > 1 {
                for concurrent in self.running.values_mut() {
                    *concurrent += delta;
                }
            }
        }
        self.last_update = now;
    }
}

/// The methods that a subclass of `TaskGraph::Sequence` overrides in C++
/// (`AddTask`, `BeginTask`, `FinishTask`, `ContinueTask` and
/// `OnFrontTaskUnblocked`), as optional hooks of a [`Sequence`].
///
/// A sequence without hooks does exactly what it did before hooks existed. The
/// hook methods have empty default bodies, so an implementation only writes
/// the ones it needs.
///
/// The first four hooks get the sequence ID only, since the sequence itself is
/// borrowed by the call. `on_front_task_unblocked` also gets the graph, locked,
/// because the C++ override calls the scheduler, which reads other sequences.
/// The graph calls it after the sequence has been released, with the same lock.
pub trait SequenceHooks: Send + Sync {
    /// `AddTask` override. Called after the task is queued, with its order
    /// number.
    fn add_task(&self, _sequence_id: SequenceId, _order_num: u64) {}

    /// `BeginTask` override. Called before the base work of `begin_task`.
    fn begin_task(&self, _sequence_id: SequenceId) {}

    /// `FinishTask` override. Called before the base work of `finish_task`.
    fn finish_task(&self, _sequence_id: SequenceId) {}

    /// `ContinueTask` override. Called before the base work of `continue_task`.
    fn continue_task(&self, _sequence_id: SequenceId) {}

    /// `OnFrontTaskUnblocked` override. Called with the graph lock held, after
    /// the sequence has finished its own update.
    fn on_front_task_unblocked(
        &self,
        _graph: &mut GraphState,
        _sequence_id: SequenceId,
        _order_num: u64,
    ) {
    }
}

/// `TaskGraph::Sequence`: an ordered list of tasks, with the waits of its
/// front task.
pub struct Sequence {
    /// The overrides of a subclass, if any. See [`SequenceHooks`].
    hooks: Option<Arc<dyn SequenceHooks>>,
    task_graph: Weak<Mutex<GraphState>>,
    sync_point_manager: Arc<SyncPointManager>,
    clock: Arc<dyn TaskGraphClock>,
    order_data: Arc<SyncPointOrderData>,
    sequence_id: SequenceId,
    sync_point_states: Vec<Arc<SyncPointClientState>>,
    /// Tasks are added at the back, with an increasing order number. A task
    /// that is continued is added at the front, with the same order number.
    tasks: VecDeque<Task>,
    /// The fences that this sequence waits on, ordered by order number.
    wait_fences: BTreeSet<WaitFence>,
    /// The release of the task that is running, kept while it runs.
    current_task_release: SyncToken,
    current_task_start_time: TimeTicks,
    last_task_concurrency_ratio: f64,
    validation_timer: Option<Arc<RetainingOneShotTimerHolder>>,
}

/// What a sequence needs to validate its tasks on a timer.
pub struct ValidationRunner {
    /// The task runner that the timer runs on.
    pub task_runner: Arc<dyn SingleThreadTaskRunner>,
    /// Makes the timer on `task_runner`.
    pub make_timer: TimerFactory,
}

impl Sequence {
    /// `Sequence(task_graph, validation_runner, namespace_id,
    /// command_buffer_id)`.
    ///
    /// `validation_runner` is used for task dependency validation when graph
    /// validation is enabled. Without it, the owner of the sequence must call
    /// [`TaskGraph::validate_sequence_task_fence_deps`]. If `namespace_id` is
    /// valid, a sync point client state is created that lasts as long as the
    /// sequence.
    ///
    /// # Panics
    /// Panics if the sync point manager already has the command buffer, as the
    /// C++ `CHECK` does.
    pub fn new(
        task_graph: &TaskGraph,
        validation_runner: Option<ValidationRunner>,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> Self {
        let sync_point_manager = Arc::clone(&task_graph.sync_point_manager);
        let order_data = sync_point_manager.create_sync_point_order_data();
        let sequence_id = order_data.sequence_id();
        let mut sequence = Self {
            hooks: None,
            task_graph: Arc::downgrade(&task_graph.state),
            sync_point_manager: Arc::clone(&sync_point_manager),
            clock: Arc::clone(&task_graph.clock),
            order_data,
            sequence_id,
            sync_point_states: Vec::new(),
            tasks: VecDeque::new(),
            wait_fences: BTreeSet::new(),
            current_task_release: SyncToken::default(),
            current_task_start_time: TimeTicks::default(),
            last_task_concurrency_ratio: 0.0,
            validation_timer: None,
        };
        if sync_point_manager.graph_validation_enabled() {
            if let Some(runner) = validation_runner {
                let weak = Arc::downgrade(&task_graph.state);
                let user_task = Box::new(move || {
                    if let Some(state) = weak.upgrade() {
                        validate_sequence(&state, sequence_id.get_unsafe_value());
                    }
                });
                sequence.validation_timer = Some(RetainingOneShotTimerHolder::new(
                    TaskGraph::MAX_VALIDATION_DELAY,
                    TaskGraph::MIN_VALIDATION_DELAY,
                    runner.task_runner,
                    user_task,
                    runner.make_timer,
                ));
            }
        }
        if namespace_id != CommandBufferNamespace::INVALID {
            sequence
                .sync_point_states
                .push(sync_point_manager.create_sync_point_client_state(
                    namespace_id,
                    command_buffer_id,
                    sequence_id,
                ));
        }
        sequence
    }

    /// `sequence_id()`.
    pub fn sequence_id(&self) -> SequenceId {
        self.sequence_id
    }

    /// `order_data()`.
    pub fn order_data(&self) -> &Arc<SyncPointOrderData> {
        &self.order_data
    }

    /// Sets the overrides of a subclass, replacing any earlier hooks. A
    /// sequence without hooks keeps the base behaviour.
    pub fn set_hooks(&mut self, hooks: Arc<dyn SequenceHooks>) {
        self.hooks = Some(hooks);
    }

    /// `lock()`: the mutex that guards the graph (`TaskGraph::lock_`). The
    /// sequence holds only a `Weak` pointer to the graph, so this is `None` once
    /// the graph is gone. Lock the mutex to use the sequence with
    /// [`GraphState::get_sequence`] or [`GraphState::with_sequence`].
    pub fn lock(&self) -> Option<Arc<Mutex<GraphState>>> {
        self.task_graph.upgrade()
    }

    /// `HasTasks()`.
    pub fn has_tasks(&self) -> bool {
        !self.tasks.is_empty()
    }

    /// `current_task_release()`: the release of the task that is running.
    pub fn current_task_release(&self) -> &SyncToken {
        &self.current_task_release
    }

    /// `last_task_concurrency_ratio_`: the ratio of the last finished task. The
    /// C++ subclasses read it.
    pub fn last_task_concurrency_ratio(&self) -> f64 {
        self.last_task_concurrency_ratio
    }

    /// `CreateSyncPointClientState(namespace_id, command_buffer_id)`. The state
    /// lasts until the returned object is reset or the sequence is destroyed.
    pub fn create_sync_point_client_state(
        &mut self,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> ScopedSyncPointClientState {
        self.sync_point_states
            .push(self.sync_point_manager.create_sync_point_client_state(
                namespace_id,
                command_buffer_id,
                self.sequence_id,
            ));
        ScopedSyncPointClientState {
            task_graph: Some(self.task_graph.clone()),
            sequence_id: self.sequence_id,
            namespace_id,
            command_buffer_id,
        }
    }

    /// `AddTask(task_callback, wait_fences, release, report_callback)`. Returns
    /// the order number of the task.
    pub fn add_task(
        &mut self,
        task_callback: TaskCallback,
        wait_fences: Vec<SyncToken>,
        release: SyncToken,
        report_callback: Option<ReportingCallback>,
    ) -> u64 {
        let order_num = self.order_data.generate_unprocessed_order_number();
        let now = self.clock.now();
        self.tasks.push_back(Task::new(
            task_callback,
            order_num,
            release,
            report_callback,
            now,
        ));
        for sync_token in reduce_sync_tokens(&wait_fences) {
            let release_sequence_id = self
                .sync_point_manager
                .get_sync_token_release_sequence_id(&sync_token);
            let fence = WaitFence {
                sync_token,
                order_num,
                release_sequence_id,
            };
            // Only wait if this sequence is not already waiting on the same
            // sync token for the same order number.
            if self.wait_fences.contains(&fence) {
                continue;
            }
            let weak = self.task_graph.clone();
            let waiting_sequence_id = self.sequence_id;
            let release_callback: ReleaseClosure = Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    sync_token_fence_released(
                        &state,
                        sync_token,
                        order_num,
                        release_sequence_id,
                        waiting_sequence_id,
                    );
                }
            });
            if self.sync_point_manager.wait(
                &sync_token,
                self.sequence_id,
                order_num,
                release_callback,
            ) {
                self.wait_fences.insert(fence);
                self.set_last_task_first_dependency_time_if_needed();
            }
        }
        if self.tasks.len() == 1 {
            // The queue just got the first element, update the timer if necessary.
            self.update_validation_timer();
        }
        if let Some(hooks) = &self.hooks {
            hooks.add_task(self.sequence_id, order_num);
        }
        order_num
    }

    /// `AddTask(task_closure, wait_fences, release, report_callback)` for a
    /// closure that does not take the release delegate.
    pub fn add_task_closure(
        &mut self,
        task_closure: OnceClosure,
        wait_fences: Vec<SyncToken>,
        release: SyncToken,
        report_callback: Option<ReportingCallback>,
    ) -> u64 {
        let task: TaskCallback = Box::new(move |_: &mut FenceSyncReleaseDelegate| task_closure());
        self.add_task(task, wait_fences, release, report_callback)
    }

    /// `BeginTask(task_closure)`: takes the front task, and returns its order
    /// number and its closure. The closure runs the task, and the caller calls
    /// [`Sequence::finish_task`] after it.
    ///
    /// # Panics
    /// Panics if the sequence has no task, as the C++ `DCHECK` says.
    pub fn begin_task(&mut self, concurrency: &mut ConcurrencyTracker) -> (u64, OnceClosure) {
        if let Some(hooks) = &self.hooks {
            hooks.begin_task(self.sequence_id);
        }
        let now = self.clock.now();
        concurrency.update(now);
        concurrency
            .running
            .insert(self.sequence_id.get_unsafe_value(), TimeDelta::ZERO);
        let Some(task) = self.tasks.pop_front() else {
            panic!("BeginTask() on a sequence with no task");
        };
        let Task {
            task_closure,
            order_num,
            release,
            report_callback,
            running_ready,
            ..
        } = task;
        self.current_task_release = release;
        self.current_task_start_time = now;
        if let Some(report_callback) = report_callback {
            report_callback(running_ready);
        }
        // `release_delegate_.Reset(current_task_release_)`: the delegate of the
        // task has the release bound of the task.
        let mut delegate = FenceSyncReleaseDelegate::new(Arc::clone(&self.sync_point_manager));
        delegate.reset(release);
        let closure: OnceClosure = Box::new(move || {
            let mut delegate = delegate;
            task_closure(&mut delegate);
        });
        (order_num, closure)
    }

    /// `FinishTask()`: called after running the closure from `begin_task`.
    pub fn finish_task(&mut self, concurrency: &mut ConcurrencyTracker) {
        if let Some(hooks) = &self.hooks {
            hooks.finish_task(self.sequence_id);
        }
        let now = self.clock.now();
        concurrency.update(now);
        let concurrent_time = concurrency
            .running
            .remove(&self.sequence_id.get_unsafe_value())
            .unwrap_or(TimeDelta::ZERO);
        let duration = now - self.current_task_start_time;
        if duration > TimeDelta::ZERO {
            self.last_task_concurrency_ratio =
                concurrent_time.in_micros() as f64 / duration.in_micros() as f64;
        } else {
            self.last_task_concurrency_ratio = 0.0;
        }
        self.current_task_release.clear();
        self.update_validation_timer();
    }

    /// `ContinueTask(task_callback)`. Must be called between `begin_task` and
    /// `finish_task`. The task runs again first, with the same order number.
    pub fn continue_task(&mut self, task_callback: TaskCallback) {
        if let Some(hooks) = &self.hooks {
            hooks.continue_task(self.sequence_id);
        }
        let order_num = self.order_data.current_order_num();
        let now = self.clock.now();
        self.tasks.push_front(Task::new(
            task_callback,
            order_num,
            self.current_task_release,
            None,
            now,
        ));
        self.current_task_release.clear();
        self.order_data.pause_processing_order_number(order_num);
    }

    /// `ContinueTask(task_closure)` for a closure that does not take the
    /// release delegate.
    pub fn continue_task_closure(&mut self, task_closure: OnceClosure) {
        let task: TaskCallback = Box::new(move |_: &mut FenceSyncReleaseDelegate| task_closure());
        self.continue_task(task);
    }

    /// `OnFrontTaskUnblocked(order_num)`. The C++ base class does nothing.
    /// The overrides are in the subclasses, which are not ported here.
    pub fn on_front_task_unblocked(&mut self, _order_num: u64) {}

    /// `SetLastTaskFirstDependencyTimeIfNeeded()`: sets the first dependency
    /// time of the last task, if it is not set yet.
    pub fn set_last_task_first_dependency_time_if_needed(&mut self) {
        if let Some(back) = self.tasks.back_mut() {
            if back.first_dependency_added.is_null() {
                back.first_dependency_added = self.clock.now();
            }
        }
    }

    /// `FrontTaskWaitingDependencyDelta()`: the time that the front task
    /// waited for its dependencies. Zero if it did not wait.
    pub fn front_task_waiting_dependency_delta(&self) -> TimeDelta {
        match self.tasks.front() {
            Some(front) if !front.first_dependency_added.is_null() => {
                front.running_ready - front.first_dependency_added
            }
            _ => TimeDelta::ZERO,
        }
    }

    /// `RemoveWaitFence(sync_token, order_num, release_sequence_id)`.
    ///
    /// This method has no graph, so when the front task becomes unblocked it
    /// calls the base `on_front_task_unblocked`, and the hook of a sequence
    /// with hooks does not run. The graph uses
    /// [`Sequence::remove_wait_fence_for_graph`], which runs the hook.
    pub fn remove_wait_fence(
        &mut self,
        sync_token: &SyncToken,
        order_num: u64,
        release_sequence_id: SequenceId,
    ) {
        // Without a graph there is no lock to run the hook with, so the
        // returned hooks are not used here.
        let _ = self.remove_wait_fence_for_graph(sync_token, order_num, release_sequence_id);
    }

    /// The part of `RemoveWaitFence` that changes the sequence, with the
    /// base `on_front_task_unblocked` called when the front task is unblocked
    /// and the sequence has no hooks. With hooks, returns them so that the
    /// caller can call their `on_front_task_unblocked` with the locked graph.
    pub(crate) fn remove_wait_fence_for_graph(
        &mut self,
        sync_token: &SyncToken,
        order_num: u64,
        release_sequence_id: SequenceId,
    ) -> Option<Arc<dyn SequenceHooks>> {
        let fence = WaitFence {
            sync_token: *sync_token,
            order_num,
            release_sequence_id,
        };
        if !self.wait_fences.remove(&fence) {
            return None;
        }
        let now = self.clock.now();
        for task in self.tasks.iter_mut() {
            if order_num == task.order_num {
                // The fence applies to this task, bump the readiness timestamp.
                task.running_ready = now;
                break;
            } else if order_num < task.order_num {
                // Updated all task related to this fence.
                break;
            }
        }
        let front_is_this_order = self
            .tasks
            .front()
            .is_some_and(|front| front.order_num == order_num);
        if front_is_this_order && self.is_front_task_unblocked() {
            if let Some(hooks) = &self.hooks {
                return Some(Arc::clone(hooks));
            }
            self.on_front_task_unblocked(order_num);
        }
        None
    }

    /// `IsFrontTaskUnblocked()`: true if the sequence has a task, and the
    /// first task has no pending waits.
    pub fn is_front_task_unblocked(&self) -> bool {
        match self.tasks.front() {
            None => false,
            Some(front) => match self.wait_fences.first() {
                None => true,
                Some(first) => first.order_num > front.order_num,
            },
        }
    }

    /// The waits of this sequence in order, as `(order_num, release_sequence_id)`.
    /// This is `wait_fences_` as the scheduler reads it. It is a copy, so the
    /// caller can use it after the sequence changes.
    pub fn wait_fences_for_scheduler(&self) -> Vec<(u64, SequenceId)> {
        self.wait_fences
            .iter()
            .map(|fence| (fence.order_num, fence.release_sequence_id))
            .collect()
    }

    /// `tasks_.front().order_num`, if the sequence has a task.
    pub fn front_task_order_num(&self) -> Option<u64> {
        self.tasks.front().map(|task| task.order_num)
    }

    /// `(registration, running_ready)` of the front task, if the sequence has
    /// one. The scheduler records them as histograms.
    pub fn front_task_times(&self) -> Option<(TimeTicks, TimeTicks)> {
        self.tasks
            .front()
            .map(|task| (task.registration, task.running_ready))
    }

    /// `UpdateValidationTimer()`.
    fn update_validation_timer(&self) {
        if let Some(timer) = &self.validation_timer {
            if !self.tasks.is_empty() {
                timer.reset_timer_if_necessary();
            }
        }
    }

    /// `Destroy()`: the sequence has been removed from the graph. Destroys its
    /// validation timer, its sync point client states and its order data.
    ///
    /// # Panics
    /// Panics if a task still has a reporting callback, as the C++ `CHECK` in
    /// `~Task()` does.
    fn destroy(mut self) {
        let sync_point_states = std::mem::take(&mut self.sync_point_states);
        let tasks = std::mem::take(&mut self.tasks);
        assert!(
            tasks.iter().all(|task| task.report_callback.is_none()),
            "a task was destroyed before its report callback ran"
        );
        if let Some(timer) = self.validation_timer.take() {
            timer.destroy_timer();
        }
        for state in sync_point_states {
            state.destroy();
        }
        self.order_data.destroy();
    }

    /// `TakeSyncPointClientState(namespace_id, command_buffer_id)`: removes the
    /// state of this sequence for the command buffer, if it has one.
    fn take_sync_point_client_state(
        &mut self,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> Option<Arc<SyncPointClientState>> {
        let index = self.sync_point_states.iter().position(|state| {
            state.namespace_id() == namespace_id && state.command_buffer_id() == command_buffer_id
        })?;
        Some(self.sync_point_states.remove(index))
    }

    /// `GetTaskWaitFences(task)`: the fences whose order number is the task's.
    fn get_task_wait_fences(&self, order_num: u64) -> Vec<WaitFence> {
        self.wait_fences
            .iter()
            .filter(|fence| fence.order_num == order_num)
            .cloned()
            .collect()
    }

    /// `FindReleaseTask(sync_token)`: the first task that releases at least
    /// `sync_token`. Returns its index and order number.
    fn find_release_task(&self, sync_token: &SyncToken) -> Option<(usize, u64)> {
        self.tasks
            .iter()
            .enumerate()
            .find(|(_, task)| {
                task.release.has_data()
                    && task.release.namespace_id() == sync_token.namespace_id()
                    && task.release.command_buffer_id() == sync_token.command_buffer_id()
                    && task.release.release_count() >= sync_token.release_count()
            })
            .map(|(index, task)| (index, task.order_num))
    }
}

/// `TaskGraph::ValidateState`: the validation state of one sequence.
#[derive(Default)]
struct ValidateState {
    /// Index of the next task of the sequence to validate. The length of the
    /// task list if there is none.
    next_to_validate: usize,
    validating: bool,
}

/// The maps of one validation round.
#[derive(Default)]
struct Validation {
    /// Releases that are supposed to happen once the validated tasks are run.
    pending_releases: BTreeMap<SyncPointClientId, u64>,
    /// Releases that must be forced to avoid invalid waits.
    force_releases: BTreeMap<SyncPointClientId, u64>,
    validate_states: BTreeMap<u32, ValidateState>,
}

/// The state that the graph lock protects: the sequences and the concurrency.
pub struct GraphState {
    /// Sequences by their unsafe ID value. Each one is owned by the graph.
    sequences: BTreeMap<u32, Sequence>,
    concurrency: ConcurrencyTracker,
}

impl GraphState {
    /// `GetSequence(sequence_id)`: the sequence, if the graph has it.
    pub fn get_sequence(&mut self, sequence_id: SequenceId) -> Option<&mut Sequence> {
        self.sequences.get_mut(&sequence_id.get_unsafe_value())
    }

    /// Runs `f` on a sequence and on the concurrency tracker. Returns `None` if
    /// the graph does not have the sequence. This is the form of
    /// `GetSequence()` for methods that need the concurrency tracker too.
    pub fn with_sequence<R>(
        &mut self,
        sequence_id: SequenceId,
        f: impl FnOnce(&mut Sequence, &mut ConcurrencyTracker) -> R,
    ) -> Option<R> {
        let concurrency = &mut self.concurrency;
        let sequence = self.sequences.get_mut(&sequence_id.get_unsafe_value())?;
        Some(f(sequence, concurrency))
    }

    /// `ValidateSequenceTaskFenceDeps(root_sequence)`, locked part. It returns
    /// the releases to force, which the caller does without the lock.
    fn validate_root(&mut self, root_id: u32) -> BTreeMap<SyncPointClientId, u64> {
        let mut validation = Validation::default();
        let Some(root) = self.sequences.get(&root_id) else {
            return validation.force_releases;
        };
        if !root.has_tasks() {
            // Return without updating the timer. When the sequence becomes
            // non-empty, or after the ongoing task, the timer is reset as needed.
            return validation.force_releases;
        }
        let now = root.clock.now();
        let mut index = 0;
        while let Some(task) = self
            .sequences
            .get(&root_id)
            .and_then(|root| root.tasks.get(index))
        {
            if now - task.registration <= TaskGraph::MIN_VALIDATION_DELAY {
                break;
            }
            if !task.validated {
                self.validate_task_fence_deps(root_id, index, &mut validation);
            }
            index += 1;
        }
        validation.force_releases
    }

    /// `ValidateTaskFenceDeps(sequence, task_iter, ...)`: validates the task at
    /// `task_index` of the sequence `sequence_id`, and the tasks that it
    /// depends on.
    fn validate_task_fence_deps(
        &mut self,
        sequence_id: u32,
        task_index: usize,
        validation: &mut Validation,
    ) {
        let (release, fences) = {
            let Some(sequence) = self.sequences.get(&sequence_id) else {
                return;
            };
            let Some(task) = sequence.tasks.get(task_index) else {
                return;
            };
            (task.release, sequence.get_task_wait_fences(task.order_num))
        };
        self.get_sequence_validate_state(validation, sequence_id);
        if let Some(state) = validation.validate_states.get_mut(&sequence_id) {
            assert!(
                state.next_to_validate == task_index,
                "validation must go in task order"
            );
            assert!(!state.validating, "a task is validated twice");
            state.validating = true;
        }

        for fence in fences {
            let client_id = fence.sync_token.get_client_id();
            let release_sequence_id = fence.release_sequence_id.get_unsafe_value();
            let release_exists = self.sequences.contains_key(&release_sequence_id);
            if release_exists {
                self.get_sequence_validate_state(validation, release_sequence_id);
            }
            // This is after the call above, which ensures that the pending
            // releases were updated for the release sequence.
            if let Some(pending) = validation.pending_releases.get(&client_id) {
                if *pending >= fence.sync_token.release_count() {
                    continue;
                }
            }
            let release_task = if release_exists {
                self.sequences
                    .get(&release_sequence_id)
                    .and_then(|release_sequence| {
                        release_sequence.find_release_task(&fence.sync_token)
                    })
            } else {
                None
            };
            let Some((_, release_order_num)) = release_task else {
                // No release is registered: the wait-without-release case. The
                // fence is forcefully released.
                update_release_count(
                    &mut validation.pending_releases,
                    client_id,
                    fence.sync_token.release_count(),
                );
                update_release_count(
                    &mut validation.force_releases,
                    client_id,
                    fence.sync_token.release_count(),
                );
                continue;
            };
            let release_validating = validation
                .validate_states
                .get(&release_sequence_id)
                .is_some_and(|state| state.validating);
            if release_validating {
                // Circular dependency detected: forcefully release the fence to
                // break the cycle.
                update_release_count(
                    &mut validation.pending_releases,
                    client_id,
                    fence.sync_token.release_count(),
                );
                update_release_count(
                    &mut validation.force_releases,
                    client_id,
                    fence.sync_token.release_count(),
                );
                continue;
            }
            // For `release_task` to get a chance to run, all prior tasks in the
            // same sequence must be able to run, so validate them all.
            let mut dep_index = validation
                .validate_states
                .get(&release_sequence_id)
                .map_or(0, |state| state.next_to_validate);
            while let Some(dep_task) = self
                .sequences
                .get(&release_sequence_id)
                .and_then(|release_sequence| release_sequence.tasks.get(dep_index))
            {
                if dep_task.order_num > release_order_num {
                    break;
                }
                self.validate_task_fence_deps(release_sequence_id, dep_index, validation);
                dep_index += 1;
            }
        }

        if release.has_data() {
            update_release_count(
                &mut validation.pending_releases,
                release.get_client_id(),
                release.release_count(),
            );
        }
        if let Some(sequence) = self.sequences.get_mut(&sequence_id) {
            if let Some(task) = sequence.tasks.get_mut(task_index) {
                task.validated = true;
            }
        }
        if let Some(state) = validation.validate_states.get_mut(&sequence_id) {
            state.validating = false;
            state.next_to_validate = task_index + 1;
        }
    }

    /// `GetSequenceValidateState(validate_states, pending_releases, sequence)`.
    /// Creates the state of the sequence if it does not exist. The release of
    /// the running task and of the validated tasks become pending.
    fn get_sequence_validate_state(&self, validation: &mut Validation, sequence_id: u32) {
        if validation.validate_states.contains_key(&sequence_id) {
            return;
        }
        let Some(sequence) = self.sequences.get(&sequence_id) else {
            return;
        };
        if sequence.current_task_release.has_data() {
            update_release_count(
                &mut validation.pending_releases,
                sequence.current_task_release.get_client_id(),
                sequence.current_task_release.release_count(),
            );
        }
        let mut next_to_validate = sequence.tasks.len();
        for (index, task) in sequence.tasks.iter().enumerate() {
            if !task.validated {
                next_to_validate = index;
                break;
            }
            // A validated task is considered satisfiable, so its release is
            // pending now.
            if task.release.has_data() {
                update_release_count(
                    &mut validation.pending_releases,
                    task.release.get_client_id(),
                    task.release.release_count(),
                );
            }
        }
        validation.validate_states.insert(
            sequence_id,
            ValidateState {
                next_to_validate,
                validating: false,
            },
        );
    }
}

/// `gpu::TaskGraph`: the sequences of tasks and the sync point waits between
/// them.
pub struct TaskGraph {
    /// `lock_` and the state that it guards.
    state: Arc<Mutex<GraphState>>,
    sync_point_manager: Arc<SyncPointManager>,
    clock: Arc<dyn TaskGraphClock>,
}

impl TaskGraph {
    /// `kMaxValidationDelay`.
    pub const MAX_VALIDATION_DELAY: TimeDelta = TimeDelta::from_secs(6);
    /// `kMinValidationDelay`.
    pub const MIN_VALIDATION_DELAY: TimeDelta = TimeDelta::from_secs(3);

    /// `TaskGraph(sync_point_manager)`, with the clock that it reads.
    pub fn new(sync_point_manager: Arc<SyncPointManager>, clock: Arc<dyn TaskGraphClock>) -> Self {
        let state = Arc::new(Mutex::new(GraphState {
            sequences: BTreeMap::new(),
            concurrency: ConcurrencyTracker::default(),
        }));
        Self {
            state,
            sync_point_manager,
            clock,
        }
    }

    /// `sync_point_manager()`.
    pub fn sync_point_manager(&self) -> &Arc<SyncPointManager> {
        &self.sync_point_manager
    }

    /// `graph_validation_enabled()`.
    pub fn graph_validation_enabled(&self) -> bool {
        self.sync_point_manager.graph_validation_enabled()
    }

    /// `lock()`: the lock that guards the sequences. Hold it to use a sequence
    /// with [`GraphState::get_sequence`] or [`GraphState::with_sequence`].
    pub fn lock(&self) -> MutexGuard<'_, GraphState> {
        lock(&self.state)
    }

    /// `AddSequence(sequence)`. The graph owns the sequence until it is
    /// destroyed with [`TaskGraph::destroy_sequence`].
    pub fn add_sequence(&self, sequence: Sequence) {
        let mut state = self.lock();
        let key = sequence.sequence_id().get_unsafe_value();
        debug_assert!(!state.sequences.contains_key(&key));
        state.sequences.entry(key).or_insert(sequence);
    }

    /// `CreateSyncPointClientState(sequence_id, namespace_id,
    /// command_buffer_id)`. Returns `None` if the graph does not have the
    /// sequence, and the caller decides what to do.
    pub fn create_sync_point_client_state(
        &self,
        sequence_id: SequenceId,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> Option<ScopedSyncPointClientState> {
        let mut state = self.lock();
        let sequence = state.get_sequence(sequence_id)?;
        Some(sequence.create_sync_point_client_state(namespace_id, command_buffer_id))
    }

    /// `DestroySequence(sequence_id)`. The sequence is removed first, so that
    /// the callbacks that run while it is destroyed do not see it. Returns
    /// `false`, and does nothing, if the graph does not have the sequence. The
    /// C++ `at()` throws there.
    pub fn destroy_sequence(&self, sequence_id: SequenceId) -> bool {
        let sequence = {
            let mut state = self.lock();
            let Some(sequence) = state.sequences.remove(&sequence_id.get_unsafe_value()) else {
                return false;
            };
            // The part of `~Sequence()` that needs the lock.
            let now = self.clock.now();
            state.concurrency.update(now);
            state
                .concurrency
                .running
                .remove(&sequence_id.get_unsafe_value());
            sequence
        };
        sequence.destroy();
        true
    }

    /// `ValidateSequenceTaskFenceDeps(root_sequence)`, for the sequence with
    /// `root_sequence`. Does nothing if the graph does not have the sequence.
    ///
    /// This is the same as the validation timer does when it fires.
    pub fn validate_sequence_task_fence_deps(&self, root_sequence: SequenceId) {
        validate_sequence(&self.state, root_sequence.get_unsafe_value());
    }
}

impl Drop for TaskGraph {
    /// `~TaskGraph()`: the graph has no sequence left.
    fn drop(&mut self) {
        debug_assert!(lock(&self.state).sequences.is_empty());
    }
}

/// `ValidateSequenceTaskFenceDeps` for the graph in `state`, and the force
/// releases of it, which run without the lock.
fn validate_sequence(state: &Arc<Mutex<GraphState>>, root_id: u32) {
    let (sync_point_manager, force_releases) = {
        let mut graph = lock(state);
        let force_releases = graph.validate_root(root_id);
        let sync_point_manager = graph
            .sequences
            .get(&root_id)
            .map(|sequence| Arc::clone(&sequence.sync_point_manager));
        (sync_point_manager, force_releases)
    };
    let Some(sync_point_manager) = sync_point_manager else {
        return;
    };
    debug_assert!(sync_point_manager.graph_validation_enabled());
    for (client_id, release) in force_releases {
        sync_point_manager.ensure_fence_sync_released(
            &SyncToken::new(client_id.namespace_id, client_id.command_buffer_id, release),
            ReleaseCause::ForceRelease,
        );
    }
}

/// `TaskGraph::SyncTokenFenceReleased`: a wait of the sequence `waiting` on
/// `sync_token` is over.
fn sync_token_fence_released(
    state: &Arc<Mutex<GraphState>>,
    sync_token: SyncToken,
    order_num: u64,
    release_sequence_id: SequenceId,
    waiting_sequence_id: SequenceId,
) {
    let mut graph = lock(state);
    let hooks = graph
        .get_sequence(waiting_sequence_id)
        .and_then(|sequence| {
            sequence.remove_wait_fence_for_graph(&sync_token, order_num, release_sequence_id)
        });
    // The override of `OnFrontTaskUnblocked` runs here, with the graph locked
    // and the sequence no longer borrowed.
    if let Some(hooks) = hooks {
        hooks.on_front_task_unblocked(&mut graph, waiting_sequence_id, order_num);
    }
}

/// `TaskGraph::DestroySyncPointClientState(sequence_id, namespace_id,
/// command_buffer_id)`. The state is destroyed without the lock, since its
/// callbacks may need it.
fn destroy_sync_point_client_state(
    state: &Arc<Mutex<GraphState>>,
    sequence_id: SequenceId,
    namespace_id: CommandBufferNamespace,
    command_buffer_id: CommandBufferId,
) {
    let taken = {
        let mut graph = lock(state);
        graph.get_sequence(sequence_id).and_then(|sequence| {
            sequence.take_sync_point_client_state(namespace_id, command_buffer_id)
        })
    };
    if let Some(sync_point_client_state) = taken {
        sync_point_client_state.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpu_command_buffer_s7::retaining_one_shot_timer_holder::RetainingOneShotTimer;

    /// `kNamespaceId` of the fixture.
    const NS: CommandBufferNamespace = CommandBufferNamespace::GPU_IO;

    /// The callback of a timer. It is run without the timer's lock.
    type TimerCallback = Arc<dyn Fn() + Send + Sync>;

    struct TimerState {
        delay: TimeDelta,
        desired: Option<TimeTicks>,
        callback: TimerCallback,
    }

    /// The mock time of the C++ `TaskEnvironment::MOCK_TIME`: a clock that moves
    /// only when the test moves it, and timers that fire when it passes them.
    /// The runner is always on the current thread, so its tasks run at once.
    struct FakeEnv {
        now: Mutex<TimeTicks>,
        timers: Mutex<Vec<Weak<Mutex<TimerState>>>>,
    }

    impl FakeEnv {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                // Not null, since a null time means no time at all.
                now: Mutex::new(TimeTicks::from_origin(TimeDelta::from_secs(86_400))),
                timers: Mutex::new(Vec::new()),
            })
        }

        fn current_time(&self) -> TimeTicks {
            *lock(&self.now)
        }

        /// `FastForwardBy(delta)`: moves the clock forward, and fires the timers
        /// that come due, in the order of their times.
        fn fast_forward_by(&self, delta: TimeDelta) {
            let target = self.current_time() + delta;
            while let Some((time, callback)) = self.next_due_timer(target) {
                *lock(&self.now) = time;
                callback();
            }
            *lock(&self.now) = target;
        }

        /// Takes the earliest timer that is due by `target`, marks it as not
        /// running, and returns its time and callback.
        fn next_due_timer(&self, target: TimeTicks) -> Option<(TimeTicks, TimerCallback)> {
            let mut timers = lock(&self.timers);
            timers.retain(|timer| timer.strong_count() > 0);
            let mut best: Option<(TimeTicks, Arc<Mutex<TimerState>>)> = None;
            for timer in timers.iter() {
                let Some(state) = timer.upgrade() else {
                    continue;
                };
                let desired = lock(&state).desired;
                if let Some(desired) = desired {
                    if desired <= target && best.as_ref().is_none_or(|(time, _)| desired < *time) {
                        best = Some((desired, state));
                    }
                }
            }
            let (time, state) = best?;
            let mut timer = lock(&state);
            timer.desired = None;
            Some((time, Arc::clone(&timer.callback)))
        }

        fn make_timer(
            self: &Arc<Self>,
            delay: TimeDelta,
            callback: Box<dyn Fn() + Send + Sync>,
        ) -> Box<dyn RetainingOneShotTimer> {
            let state = Arc::new(Mutex::new(TimerState {
                delay,
                desired: None,
                callback: Arc::from(callback),
            }));
            lock(&self.timers).push(Arc::downgrade(&state));
            Box::new(FakeTimer {
                state,
                env: Arc::clone(self),
            })
        }
    }

    impl TaskGraphClock for FakeEnv {
        fn now(&self) -> TimeTicks {
            self.current_time()
        }
    }

    impl SingleThreadTaskRunner for FakeEnv {
        fn belongs_to_current_thread(&self) -> bool {
            true
        }

        fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
            // Never used by these tests: the runner is always the current thread.
            task();
        }

        fn now_ticks(&self) -> TimeTicks {
            self.current_time()
        }
    }

    struct FakeTimer {
        state: Arc<Mutex<TimerState>>,
        env: Arc<FakeEnv>,
    }

    impl RetainingOneShotTimer for FakeTimer {
        fn is_running(&self) -> bool {
            lock(&self.state).desired.is_some()
        }

        fn desired_run_time(&self) -> TimeTicks {
            lock(&self.state).desired.unwrap_or_default()
        }

        fn reset(&mut self) {
            let now = self.env.current_time();
            let mut state = lock(&self.state);
            state.desired = Some(now + state.delay);
        }
    }

    struct SequenceInfo {
        sequence_id: SequenceId,
        command_buffer_id: CommandBufferId,
    }

    /// `TaskGraphTest`.
    struct Fixture {
        env: Arc<FakeEnv>,
        sync_point_manager: Arc<SyncPointManager>,
        task_graph: TaskGraph,
        sequence_info: BTreeMap<i32, SequenceInfo>,
        sync_tokens: BTreeMap<i32, SyncToken>,
        tasks_executed: Arc<Mutex<Vec<i32>>>,
        num_tasks_added: i32,
    }

    impl Fixture {
        fn new() -> Self {
            let env = FakeEnv::new();
            // The graph validation feature is on, as in the C++ fixture.
            let sync_point_manager = SyncPointManager::new(true);
            let clock: Arc<dyn TaskGraphClock> = env.clone();
            let task_graph = TaskGraph::new(Arc::clone(&sync_point_manager), clock);
            assert!(task_graph.graph_validation_enabled());
            Self {
                env,
                sync_point_manager,
                task_graph,
                sequence_info: BTreeMap::new(),
                sync_tokens: BTreeMap::new(),
                tasks_executed: Arc::new(Mutex::new(Vec::new())),
                num_tasks_added: 0,
            }
        }

        /// `CreateSequence(sequence_key, manual_validation)`.
        fn create_sequence(&mut self, sequence_key: i32, manual_validation: bool) {
            let command_buffer_id = CommandBufferId::from_unsafe_value(sequence_key as u64);
            let validation = if manual_validation {
                None
            } else {
                let env = Arc::clone(&self.env);
                let task_runner: Arc<dyn SingleThreadTaskRunner> = self.env.clone();
                Some(ValidationRunner {
                    task_runner,
                    make_timer: Box::new(move |delay, callback| env.make_timer(delay, callback)),
                })
            };
            let sequence = Sequence::new(&self.task_graph, validation, NS, command_buffer_id);
            self.sequence_info.insert(
                sequence_key,
                SequenceInfo {
                    sequence_id: sequence.sequence_id(),
                    command_buffer_id,
                },
            );
            self.task_graph.add_sequence(sequence);
        }

        fn sequence_id(&self, sequence_key: i32) -> SequenceId {
            self.sequence_info[&sequence_key].sequence_id
        }

        /// `CreateSyncToken(sequence_key, release_sync)`: declares the sync token
        /// `release_sync`, released by the sequence with a count of one more.
        fn create_sync_token(&mut self, sequence_key: i32, release_sync: i32) {
            let command_buffer_id = self.sequence_info[&sequence_key].command_buffer_id;
            let release = (release_sync + 1) as u64;
            self.sync_tokens
                .entry(release_sync)
                .or_insert(SyncToken::new(NS, command_buffer_id, release));
        }

        /// `GetTaskCallback()`: a task that releases its sync token, and records
        /// that it ran.
        fn task_callback(&mut self) -> TaskCallback {
            let task_id = self.num_tasks_added;
            self.num_tasks_added += 1;
            let tasks_executed = Arc::clone(&self.tasks_executed);
            Box::new(move |release_delegate: &mut FenceSyncReleaseDelegate| {
                release_delegate.release();
                lock(&tasks_executed).push(task_id);
            })
        }

        /// `AddTask(sequence_key, wait_sync, release_sync)`.
        fn add_task(&mut self, sequence_key: i32, wait_sync: i32, release_sync: i32) {
            self.add_task_with_waits(sequence_key, &[wait_sync], release_sync);
        }

        /// `AddTask(sequence_key, wait_syncs, release_sync)`. A negative sync
        /// number means no wait, or no release.
        fn add_task_with_waits(
            &mut self,
            sequence_key: i32,
            wait_syncs: &[i32],
            release_sync: i32,
        ) {
            let sequence_id = self.sequence_id(sequence_key);
            let waits: Vec<SyncToken> = wait_syncs
                .iter()
                .filter(|wait_sync| **wait_sync >= 0)
                .map(|wait_sync| self.sync_tokens[wait_sync])
                .collect();
            let release = if release_sync >= 0 {
                self.sync_tokens[&release_sync]
            } else {
                SyncToken::default()
            };
            let callback = self.task_callback();
            let mut graph = self.task_graph.lock();
            let added = graph.with_sequence(sequence_id, |sequence, _| {
                sequence.add_task(callback, waits, release, None)
            });
            assert!(added.is_some(), "the sequence is in the graph");
        }

        /// `RunAllPendingTasks()`: runs the tasks that can run, until none is
        /// left. The lock is released while a task runs, as in the C++.
        fn run_all_pending_tasks(&mut self) {
            loop {
                let previous_tasks_executed = self.executed().len();
                let sequence_ids: Vec<SequenceId> = self
                    .sequence_info
                    .values()
                    .map(|info| info.sequence_id)
                    .collect();
                for sequence_id in sequence_ids {
                    loop {
                        let mut graph = self.task_graph.lock();
                        let Some((unblocked, order_data)) =
                            graph.with_sequence(sequence_id, |sequence, _| {
                                (
                                    sequence.is_front_task_unblocked(),
                                    Arc::clone(sequence.order_data()),
                                )
                            })
                        else {
                            break;
                        };
                        if !unblocked {
                            break;
                        }
                        let Some((order_num, closure, release)) =
                            graph.with_sequence(sequence_id, |sequence, concurrency| {
                                let (order_num, closure) = sequence.begin_task(concurrency);
                                (order_num, closure, *sequence.current_task_release())
                            })
                        else {
                            break;
                        };
                        drop(graph);
                        order_data.begin_processing_order_number(order_num);
                        closure();
                        if release.has_data() {
                            self.sync_point_manager.ensure_fence_sync_released(
                                &release,
                                ReleaseCause::TaskCompletionRelease,
                            );
                        }
                        order_data.finish_processing_order_number(order_num);
                        let mut graph = self.task_graph.lock();
                        graph.with_sequence(sequence_id, |sequence, concurrency| {
                            sequence.finish_task(concurrency);
                        });
                    }
                }
                if self.executed().len() == previous_tasks_executed {
                    break;
                }
            }
        }

        /// `RunValidation(sequence_key)`.
        fn run_validation(&self, sequence_key: i32) {
            self.task_graph
                .validate_sequence_task_fence_deps(self.sequence_id(sequence_key));
        }

        fn executed(&self) -> Vec<i32> {
            lock(&self.tasks_executed).clone()
        }

        fn fast_forward(&self, delta: TimeDelta) {
            self.env.fast_forward_by(delta);
        }
    }

    impl Drop for Fixture {
        /// `~TaskGraphTest()`.
        fn drop(&mut self) {
            for info in self.sequence_info.values() {
                self.task_graph.destroy_sequence(info.sequence_id);
            }
        }
    }

    #[test]
    fn destroy_sequence_releases_sync_points() {
        // When a sequence is destroyed, the wait fences that it was supposed to
        // release are unblocked. No validation is required.
        let mut f = Fixture::new();
        f.create_sequence(0, false);
        f.create_sequence(1, false);
        f.create_sync_token(1, 0);
        f.add_task(0, 0, -1);
        f.run_all_pending_tasks();
        assert!(f.executed().is_empty());
        f.task_graph.destroy_sequence(f.sequence_id(1));
        f.sequence_info.remove(&1);
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![0]);
    }

    #[test]
    fn validation_wait_without_release() {
        // Two tasks on the same sequence wait for unreleased fences.
        let mut f = Fixture::new();
        f.create_sequence(0, false);
        f.create_sequence(1, false);
        f.create_sequence(2, false);
        f.create_sync_token(1, 0);
        f.create_sync_token(1, 1);
        f.create_sync_token(2, 2);
        f.create_sync_token(2, 3);
        f.add_task_with_waits(0, &[0, 3], -1);
        // Submit a task close to the time when the validation timer will fire.
        f.fast_forward(
            TaskGraph::MAX_VALIDATION_DELAY - TaskGraph::MIN_VALIDATION_DELAY
                + TimeDelta::from_secs(1),
        );
        f.add_task_with_waits(0, &[1, 2], -1);
        // Cause the validation timer to fire.
        f.fast_forward(TaskGraph::MIN_VALIDATION_DELAY);
        f.run_all_pending_tasks();
        // Only task 0 is supposed to run. Task 1 is too new to be validated.
        assert_eq!(f.executed(), vec![0]);
        // The validation timer fires again and resolves the invalid waits of task 1.
        f.fast_forward(TaskGraph::MAX_VALIDATION_DELAY + TimeDelta::from_secs(1));
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![0, 1]);
    }

    #[test]
    fn manually_call_validation_wait_without_release() {
        // Two tasks on the same sequence wait for unreleased fences.
        let mut f = Fixture::new();
        f.create_sequence(0, true);
        f.create_sequence(1, false);
        f.create_sequence(2, false);
        f.create_sync_token(1, 0);
        f.create_sync_token(1, 1);
        f.create_sync_token(2, 2);
        f.create_sync_token(2, 3);
        f.add_task_with_waits(0, &[0, 3], -1);
        // Validation is configured to be triggered manually. Moving time forward
        // does not trigger it.
        f.fast_forward(
            TaskGraph::MAX_VALIDATION_DELAY - TaskGraph::MIN_VALIDATION_DELAY
                + TimeDelta::from_secs(1),
        );
        f.add_task_with_waits(0, &[1, 2], -1);
        f.fast_forward(TaskGraph::MIN_VALIDATION_DELAY);
        f.run_all_pending_tasks();
        assert!(f.executed().is_empty());
        f.run_validation(0);
        f.run_all_pending_tasks();
        // Only task 0 is supposed to run. Task 1 is too new to be validated.
        assert_eq!(f.executed(), vec![0]);
        f.fast_forward(TaskGraph::MAX_VALIDATION_DELAY + TimeDelta::from_secs(1));
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![0]);
        f.run_validation(0);
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![0, 1]);
    }

    #[test]
    fn validation_wait_without_release2() {
        // Task 0 waits for task 1 on a different sequence. Task 1 waits for an
        // unreleased fence.
        let mut f = Fixture::new();
        f.create_sequence(0, false);
        f.create_sequence(1, false);
        f.create_sequence(2, false);
        f.create_sync_token(1, 0);
        f.create_sync_token(2, 1);
        f.add_task(0, 0, -1);
        // Submit task 1 on sequence 1 later. Validation on sequence 0 is
        // triggered first.
        f.fast_forward(TaskGraph::MAX_VALIDATION_DELAY - TimeDelta::from_secs(1));
        // Sync token 1, which task 1 waits on, is not released by anyone.
        f.add_task(1, 1, 0);
        f.run_all_pending_tasks();
        assert!(f.executed().is_empty());
        // Trigger validation on sequence 0.
        f.fast_forward(TimeDelta::from_secs(2));
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![1, 0]);
    }

    #[test]
    fn validation_circular_waits() {
        // Task 0 and task 1 wait for each other.
        let mut f = Fixture::new();
        f.create_sequence(0, false);
        f.create_sequence(1, false);
        f.create_sync_token(1, 2);
        f.create_sync_token(0, 3);
        f.add_task(0, 2, 3);
        // Submit task 1 on sequence 1 later. Validation on sequence 0 is
        // triggered first.
        f.fast_forward(TaskGraph::MAX_VALIDATION_DELAY - TimeDelta::from_secs(1));
        f.add_task(1, 3, 2);
        f.run_all_pending_tasks();
        assert!(f.executed().is_empty());
        // Trigger validation on sequence 0.
        f.fast_forward(TimeDelta::from_secs(2));
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![1, 0]);
    }

    #[test]
    fn validation_circular_waits2() {
        // Task 0 waits for task 1, while task 1 waits for task 2.
        let mut f = Fixture::new();
        f.create_sequence(0, false);
        f.create_sequence(1, false);
        f.create_sync_token(1, 2);
        f.create_sync_token(0, 3);
        f.add_task(0, 2, -1);
        // Submit task 1 on sequence 1 later. Validation on sequence 0 is
        // triggered first.
        f.fast_forward(TaskGraph::MAX_VALIDATION_DELAY - TimeDelta::from_secs(1));
        f.add_task(1, 3, 2);
        f.add_task(0, -1, 3);
        f.run_all_pending_tasks();
        assert!(f.executed().is_empty());
        // Trigger validation on sequence 0.
        f.fast_forward(TimeDelta::from_secs(2));
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![1, 0, 2]);
    }

    #[test]
    fn validation_circular_waits3() {
        // Task 0 waits for task 1 on the same sequence.
        let mut f = Fixture::new();
        f.create_sequence(0, false);
        f.create_sync_token(0, 0);
        f.add_task(0, 0, -1);
        f.add_task(0, -1, 0);
        // No need to trigger the validation: SyncPointManager::Wait() refuses a
        // wait on the same sequence, so task 0 is not blocked by a cycle.
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![0, 1]);
    }

    #[test]
    fn validation_circular_waits4() {
        // A more complex graph with multiple cycles.
        let mut f = Fixture::new();
        f.sync_point_manager.set_suppress_fatal_log_for_testing();
        f.create_sequence(0, false);
        f.create_sequence(1, false);
        f.create_sequence(2, false);
        f.create_sync_token(0, 3);
        f.create_sync_token(1, 0);
        f.create_sync_token(1, 2);
        f.create_sync_token(1, 5);
        f.create_sync_token(2, 1);
        f.create_sync_token(2, 4);
        f.add_task(0, 2, -1); // task 0: seq 0, wait 2, no release
                              // Submit task 1 on sequence 0 later, so that the first validation only
                              // covers task 0.
        f.fast_forward(TaskGraph::MAX_VALIDATION_DELAY - TimeDelta::from_secs(2));
        f.add_task(0, 5, -1); // task 1: seq 0, wait 5, no release
        f.add_task(0, -1, 3); // task 2: seq 0, no wait, release 3
        f.add_task(1, -1, -1); // task 3: seq 1, no wait, no release
        f.add_task(1, 1, 2); // task 4: seq 1, wait 1, release 2
        f.add_task(1, 4, 5); // task 5: seq 1, wait 4, release 5
        f.add_task(1, -1, 0); // task 6: seq 1, no wait, release 0
                              // Submit tasks on sequence 2 later. The next validation happens on
                              // sequence 1.
        f.fast_forward(TimeDelta::from_secs(1));
        f.add_task(2, 0, 1); // task 7: seq 2, wait 0, release 1
        f.add_task(2, 3, 4); // task 8: seq 2, wait 3, release 4
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![3]);
        // Trigger validation on sequence 0 for task 0. It forcefully releases
        // sync token 0 to break the circular dependencies.
        f.fast_forward(TimeDelta::from_secs(2));
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![3, 7, 4, 0]);
        // Trigger another validation on sequence 1 for tasks 5 and 6. It
        // forcefully releases sync token 5 to break the circular dependencies.
        f.fast_forward(TaskGraph::MAX_VALIDATION_DELAY);
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![3, 7, 4, 0, 1, 2, 8, 5, 6]);
    }

    #[test]
    fn validation_partially_validated() {
        // Part of the graph has been validated in earlier rounds. Task 0 and
        // task 1 are validated by the first round, triggered on sequence 0. Task
        // 2 and task 3 are validated by the second round, triggered on sequence 1.
        let mut f = Fixture::new();
        f.create_sequence(0, false);
        f.create_sequence(1, false);
        f.create_sync_token(1, 4);
        f.create_sync_token(0, 5);
        f.add_task(0, 4, -1); // task 0: seq 0, wait 4, no release
                              // Submit task 1 on sequence 1 later, so that the first validation is
                              // triggered on seq 0.
        f.fast_forward(TimeDelta::from_secs(1));
        f.add_task(1, -1, 4); // task 1: seq 1, no wait, release 4
        f.fast_forward(TimeDelta::from_secs(1));
        f.add_task(1, 5, -1); // task 2: seq 1, wait 5, no release
        f.fast_forward(TaskGraph::MAX_VALIDATION_DELAY - TimeDelta::from_secs(3));
        f.add_task(0, -1, 5); // task 3: seq 0, no wait, release 5
                              // Trigger the first validation round on seq 0.
        f.fast_forward(TimeDelta::from_millis(1500));
        // Trigger the second validation round on seq 1.
        f.fast_forward(TimeDelta::from_secs(1));
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![1, 0, 3, 2]);
    }

    #[test]
    fn validation_non_existent_release_sequence() {
        // Validation happens between (1) a sequence that has been destroyed and
        // (2) wait fences that are supposed to be released by it, which have
        // not been cleaned up from other sequences.
        let mut f = Fixture::new();
        f.create_sequence(0, true);
        f.create_sequence(1, false);
        f.create_sync_token(1, 0);
        let sync_token = f.sync_tokens[&0];
        let sequence_0 = f.sequence_id(0);
        // A callback waits for `sync_token` before task 0 is added. When sequence
        // 1 is destroyed, the callback runs before the wait fences of task 0 are
        // cleaned up.
        let state = Arc::clone(&f.task_graph.state);
        let order_num = f.sync_point_manager.generate_order_number();
        let _ = f.sync_point_manager.wait(
            &sync_token,
            sequence_0,
            order_num,
            Box::new(move || validate_sequence(&state, sequence_0.get_unsafe_value())),
        );
        f.add_task(0, 0, -1); // task 0: seq 0, wait 0, no release
        f.fast_forward(TaskGraph::MAX_VALIDATION_DELAY + TimeDelta::from_secs(1));
        f.task_graph.destroy_sequence(f.sequence_id(1));
        f.sequence_info.remove(&1);
        f.run_all_pending_tasks();
        assert_eq!(f.executed(), vec![0]);
    }
}
