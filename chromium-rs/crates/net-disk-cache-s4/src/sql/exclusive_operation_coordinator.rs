// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/exclusive_operation_coordinator.{h,cc}`: runs
//! "normal" operations, serialized by key, and "exclusive" operations, one at a
//! time, so that an exclusive operation has the resource to itself.
//!
//! The C++ class is used on one sequence. Here it is used on one thread, and
//! its state is in an `Rc<RefCell<..>>`, which the handles of the running
//! operations refer to with a `Weak`, as the C++ handles use a `WeakPtr`.
//! The "pending task" flag is an `Arc<AtomicBool>`, so that other threads can
//! read it, as the C++ `RefCountedData<std::atomic_bool>` allows.
//!
//! The C++ `base::queue` of operations is a `VecDeque`. The C++ "null
//! callback" that marks an operation as running is `None` here.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use net_base_s3::features::SQL_DISK_CACHE_REDUCE_UMA;
use net_disk_cache_s2::cache_entry_key::CacheEntryKey;

/// The callback of an operation. It runs with the handle of the operation,
/// which marks the operation as finished when it is dropped.
/// `ExclusiveOperationCoordinator::OperationCallback`.
pub type OperationCallback = Box<dyn FnOnce(Box<OperationHandle>)>;

/// `Net.SqlDiskCache.ExclusiveOperationDelay`.
const EXCLUSIVE_OPERATION_DELAY_HISTOGRAM: &str = "Net.SqlDiskCache.ExclusiveOperationDelay";
/// `Net.SqlDiskCache.NormalOperationDelay`.
const NORMAL_OPERATION_DELAY_HISTOGRAM: &str = "Net.SqlDiskCache.NormalOperationDelay";

/// `base::ScopedClosureRunner`: runs its closure when it is dropped, or when
/// `run_and_reset` is called. The closure runs at most once.
#[derive(Default)]
pub struct ScopedClosureRunner {
    closure: Option<Box<dyn FnOnce()>>,
}

impl ScopedClosureRunner {
    /// `ScopedClosureRunner(OnceClosure)`.
    pub fn new(closure: Box<dyn FnOnce()>) -> Self {
        Self {
            closure: Some(closure),
        }
    }

    /// `RunAndReset()`: runs the closure now, if there is one.
    pub fn run_and_reset(&mut self) {
        if let Some(closure) = self.closure.take() {
            closure();
        }
    }
}

impl Drop for ScopedClosureRunner {
    /// `~ScopedClosureRunner()`.
    fn drop(&mut self) {
        self.run_and_reset();
    }
}

/// `NormalOperationsQueueMap`: the normal operations of one phase, serialized
/// per key. A `None` entry is an operation that is running.
type NormalOperationsQueueMap = BTreeMap<CacheEntryKey, VecDeque<Option<OperationCallback>>>;

/// A phase of the queue: a batch of normal operations, or one exclusive
/// operation. `None` in the exclusive operation is an operation that is
/// running.
enum Phase {
    Normal(NormalOperationsQueueMap),
    Exclusive(Option<OperationCallback>),
}

/// The state shared with the handles of the running operations.
struct State {
    /// `queue_`: the phases, in order.
    queue: VecDeque<Phase>,
    /// `pending_task_count_`: the number of pending tasks in the queue. It does
    /// not include running tasks, nor tasks posted with `low_priority=true`.
    pending_task_count: i64,
    /// `reduce_uma_`: the value of `kSqlDiskCacheReduceUma` when the coordinator
    /// was created.
    reduce_uma: bool,
    /// Where the delays are recorded.
    histograms: Histograms,
}

/// `ExclusiveOperationCoordinator`.
///
/// - Normal operations are serialized by key. Operations with different keys
///   can run concurrently with each other.
/// - Exclusive operations run one at a time, and only when no normal operations
///   are running.
/// - When an exclusive operation is requested, it waits for all running normal
///   operations to complete.
/// - While an exclusive operation is pending or running, any new normal
///   operations are queued and will only be executed after all pending
///   exclusive operations have finished.
pub struct ExclusiveOperationCoordinator {
    state: Rc<RefCell<State>>,
    /// `has_pending_task_`: see [`ExclusiveOperationCoordinator::get_has_pending_task_flag`].
    has_pending_task: Arc<AtomicBool>,
}

/// An RAII-style handle that represents a running operation. The operation is
/// considered "finished" when this handle is destroyed. The destructor notifies
/// the coordinator to potentially start the next operation.
///
/// An operation is "exclusive" if its key is `None`, and "normal" if it has a
/// key.
///
/// The C++ constructor takes a `base::PassKey`, so that only the coordinator can
/// create a handle. Here the constructor is private to this module.
pub struct OperationHandle {
    coordinator: Weak<RefCell<State>>,
    key: Option<CacheEntryKey>,
}

impl OperationHandle {
    /// `OperationHandle(coordinator, key)`.
    fn new(coordinator: Weak<RefCell<State>>, key: Option<CacheEntryKey>) -> Self {
        Self { coordinator, key }
    }
}

impl Drop for OperationHandle {
    /// `~OperationHandle()`: tells the coordinator that the operation finished,
    /// if the coordinator still exists.
    fn drop(&mut self) {
        if let Some(state) = self.coordinator.upgrade() {
            on_operation_finished(&state, self.key.take());
        }
    }
}

/// `WrapOperation`: wraps `operation` to record its queuing time in a histogram,
/// and to decrement the pending task count when the operation actually starts
/// running. The time is measured from this call.
fn wrap_operation(
    operation: OperationCallback,
    mut maybe_decrement_pending_task_count: ScopedClosureRunner,
    histogram_name: &'static str,
    reduce_uma: bool,
    histograms: Histograms,
) -> OperationCallback {
    let timer = Instant::now();
    Box::new(move |handle: Box<OperationHandle>| {
        if !reduce_uma {
            let micros = timer.elapsed().as_micros();
            histograms.record(histogram_name, i64::try_from(micros).unwrap_or(i64::MAX));
        }
        maybe_decrement_pending_task_count.run_and_reset();
        operation(handle);
    })
}

/// `MaybeIncrementPendingTaskCount(low_priority)`: counts a pending task unless
/// `low_priority` is set. The returned runner decrements the count when it runs.
fn maybe_increment_pending_task_count(
    state: &Rc<RefCell<State>>,
    has_pending_task: &Arc<AtomicBool>,
    low_priority: bool,
) -> ScopedClosureRunner {
    if low_priority {
        return ScopedClosureRunner::default();
    }
    let weak = Rc::downgrade(state);
    {
        let mut state = state.borrow_mut();
        state.pending_task_count += 1;
        if state.pending_task_count == 1 {
            has_pending_task.store(true, Ordering::Relaxed);
        }
    }
    let flag = Arc::clone(has_pending_task);
    ScopedClosureRunner::new(Box::new(move || {
        decrement_pending_task_count(&weak, &flag);
    }))
}

/// `DecrementPendingTaskCount()`: called when a pending task starts running.
fn decrement_pending_task_count(weak: &Weak<RefCell<State>>, has_pending_task: &AtomicBool) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let mut state = state.borrow_mut();
    state.pending_task_count -= 1;
    assert!(
        state.pending_task_count >= 0,
        "CHECK_GE(pending_task_count_, 0)"
    );
    if state.pending_task_count == 0 {
        has_pending_task.store(false, Ordering::Relaxed);
    }
}

/// `MaybeTakeAndResetPendingOperation`: if `operation` is not running, takes it
/// and adds it to `runnable_ops`, with a handle for `key`. The slot is then
/// marked as running.
fn maybe_take_and_reset_pending_operation(
    weak: &Weak<RefCell<State>>,
    operation: &mut Option<OperationCallback>,
    key: Option<CacheEntryKey>,
    runnable_ops: &mut Vec<Box<dyn FnOnce()>>,
) {
    let Some(op) = operation.take() else {
        return;
    };
    let handle = Box::new(OperationHandle::new(weak.clone(), key));
    runnable_ops.push(Box::new(move || op(handle)));
}

/// `OnOperationFinished(key)`: called by a handle when its operation finishes.
/// `key` is set for a normal operation, and `None` for an exclusive operation.
fn on_operation_finished(state: &Rc<RefCell<State>>, key: Option<CacheEntryKey>) {
    let weak = Rc::downgrade(state);
    {
        let mut guard = state.borrow_mut();
        let state = &mut *guard;
        assert!(!state.queue.is_empty(), "CHECK(!queue_.empty())");
        let front_is_normal = matches!(state.queue.front(), Some(Phase::Normal(_)));
        // Verify that the front of the queue is a `NormalOperationsQueueMap` iff
        // a `key` was provided.
        assert_eq!(front_is_normal, key.is_some());

        match &key {
            Some(key) => {
                let Some(Phase::Normal(map)) = state.queue.front_mut() else {
                    unreachable!("checked above");
                };
                // The `NormalOperationsQueueMap` at the front of `queue_` must
                // have a queue for `key`, which must not be empty, and whose front
                // must be a running operation.
                let Some(operations) = map.get_mut(key) else {
                    panic!("CHECK(it != normal_operations_map.end())");
                };
                assert!(!operations.is_empty(), "CHECK(!it->second.empty())");
                assert!(
                    operations.front().is_some_and(|slot| slot.is_none()),
                    "CHECK(it->second.front().is_null())"
                );
                // Remove the operation that just finished running.
                operations.pop_front();
                if operations.is_empty() {
                    // No more operations for this key: remove the key.
                    map.remove(key);
                    if map.is_empty() {
                        // No more operations in the map: this phase has completed.
                        state.queue.pop_front();
                    }
                }
            }
            None => {
                let Some(Phase::Exclusive(slot)) = state.queue.front() else {
                    unreachable!("checked above");
                };
                // The exclusive operation at the front must be running.
                assert!(slot.is_none(), "CHECK(exclusive_operation.is_null())");
                // Remove it from the queue: this phase has completed.
                state.queue.pop_front();
            }
        }
    }

    // The completion of an operation might allow the next one to start.
    try_to_run_next_operation_with(&weak, state, key.as_ref());
}

/// `TryToRunNextOperation(key)`. `key` has a value if a normal operation was
/// posted or finished, and is `None` if an exclusive operation was posted or
/// finished.
fn try_to_run_next_operation_with(
    weak: &Weak<RefCell<State>>,
    state: &Rc<RefCell<State>>,
    key: Option<&CacheEntryKey>,
) {
    let mut runnable_ops: Vec<Box<dyn FnOnce()>> = Vec::new();
    {
        let mut guard = state.borrow_mut();
        let state = &mut *guard;
        let Some(front) = state.queue.front_mut() else {
            // Nothing to do.
            return;
        };
        match front {
            Phase::Normal(map) => {
                // If a `key` was provided, attempt to run the next operation for
                // that `key`. Otherwise, attempt to run operations for all keys.
                match key {
                    Some(key) => {
                        if let Some(operations) = map.get_mut(key) {
                            assert!(!operations.is_empty(), "CHECK(!it->second.empty())");
                            let slot = operations.front_mut();
                            if let Some(slot) = slot {
                                maybe_take_and_reset_pending_operation(
                                    weak,
                                    slot,
                                    Some(key.clone()),
                                    &mut runnable_ops,
                                );
                            }
                        }
                    }
                    None => {
                        // Attempt to run one operation for each key in the map.
                        for (pair_key, operations) in map.iter_mut() {
                            assert!(!operations.is_empty(), "CHECK(!pair.second.empty())");
                            if let Some(slot) = operations.front_mut() {
                                maybe_take_and_reset_pending_operation(
                                    weak,
                                    slot,
                                    Some(pair_key.clone()),
                                    &mut runnable_ops,
                                );
                            }
                        }
                    }
                }
            }
            Phase::Exclusive(slot) => {
                // The next phase is an exclusive operation.
                maybe_take_and_reset_pending_operation(weak, slot, None, &mut runnable_ops);
            }
        }
    }

    // Run the collected operations, with no borrow of the state held.
    for runnable_op in runnable_ops {
        runnable_op();
    }
}

impl ExclusiveOperationCoordinator {
    /// `ExclusiveOperationCoordinator()`. `features` gives the value of
    /// `kSqlDiskCacheReduceUma`, which is read once, as in C++. The delays are
    /// recorded in `histograms`.
    pub fn new(features: &FeatureList, histograms: Histograms) -> Self {
        let reduce_uma = SQL_DISK_CACHE_REDUCE_UMA.get(features);
        Self {
            state: Rc::new(RefCell::new(State {
                queue: VecDeque::new(),
                pending_task_count: 0,
                reduce_uma,
                histograms,
            })),
            has_pending_task: Arc::new(AtomicBool::new(false)),
        }
    }

    /// `PostOrRunExclusiveOperation(operation, low_priority)`. The operation runs
    /// after all currently running normal operations have completed. While this
    /// and any other exclusive operations are pending or running, no new normal
    /// operations will start.
    ///
    /// If `low_priority` is false, this operation is considered a "pending task"
    /// by [`ExclusiveOperationCoordinator::get_has_pending_task_flag`] while it is
    /// waiting in the queue.
    pub fn post_or_run_exclusive_operation(
        &self,
        operation: OperationCallback,
        low_priority: bool,
    ) {
        let (weak, reduce_uma, histograms) = self.parts();
        let decrement =
            maybe_increment_pending_task_count(&self.state, &self.has_pending_task, low_priority);
        let operation = wrap_operation(
            operation,
            decrement,
            EXCLUSIVE_OPERATION_DELAY_HISTOGRAM,
            reduce_uma,
            histograms,
        );
        self.state
            .borrow_mut()
            .queue
            .push_back(Phase::Exclusive(Some(operation)));
        try_to_run_next_operation_with(&weak, &self.state, None);
    }

    /// `PostOrRunNormalOperation(key, operation, low_priority)`. If no exclusive
    /// operations are pending or running, the operation is executed immediately.
    /// Otherwise, it is queued and will be executed after all exclusive
    /// operations have finished. This operation will be serialized with other
    /// normal operations that have the same `key`.
    ///
    /// If `low_priority` is false, this operation is considered a "pending task"
    /// by [`ExclusiveOperationCoordinator::get_has_pending_task_flag`] while it is
    /// waiting in the queue.
    pub fn post_or_run_normal_operation(
        &self,
        key: &CacheEntryKey,
        operation: OperationCallback,
        low_priority: bool,
    ) {
        let (weak, reduce_uma, histograms) = self.parts();
        let decrement =
            maybe_increment_pending_task_count(&self.state, &self.has_pending_task, low_priority);
        let operation = wrap_operation(
            operation,
            decrement,
            NORMAL_OPERATION_DELAY_HISTOGRAM,
            reduce_uma,
            histograms,
        );
        {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            // If there is no queue, or the back of the queue is an exclusive
            // operation, add a new `NormalOperationsQueueMap` to the back of the
            // queue.
            let needs_new_phase = match state.queue.back() {
                None => true,
                Some(Phase::Exclusive(_)) => true,
                Some(Phase::Normal(_)) => false,
            };
            if needs_new_phase {
                state.queue.push_back(Phase::Normal(BTreeMap::new()));
            }
            // Add the callback to the queue for the given `key`. Normal operations
            // with the same key are serialized.
            if let Some(Phase::Normal(map)) = state.queue.back_mut() {
                map.entry(key.clone())
                    .or_default()
                    .push_back(Some(operation));
            }
        }
        try_to_run_next_operation_with(&weak, &self.state, Some(key));
    }

    /// `GetHasPendingTaskFlag()`: a flag that says whether there are any
    /// "pending" tasks. A task is "pending" if it has been posted but has not yet
    /// started running, and `low_priority` was false when it was posted.
    ///
    /// The flag can be used to detect if any pending tasks have been posted, so
    /// that an operation (for example eviction) can abort or adjust its
    /// behavior. It is shared with the operations, so that they can read it
    /// without a reference to the coordinator.
    pub fn get_has_pending_task_flag(&self) -> &Arc<AtomicBool> {
        &self.has_pending_task
    }

    /// The parts that the wrapped operations need: a weak reference to the state,
    /// and the cached values from it.
    fn parts(&self) -> (Weak<RefCell<State>>, bool, Histograms) {
        let state = self.state.borrow();
        (
            Rc::downgrade(&self.state),
            state.reduce_uma,
            state.histograms.clone(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use net_disk_cache_s2::cache_entry_key::CacheEntryKey;

    use super::{ExclusiveOperationCoordinator, OperationCallback, OperationHandle};

    /// The handle slot of an operation: the callback stores its handle here, and
    /// `release` drops it, which finishes the operation.
    type Slot = Rc<RefCell<Option<Box<OperationHandle>>>>;

    fn new_coordinator() -> ExclusiveOperationCoordinator {
        ExclusiveOperationCoordinator::new(&FeatureList::default(), Histograms::default())
    }

    fn key(text: &str) -> CacheEntryKey {
        CacheEntryKey::new(text.to_string(), &FeatureList::default())
    }

    fn slot() -> Slot {
        Rc::new(RefCell::new(None))
    }

    /// An operation that stores its handle in `slot`, and logs `name` through
    /// `log` when it starts.
    fn store_in(
        slot: &Slot,
        log: &Rc<RefCell<Vec<String>>>,
        name: &'static str,
    ) -> OperationCallback {
        let slot = Rc::clone(slot);
        let log = Rc::clone(log);
        Box::new(move |handle: Box<OperationHandle>| {
            log.borrow_mut().push(name.to_string());
            *slot.borrow_mut() = Some(handle);
        })
    }

    /// Drops the handle in `slot`, if any. The handle is taken out first, so that
    /// the operations it starts can use the slots.
    fn release(slot: &Slot) {
        let handle = slot.borrow_mut().take();
        drop(handle);
    }

    fn has(slot: &Slot) -> bool {
        slot.borrow().is_some()
    }

    fn log_of(log: &Rc<RefCell<Vec<String>>>) -> Vec<String> {
        log.borrow().clone()
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn exclusive_operation_runs_when_idle() {
        let coordinator = new_coordinator();
        let executed = Rc::new(Cell::new(false));
        let flag = Rc::clone(&executed);
        coordinator.post_or_run_exclusive_operation(
            Box::new(move |_handle| {
                flag.set(true);
            }),
            false,
        );
        assert!(executed.get());
    }

    #[test]
    fn exclusive_operation_does_not_run_while_another_is_running() {
        let coordinator = new_coordinator();
        let log = Rc::new(RefCell::new(Vec::new()));
        let exclusive_handle1 = slot();
        coordinator
            .post_or_run_exclusive_operation(store_in(&exclusive_handle1, &log, "E1_start"), false);
        assert!(has(&exclusive_handle1));
        assert_eq!(log_of(&log), strings(&["E1_start"]));

        // Post another exclusive operation. This should be queued.
        let e2_executed = Rc::new(Cell::new(false));
        let e2_flag = Rc::clone(&e2_executed);
        let e2_log = Rc::clone(&log);
        coordinator.post_or_run_exclusive_operation(
            Box::new(move |_handle| {
                e2_log.borrow_mut().push("E2_start".to_string());
                e2_flag.set(true);
            }),
            false,
        );
        // E2 should not have run yet because E1 is in flight.
        assert!(!e2_executed.get());
        assert_eq!(log_of(&log), strings(&["E1_start"]));

        // Complete E1. Now E2 should run.
        log.borrow_mut().push("E1_end".to_string());
        release(&exclusive_handle1);
        assert!(e2_executed.get());
        assert_eq!(log_of(&log), strings(&["E1_start", "E1_end", "E2_start"]));
    }

    #[test]
    fn normal_operations_are_serial() {
        let coordinator = new_coordinator();
        let log = Rc::new(RefCell::new(Vec::new()));
        let k = key("my_key");
        let handle1 = slot();
        coordinator.post_or_run_normal_operation(&k, store_in(&handle1, &log, "N1_start"), false);
        assert!(has(&handle1));
        assert_eq!(log_of(&log), strings(&["N1_start"]));

        let handle2 = slot();
        coordinator.post_or_run_normal_operation(&k, store_in(&handle2, &log, "N2_start"), false);
        // N2 should not have run yet.
        assert!(!has(&handle2));
        assert_eq!(log_of(&log), strings(&["N1_start"]));

        // Complete N1.
        log.borrow_mut().push("N1_end".to_string());
        release(&handle1);
        // Now N2 should run.
        assert!(has(&handle2));
        assert_eq!(log_of(&log), strings(&["N1_start", "N1_end", "N2_start"]));
    }

    #[test]
    fn normal_operations_with_different_keys_run_concurrently() {
        let coordinator = new_coordinator();
        let log = Rc::new(RefCell::new(Vec::new()));
        let key1 = key("key1");
        let key2 = key("key2");
        let handle1 = slot();
        let handle2 = slot();
        coordinator.post_or_run_normal_operation(&key1, store_in(&handle1, &log, "N1"), false);
        coordinator.post_or_run_normal_operation(&key2, store_in(&handle2, &log, "N2"), false);
        // Both operations should have run and given us a handle.
        assert!(has(&handle1));
        assert!(has(&handle2));
    }

    #[test]
    fn keyed_normal_waits_for_exclusive() {
        let coordinator = new_coordinator();
        let exclusive_handle = slot();
        let log = Rc::new(RefCell::new(Vec::new()));
        coordinator.post_or_run_exclusive_operation(store_in(&exclusive_handle, &log, "E"), false);
        assert!(has(&exclusive_handle));

        let normal_executed = Rc::new(Cell::new(false));
        let flag = Rc::clone(&normal_executed);
        coordinator.post_or_run_normal_operation(
            &key("some_key"),
            Box::new(move |_handle| {
                flag.set(true);
            }),
            false,
        );
        // The normal operation should not have run yet.
        assert!(!normal_executed.get());

        // Now, complete the exclusive operation. The normal operation runs now.
        release(&exclusive_handle);
        assert!(normal_executed.get());
    }

    #[test]
    fn exclusive_operation_waits_for_normal() {
        let coordinator = new_coordinator();
        let log = Rc::new(RefCell::new(Vec::new()));
        let k = key("my_key");
        let normal_handle = slot();
        coordinator.post_or_run_normal_operation(
            &k,
            store_in(&normal_handle, &log, "N1_start"),
            false,
        );
        assert!(has(&normal_handle));
        assert_eq!(log_of(&log), strings(&["N1_start"]));

        // Post an exclusive operation. This should be queued because a normal
        // operation is in flight.
        let exclusive_executed = Rc::new(Cell::new(false));
        let flag = Rc::clone(&exclusive_executed);
        let e_log = Rc::clone(&log);
        coordinator.post_or_run_exclusive_operation(
            Box::new(move |_handle| {
                e_log.borrow_mut().push("E1_start".to_string());
                flag.set(true);
            }),
            false,
        );
        // The exclusive operation should not have run yet.
        assert!(!exclusive_executed.get());
        assert_eq!(log_of(&log), strings(&["N1_start"]));

        // Complete the normal operation. Now the exclusive operation should run.
        log.borrow_mut().push("N1_end".to_string());
        release(&normal_handle);
        assert!(exclusive_executed.get());
        assert_eq!(log_of(&log), strings(&["N1_start", "N1_end", "E1_start"]));
    }

    #[test]
    fn queued_keyed_normal_operations_run_after_exclusive() {
        let coordinator = new_coordinator();
        let log = Rc::new(RefCell::new(Vec::new()));
        let exclusive_handle = slot();
        coordinator
            .post_or_run_exclusive_operation(store_in(&exclusive_handle, &log, "E_start"), false);
        assert!(has(&exclusive_handle));

        let key1 = key("key1");
        let key2 = key("key2");
        let n1a_handle = slot();
        let n2_handle = slot();
        coordinator.post_or_run_normal_operation(
            &key1,
            store_in(&n1a_handle, &log, "N1a_run"),
            false,
        );
        coordinator.post_or_run_normal_operation(
            &key2,
            store_in(&n2_handle, &log, "N2_run"),
            false,
        );
        // This operation uses the same key as the first normal operation.
        let n1b_handle = slot();
        coordinator.post_or_run_normal_operation(
            &key1,
            store_in(&n1b_handle, &log, "N1b_run"),
            false,
        );

        // Normal operations should be queued.
        assert_eq!(log_of(&log), strings(&["E_start"]));

        // Complete the exclusive operation.
        log.borrow_mut().push("E_end".to_string());
        release(&exclusive_handle);

        // N1a and N2 should have run now. N1b is queued behind N1a.
        assert!(has(&n1a_handle));
        assert!(has(&n2_handle));
        assert_eq!(
            log_of(&log),
            strings(&["E_start", "E_end", "N1a_run", "N2_run"])
        );

        // Complete N1a.
        log.borrow_mut().push("N1a_end".to_string());
        release(&n1a_handle);

        // N1b should run now.
        assert_eq!(
            log_of(&log),
            strings(&["E_start", "E_end", "N1a_run", "N2_run", "N1a_end", "N1b_run"])
        );
    }

    #[test]
    fn older_normal_op_runs_before_newer_exclusive_op() {
        let coordinator = new_coordinator();
        let log = Rc::new(RefCell::new(Vec::new()));
        // Start an exclusive operation (E1).
        let exclusive_handle1 = slot();
        coordinator
            .post_or_run_exclusive_operation(store_in(&exclusive_handle1, &log, "E1_start"), false);
        assert!(has(&exclusive_handle1));
        assert_eq!(log_of(&log), strings(&["E1_start"]));

        // Queue a normal operation (N1).
        let k = key("my_key");
        let n1_handle = slot();
        coordinator.post_or_run_normal_operation(&k, store_in(&n1_handle, &log, "N1_start"), false);

        // Queue another exclusive operation (E2).
        let exclusive_handle2 = slot();
        coordinator
            .post_or_run_exclusive_operation(store_in(&exclusive_handle2, &log, "E2_start"), false);

        // Neither N1 nor E2 should have run yet.
        assert!(!has(&n1_handle));
        assert!(!has(&exclusive_handle2));
        assert_eq!(log_of(&log), strings(&["E1_start"]));

        // Complete E1. N1 should run next.
        log.borrow_mut().push("E1_end".to_string());
        release(&exclusive_handle1);
        assert!(has(&n1_handle));
        assert!(!has(&exclusive_handle2));
        assert_eq!(log_of(&log), strings(&["E1_start", "E1_end", "N1_start"]));

        // Complete N1. E2 should run now.
        log.borrow_mut().push("N1_end".to_string());
        release(&n1_handle);
        assert!(has(&exclusive_handle2));
        assert_eq!(
            log_of(&log),
            strings(&["E1_start", "E1_end", "N1_start", "N1_end", "E2_start"])
        );
    }

    #[test]
    fn exclusive_operation_does_not_starve() {
        let coordinator = new_coordinator();
        let log = Rc::new(RefCell::new(Vec::new()));
        // Start a normal operation N1a.
        let key1 = key("key1");
        let n1a_handle = slot();
        coordinator.post_or_run_normal_operation(
            &key1,
            store_in(&n1a_handle, &log, "N1a_start"),
            false,
        );
        assert!(has(&n1a_handle));
        assert_eq!(log_of(&log), strings(&["N1a_start"]));

        // While N1 is running, queue an exclusive operation E1.
        let e1_handle = slot();
        coordinator.post_or_run_exclusive_operation(store_in(&e1_handle, &log, "E1_start"), false);
        // E1 should not run yet.
        assert!(!has(&e1_handle));

        // While N1a is still running, queue another normal operation with the
        // same key.
        let n1b_handle = slot();
        coordinator.post_or_run_normal_operation(
            &key1,
            store_in(&n1b_handle, &log, "N1b_start"),
            false,
        );
        // N1b should not run yet.
        assert!(!has(&n1b_handle));
        assert_eq!(log_of(&log), strings(&["N1a_start"]));

        // Complete N1.
        log.borrow_mut().push("N1a_end".to_string());
        release(&n1a_handle);
        // E1 should run next, not N1b. This shows E1 isn't starved.
        assert!(has(&e1_handle));
        assert!(!has(&n1b_handle));
        assert_eq!(log_of(&log), strings(&["N1a_start", "N1a_end", "E1_start"]));

        // Complete E1.
        log.borrow_mut().push("E1_end".to_string());
        release(&e1_handle);
        // N1b should run.
        assert!(has(&n1b_handle));
        assert_eq!(
            log_of(&log),
            strings(&["N1a_start", "N1a_end", "E1_start", "E1_end", "N1b_start"])
        );
    }

    #[test]
    fn has_pending_task_flag_behavior() {
        let coordinator = new_coordinator();
        let flag = Arc::clone(coordinator.get_has_pending_task_flag());
        assert!(!flag.load(Ordering::Relaxed));

        // Operation 1
        let handle1 = slot();
        let flag1 = Arc::clone(&flag);
        let h1 = Rc::clone(&handle1);
        coordinator.post_or_run_exclusive_operation(
            Box::new(move |handle| {
                *h1.borrow_mut() = Some(handle);
                assert!(!flag1.load(Ordering::Relaxed));
            }),
            false,
        );
        assert!(has(&handle1));
        // No operations are waiting.
        assert!(!flag.load(Ordering::Relaxed));

        // Operation 2
        let handle2 = slot();
        let flag2 = Arc::clone(&flag);
        let h2 = Rc::clone(&handle2);
        coordinator.post_or_run_normal_operation(
            &key("key1"),
            Box::new(move |handle| {
                *h2.borrow_mut() = Some(handle);
                assert!(!flag2.load(Ordering::Relaxed));
            }),
            false,
        );
        assert!(!has(&handle2));
        // Operation 2 is waiting.
        assert!(flag.load(Ordering::Relaxed));

        release(&handle1);
        assert!(has(&handle2));
        // No operations are waiting.
        assert!(!flag.load(Ordering::Relaxed));

        // Operation 3
        let handle3 = slot();
        let flag3 = Arc::clone(&flag);
        let h3 = Rc::clone(&handle3);
        coordinator.post_or_run_exclusive_operation(
            Box::new(move |handle| {
                *h3.borrow_mut() = Some(handle);
                assert!(flag3.load(Ordering::Relaxed));
            }),
            false,
        );
        assert!(!has(&handle3));
        // Operation 3 is waiting.
        assert!(flag.load(Ordering::Relaxed));

        // Operation 4
        let handle4 = slot();
        let flag4 = Arc::clone(&flag);
        let h4 = Rc::clone(&handle4);
        coordinator.post_or_run_exclusive_operation(
            Box::new(move |handle| {
                *h4.borrow_mut() = Some(handle);
                assert!(!flag4.load(Ordering::Relaxed));
            }),
            false,
        );
        assert!(!has(&handle4));
        // Operation 3 and 4 are waiting.
        assert!(flag.load(Ordering::Relaxed));

        release(&handle2);
        assert!(has(&handle3));
        assert!(!has(&handle4));
        // Operation 4 is waiting.
        assert!(flag.load(Ordering::Relaxed));

        release(&handle3);
        assert!(has(&handle4));
        // No operations are waiting.
        assert!(!flag.load(Ordering::Relaxed));

        release(&handle4);
        // No operations are waiting.
        assert!(!flag.load(Ordering::Relaxed));
    }

    #[test]
    fn low_priority_normal_task_behavior() {
        let coordinator = new_coordinator();
        let flag = Arc::clone(coordinator.get_has_pending_task_flag());
        assert!(!flag.load(Ordering::Relaxed));

        // Operation 1
        let handle1 = slot();
        let h1 = Rc::clone(&handle1);
        coordinator.post_or_run_exclusive_operation(
            Box::new(move |handle| {
                *h1.borrow_mut() = Some(handle);
            }),
            false,
        );
        assert!(has(&handle1));
        assert!(!flag.load(Ordering::Relaxed));

        // Operation 2
        let handle2 = slot();
        let h2 = Rc::clone(&handle2);
        coordinator.post_or_run_normal_operation(
            &key("key1"),
            Box::new(move |handle| {
                *h2.borrow_mut() = Some(handle);
            }),
            true,
        );
        assert!(!has(&handle2));
        // Only a low priority operation 2 is waiting.
        assert!(!flag.load(Ordering::Relaxed));

        release(&handle1);
        assert!(has(&handle2));
        assert!(!flag.load(Ordering::Relaxed));

        release(&handle2);
        assert!(!flag.load(Ordering::Relaxed));
    }

    #[test]
    fn low_priority_exclusive_task_behavior() {
        let coordinator = new_coordinator();
        let flag = Arc::clone(coordinator.get_has_pending_task_flag());
        assert!(!flag.load(Ordering::Relaxed));

        // Operation 1
        let handle1 = slot();
        let h1 = Rc::clone(&handle1);
        coordinator.post_or_run_normal_operation(
            &key("key1"),
            Box::new(move |handle| {
                *h1.borrow_mut() = Some(handle);
            }),
            false,
        );
        assert!(has(&handle1));
        assert!(!flag.load(Ordering::Relaxed));

        // Operation 2
        let handle2 = slot();
        let h2 = Rc::clone(&handle2);
        coordinator.post_or_run_exclusive_operation(
            Box::new(move |handle| {
                *h2.borrow_mut() = Some(handle);
            }),
            true,
        );
        assert!(!has(&handle2));
        // Only a low priority operation 2 is waiting.
        assert!(!flag.load(Ordering::Relaxed));

        release(&handle1);
        assert!(has(&handle2));
        assert!(!flag.load(Ordering::Relaxed));

        release(&handle2);
        assert!(!flag.load(Ordering::Relaxed));
    }
}
