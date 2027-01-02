// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/cache_storage/cache_storage_scheduler.{h,cc}`.
//!
//! The scheduler runs the operations of the cache storage in order. Operations
//! in shared mode may run in parallel, up to the maximum number of shared
//! operations, and an exclusive operation runs alone.
//!
//! The C++ `kCacheStorageParallelOps` feature and its `max_shared_ops`
//! parameter are [`CACHE_STORAGE_PARALLEL_OPS`] and
//! [`CACHE_STORAGE_MAX_SHARED_OPS`]. The value of the parameter is given to
//! [`CacheStorageScheduler::new`] when the scheduler is created, because a
//! Rust value has no access to the global `base::FeatureList`.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};
use std::rc::{Rc, Weak};

use chromium_base::feature::{Feature, FeatureParam};
use content_browser_s1::cache_storage_histogram_utils::{
    record_cache_storage_scheduler_uma_count, record_cache_storage_scheduler_uma_time,
    CacheStorageSchedulerUma,
};
use content_browser_s1::cache_storage_scheduler_types::{
    CacheStorageSchedulerClient, CacheStorageSchedulerId, CacheStorageSchedulerMode,
    CacheStorageSchedulerOp, CacheStorageSchedulerPriority,
};

use crate::cache_storage_operation::{CacheStorageOperation, CacheStorageSchedulerMetrics};

/// `kCacheStorageParallelOps`: enables parallel cache storage operations. It is
/// enabled by default.
pub static CACHE_STORAGE_PARALLEL_OPS: Feature = Feature {
    name: "CacheStorageParallelOps",
    enabled_by_default: true,
};

/// The default of the `max_shared_ops` parameter. It was chosen by experiment:
/// 16 was clearly better than 4, and 64 gave no significant further benefit.
pub const DEFAULT_MAX_SHARED_OPS: i32 = 16;

/// `kCacheStorageMaxSharedOps`: the `max_shared_ops` parameter of
/// [`CACHE_STORAGE_PARALLEL_OPS`].
pub static CACHE_STORAGE_MAX_SHARED_OPS: FeatureParam<i32> = FeatureParam {
    feature: &CACHE_STORAGE_PARALLEL_OPS,
    name: "max_shared_ops",
    default: DEFAULT_MAX_SHARED_OPS,
};

/// Runs a task that the scheduler dispatches. `CacheStorageScheduler::
/// DispatchOperationTask` is virtual in C++ for tests. The default runs the
/// task right away, as [`DirectDispatcher`] does.
pub trait OperationDispatcher {
    /// Runs or posts `task`.
    fn dispatch(&self, task: Box<dyn FnOnce()>);
}

/// Runs each task right away, in the calling thread.
#[derive(Debug, Default)]
pub struct DirectDispatcher;

impl OperationDispatcher for DirectDispatcher {
    fn dispatch(&self, task: Box<dyn FnOnce()>) {
        task();
    }
}

/// A pending operation, in the order of the heap: the highest priority first,
/// then the lowest id, as `OpPointerLessThan` orders them.
struct QueuedOperation(Rc<CacheStorageOperation>);

impl PartialEq for QueuedOperation {
    fn eq(&self, other: &Self) -> bool {
        self.0.id() == other.0.id()
    }
}

impl Eq for QueuedOperation {}

impl PartialOrd for QueuedOperation {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for QueuedOperation {
    fn cmp(&self, other: &Self) -> Ordering {
        // The priority is an enum with the C++ values, Normal = 0 and High = 1.
        (self.0.priority() as i32)
            .cmp(&(other.0.priority() as i32))
            .then_with(|| other.0.id().cmp(&self.0.id()))
    }
}

/// The state of the scheduler. It is changed only while its `RefCell` is
/// borrowed, and never while an operation runs.
struct State {
    /// The heap of the operations that wait to run.
    pending_operations: BinaryHeap<QueuedOperation>,
    /// The operations that run, by id.
    running_operations: BTreeMap<CacheStorageSchedulerId, Rc<CacheStorageOperation>>,
    next_id: CacheStorageSchedulerId,
    /// The number of shared and exclusive operations that run.
    num_running_shared: i32,
    num_running_exclusive: i32,
    /// Whether the control flow is already inside `maybe_run_operation`. Used
    /// to prevent recursion.
    in_maybe_run: bool,
}

/// What the scheduler shares with the callbacks that it gives out. A callback
/// holds a `Weak` reference, the `WeakPtr` of the C++ code, and a dropped
/// scheduler is marked by `destroyed`.
struct Shared {
    client_type: CacheStorageSchedulerClient,
    max_shared_ops: i32,
    metrics: Rc<CacheStorageSchedulerMetrics>,
    dispatcher: Box<dyn OperationDispatcher>,
    state: RefCell<State>,
    destroyed: Cell<bool>,
}

/// Resets `in_maybe_run` when `maybe_run_operation` returns, as the
/// `ScopedClosureRunner` of the C++ code does.
struct ResetInMaybeRun(Rc<Shared>);

impl Drop for ResetInMaybeRun {
    fn drop(&mut self) {
        self.0.state.borrow_mut().in_maybe_run = false;
    }
}

impl Shared {
    /// `MaybeRunOperation`. Starts the operations at the head of the queue, as
    /// far as their modes allow.
    fn maybe_run_operation(self: &Rc<Self>) {
        // Most operations are wrapped with `complete_operation_and_run_next`,
        // so running an operation can re-enter this function. Then it does
        // nothing, and the next operation runs in the next loop iteration.
        {
            let mut state = self.state.borrow_mut();
            if state.in_maybe_run {
                return;
            }
            state.in_maybe_run = true;
        }
        let _reset = ResetInMaybeRun(Rc::clone(self));

        loop {
            // A scheduler that was dropped by an operation stops here.
            if self.destroyed.get() {
                return;
            }

            // Decide whether the next operation may run, from its mode and the
            // operations that run now. Shared operations may overlap, and an
            // exclusive operation must not overlap with any other.
            let (next_operation, is_shared_op) = {
                let state = self.state.borrow();
                let Some(top) = state.pending_operations.peek() else {
                    return;
                };
                if state.num_running_exclusive > 0 {
                    return;
                }
                let is_shared_op = top.0.mode() == CacheStorageSchedulerMode::Shared;
                let max_concurrent_ops = if is_shared_op { self.max_shared_ops } else { 1 };
                if state.num_running_shared >= max_concurrent_ops {
                    return;
                }
                (Rc::clone(&top.0), is_shared_op)
            };

            {
                let mut state = self.state.borrow_mut();
                let Some(QueuedOperation(top)) = state.pending_operations.pop() else {
                    return;
                };
                state
                    .running_operations
                    .insert(next_operation.id(), Rc::clone(&top));
                let now = self.metrics.clock.now_ticks();
                record_cache_storage_scheduler_uma_time(
                    &self.metrics.histograms,
                    CacheStorageSchedulerUma::QueueDuration,
                    self.client_type,
                    top.op_type(),
                    now - top.creation_ticks(),
                );
                if is_shared_op {
                    assert_eq!(state.num_running_exclusive, 0);
                    state.num_running_shared += 1;
                } else {
                    assert_eq!(state.num_running_exclusive, 0);
                    assert_eq!(state.num_running_shared, 0);
                    state.num_running_exclusive += 1;
                }
            }

            // The operation is run through a weak reference, as the C++ code
            // binds a `WeakPtr`. It is kept alive by the running map.
            let weak_operation = next_operation.as_weak_ptr();
            drop(next_operation);
            self.dispatcher.dispatch(Box::new(move || {
                if let Some(operation) = weak_operation.upgrade() {
                    operation.run();
                }
            }));
            // The operation and the scheduler may have been dropped here.
        }
    }

    /// `CompleteOperationAndRunNext`.
    fn complete_operation_and_run_next(self: &Rc<Self>, id: CacheStorageSchedulerId) {
        let operation = {
            let mut state = self.state.borrow_mut();
            let Some(operation) = state.running_operations.remove(&id) else {
                panic!("CompleteOperationAndRunNext: no operation runs with this id");
            };
            assert_eq!(operation.id(), id);
            if operation.mode() == CacheStorageSchedulerMode::Shared {
                assert_eq!(state.num_running_exclusive, 0);
                assert!(state.num_running_shared > 0);
                state.num_running_shared -= 1;
            } else {
                assert_eq!(state.num_running_shared, 0);
                assert_eq!(state.num_running_exclusive, 1);
                state.num_running_exclusive -= 1;
            }
            operation
        };
        // The operation is destroyed here, which records its duration. The
        // state is not borrowed at this point.
        drop(operation);
        self.maybe_run_operation();
    }
}

/// `content::CacheStorageScheduler`: runs the cache storage operations in
/// order, as their modes allow.
pub struct CacheStorageScheduler {
    shared: Rc<Shared>,
}

impl CacheStorageScheduler {
    /// `CacheStorageScheduler(client_type)`. The maximum number of shared
    /// operations is the value of the `max_shared_ops` parameter, and the
    /// operations are dispatched with [`DirectDispatcher`].
    pub fn new(
        client_type: CacheStorageSchedulerClient,
        max_shared_ops: i32,
        metrics: Rc<CacheStorageSchedulerMetrics>,
    ) -> Self {
        Self::with_dispatcher(
            client_type,
            max_shared_ops,
            metrics,
            Box::new(DirectDispatcher),
        )
    }

    /// Like [`CacheStorageScheduler::new`], with a dispatcher that replaces
    /// the `DispatchOperationTask` of the C++ code.
    pub fn with_dispatcher(
        client_type: CacheStorageSchedulerClient,
        max_shared_ops: i32,
        metrics: Rc<CacheStorageSchedulerMetrics>,
        dispatcher: Box<dyn OperationDispatcher>,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                client_type,
                max_shared_ops,
                metrics,
                dispatcher,
                state: RefCell::new(State {
                    pending_operations: BinaryHeap::new(),
                    running_operations: BTreeMap::new(),
                    next_id: 0,
                    num_running_shared: 0,
                    num_running_exclusive: 0,
                    in_maybe_run: false,
                }),
                destroyed: Cell::new(false),
            }),
        }
    }

    /// `CreateId`: a scheduler-unique identifier for an operation to be
    /// scheduled. It is passed to `schedule_operation`,
    /// `complete_operation_and_run_next` and `wrap_callback_to_run_next`.
    pub fn create_id(&self) -> CacheStorageSchedulerId {
        let mut state = self.shared.state.borrow_mut();
        let id = state.next_id;
        state.next_id += 1;
        id
    }

    /// `ScheduleOperation`: adds the operation to the tail of the queue, and
    /// starts it if it may run. The operation may run before this returns.
    pub fn schedule_operation(
        &self,
        id: CacheStorageSchedulerId,
        mode: CacheStorageSchedulerMode,
        op_type: CacheStorageSchedulerOp,
        priority: CacheStorageSchedulerPriority,
        closure: Box<dyn FnOnce()>,
    ) {
        let operation = Rc::new(CacheStorageOperation::new(
            closure,
            id,
            self.shared.client_type,
            mode,
            op_type,
            priority,
            Rc::clone(&self.shared.metrics),
        ));
        {
            let mut state = self.shared.state.borrow_mut();
            let queue_length = state.pending_operations.len();
            record_cache_storage_scheduler_uma_count(
                &self.shared.metrics.histograms,
                CacheStorageSchedulerUma::QueueLength,
                self.shared.client_type,
                i32::try_from(queue_length).unwrap_or(i32::MAX),
            );
            state.pending_operations.push(QueuedOperation(operation));
        }
        self.shared.maybe_run_operation();
    }

    /// `CompleteOperationAndRunNext`: called after each operation completes. It
    /// cleans up the operation with the given id, and may start the next
    /// operations.
    ///
    /// # Panics
    ///
    /// Panics if no operation with `id` runs, or if the counts of the running
    /// operations do not match its mode, as the `CHECK`s of the C++ code do.
    pub fn complete_operation_and_run_next(&self, id: CacheStorageSchedulerId) {
        self.shared.complete_operation_and_run_next(id);
    }

    /// `ScheduledOperations`: whether any operation runs or waits.
    pub fn scheduled_operations(&self) -> bool {
        let state = self.shared.state.borrow();
        !state.running_operations.is_empty() || !state.pending_operations.is_empty()
    }

    /// `IsRunningExclusiveOperation`.
    pub fn is_running_exclusive_operation(&self) -> bool {
        self.shared.state.borrow().num_running_exclusive > 0
    }

    /// `WrapCallbackToRunNext`: wraps `callback` so that it also calls
    /// `complete_operation_and_run_next(id)` after it runs, unless the
    /// scheduler was dropped in the meantime. The callback takes one argument,
    /// or a tuple for several.
    pub fn wrap_callback_to_run_next<A: 'static>(
        &self,
        id: CacheStorageSchedulerId,
        callback: Box<dyn FnOnce(A)>,
    ) -> Box<dyn FnOnce(A)> {
        let weak: Weak<Shared> = Rc::downgrade(&self.shared);
        Box::new(move |args: A| {
            // The scheduler is checked after the callback, as the C++
            // `RunNextContinuation` checks its weak pointer.
            callback(args);
            if let Some(shared) = weak.upgrade() {
                if !shared.destroyed.get() {
                    shared.complete_operation_and_run_next(id);
                }
            }
        })
    }
}

impl Drop for CacheStorageScheduler {
    fn drop(&mut self) {
        // Callbacks that are still held see the scheduler as dropped.
        self.shared.destroyed.set(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::TestClock;

    fn metrics() -> Rc<CacheStorageSchedulerMetrics> {
        Rc::new(CacheStorageSchedulerMetrics {
            histograms: Histograms::default(),
            clock: Rc::new(TestClock::default()),
        })
    }

    /// The test task of the C++ file: a closure that counts its runs, and
    /// a `Done` that completes the operation.
    struct TestTask {
        id: CacheStorageSchedulerId,
        callback_count: Rc<Cell<i32>>,
    }

    impl TestTask {
        fn new(scheduler: &CacheStorageScheduler) -> Self {
            Self {
                id: scheduler.create_id(),
                callback_count: Rc::new(Cell::new(0)),
            }
        }

        fn run_closure(&self) -> Box<dyn FnOnce()> {
            let count = Rc::clone(&self.callback_count);
            Box::new(move || count.set(count.get() + 1))
        }

        fn done(&self, scheduler: &CacheStorageScheduler) {
            scheduler.complete_operation_and_run_next(self.id);
        }

        fn count(&self) -> i32 {
            self.callback_count.get()
        }
    }

    struct Fixture {
        scheduler: CacheStorageScheduler,
        task1: TestTask,
        task2: TestTask,
        task3: TestTask,
    }

    fn fixture(max_shared_ops: i32) -> Fixture {
        let scheduler = CacheStorageScheduler::new(
            CacheStorageSchedulerClient::Storage,
            max_shared_ops,
            metrics(),
        );
        let task1 = TestTask::new(&scheduler);
        let task2 = TestTask::new(&scheduler);
        let task3 = TestTask::new(&scheduler);
        Fixture {
            scheduler,
            task1,
            task2,
            task3,
        }
    }

    use CacheStorageSchedulerMode::{Exclusive, Shared};
    use CacheStorageSchedulerPriority::{High, Normal};

    fn schedule(
        f: &Fixture,
        task: &TestTask,
        mode: CacheStorageSchedulerMode,
        priority: CacheStorageSchedulerPriority,
    ) {
        f.scheduler.schedule_operation(
            task.id,
            mode,
            CacheStorageSchedulerOp::Test,
            priority,
            task.run_closure(),
        );
    }

    #[test]
    fn schedule_one() {
        let f = fixture(3);
        schedule(&f, &f.task1, Exclusive, Normal);
        // The task is run synchronously.
        assert_eq!(f.task1.count(), 1);
    }

    #[test]
    fn scheduled_operations() {
        let f = fixture(3);
        schedule(&f, &f.task1, Exclusive, Normal);
        assert_eq!(f.task1.count(), 1);
        assert!(f.scheduler.scheduled_operations());
        assert!(f.scheduler.is_running_exclusive_operation());
        f.task1.done(&f.scheduler);
        assert!(!f.scheduler.scheduled_operations());
        assert!(!f.scheduler.is_running_exclusive_operation());
    }

    #[test]
    fn schedule_two_exclusive() {
        let f = fixture(3);
        schedule(&f, &f.task1, Exclusive, Normal);
        schedule(&f, &f.task2, Exclusive, Normal);
        // Only the first exclusive operation runs.
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 0);
        assert!(f.scheduler.is_running_exclusive_operation());
        // The second runs after the first completes.
        f.task1.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 1);
        assert!(f.scheduler.is_running_exclusive_operation());
    }

    #[test]
    fn schedule_two_shared() {
        let f = fixture(3);
        schedule(&f, &f.task1, Shared, Normal);
        schedule(&f, &f.task2, Shared, Normal);
        // Both shared operations run in parallel.
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 1);
        assert!(!f.scheduler.is_running_exclusive_operation());
        // Completing the first does not start anything new.
        f.task1.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 1);
        assert!(!f.scheduler.is_running_exclusive_operation());
        // Completing the second makes the scheduler idle.
        f.task2.done(&f.scheduler);
        assert!(!f.scheduler.scheduled_operations());
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 1);
    }

    #[test]
    fn schedule_one_exclusive_one_shared() {
        let f = fixture(3);
        schedule(&f, &f.task1, Exclusive, Normal);
        schedule(&f, &f.task2, Shared, Normal);
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 0);
        assert!(f.scheduler.is_running_exclusive_operation());
        // The shared operation runs after the first is completed.
        f.task1.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 1);
        assert!(!f.scheduler.is_running_exclusive_operation());
        f.task2.done(&f.scheduler);
        assert!(!f.scheduler.scheduled_operations());
    }

    #[test]
    fn schedule_one_shared_one_exclusive() {
        let f = fixture(3);
        schedule(&f, &f.task1, Shared, Normal);
        schedule(&f, &f.task2, Exclusive, Normal);
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 0);
        assert!(!f.scheduler.is_running_exclusive_operation());
        // The exclusive operation runs after the shared one completes.
        f.task1.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 1);
        assert!(f.scheduler.is_running_exclusive_operation());
        f.task2.done(&f.scheduler);
        assert!(!f.scheduler.scheduled_operations());
    }

    #[test]
    fn schedule_two_shared_one_exclusive() {
        let f = fixture(3);
        schedule(&f, &f.task1, Shared, Normal);
        schedule(&f, &f.task2, Shared, Normal);
        schedule(&f, &f.task3, Exclusive, Normal);
        // The two shared operations run in parallel, the exclusive one waits.
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 1);
        assert_eq!(f.task3.count(), 0);
        assert!(!f.scheduler.is_running_exclusive_operation());
        // The first shared completion does not let the exclusive one run.
        f.task1.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 1);
        assert_eq!(f.task3.count(), 0);
        assert!(!f.scheduler.is_running_exclusive_operation());
        // The exclusive one runs after both shared ones complete.
        f.task2.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task3.count(), 1);
        assert!(f.scheduler.is_running_exclusive_operation());
        f.task3.done(&f.scheduler);
        assert!(!f.scheduler.scheduled_operations());
    }

    #[test]
    fn schedule_one_exclusive_two_shared() {
        let f = fixture(3);
        schedule(&f, &f.task1, Exclusive, Normal);
        schedule(&f, &f.task2, Shared, Normal);
        schedule(&f, &f.task3, Shared, Normal);
        // Only the exclusive operation runs.
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 0);
        assert_eq!(f.task3.count(), 0);
        assert!(f.scheduler.is_running_exclusive_operation());
        // Both shared operations run in parallel after it.
        f.task1.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task2.count(), 1);
        assert_eq!(f.task3.count(), 1);
        assert!(!f.scheduler.is_running_exclusive_operation());
        f.task2.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 1);
        assert_eq!(f.task3.count(), 1);
        assert!(!f.scheduler.is_running_exclusive_operation());
        f.task3.done(&f.scheduler);
        assert!(!f.scheduler.scheduled_operations());
    }

    #[test]
    fn schedule_one_shared_one_exclusive_one_shared() {
        let f = fixture(3);
        schedule(&f, &f.task1, Shared, Normal);
        schedule(&f, &f.task2, Exclusive, Normal);
        schedule(&f, &f.task3, Shared, Normal);
        // Only the first shared operation runs.
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 0);
        assert_eq!(f.task3.count(), 0);
        assert!(!f.scheduler.is_running_exclusive_operation());
        // The exclusive operation runs next, and the last shared one after it.
        f.task1.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task2.count(), 1);
        assert_eq!(f.task3.count(), 0);
        assert!(f.scheduler.is_running_exclusive_operation());
        f.task2.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task3.count(), 1);
        assert!(!f.scheduler.is_running_exclusive_operation());
        f.task3.done(&f.scheduler);
        assert!(!f.scheduler.scheduled_operations());
    }

    #[test]
    fn schedule_two_shared_not_parallel() {
        // Parallelism is disabled with a maximum of one shared operation.
        let f = fixture(1);
        schedule(&f, &f.task1, Shared, Normal);
        schedule(&f, &f.task2, Shared, Normal);
        // Only one shared operation runs.
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 0);
        assert!(!f.scheduler.is_running_exclusive_operation());
        // The next one runs after the first completes.
        f.task1.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task2.count(), 1);
        assert!(!f.scheduler.is_running_exclusive_operation());
    }

    #[test]
    fn schedule_by_priority_two_normal_one_high() {
        let f = fixture(3);
        schedule(&f, &f.task1, Exclusive, Normal);
        schedule(&f, &f.task2, Exclusive, Normal);
        schedule(&f, &f.task3, Exclusive, High);
        // The first normal operation runs, since the queue was empty when it
        // was added.
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 0);
        assert_eq!(f.task3.count(), 0);
        // The high priority operation runs next.
        f.task1.done(&f.scheduler);
        assert_eq!(f.task1.count(), 1);
        assert_eq!(f.task2.count(), 0);
        assert_eq!(f.task3.count(), 1);
        // The last normal operation runs after the high priority one.
        f.task3.done(&f.scheduler);
        assert!(f.scheduler.scheduled_operations());
        assert_eq!(f.task2.count(), 1);
        assert_eq!(f.task3.count(), 1);
    }

    #[test]
    fn dropping_the_scheduler_inside_an_operation_is_safe() {
        // The C++ test deletes the scheduler from its own operation. A Rust
        // handle is not freed while its method runs, so the scheduler is kept
        // in an `Rc`, and its last owner is dropped in the operation.
        let scheduler = Rc::new(CacheStorageScheduler::new(
            CacheStorageSchedulerClient::Storage,
            3,
            metrics(),
        ));
        let weak = Rc::downgrade(&scheduler);
        let owner = Rc::clone(&scheduler);
        scheduler.schedule_operation(
            1,
            Exclusive,
            CacheStorageSchedulerOp::Test,
            Normal,
            Box::new(move || drop(owner)),
        );
        drop(scheduler);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn wrapped_callbacks_complete_the_operation_after_they_run() {
        let f = fixture(3);
        schedule(&f, &f.task1, Exclusive, Normal);
        schedule(&f, &f.task2, Exclusive, Normal);
        assert_eq!(f.task2.count(), 0);
        let ran = Rc::new(Cell::new(0));
        let shared_ran = Rc::clone(&ran);
        let wrapped = f.scheduler.wrap_callback_to_run_next(
            f.task1.id,
            Box::new(move |value: i32| shared_ran.set(value)),
        );
        wrapped(5);
        assert_eq!(ran.get(), 5);
        // Completing the first operation through the wrapper starts the second.
        assert_eq!(f.task2.count(), 1);
    }

    #[test]
    fn a_wrapped_callback_after_the_scheduler_is_dropped_does_not_complete() {
        let f = fixture(3);
        schedule(&f, &f.task1, Exclusive, Normal);
        let ran = Rc::new(Cell::new(false));
        let shared_ran = Rc::clone(&ran);
        let wrapped = f
            .scheduler
            .wrap_callback_to_run_next(f.task1.id, Box::new(move |_: ()| shared_ran.set(true)));
        drop(f);
        wrapped(());
        assert!(ran.get());
    }
}
