// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::value::Value;

use super::{LockType, PartitionedLockManager, PartitionedLockRequest, TestLockResult};
use crate::from_here;
use crate::location::Location;
use crate::partitioned_lock_holder::PartitionedLockHolder;
use crate::partitioned_lock_id::PartitionedLockId;

/// `IntegerKey()`: a ten digit decimal key.
fn integer_key(num: usize) -> Vec<u8> {
    format!("{num:010}").into_bytes()
}

/// A `base::test::TestFuture<void>`: set when its callback runs.
#[derive(Clone, Default)]
struct Future {
    ready: Rc<Cell<bool>>,
}

impl Future {
    fn callback(&self) -> Box<dyn FnOnce()> {
        let ready = Rc::clone(&self.ready);
        Box::new(move || ready.set(true))
    }

    fn is_ready(&self) -> bool {
        self.ready.get()
    }

    /// `Wait()`: runs the queued tasks, and says whether the callback ran.
    fn wait(&self, queue: &TaskQueue) -> bool {
        queue.run_until_idle();
        self.is_ready()
    }
}

/// `PartitionedLockManagerTest`: a manager on a task queue.
struct Fixture {
    task_queue: TaskQueue,
    manager: PartitionedLockManager,
}

impl Fixture {
    fn new() -> Self {
        let task_queue = TaskQueue::default();
        let manager = PartitionedLockManager::new(task_queue.clone());
        Self {
            task_queue,
            manager,
        }
    }

    /// `AcquireImmediately()`: acquires the locks, and says whether they were
    /// granted once the task queue has run.
    fn acquire_immediately(
        &self,
        lock_requests: Vec<PartitionedLockRequest>,
        holder: &PartitionedLockHolder,
    ) -> bool {
        let future = Future::default();
        self.manager
            .acquire_locks(lock_requests, holder, future.callback(), from_here!());
        future.wait(&self.task_queue)
    }

    /// `FlushTaskQueue()`.
    fn flush(&self) {
        self.task_queue.run_until_idle();
    }
}

fn request(lock_id: &PartitionedLockId, lock_type: LockType) -> PartitionedLockRequest {
    PartitionedLockRequest::new(lock_id.clone(), lock_type)
}

fn lock_id(partition: i32, key: &[u8]) -> PartitionedLockId {
    PartitionedLockId {
        partition,
        key: key.to_vec(),
    }
}

#[test]
fn test_id_population() {
    let lock_id = PartitionedLockId {
        partition: 1,
        key: b"2".to_vec(),
    };
    assert_eq!(1, lock_id.partition);
    assert_eq!(b"2", lock_id.key.as_slice());
}

#[test]
fn basic_acquisition() {
    let fixture = Fixture::new();
    let manager = &fixture.manager;
    const TOTAL_LOCKS: usize = 10;
    assert_eq!(0, manager.locks_held_for_testing());
    assert_eq!(0, manager.requests_waiting_for_testing());

    let holder1 = PartitionedLockHolder::new();
    let holder2 = PartitionedLockHolder::new();
    let first = Future::default();
    let second = Future::default();
    let locks1_requests: Vec<PartitionedLockRequest> = (0..TOTAL_LOCKS / 2)
        .map(|i| {
            PartitionedLockRequest::new(
                PartitionedLockId {
                    partition: 0,
                    key: integer_key(i),
                },
                LockType::Exclusive,
            )
        })
        .collect();
    manager.acquire_locks(locks1_requests, &holder1, first.callback(), from_here!());
    // Now acquire TOTAL_LOCKS/2 locks starting at (TOTAL_LOCKS-1) to verify
    // they acquire in the correct order.
    let locks2_requests: Vec<PartitionedLockRequest> = (TOTAL_LOCKS / 2..TOTAL_LOCKS)
        .rev()
        .map(|i| {
            PartitionedLockRequest::new(
                PartitionedLockId {
                    partition: 0,
                    key: integer_key(i),
                },
                LockType::Exclusive,
            )
        })
        .collect();
    manager.acquire_locks(locks2_requests, &holder2, second.callback(), from_here!());

    fixture.flush();
    assert!(first.is_ready() && second.is_ready());
    assert_eq!(TOTAL_LOCKS as i64, manager.locks_held_for_testing());
    assert_eq!(0, manager.requests_waiting_for_testing());

    // All locks should be acquired.
    assert!(holder1.is_locked());
    assert!(holder2.is_locked());

    let mut holder1 = holder1;
    let mut holder2 = holder2;
    holder1.release();
    holder2.release();
    assert!(!holder1.is_locked());
    assert!(!holder2.is_locked());
    assert_eq!(0, manager.locks_held_for_testing());
}

#[test]
fn shared() {
    let fixture = Fixture::new();
    let manager = &fixture.manager;
    assert_eq!(0, manager.locks_held_for_testing());
    assert_eq!(0, manager.requests_waiting_for_testing());

    let lock_id = lock_id(0, &integer_key(0));
    let locks_holder1 = PartitionedLockHolder::new();
    let locks_holder2 = PartitionedLockHolder::new();
    let first = Future::default();
    let second = Future::default();
    assert_eq!(
        TestLockResult::Free,
        manager.test_lock(&request(&lock_id, LockType::Shared))
    );
    manager.acquire_locks(
        vec![request(&lock_id, LockType::Shared)],
        &locks_holder1,
        first.callback(),
        from_here!(),
    );
    assert_eq!(
        TestLockResult::Free,
        manager.test_lock(&request(&lock_id, LockType::Shared))
    );
    manager.acquire_locks(
        vec![request(&lock_id, LockType::Shared)],
        &locks_holder2,
        second.callback(),
        from_here!(),
    );
    fixture.flush();
    assert_eq!(2, manager.locks_held_for_testing());
    assert!(locks_holder1.is_locked());
    assert!(locks_holder2.is_locked());
}

#[test]
fn shared_and_exclusive_queuing() {
    let fixture = Fixture::new();
    let manager = &fixture.manager;
    assert_eq!(0, manager.locks_held_for_testing());
    assert_eq!(0, manager.requests_waiting_for_testing());

    let lock_id = lock_id(0, &integer_key(0));
    let mut shared_lock1_holder = PartitionedLockHolder::new();
    let mut shared_lock2_holder = PartitionedLockHolder::new();
    let exclusive_lock3_holder = PartitionedLockHolder::new();
    let shared_lock3_holder = PartitionedLockHolder::new();
    let granted = Future::default();
    manager.acquire_locks(
        vec![request(&lock_id, LockType::Shared)],
        &shared_lock1_holder,
        granted.callback(),
        from_here!(),
    );
    manager.acquire_locks(
        vec![request(&lock_id, LockType::Shared)],
        &shared_lock2_holder,
        granted.callback(),
        from_here!(),
    );
    fixture.flush();
    assert_eq!(2, manager.locks_held_for_testing());
    assert_eq!(0, manager.requests_waiting_for_testing());

    // Exclusive request is blocked, shared is free.
    assert_eq!(
        TestLockResult::Locked,
        manager.test_lock(&request(&lock_id, LockType::Exclusive))
    );
    assert_eq!(
        TestLockResult::Free,
        manager.test_lock(&request(&lock_id, LockType::Shared))
    );

    // Both of the following locks should be queued - the exclusive is next in
    // line, then the shared lock will come after it.
    manager.acquire_locks(
        vec![request(&lock_id, LockType::Exclusive)],
        &exclusive_lock3_holder,
        Box::new(|| {}),
        from_here!(),
    );
    manager.acquire_locks(
        vec![request(&lock_id, LockType::Shared)],
        &shared_lock3_holder,
        Box::new(|| {}),
        from_here!(),
    );

    // Flush the task queue.
    fixture.flush();
    assert!(!exclusive_lock3_holder.is_locked());
    assert!(!shared_lock3_holder.is_locked());
    assert_eq!(2, manager.locks_held_for_testing());
    assert_eq!(2, manager.requests_waiting_for_testing());

    // Release the shared locks.
    shared_lock1_holder.release();
    shared_lock2_holder.release();

    // Flush the task queue to propagate the lock releases and grant the
    // exclusive lock.
    fixture.flush();
    assert!(exclusive_lock3_holder.is_locked());
    assert!(!shared_lock3_holder.is_locked());
    assert_eq!(1, manager.locks_held_for_testing());
    assert_eq!(1, manager.requests_waiting_for_testing());

    // Both exclusive and shared requests are blocked.
    assert_eq!(
        TestLockResult::Locked,
        manager.test_lock(&request(&lock_id, LockType::Exclusive))
    );
    assert_eq!(
        TestLockResult::Locked,
        manager.test_lock(&request(&lock_id, LockType::Shared))
    );

    let mut exclusive_lock3_holder = exclusive_lock3_holder;
    exclusive_lock3_holder.release();

    // Flush the task queue to propagate the lock releases and grant the shared
    // lock.
    fixture.flush();
    assert!(shared_lock3_holder.is_locked());
    assert_eq!(1, manager.locks_held_for_testing());
    assert_eq!(0, manager.requests_waiting_for_testing());
}

#[test]
fn partitions_operate_separately() {
    let fixture = Fixture::new();
    let manager = &fixture.manager;
    let mut p0_lock_holder = PartitionedLockHolder::new();
    let mut p1_lock_holder = PartitionedLockHolder::new();
    let lock_id_p0 = lock_id(0, &integer_key(0));
    let lock_id_p1 = lock_id(1, &integer_key(0));
    assert_eq!(
        TestLockResult::Free,
        manager.test_lock(&request(&lock_id_p0, LockType::Exclusive))
    );
    let granted = Future::default();
    manager.acquire_locks(
        vec![request(&lock_id_p0, LockType::Exclusive)],
        &p0_lock_holder,
        granted.callback(),
        from_here!(),
    );
    assert_eq!(
        TestLockResult::Free,
        manager.test_lock(&request(&lock_id_p1, LockType::Exclusive))
    );
    manager.acquire_locks(
        vec![request(&lock_id_p1, LockType::Exclusive)],
        &p1_lock_holder,
        granted.callback(),
        from_here!(),
    );
    fixture.flush();
    assert!(p0_lock_holder.is_locked());
    assert!(p1_lock_holder.is_locked());
    assert_eq!(2, manager.locks_held_for_testing());
    assert_eq!(0, manager.requests_waiting_for_testing());

    p0_lock_holder.release();
    p1_lock_holder.release();
    assert_eq!(0, manager.locks_held_for_testing());
}

#[test]
fn acquire_options_ensure_async() {
    let fixture = Fixture::new();
    let mut lock_holder = PartitionedLockHolder::new();
    let lock_id = lock_id(0, &integer_key(0));
    assert_eq!(
        TestLockResult::Free,
        fixture
            .manager
            .test_lock(&request(&lock_id, LockType::Shared))
    );
    let callback_ran = Future::default();
    fixture.manager.acquire_locks(
        vec![request(&lock_id, LockType::Shared)],
        &lock_holder,
        callback_ran.callback(),
        from_here!(),
    );
    assert!(!callback_ran.is_ready());
    fixture.flush();
    assert!(callback_ran.is_ready());
    lock_holder.release();
}

#[test]
fn locations() {
    let fixture = Fixture::new();
    let manager = &fixture.manager;
    let location1 = from_here!();
    let location2 = from_here!();
    let location3 = from_here!();
    assert_eq!(0, manager.locks_held_for_testing());
    assert_eq!(0, manager.requests_waiting_for_testing());

    let lock_id = lock_id(0, b"foo");
    let holder1 = PartitionedLockHolder::new();
    let holder2 = PartitionedLockHolder::new();
    let holder3 = PartitionedLockHolder::new();
    assert!(fixture.acquire_immediately_at(
        vec![request(&lock_id, LockType::Shared)],
        &holder1,
        location1
    ));
    assert!(fixture.acquire_immediately_at(
        vec![request(&lock_id, LockType::Shared)],
        &holder2,
        location2
    ));
    manager.acquire_locks(
        vec![request(&lock_id, LockType::Exclusive)],
        &holder3,
        Box::new(|| {}),
        location3,
    );

    let held_locations =
        manager.get_held_and_queued_lock_locations(&[request(&lock_id, LockType::Shared)]);
    assert_eq!(held_locations.len(), 3);
    for location in [location1, location2, location3] {
        assert!(held_locations.contains(&location), "{location}");
    }
}

#[test]
fn debug_value_no_crash() {
    let fixture = Fixture::new();
    let manager = &fixture.manager;
    let location1 = from_here!();
    let location2 = from_here!();
    let location3 = from_here!();
    assert_eq!(0, manager.locks_held_for_testing());
    assert_eq!(0, manager.requests_waiting_for_testing());

    let lock_id = lock_id(0, b"foo");
    let holder1 = PartitionedLockHolder::new();
    let holder2 = PartitionedLockHolder::new();
    let holder3 = PartitionedLockHolder::new();
    assert!(fixture.acquire_immediately_at(
        vec![request(&lock_id, LockType::Shared)],
        &holder1,
        location1
    ));
    assert!(fixture.acquire_immediately_at(
        vec![request(&lock_id, LockType::Shared)],
        &holder2,
        location2
    ));
    manager.acquire_locks(
        vec![request(&lock_id, LockType::Exclusive)],
        &holder3,
        Box::new(|| {}),
        location3,
    );

    let debug_value = manager.to_debug_value(|lock| {
        format!("{} {}", lock.partition, String::from_utf8_lossy(&lock.key))
    });
    assert!(matches!(debug_value, Value::Dict(_)));
}

#[test]
fn deadlock_prevention_with_ordering() {
    let fixture = Fixture::new();
    let manager = &fixture.manager;
    let mut holder1 = PartitionedLockHolder::new();
    let holder2 = PartitionedLockHolder::new();
    let lock_a = lock_id(0, b"");
    let lock_b = lock_id(1, b"");

    // Deadlock case that ordering prevents (where, when given multiple locks,
    // locks are only requested after the previous one is granted):
    // 1. Holder 1 requests A
    // 2. Holder 2 requests A and B
    // 3. Holder 1 requests B.
    // Deadlock unless holder 2 didn't get B due to lack of A availability.
    let step_1 = Future::default();
    manager.acquire_locks(
        vec![request(&lock_a, LockType::Exclusive)],
        &holder1,
        step_1.callback(),
        from_here!(),
    );
    assert!(step_1.wait(&fixture.task_queue));

    let step_2 = Future::default();
    manager.acquire_locks(
        vec![
            request(&lock_a, LockType::Exclusive),
            request(&lock_b, LockType::Exclusive),
        ],
        &holder2,
        step_2.callback(),
        from_here!(),
    );

    let step_3 = Future::default();
    manager.acquire_locks(
        vec![request(&lock_b, LockType::Exclusive)],
        &holder1,
        step_3.callback(),
        from_here!(),
    );

    // The 3rd step should complete before the 2nd step.
    assert!(step_3.wait(&fixture.task_queue), "step three must complete");
    assert!(!step_2.is_ready(), "step two must wait");
    holder1.release();
    assert!(step_2.wait(&fixture.task_queue));
}

#[test]
fn upgrade_exclusive_simple() {
    let fixture = Fixture::new();
    let mut holder = PartitionedLockHolder::new();
    let lock = lock_id(0, b"");
    assert!(fixture.acquire_immediately(vec![request(&lock, LockType::Shared)], &holder));

    let step_2 = Future::default();
    fixture
        .manager
        .upgrade_to_exclusive(&holder, &lock, step_2.callback(), from_here!());
    assert!(step_2.wait(&fixture.task_queue));
    holder.release();
}

#[test]
fn upgrade_exclusive_wait_for_other_shared() {
    let fixture = Fixture::new();
    let mut holder1 = PartitionedLockHolder::new();
    let mut holder2 = PartitionedLockHolder::new();
    let lock_a = lock_id(0, b"");
    assert!(fixture.acquire_immediately(vec![request(&lock_a, LockType::Shared)], &holder1));
    assert!(fixture.acquire_immediately(vec![request(&lock_a, LockType::Shared)], &holder2));

    let exclusive_future = Future::default();
    fixture.manager.upgrade_to_exclusive(
        &holder1,
        &lock_a,
        exclusive_future.callback(),
        from_here!(),
    );

    // The upgrade should not occur yet.
    fixture.flush();
    assert!(!exclusive_future.is_ready());
    holder2.release();
    assert!(exclusive_future.wait(&fixture.task_queue));
    holder1.release();
}

#[test]
fn upgrade_exclusive_skip_line() {
    let fixture = Fixture::new();
    let mut holder1 = PartitionedLockHolder::new();
    let holder2 = PartitionedLockHolder::new();
    let lock_a = lock_id(0, b"");
    assert!(fixture.acquire_immediately(vec![request(&lock_a, LockType::Shared)], &holder1));

    // Schedule acquiring an exclusive lock, which should be blocked.
    fixture.manager.acquire_locks(
        vec![request(&lock_a, LockType::Exclusive)],
        &holder2,
        Box::new(|| {}),
        from_here!(),
    );

    // Upgrade the first lock, which should occur before the above request is
    // granted.
    let exclusive_future = Future::default();
    fixture.manager.upgrade_to_exclusive(
        &holder1,
        &lock_a,
        exclusive_future.callback(),
        from_here!(),
    );
    assert!(exclusive_future.wait(&fixture.task_queue));
    holder1.release();
}

impl Fixture {
    /// `AcquireImmediately()` with the given location of the request.
    fn acquire_immediately_at(
        &self,
        lock_requests: Vec<PartitionedLockRequest>,
        holder: &PartitionedLockHolder,
        location: Location,
    ) -> bool {
        let future = Future::default();
        self.manager
            .acquire_locks(lock_requests, holder, future.callback(), location);
        future.wait(&self.task_queue)
    }
}
