// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/locks/partitioned_lock_manager.{h,cc}`.
//!
//! The C++ manager posts its callbacks to the sequence it was created on. Here
//! that sequence is a [`TaskQueue`]. Its state is shared with the callbacks
//! through an `Rc`, and they keep a `Weak`: a callback whose manager is gone
//! does nothing, as the C++ `WeakPtr` callbacks are cancelled.
//!
//! The C++ sequence checker is not needed: the manager is not `Send`.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, List, Value};

use crate::location::Location;
use crate::partitioned_lock::{LockReleasedCallback, PartitionedLock};
use crate::partitioned_lock_holder::{PartitionedLockHolder, WeakPartitionedLockHolder};
use crate::partitioned_lock_id::PartitionedLockId;

/// `PartitionedLockManager::LocksAcquiredCallback`.
pub type LocksAcquiredCallback = Box<dyn FnOnce()>;

/// `PartitionedLockManager::LockType`. Shared locks can share access to a
/// lock id, while exclusive locks require that they are the only lock for
/// their lock id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LockType {
    #[default]
    Shared,
    Exclusive,
}

/// `PartitionedLockManager::PartitionedLockRequest`. The fields are compared in
/// this order, as the C++ `operator<` does.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartitionedLockRequest {
    pub lock_id: PartitionedLockId,
    /// `type` in the C++ code.
    pub lock_type: LockType,
}

impl PartitionedLockRequest {
    /// `PartitionedLockRequest(lock_id, type)`.
    pub fn new(lock_id: PartitionedLockId, lock_type: LockType) -> Self {
        Self { lock_id, lock_type }
    }
}

/// `PartitionedLockManager::TestLockResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestLockResult {
    Locked,
    Free,
}

/// `LockRequest`: a request that waits in the queue of a lock.
struct LockRequest {
    requested_type: LockType,
    locks_holder: WeakPartitionedLockHolder,
    /// Runs when the lock is granted, in place of the C++ bound callback.
    acquire_next_lock_or_post_completion: Box<dyn FnOnce()>,
    location: Location,
}

impl LockRequest {
    /// `LockRequest(type, locks_holder, acquire_next_lock_or_post_completion, location)`.
    fn new(
        requested_type: LockType,
        locks_holder: WeakPartitionedLockHolder,
        acquire_next_lock_or_post_completion: Box<dyn FnOnce()>,
        location: Location,
    ) -> Self {
        Self {
            requested_type,
            locks_holder,
            acquire_next_lock_or_post_completion,
            location,
        }
    }
}

impl Default for LockRequest {
    /// `LockRequest()`: a shared request with no holder, no callback and an
    /// empty location.
    fn default() -> Self {
        Self::new(
            LockType::Shared,
            WeakPartitionedLockHolder::default(),
            Box::new(|| {}),
            Location::new("", 0, ""),
        )
    }
}

/// `CallIfHolderIsAlive()`: runs `on_all_locks_acquired` only if the holder is
/// still there when this runs.
fn call_if_holder_is_alive(
    lock_holder: &WeakPartitionedLockHolder,
    on_all_locks_acquired: LocksAcquiredCallback,
) {
    if lock_holder.upgrade().is_some() {
        on_all_locks_acquired();
    }
}

/// `Lock`: a lock that has holders, and the requests that wait for it.
#[derive(Default)]
struct Lock {
    /// How many holders have the lock. Shared locks can be held many times.
    acquired_count: i32,
    /// The locations that hold the lock, with the number of holders from each.
    request_locations: HashMap<Location, i32>,
    lock_mode: LockType,
    queue: VecDeque<LockRequest>,
}

impl Lock {
    /// `CanBeAcquired()`.
    fn can_be_acquired(&self, lock_type: LockType) -> bool {
        self.acquired_count == 0
            || (self.queue.is_empty()
                && self.lock_mode == LockType::Shared
                && lock_type == LockType::Shared)
    }
}

/// The state of a manager. The callbacks reach it through a `Weak`.
struct ManagerState {
    /// `task_runner_`: the callbacks are posted here.
    task_queue: TaskQueue,
    locks: HashMap<PartitionedLockId, Lock>,
}

type WeakManagerState = Weak<RefCell<ManagerState>>;

/// `PartitionedLockManager`: grants locks on lock ids, in the order that they
/// were requested.
pub struct PartitionedLockManager {
    state: Rc<RefCell<ManagerState>>,
}

/// `PartitionedLockManager::PartitionedLockManager()`. The callbacks are
/// posted to `task_queue`, the queue of the sequence the manager runs on.
impl PartitionedLockManager {
    pub fn new(task_queue: TaskQueue) -> Self {
        Self {
            state: Rc::new(RefCell::new(ManagerState {
                task_queue,
                locks: HashMap::new(),
            })),
        }
    }

    /// `LocksHeldForTesting()`: the number of locks that are held.
    pub fn locks_held_for_testing(&self) -> i64 {
        self.state
            .borrow()
            .locks
            .values()
            .map(|lock| i64::from(lock.acquired_count))
            .sum()
    }

    /// `RequestsWaitingForTesting()`: the number of requests in the queues.
    pub fn requests_waiting_for_testing(&self) -> i64 {
        self.state
            .borrow()
            .locks
            .values()
            .map(|lock| i64::try_from(lock.queue.len()).unwrap_or(i64::MAX))
            .sum()
    }

    /// `AcquireLocks()`. Acquires the locks of `lock_requests` for
    /// `locks_holder`, in the order of their lock ids. `callback` runs later,
    /// on the task queue, when all the locks are granted. It does not run if
    /// the holder is released first.
    ///
    /// Requests that are not in order with the locks that the holder already
    /// has are refused, to prevent circular waits.
    ///
    /// # Panics
    ///
    /// Panics if a requested lock id is not after a lock that `locks_holder`
    /// already holds (`CHECK`).
    pub fn acquire_locks(
        &self,
        lock_requests: Vec<PartitionedLockRequest>,
        locks_holder: &PartitionedLockHolder,
        callback: LocksAcquiredCallback,
        location: Location,
    ) {
        // The requests are a flat set: sorted, and without repeats.
        let mut lock_requests = lock_requests;
        lock_requests.sort();
        lock_requests.dedup();

        // Create all the locks of the requests first, so that the map is not
        // changed while the locks are acquired.
        {
            let mut state = self.state.borrow_mut();
            for request in &lock_requests {
                state.locks.entry(request.lock_id.clone()).or_default();
                // None of the locks must be before a lock that the holder has.
                let holder_state = locks_holder.state().borrow();
                for lock in &holder_state.locks {
                    assert!(
                        lock.lock_id() < &request.lock_id,
                        "{} vs {}",
                        lock.lock_id(),
                        request.lock_id
                    );
                }
            }
        }

        // The callback runs only while the holder is alive.
        let weak_holder = locks_holder.as_weak_ptr();
        let on_all_acquired: Box<dyn FnOnce()> =
            Box::new(move || call_if_holder_is_alive(&weak_holder, callback));
        acquire_next_lock_or_post_completion(
            &Rc::downgrade(&self.state),
            Rc::new(lock_requests),
            0,
            locks_holder.as_weak_ptr(),
            on_all_acquired,
            location,
        );
    }

    /// `UpgradeToExclusive()`. Changes the shared lock of `lock_id` that
    /// `locks_holder` holds to an exclusive lock. `upgrade_complete` runs when
    /// the upgrade is granted: later, on the task queue, or right away when the
    /// lock is already exclusive.
    ///
    /// # Panics
    ///
    /// Panics if the lock is not held by `locks_holder` (`CHECK`).
    pub fn upgrade_to_exclusive(
        &self,
        locks_holder: &PartitionedLockHolder,
        lock_id: &PartitionedLockId,
        upgrade_complete: Box<dyn FnOnce()>,
        location: Location,
    ) {
        assert!(self.state.borrow().locks.contains_key(lock_id));
        let holder_state = locks_holder.state();
        let request_location = {
            let holder = holder_state.borrow();
            let partitioned_lock = holder.locks.iter().find(|lock| lock.lock_id() == lock_id);
            let Some(partitioned_lock) = partitioned_lock else {
                panic!("the holder must hold the lock {lock_id}");
            };
            assert!(partitioned_lock.is_locked());
            *partitioned_lock.request_location()
        };

        let already_exclusive = {
            let mut state = self.state.borrow_mut();
            let lock = lock_mut(&mut state, lock_id);
            assert!(lock.acquired_count > 0);
            assert!(lock.request_locations.contains_key(&request_location));
            lock.lock_mode == LockType::Exclusive
        };
        if already_exclusive {
            // Exit early, as it's already exclusive.
            let task_queue = self.state.borrow().task_queue.clone();
            let _ = task_queue.post(upgrade_complete);
            return;
        }

        {
            let mut state = self.state.borrow_mut();
            let lock = lock_mut(&mut state, lock_id);
            // The upgrade is granted before the other requests.
            lock.queue.push_front(LockRequest::new(
                LockType::Exclusive,
                locks_holder.as_weak_ptr(),
                upgrade_complete,
                location,
            ));
        }

        // "Release" the shared lock that has been upgraded, so that the new
        // exclusive request at the front of the queue can be granted. The
        // release runs with no borrow held, as it grants other requests.
        let release = {
            let mut holder = holder_state.borrow_mut();
            holder.is_locked = false;
            holder
                .locks
                .iter_mut()
                .find(|lock| lock.lock_id() == lock_id)
                .and_then(PartitionedLock::take_release_callback)
        };
        if let Some(release) = release {
            release(lock_id.clone());
        }
    }

    /// `TestLock()`: whether `request` could be acquired now.
    pub fn test_lock(&self, request: &PartitionedLockRequest) -> TestLockResult {
        let mut state = self.state.borrow_mut();
        let lock = state.locks.entry(request.lock_id.clone()).or_default();
        if lock.can_be_acquired(request.lock_type) {
            TestLockResult::Free
        } else {
            TestLockResult::Locked
        }
    }

    /// `GetHeldAndQueuedLockLocations()`: the locations of the holders and of
    /// the queued requests of the locks in `requests`.
    pub fn get_held_and_queued_lock_locations(
        &self,
        requests: &[PartitionedLockRequest],
    ) -> Vec<Location> {
        let state = self.state.borrow();
        let mut result = Vec::new();
        for request in requests {
            let Some(lock) = state.locks.get(&request.lock_id) else {
                continue;
            };
            result.extend(lock.request_locations.keys().copied());
            result.extend(lock.queue.iter().map(|queued| queued.location));
        }
        result
    }

    /// `GetUnacquirableLocks()`: the lock ids of `lock_requests` that cannot be
    /// acquired now.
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

    /// `GetQueuedRequests()`: the holders with a request that waits for
    /// `lock_id`. A holder is named by its [identity](PartitionedLockHolder),
    /// which is the address of its state.
    pub fn get_queued_requests(&self, lock_id: &PartitionedLockId) -> BTreeSet<usize> {
        let state = self.state.borrow();
        let mut blocked = BTreeSet::new();
        if let Some(lock) = state.locks.get(lock_id) {
            for request in &lock.queue {
                if let Some(holder) = request.locks_holder.upgrade() {
                    blocked.insert(Rc::as_ptr(&holder) as usize);
                }
            }
        }
        blocked
    }

    /// `ToDebugValue()`: the held and queued locations of every lock, keyed by
    /// the name that `transform` gives the lock id. The names must be unique.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if two lock ids have the same name (`DCHECK`).
    pub fn to_debug_value(&self, transform: impl Fn(&PartitionedLockId) -> String) -> Value {
        // The names are made without holding the borrow, as `transform` is
        // a callback.
        let snapshot: Vec<(PartitionedLockId, List, List)> = {
            let state = self.state.borrow();
            state
                .locks
                .iter()
                .map(|(lock_id, lock)| {
                    let held = lock
                        .request_locations
                        .keys()
                        .map(|location| Value::String(location.to_string()))
                        .collect();
                    let queued = lock
                        .queue
                        .iter()
                        .map(|request| Value::String(request.location.to_string()))
                        .collect();
                    (lock_id.clone(), held, queued)
                })
                .collect()
        };

        let mut result = Dict::new();
        for (lock_id, held, queued) in snapshot {
            let mut lock_state = Dict::new();
            lock_state.insert("held_locations".to_owned(), Value::List(held));
            lock_state.insert("queue".to_owned(), Value::List(queued));
            let id_as_str = transform(&lock_id);
            debug_assert!(
                !result.contains_key(&id_as_str),
                "{id_as_str} already exists"
            );
            result.insert(id_as_str, Value::Dict(lock_state));
        }
        Value::Dict(result)
    }
}

/// The lock of `lock_id`, which the caller has checked exists.
///
/// # Panics
///
/// Panics if the lock does not exist (`CHECK`).
fn lock_mut<'a>(state: &'a mut ManagerState, lock_id: &PartitionedLockId) -> &'a mut Lock {
    match state.locks.get_mut(lock_id) {
        Some(lock) => lock,
        None => panic!("the lock {lock_id} must exist"),
    }
}

/// `IncrementLocation()`.
fn increment_location(locations: &mut HashMap<Location, i32>, location: Location) {
    *locations.entry(location).or_insert(0) += 1;
}

/// `DecrementMaybeDeleteLocation()`.
///
/// # Panics
///
/// Panics if `location` is not in `locations` (`CHECK`).
fn decrement_maybe_delete_location(locations: &mut HashMap<Location, i32>, location: Location) {
    let Some(count) = locations.get_mut(&location) else {
        panic!("the location {location} must be held");
    };
    *count -= 1;
    if *count == 0 {
        locations.remove(&location);
    }
}

/// The callback that a held lock runs when it is released.
fn released_callback(manager: WeakManagerState, location: Location) -> LockReleasedCallback {
    Box::new(move |lock_id| {
        if let Some(state) = manager.upgrade() {
            lock_released(&state, location, lock_id);
        }
    })
}

/// `AcquireNextLockOrPostCompletion()`: acquires the lock at index `current` of
/// `requests`, or queues the request for it. Runs `on_all_acquired` on the task
/// queue when every lock has been acquired.
fn acquire_next_lock_or_post_completion(
    manager: &WeakManagerState,
    requests: Rc<Vec<PartitionedLockRequest>>,
    current: usize,
    locks_holder: WeakPartitionedLockHolder,
    on_all_acquired: Box<dyn FnOnce()>,
    location: Location,
) {
    // The callback of a manager that was destroyed is cancelled.
    let Some(state) = manager.upgrade() else {
        return;
    };
    let holder_state = locks_holder.upgrade();
    let request = match (&holder_state, requests.get(current)) {
        (Some(_), Some(request)) => request.clone(),
        _ => {
            // All locks have been acquired, or the holder is gone. The holder
            // is marked as locked only if it is still there.
            if let Some(holder_state) = &holder_state {
                holder_state.borrow_mut().is_locked = true;
            }
            let task_queue = state.borrow().task_queue.clone();
            let _ = task_queue.post(on_all_acquired);
            return;
        }
    };
    let lock_id = request.lock_id;
    let lock_type = request.lock_type;

    let can_acquire = {
        let mut state = state.borrow_mut();
        lock_mut(&mut state, &lock_id).can_be_acquired(lock_type)
    };
    if can_acquire {
        {
            let mut state = state.borrow_mut();
            let lock = lock_mut(&mut state, &lock_id);
            lock.acquired_count += 1;
            lock.lock_mode = lock_type;
            increment_location(&mut lock.request_locations, location);
        }
        let released = released_callback(manager.clone(), location);
        if let Some(holder_state) = &holder_state {
            holder_state
                .borrow_mut()
                .locks
                .push(PartitionedLock::new(lock_id, location, released));
        }
        // Do not keep the holder alive while the next locks are acquired.
        drop(holder_state);
        acquire_next_lock_or_post_completion(
            manager,
            requests,
            current + 1,
            locks_holder,
            on_all_acquired,
            location,
        );
        return;
    }

    // The lock cannot be acquired now: the request waits in its queue, and
    // continues with the next lock when it is granted.
    let next_manager = manager.clone();
    let next_requests = Rc::clone(&requests);
    let next_holder = locks_holder.clone();
    let acquire_next: Box<dyn FnOnce()> = Box::new(move || {
        acquire_next_lock_or_post_completion(
            &next_manager,
            next_requests,
            current + 1,
            next_holder,
            on_all_acquired,
            location,
        );
    });
    let mut state = state.borrow_mut();
    lock_mut(&mut state, &lock_id)
        .queue
        .push_back(LockRequest::new(
            lock_type,
            locks_holder,
            acquire_next,
            location,
        ));
}

/// `LockReleased()`: the holder at `request_location` released its hold on
/// `lock_id`. Grants the queued requests that can now be granted.
fn lock_released(
    state: &Rc<RefCell<ManagerState>>,
    request_location: Location,
    lock_id: PartitionedLockId,
) {
    {
        let mut manager = state.borrow_mut();
        let lock = lock_mut(&mut manager, &lock_id);
        // First, decrement the lock `acquired_count`.
        assert!(lock.acquired_count > 0);
        lock.acquired_count -= 1;
        decrement_maybe_delete_location(&mut lock.request_locations, request_location);
        if lock.acquired_count != 0 {
            return;
        }
    }

    // Grant shared locks eagerly, and exclusive locks only when no lock is
    // held. An exclusive lock ends the loop once it is granted.
    loop {
        let requester = {
            let mut manager = state.borrow_mut();
            let lock = lock_mut(&mut manager, &lock_id);
            let grantable = lock.queue.front().is_some_and(|front| {
                front.requested_type == LockType::Shared || lock.acquired_count == 0
            });
            if !grantable {
                break;
            }
            match lock.queue.pop_front() {
                Some(requester) => requester,
                None => break,
            }
        };
        // Skip the request if the holder is already destroyed. This avoids
        // stack overflows for long chains of released locks.
        let Some(holder_state) = requester.locks_holder.upgrade() else {
            continue;
        };
        {
            let mut manager = state.borrow_mut();
            let lock = lock_mut(&mut manager, &lock_id);
            lock.acquired_count += 1;
            lock.lock_mode = requester.requested_type;
            increment_location(&mut lock.request_locations, requester.location);
        }
        let released = released_callback(Rc::downgrade(state), requester.location);
        holder_state.borrow_mut().locks.push(PartitionedLock::new(
            lock_id.clone(),
            requester.location,
            released,
        ));
        drop(holder_state);
        (requester.acquire_next_lock_or_post_completion)();
        if requester.requested_type == LockType::Exclusive {
            return;
        }
    }
}

#[cfg(test)]
mod tests;
