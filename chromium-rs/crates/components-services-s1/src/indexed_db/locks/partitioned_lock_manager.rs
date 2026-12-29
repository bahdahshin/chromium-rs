// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/services/storage/indexed_db/locks/partitioned_lock_manager.{h,cc}`.
//!
//! Callbacks run on the task queue given to [`PartitionedLockManager::new`], as
//! in C++. Every `RefCell` borrow is ended before a callback runs or a value
//! that can run code is dropped, so a callback may call back into the manager.

use std::cell::{Cell, Ref, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::Location as CallSite;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, List, Value};

use super::partitioned_lock::PartitionedLock;
use super::partitioned_lock_id::PartitionedLockId;

/// Where a lock was requested. `FROM_HERE` is `Location::caller()`.
pub type Location = &'static CallSite<'static>;

/// Runs once the locks of a request are all granted. `base::OnceClosure`.
pub type LocksAcquiredCallback = Box<dyn FnOnce()>;

/// The state of a holder's granted locks. The manager keeps weak references to
/// it, so a request whose holder was dropped or cancelled is skipped.
pub struct HolderState {
    locks: RefCell<Vec<PartitionedLock>>,
}

/// Receives the locks granted to a request. `PartitionedLockHolder` in C++.
///
/// The locks are kept here, not in the manager, so that they stay with the
/// caller. Dropping the holder releases them.
pub struct PartitionedLockHolder {
    state: Rc<HolderState>,
}

impl PartitionedLockHolder {
    pub fn new() -> Self {
        Self {
            state: Rc::new(HolderState {
                locks: RefCell::new(Vec::new()),
            }),
        }
    }

    /// The locks granted so far. Do not call a method of the manager while this
    /// borrow is alive: a grant needs to add to this list.
    pub fn locks(&self) -> Ref<'_, Vec<PartitionedLock>> {
        self.state.locks.borrow()
    }

    /// `locks.clear()`. The locks are dropped after the list is emptied, since
    /// releasing one can run code that looks at this holder.
    pub fn clear_locks(&self) {
        let released = std::mem::take(&mut *self.state.locks.borrow_mut());
        drop(released);
    }

    /// `CancelLockRequest`. Requests that wait for this holder are skipped from
    /// now on. The granted locks stay in the holder.
    pub fn cancel_lock_request(&mut self) {
        let locks = std::mem::take(&mut *self.state.locks.borrow_mut());
        self.state = Rc::new(HolderState {
            locks: RefCell::new(locks),
        });
    }

    fn downgrade(&self) -> Weak<HolderState> {
        Rc::downgrade(&self.state)
    }
}

impl Default for PartitionedLockHolder {
    fn default() -> Self {
        Self::new()
    }
}

/// Shared and exclusive access to a lock id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LockType {
    #[default]
    Shared,
    Exclusive,
}

/// The result of [`PartitionedLockManager::test_lock`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestLockResult {
    Locked,
    Free,
}

/// A lock id with the type of access wanted. Requests are ordered by lock id,
/// then by type, as the C++ `operator<` is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PartitionedLockRequest {
    pub lock_id: PartitionedLockId,
    /// `type` in C++.
    pub lock_type: LockType,
}

impl PartitionedLockRequest {
    pub fn new(lock_id: PartitionedLockId, lock_type: LockType) -> Self {
        Self { lock_id, lock_type }
    }
}

/// A request waiting for a lock.
struct LockRequest {
    requested_type: LockType,
    locks_holder: Weak<HolderState>,
    acquired_callback: LocksAcquiredCallback,
    location: Location,
}

/// The state of one lockable entity.
#[derive(Default)]
struct Lock {
    /// The number of holders sharing the lock.
    acquired_count: usize,
    request_locations: BTreeSet<Location>,
    /// The current access mode. Meaningless when `acquired_count` is zero.
    lock_mode: LockType,
    queue: VecDeque<LockRequest>,
}

impl Lock {
    fn can_be_acquired(&self, lock_type: LockType) -> bool {
        self.acquired_count == 0
            || (self.queue.is_empty()
                && self.lock_mode == LockType::Shared
                && lock_type == LockType::Shared)
    }
}

#[derive(Default)]
struct State {
    locks: BTreeMap<PartitionedLockId, Lock>,
}

/// Holds the locks of the scopes system. Granted locks are `PartitionedLock`s.
///
/// Invariants:
/// - Calls must come from the same task queue.
/// - Locks are granted in the order they were requested.
/// - Locks held by an entity are acquired all at once. To get more locks, the
///   held ones are released first, and then all the needed locks are acquired in
///   one call.
pub struct PartitionedLockManager {
    state: Rc<RefCell<State>>,
    /// The queue that callbacks are posted to when they cannot run at once.
    task_queue: TaskQueue,
}

impl PartitionedLockManager {
    /// `task_queue` is the queue that the lock acquisition callbacks are posted to.
    /// C++ uses the current default task runner.
    pub fn new(task_queue: TaskQueue) -> Self {
        Self {
            state: Rc::new(RefCell::new(State::default())),
            task_queue,
        }
    }

    /// The number of locks granted, counting shared holders separately.
    pub fn locks_held_for_testing(&self) -> i64 {
        self.state
            .borrow()
            .locks
            .values()
            .map(|lock| lock.acquired_count as i64)
            .sum()
    }

    /// The number of requests that wait for a lock.
    pub fn requests_waiting_for_testing(&self) -> i64 {
        self.requests_waiting_for_metrics()
    }

    /// A rough count of the requests that wait for a lock.
    pub fn requests_waiting_for_metrics(&self) -> i64 {
        self.state
            .borrow()
            .locks
            .values()
            .map(|lock| lock.queue.len() as i64)
            .sum()
    }

    /// Acquires the locks for `lock_requests`. The callback runs once all of them
    /// are granted. It runs before this returns if they were free, and otherwise
    /// it is posted to the task queue.
    #[track_caller]
    pub fn acquire_locks(
        &self,
        lock_requests: BTreeSet<PartitionedLockRequest>,
        holder: &PartitionedLockHolder,
        callback: LocksAcquiredCallback,
    ) {
        self.acquire_locks_at(CallSite::caller(), lock_requests, holder, callback);
    }

    /// `AcquireLocks` with an explicit `location`, which is kept for debugging.
    pub fn acquire_locks_at(
        &self,
        location: Location,
        lock_requests: BTreeSet<PartitionedLockRequest>,
        holder: &PartitionedLockHolder,
        callback: LocksAcquiredCallback,
    ) {
        // Free locks are granted synchronously, and the callback then runs
        // synchronously too. A callback that waits for a grant is posted, so
        // that a long chain of grants does not grow the stack.
        let run_callback_synchronously = Rc::new(Cell::new(true));
        let holder_weak = holder.downgrade();
        let queue = self.task_queue.clone();
        let sync = Rc::clone(&run_callback_synchronously);
        let all_locks_acquired: Box<dyn FnOnce()> = Box::new(move || {
            // The holder was dropped or cancelled: the callback is not run.
            if holder_weak.upgrade().is_none() {
                return;
            }
            if sync.get() {
                callback();
            } else {
                queue.post(callback);
            }
        });

        if lock_requests.is_empty() {
            // A barrier with no closures runs its callback at once.
            all_locks_acquired();
            return;
        }
        let barrier = Rc::new(Barrier {
            remaining: Cell::new(lock_requests.len()),
            on_done: RefCell::new(Some(all_locks_acquired)),
        });
        for request in lock_requests {
            let barrier = Rc::clone(&barrier);
            let arrived: LocksAcquiredCallback = Box::new(move || barrier.arrive());
            self.acquire_lock(request, holder, arrived, location);
        }
        // Any callback that has not run yet runs asynchronously.
        run_callback_synchronously.set(false);
    }

    /// Tests whether the request could be acquired now.
    pub fn test_lock(&self, request: PartitionedLockRequest) -> TestLockResult {
        let mut state = self.state.borrow_mut();
        let lock = state.locks.entry(request.lock_id).or_default();
        if lock.can_be_acquired(request.lock_type) {
            TestLockResult::Free
        } else {
            TestLockResult::Locked
        }
    }

    /// Returns the ids among `lock_requests` that cannot be acquired now.
    pub fn get_unacquirable_locks(
        &self,
        lock_requests: &[PartitionedLockRequest],
    ) -> Vec<PartitionedLockId> {
        let state = self.state.borrow();
        lock_requests
            .iter()
            .filter(|request| {
                state
                    .locks
                    .get(&request.lock_id)
                    .is_some_and(|lock| !lock.can_be_acquired(request.lock_type))
            })
            .map(|request| request.lock_id.clone())
            .collect()
    }

    /// Returns true if the held locks block a queued request for which `filter`
    /// returns true. The filter is called on each blocked request's holder, in
    /// queue order.
    ///
    /// # Panics
    ///
    /// Panics if one of `held_locks` is not known to the manager. In C++ this is
    /// a `CHECK`.
    pub fn is_blocking_any_request(
        &self,
        held_locks: &BTreeSet<PartitionedLockId>,
        filter: &dyn Fn(&PartitionedLockHolder) -> bool,
    ) -> bool {
        for lock_id in held_locks {
            // The holders are collected first, so that the filter runs with no
            // borrow of the manager held.
            let holders: Vec<Rc<HolderState>> = {
                let state = self.state.borrow();
                let lock = state
                    .locks
                    .get(lock_id)
                    .unwrap_or_else(|| panic!("IsBlockingAnyRequest: unknown lock id {lock_id}"));
                lock.queue
                    .iter()
                    .filter_map(|request| request.locks_holder.upgrade())
                    .collect()
            };
            for state in holders {
                if filter(&PartitionedLockHolder { state }) {
                    return true;
                }
            }
        }
        false
    }

    /// Removes a lock id that will not be used again.
    ///
    /// # Panics
    ///
    /// Panics if the lock is still held. In C++ this is a `CHECK_EQ`.
    pub fn remove_lock_id(&self, lock_id: &PartitionedLockId) {
        let removed = {
            let mut state = self.state.borrow_mut();
            let Some(lock) = state.locks.get(lock_id) else {
                return;
            };
            assert_eq!(lock.acquired_count, 0, "RemoveLockId: lock is still held");
            state.locks.remove(lock_id)
        };
        // Dropping the requests can drop callbacks, which can run code.
        drop(removed);
    }

    /// The holders that are waiting for `lock_id`. Each holder appears once. The
    /// result gives identity only: it does not keep the holders alive, and it
    /// cannot be turned back into a `PartitionedLockHolder`.
    pub fn get_queued_requests(&self, lock_id: &PartitionedLockId) -> Vec<Weak<HolderState>> {
        let state = self.state.borrow();
        let mut result: Vec<Weak<HolderState>> = Vec::new();
        let Some(lock) = state.locks.get(lock_id) else {
            return result;
        };
        for request in &lock.queue {
            if request.locks_holder.strong_count() == 0 {
                continue;
            }
            if !result
                .iter()
                .any(|known| Weak::ptr_eq(known, &request.locks_holder))
            {
                result.push(request.locks_holder.clone());
            }
        }
        result
    }

    /// The lock state as a debug value: for each lock id, the locations that hold
    /// it and the locations that wait for it. `transform` turns a lock id into the
    /// key of the entry. Keys must be unique.
    ///
    /// # Panics
    ///
    /// Panics if two lock ids give the same key. In C++ this is a `CHECK`.
    pub fn to_debug_value(&self, transform: &dyn Fn(&PartitionedLockId) -> String) -> Value {
        // The entries are built with the borrow held, and the transform runs
        // after it is released.
        let entries: Vec<(PartitionedLockId, Dict)> = {
            let state = self.state.borrow();
            state
                .locks
                .iter()
                .map(|(lock_id, lock)| {
                    let held: List = lock
                        .request_locations
                        .iter()
                        .map(|location| Value::String(location_to_string(location)))
                        .collect();
                    let queued: List = lock
                        .queue
                        .iter()
                        .map(|request| Value::String(location_to_string(request.location)))
                        .collect();
                    let mut lock_state = Dict::new();
                    lock_state.insert("held_locations".to_owned(), Value::List(held));
                    lock_state.insert("queue".to_owned(), Value::List(queued));
                    (lock_id.clone(), lock_state)
                })
                .collect()
        };
        let mut result = Dict::new();
        for (lock_id, lock_state) in entries {
            let id_as_str = transform(&lock_id);
            assert!(
                !result.contains_key(&id_as_str),
                "{id_as_str} already exists in the debug value"
            );
            result.insert(id_as_str, Value::Dict(lock_state));
        }
        Value::Dict(result)
    }

    /// `AcquireLock`: grants the request if it can be granted now, and queues it
    /// otherwise.
    fn acquire_lock(
        &self,
        request: PartitionedLockRequest,
        holder: &PartitionedLockHolder,
        acquired_callback: LocksAcquiredCallback,
        location: Location,
    ) {
        let granted = {
            let mut state = self.state.borrow_mut();
            let lock = state.locks.entry(request.lock_id.clone()).or_default();
            if lock.can_be_acquired(request.lock_type) {
                lock.acquired_count += 1;
                lock.lock_mode = request.lock_type;
                lock.request_locations.insert(location);
                let release = release_callback(&self.state, location);
                holder
                    .state
                    .locks
                    .borrow_mut()
                    .push(PartitionedLock::new_locked(request.lock_id, release));
                Some(acquired_callback)
            } else {
                // The callback runs when the lock is released.
                lock.queue.push_back(LockRequest {
                    requested_type: request.lock_type,
                    locks_holder: holder.downgrade(),
                    acquired_callback,
                    location,
                });
                None
            }
        };
        if let Some(callback) = granted {
            callback();
        }
    }
}

/// Counts down the requests of one `AcquireLocks` call. The callback runs when
/// the last one arrives.
struct Barrier {
    remaining: Cell<usize>,
    on_done: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl Barrier {
    fn arrive(&self) {
        let left = self.remaining.get().saturating_sub(1);
        self.remaining.set(left);
        if left == 0 {
            let done = self.on_done.borrow_mut().take();
            if let Some(done) = done {
                done();
            }
        }
    }
}

/// What the grant loop does next.
enum Step {
    /// Nothing more can be granted.
    Stop,
    /// A request whose holder is gone. Its callback is dropped outside the borrow.
    Skip(LocksAcquiredCallback),
    /// A request to grant. `exclusive` tells the loop to stop after the callback.
    Grant {
        callback: LocksAcquiredCallback,
        exclusive: bool,
    },
}

/// The callback that releases a granted lock: `LockReleased` bound to a weak
/// reference to the manager.
fn release_callback(
    state: &Rc<RefCell<State>>,
    location: Location,
) -> Box<dyn FnOnce(PartitionedLockId)> {
    let state = Rc::downgrade(state);
    Box::new(move |lock_id| {
        if let Some(state) = state.upgrade() {
            lock_released(&state, location, lock_id);
        }
    })
}

/// `LockReleased`: releases one holder, then grants what can now be granted.
fn lock_released(
    state: &Rc<RefCell<State>>,
    request_location: Location,
    lock_id: PartitionedLockId,
) {
    {
        let mut state = state.borrow_mut();
        let Some(lock) = state.locks.get_mut(&lock_id) else {
            panic!("LockReleased: unknown lock id {lock_id}");
        };
        assert!(lock.acquired_count > 0, "LockReleased: lock is not held");
        lock.acquired_count -= 1;
        lock.request_locations.remove(&request_location);
        if lock.acquired_count != 0 {
            // Other holders still share the lock.
            return;
        }
    }
    // The lock is free, or more shared requests can be granted.
    loop {
        match next_grant(state, &lock_id) {
            Step::Stop => return,
            Step::Skip(callback) => drop(callback),
            Step::Grant {
                callback,
                exclusive,
            } => {
                callback();
                if exclusive {
                    return;
                }
            }
        }
    }
}

/// Looks at the first queued request of `lock_id`. Grants it if it can be granted
/// now. The borrow of the state ends before this returns.
fn next_grant(state_rc: &Rc<RefCell<State>>, lock_id: &PartitionedLockId) -> Step {
    let mut state = state_rc.borrow_mut();
    let Some(lock) = state.locks.get_mut(lock_id) else {
        return Step::Stop;
    };
    let may_grant = match lock.queue.front() {
        Some(front) => lock.acquired_count == 0 || front.requested_type == LockType::Shared,
        None => false,
    };
    if !may_grant {
        return Step::Stop;
    }
    let Some(requester) = lock.queue.pop_front() else {
        return Step::Stop;
    };
    let Some(holder) = requester.locks_holder.upgrade() else {
        return Step::Skip(requester.acquired_callback);
    };
    lock.acquired_count += 1;
    lock.lock_mode = requester.requested_type;
    lock.request_locations.insert(requester.location);
    let release = release_callback(state_rc, requester.location);
    holder
        .locks
        .borrow_mut()
        .push(PartitionedLock::new_locked(lock_id.clone(), release));
    Step::Grant {
        callback: requester.acquired_callback,
        exclusive: requester.requested_type == LockType::Exclusive,
    }
}

/// `FROM_HERE` for the location string used in the debug value.
fn location_to_string(location: &CallSite<'_>) -> String {
    format!("{}:{}", location.file(), location.line())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::task::RunLoop;

    use super::*;

    /// Runs `quit` when the last of the closures from `add_closure` is run and
    /// dropped. `ScopedClosureRunner` in C++.
    struct ContinuationRef {
        quit: Box<dyn Fn()>,
    }

    impl Drop for ContinuationRef {
        fn drop(&mut self) {
            (self.quit)();
        }
    }

    struct BarrierBuilder {
        continuation: Rc<ContinuationRef>,
    }

    impl BarrierBuilder {
        fn new(quit: impl Fn() + 'static) -> Self {
            Self {
                continuation: Rc::new(ContinuationRef {
                    quit: Box::new(quit),
                }),
            }
        }

        fn add_closure(&self) -> LocksAcquiredCallback {
            let continuation = Rc::clone(&self.continuation);
            Box::new(move || drop(continuation))
        }
    }

    fn integer_key(num: usize) -> Vec<u8> {
        format!("{num:010}").into_bytes()
    }

    fn lock_id(key: usize) -> PartitionedLockId {
        PartitionedLockId {
            partition: 0,
            key: integer_key(key),
        }
    }

    fn request(lock_id: PartitionedLockId, lock_type: LockType) -> PartitionedLockRequest {
        PartitionedLockRequest::new(lock_id, lock_type)
    }

    /// Runs the tasks that are queued now, as C++ tests do by posting a quit
    /// closure and running until it.
    fn flush(queue: &TaskQueue) {
        let run_loop = RunLoop::default();
        let quit = run_loop.quit_closure();
        queue.post(quit);
        assert!(run_loop.run(queue));
    }

    fn noop() -> LocksAcquiredCallback {
        Box::new(|| {})
    }

    fn setup() -> (TaskQueue, PartitionedLockManager) {
        let queue = TaskQueue::default();
        let manager = PartitionedLockManager::new(queue.clone());
        (queue, manager)
    }

    #[test]
    fn test_id_population() {
        let lock_id = PartitionedLockId {
            partition: 1,
            key: b"2".to_vec(),
        };
        assert_eq!(1, lock_id.partition);
        assert_eq!(b"2".as_slice(), lock_id.key.as_slice());
    }

    #[test]
    fn lock_id_display() {
        // Partitions and key bytes are printed in hex, and a byte from 0x80 to 0xff
        // as eight digits, as the signed char in C++ does.
        let lock_id = PartitionedLockId {
            partition: 10,
            key: vec![0x01, 0xff],
        };
        assert_eq!(
            "<PartitionedLockId>{id: 0x01ffffffff, partition: a}",
            lock_id.to_string()
        );
    }

    #[test]
    fn basic_acquisition() {
        const TOTAL_LOCKS: usize = 10;
        let (queue, manager) = setup();

        assert_eq!(0, manager.locks_held_for_testing());
        assert_eq!(0, manager.requests_waiting_for_testing());

        let run_loop = RunLoop::default();
        let holder1 = PartitionedLockHolder::new();
        let holder2 = PartitionedLockHolder::new();
        {
            let barrier = BarrierBuilder::new(run_loop.quit_closure());

            let locks1: BTreeSet<PartitionedLockRequest> = (0..TOTAL_LOCKS / 2)
                .map(|i| request(lock_id(i), LockType::Exclusive))
                .collect();
            manager.acquire_locks(locks1, &holder1, barrier.add_closure());

            // The second set starts at the top, but the requests are sorted, so the
            // locks are acquired in order.
            let locks2: BTreeSet<PartitionedLockRequest> = (TOTAL_LOCKS / 2..TOTAL_LOCKS)
                .rev()
                .map(|i| request(lock_id(i), LockType::Exclusive))
                .collect();
            manager.acquire_locks(locks2, &holder2, barrier.add_closure());
        }
        assert!(run_loop.run(&queue));
        assert_eq!(TOTAL_LOCKS as i64, manager.locks_held_for_testing());
        assert_eq!(0, manager.requests_waiting_for_testing());
        for lock in holder1.locks().iter() {
            assert!(lock.is_locked());
        }
        for lock in holder2.locks().iter() {
            assert!(lock.is_locked());
        }

        // Release the locks.
        holder1.clear_locks();
        holder2.clear_locks();
        assert_eq!(0, manager.locks_held_for_testing());
        assert!(holder1.locks().is_empty());
        assert!(holder2.locks().is_empty());
    }

    #[test]
    fn shared() {
        let (queue, manager) = setup();
        assert_eq!(0, manager.locks_held_for_testing());
        assert_eq!(0, manager.requests_waiting_for_testing());

        let id = lock_id(0);
        let holder1 = PartitionedLockHolder::new();
        let holder2 = PartitionedLockHolder::new();
        let run_loop = RunLoop::default();
        {
            let barrier = BarrierBuilder::new(run_loop.quit_closure());
            assert_eq!(
                TestLockResult::Free,
                manager.test_lock(request(id.clone(), LockType::Shared))
            );
            manager.acquire_locks(
                BTreeSet::from([request(id.clone(), LockType::Shared)]),
                &holder1,
                barrier.add_closure(),
            );
            assert_eq!(
                TestLockResult::Free,
                manager.test_lock(request(id.clone(), LockType::Shared))
            );
            manager.acquire_locks(
                BTreeSet::from([request(id.clone(), LockType::Shared)]),
                &holder2,
                barrier.add_closure(),
            );
        }
        assert!(run_loop.run(&queue));
        assert_eq!(2, manager.locks_held_for_testing());

        assert!(holder1.locks()[0].is_locked());
        assert!(holder2.locks()[0].is_locked());
    }

    #[test]
    fn shared_and_exclusive_queuing() {
        let (queue, manager) = setup();
        assert_eq!(0, manager.locks_held_for_testing());
        assert_eq!(0, manager.requests_waiting_for_testing());

        let id = lock_id(0);
        let shared_lock1_holder = PartitionedLockHolder::new();
        let shared_lock2_holder = PartitionedLockHolder::new();
        let exclusive_lock3_holder = PartitionedLockHolder::new();
        let shared_lock3_holder = PartitionedLockHolder::new();

        {
            let run_loop = RunLoop::default();
            {
                let barrier = BarrierBuilder::new(run_loop.quit_closure());
                manager.acquire_locks(
                    BTreeSet::from([request(id.clone(), LockType::Shared)]),
                    &shared_lock1_holder,
                    barrier.add_closure(),
                );
                manager.acquire_locks(
                    BTreeSet::from([request(id.clone(), LockType::Shared)]),
                    &shared_lock2_holder,
                    barrier.add_closure(),
                );
            }
            assert!(run_loop.run(&queue));
        }
        assert_eq!(2, manager.locks_held_for_testing());
        assert_eq!(0, manager.requests_waiting_for_testing());

        // An exclusive request is blocked; a shared one is free.
        assert_eq!(
            TestLockResult::Locked,
            manager.test_lock(request(id.clone(), LockType::Exclusive))
        );
        assert_eq!(
            TestLockResult::Free,
            manager.test_lock(request(id.clone(), LockType::Shared))
        );

        // Both of the following are queued: the exclusive one is next in line, then
        // the shared one.
        manager.acquire_locks(
            BTreeSet::from([request(id.clone(), LockType::Exclusive)]),
            &exclusive_lock3_holder,
            noop(),
        );
        manager.acquire_locks(
            BTreeSet::from([request(id.clone(), LockType::Shared)]),
            &shared_lock3_holder,
            noop(),
        );
        flush(&queue);
        assert!(exclusive_lock3_holder.locks().is_empty());
        assert!(shared_lock3_holder.locks().is_empty());
        assert_eq!(2, manager.locks_held_for_testing());
        assert_eq!(2, manager.requests_waiting_for_testing());

        // Release the shared locks. This grants the exclusive lock.
        shared_lock1_holder.clear_locks();
        shared_lock2_holder.clear_locks();
        flush(&queue);
        assert!(!exclusive_lock3_holder.locks().is_empty());
        assert!(shared_lock3_holder.locks().is_empty());
        assert_eq!(1, manager.locks_held_for_testing());
        assert_eq!(1, manager.requests_waiting_for_testing());

        // Both the exclusive and the shared requests are blocked.
        assert_eq!(
            TestLockResult::Locked,
            manager.test_lock(request(id.clone(), LockType::Exclusive))
        );
        assert_eq!(
            TestLockResult::Locked,
            manager.test_lock(request(id.clone(), LockType::Shared))
        );

        exclusive_lock3_holder.clear_locks();
        flush(&queue);
        assert!(!shared_lock3_holder.locks().is_empty());
        assert_eq!(1, manager.locks_held_for_testing());
        assert_eq!(0, manager.requests_waiting_for_testing());
    }

    #[test]
    fn partitions_operate_separately() {
        let (queue, manager) = setup();
        let p0_lock_holder = PartitionedLockHolder::new();
        let p1_lock_holder = PartitionedLockHolder::new();
        let run_loop = RunLoop::default();
        {
            let barrier = BarrierBuilder::new(run_loop.quit_closure());
            let lock_id_p0 = PartitionedLockId {
                partition: 0,
                key: integer_key(0),
            };
            let lock_id_p1 = PartitionedLockId {
                partition: 1,
                key: integer_key(0),
            };
            assert_eq!(
                TestLockResult::Free,
                manager.test_lock(request(lock_id_p0.clone(), LockType::Exclusive))
            );
            manager.acquire_locks(
                BTreeSet::from([request(lock_id_p0, LockType::Exclusive)]),
                &p0_lock_holder,
                barrier.add_closure(),
            );
            assert_eq!(
                TestLockResult::Free,
                manager.test_lock(request(lock_id_p1.clone(), LockType::Exclusive))
            );
            manager.acquire_locks(
                BTreeSet::from([request(lock_id_p1, LockType::Exclusive)]),
                &p1_lock_holder,
                barrier.add_closure(),
            );
        }
        assert!(run_loop.run(&queue));
        assert!(!p0_lock_holder.locks().is_empty());
        assert!(!p1_lock_holder.locks().is_empty());
        assert_eq!(2, manager.locks_held_for_testing());
        assert_eq!(0, manager.requests_waiting_for_testing());
        p0_lock_holder.clear_locks();
        p1_lock_holder.clear_locks();
        assert_eq!(0, manager.locks_held_for_testing());
    }

    #[test]
    fn not_reentrant() {
        let (queue, manager) = setup();
        let lock_holder = PartitionedLockHolder::new();
        let id = lock_id(0);
        let lock_request = request(id.clone(), LockType::Exclusive);

        assert_eq!(
            TestLockResult::Free,
            manager.test_lock(lock_request.clone())
        );

        // Grabbing a free lock is synchronous: the callback has run on return.
        {
            let ran = Rc::new(Cell::new(false));
            let ran_in_callback = Rc::clone(&ran);
            manager.acquire_locks(
                BTreeSet::from([lock_request.clone()]),
                &lock_holder,
                Box::new(move || ran_in_callback.set(true)),
            );
            assert!(!lock_holder.locks().is_empty());
            assert!(ran.get());
        }

        // Enqueue two requests. The first one releases its lock as soon as it is
        // granted.
        let holder2 = Rc::new(PartitionedLockHolder::new());
        let holder3 = PartitionedLockHolder::new();
        let run_loop = RunLoop::default();
        let holder2_for_callback = Rc::clone(&holder2);
        manager.acquire_locks(
            BTreeSet::from([lock_request.clone()]),
            &holder2,
            Box::new(move || holder2_for_callback.clear_locks()),
        );
        manager.acquire_locks(
            BTreeSet::from([lock_request.clone()]),
            &holder3,
            Box::new({
                let quit = run_loop.quit_closure();
                move || quit()
            }),
        );
        // Both requests are still waiting.
        assert!(holder2.locks().is_empty());
        assert!(holder3.locks().is_empty());

        // Releasing the lock grants the next request, but its callback runs later.
        lock_holder.clear_locks();
        assert!(!holder2.locks().is_empty());
        assert!(holder3.locks().is_empty());
        assert!(run_loop.run(&queue));
        assert!(holder2.locks().is_empty());
        assert!(!holder3.locks().is_empty());
    }

    #[test]
    fn lock_released() {
        let (_queue, manager) = setup();
        let exclusive_lock_0 = request(lock_id(0), LockType::Exclusive);
        let exclusive_lock_1 = request(
            PartitionedLockId {
                partition: 1,
                key: integer_key(0),
            },
            LockType::Exclusive,
        );
        let shared_lock_1 = request(
            PartitionedLockId {
                partition: 1,
                key: integer_key(0),
            },
            LockType::Shared,
        );

        // Grant locks to a couple of holders.
        let holder1 = PartitionedLockHolder::new();
        manager.acquire_locks(BTreeSet::from([exclusive_lock_0.clone()]), &holder1, noop());
        assert!(!holder1.locks().is_empty());

        let holder2 = PartitionedLockHolder::new();
        manager.acquire_locks(BTreeSet::from([exclusive_lock_1]), &holder2, noop());
        assert!(!holder2.locks().is_empty());

        // This one is blocked on both of the first holders.
        let holder3 = PartitionedLockHolder::new();
        manager.acquire_locks(
            BTreeSet::from([exclusive_lock_0, shared_lock_1.clone()]),
            &holder3,
            noop(),
        );
        assert!(holder3.locks().is_empty());

        // This one is blocked on only one of the first holders.
        let holder4 = PartitionedLockHolder::new();
        let holder5 = PartitionedLockHolder::new();
        manager.acquire_locks(BTreeSet::from([shared_lock_1.clone()]), &holder4, noop());
        manager.acquire_locks(BTreeSet::from([shared_lock_1]), &holder5, noop());
        assert!(holder4.locks().is_empty());
        assert!(holder5.locks().is_empty());

        // Release one of the held locks. holder3 is next, but it cannot get all of
        // its locks. The two after it can, since they need only the lock that was
        // freed and no exclusive access.
        holder2.clear_locks();
        assert_eq!(holder3.locks().len(), 1);
        assert!(!holder4.locks().is_empty());
        assert!(!holder5.locks().is_empty());
    }

    #[test]
    fn remove_lock_id_forgets_unused_lock() {
        let (_queue, manager) = setup();
        let id = lock_id(7);
        assert_eq!(
            TestLockResult::Free,
            manager.test_lock(request(id.clone(), LockType::Shared))
        );
        manager.remove_lock_id(&id);
        assert_eq!(0, manager.requests_waiting_for_metrics());
        assert_eq!(0, manager.locks_held_for_testing());
    }

    #[test]
    fn unacquirable_locks_are_reported() {
        let (_queue, manager) = setup();
        let holder = PartitionedLockHolder::new();
        manager.acquire_locks(
            BTreeSet::from([request(lock_id(1), LockType::Exclusive)]),
            &holder,
            noop(),
        );
        let requests = [
            request(lock_id(1), LockType::Shared),
            request(lock_id(2), LockType::Exclusive),
        ];
        assert_eq!(vec![lock_id(1)], manager.get_unacquirable_locks(&requests));
    }
}
