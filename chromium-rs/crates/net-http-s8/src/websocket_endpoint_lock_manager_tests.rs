// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/websocket_endpoint_lock_manager_unittest.cc`.
//!
//! The C++ tests run the posted tasks on a task environment, and check the
//! elapsed time of the delay. Here the posted tasks are kept by
//! [`FakeTaskRunner`]. The tests run them with `run_until_idle` or until a
//! waiter has the lock, and the delay is checked as the delay that was posted.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;

use crate::websocket_endpoint_lock_manager::{
    EndpointLock, TaskRunner, WebSocketEndpointLockManager,
};

/// The task runner of the tests. Tasks are run in the order they are posted.
/// A task posted with its delay.
type DelayedTask = (TimeDelta, Box<dyn FnOnce()>);

#[derive(Default)]
struct FakeTaskRunner {
    tasks: RefCell<VecDeque<DelayedTask>>,
}

impl TaskRunner for FakeTaskRunner {
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push_back((delay, task));
    }
}

impl FakeTaskRunner {
    /// `RunUntilIdle()`: runs the posted tasks, including those they post.
    fn run_until_idle(&self) {
        loop {
            let next = self.tasks.borrow_mut().pop_front();
            let Some((_, task)) = next else {
                return;
            };
            task();
        }
    }

    /// `WaitForLock()`: runs the posted tasks until `done` is true.
    fn run_until(&self, done: impl Fn() -> bool) {
        while !done() {
            let next = self.tasks.borrow_mut().pop_front();
            let Some((_, task)) = next else {
                panic!("the waiter did not get the lock");
            };
            task();
        }
    }
}

/// `FakeWaiter`: a callback that records that it was called once.
#[derive(Clone, Default)]
struct FakeWaiter {
    called: Rc<Cell<bool>>,
}

impl FakeWaiter {
    fn get_callback(&self) -> Box<dyn FnOnce()> {
        let called = Rc::clone(&self.called);
        Box::new(move || {
            assert!(!called.get(), "GotEndpointLock called twice");
            called.set(true);
        })
    }

    fn called(&self) -> bool {
        self.called.get()
    }
}

struct Fixture {
    runner: Rc<FakeTaskRunner>,
    manager: WebSocketEndpointLockManager,
    nak: NetworkAnonymizationKey,
}

impl Fixture {
    /// The fixture of `WebSocketEndpointLockManagerTest`: the unlock delay is
    /// zero, and the network anonymization key is partitioned.
    fn new() -> Self {
        let runner = Rc::new(FakeTaskRunner::default());
        let manager = WebSocketEndpointLockManager::new(runner.clone(), true);
        manager.set_unlock_delay_for_testing(TimeDelta::default());
        Self {
            runner,
            manager,
            nak: NetworkAnonymizationKey::default(),
        }
    }

    fn dummy_endpoint() -> IPEndPoint {
        IPEndPoint::new(IPAddress::ipv4_localhost(), 80, None)
    }

    fn unlock_dummy_endpoint(&self, times: usize) {
        for _ in 0..times {
            self.manager
                .unlock_endpoint(&Self::dummy_endpoint(), &self.nak);
            self.runner.run_until_idle();
        }
    }

    fn lock(&self, nak: &NetworkAnonymizationKey) -> EndpointLock {
        EndpointLock::new(&self.manager, Self::dummy_endpoint(), nak.clone())
    }
}

impl Drop for Fixture {
    /// `~WebSocketEndpointLockManagerTest()`: the posted tasks run, and the
    /// manager is empty.
    fn drop(&mut self) {
        self.runner.run_until_idle();
        assert!(self.manager.is_empty());
    }
}

/// `LockEndpointReturnsOkOnce`.
#[test]
fn lock_endpoint_returns_ok_once() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let waiter1 = FakeWaiter::default();
    let waiter2 = FakeWaiter::default();
    let mut endpoint_lock1 = f.lock(&nak);
    assert_eq!(OK, endpoint_lock1.lock_endpoint(waiter1.get_callback()));
    let mut endpoint_lock2 = f.lock(&nak);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock2.lock_endpoint(waiter2.get_callback())
    );
    drop(endpoint_lock1);
    drop(endpoint_lock2);
    f.unlock_dummy_endpoint(2);
}

/// `GotEndpointLockNotCalledOnOk`.
#[test]
fn got_endpoint_lock_not_called_on_ok() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let waiter = FakeWaiter::default();
    let mut endpoint_lock = f.lock(&nak);
    assert_eq!(OK, endpoint_lock.lock_endpoint(waiter.get_callback()));
    f.runner.run_until_idle();
    assert!(!waiter.called());
    drop(endpoint_lock);
    f.unlock_dummy_endpoint(1);
}

/// `GotEndpointLockNotCalledImmediately`.
#[test]
fn got_endpoint_lock_not_called_immediately() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let waiters = [FakeWaiter::default(), FakeWaiter::default()];
    let mut endpoint_lock1 = f.lock(&nak);
    assert_eq!(OK, endpoint_lock1.lock_endpoint(waiters[0].get_callback()));
    let mut endpoint_lock2 = f.lock(&nak);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock2.lock_endpoint(waiters[1].get_callback())
    );
    f.runner.run_until_idle();
    assert!(!waiters[1].called());
    drop(endpoint_lock1);
    drop(endpoint_lock2);
    f.unlock_dummy_endpoint(2);
}

/// `GotEndpointLockCalledWhenUnlocked`.
#[test]
fn got_endpoint_lock_called_when_unlocked() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let waiters = [FakeWaiter::default(), FakeWaiter::default()];
    let mut endpoint_lock1 = f.lock(&nak);
    assert_eq!(OK, endpoint_lock1.lock_endpoint(waiters[0].get_callback()));
    let mut endpoint_lock2 = f.lock(&nak);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock2.lock_endpoint(waiters[1].get_callback())
    );
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak);
    f.runner.run_until_idle();
    assert!(waiters[1].called());
    drop(endpoint_lock1);
    drop(endpoint_lock2);
    f.unlock_dummy_endpoint(1);
}

/// `EndpointUnlockedIfWaiterAlreadyDeleted`: a waiter that is dropped does not
/// keep the endpoint locked.
#[test]
fn endpoint_unlocked_if_waiter_already_deleted() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let first_lock_holder = FakeWaiter::default();
    let mut first_endpoint_lock = f.lock(&nak);
    assert_eq!(
        OK,
        first_endpoint_lock.lock_endpoint(first_lock_holder.get_callback())
    );
    {
        let short_lived_waiter = FakeWaiter::default();
        let mut short_lived_endpoint_lock = f.lock(&nak);
        assert_eq!(
            ERR_IO_PENDING,
            short_lived_endpoint_lock.lock_endpoint(short_lived_waiter.get_callback())
        );
    }
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak);
    f.runner.run_until_idle();
    let second_lock_holder = FakeWaiter::default();
    let mut second_endpoint_lock = f.lock(&nak);
    assert_eq!(
        OK,
        second_endpoint_lock.lock_endpoint(second_lock_holder.get_callback())
    );
    drop(first_endpoint_lock);
    drop(second_endpoint_lock);
    f.unlock_dummy_endpoint(1);
}

/// `DeletingEndpointLockPassesOwnership`: when the holder is dropped, the next
/// waiter gets the lock.
#[test]
fn deleting_endpoint_lock_passes_ownership() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let waiters = [FakeWaiter::default(), FakeWaiter::default()];
    let mut endpoint_lock1 = f.lock(&nak);
    assert_eq!(OK, endpoint_lock1.lock_endpoint(waiters[0].get_callback()));
    let mut endpoint_lock2 = f.lock(&nak);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock2.lock_endpoint(waiters[1].get_callback())
    );
    drop(endpoint_lock1);
    f.runner.run_until(|| waiters[1].called());
    assert!(!f.manager.is_empty());
    f.unlock_dummy_endpoint(1);
    assert!(f.manager.is_empty());
    drop(endpoint_lock2);
}

/// `EndpointLockForgottenOnUnlock`.
#[test]
fn endpoint_lock_forgotten_on_unlock() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let waiter = FakeWaiter::default();
    let mut endpoint_lock = f.lock(&nak);
    assert_eq!(OK, endpoint_lock.lock_endpoint(waiter.get_callback()));
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak);
    f.runner.run_until_idle();
    assert!(f.manager.is_empty());
    drop(endpoint_lock);
}

/// `MultipleUnlockEndpoint`: unlocking an unlocked endpoint does nothing.
#[test]
fn multiple_unlock_endpoint() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let waiters = [FakeWaiter::default(), FakeWaiter::default()];
    let mut endpoint_lock1 = f.lock(&nak);
    assert_eq!(OK, endpoint_lock1.lock_endpoint(waiters[0].get_callback()));
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak);
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak);
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak);
    drop(endpoint_lock1);
    let mut endpoint_lock2 = f.lock(&nak);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock2.lock_endpoint(waiters[1].get_callback())
    );
    f.runner.run_until(|| waiters[1].called());
    f.unlock_dummy_endpoint(1);
    drop(endpoint_lock2);
}

/// `Fifo`: the waiters get the lock in the order they came.
#[test]
fn fifo() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let waiters = [
        FakeWaiter::default(),
        FakeWaiter::default(),
        FakeWaiter::default(),
        FakeWaiter::default(),
    ];
    let mut endpoint_lock1 = f.lock(&nak);
    assert_eq!(OK, endpoint_lock1.lock_endpoint(waiters[0].get_callback()));
    let mut endpoint_lock2 = f.lock(&nak);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock2.lock_endpoint(waiters[1].get_callback())
    );
    let mut endpoint_lock3 = f.lock(&nak);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock3.lock_endpoint(waiters[2].get_callback())
    );
    let mut endpoint_lock4 = f.lock(&nak);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock4.lock_endpoint(waiters[3].get_callback())
    );

    drop(endpoint_lock1);
    f.runner.run_until(|| waiters[1].called());
    assert!(!f.manager.is_empty());
    assert!(!waiters[2].called());
    assert!(!waiters[3].called());
    f.unlock_dummy_endpoint(1);
    f.runner.run_until(|| waiters[2].called());
    assert!(!f.manager.is_empty());
    assert!(!waiters[3].called());
    drop(endpoint_lock3);
    f.runner.run_until(|| waiters[3].called());
    assert!(!f.manager.is_empty());
    f.unlock_dummy_endpoint(1);
    drop(endpoint_lock2);
    drop(endpoint_lock4);
}

/// `UnlockEndpointIsAsynchronous`: the unlock happens in a posted task.
#[test]
fn unlock_endpoint_is_asynchronous() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let waiter = FakeWaiter::default();
    let mut endpoint_lock1 = f.lock(&nak);
    assert_eq!(OK, endpoint_lock1.lock_endpoint(waiter.get_callback()));
    let mut endpoint_lock2 = f.lock(&nak);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock2.lock_endpoint(waiter.get_callback())
    );
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak);
    assert!(!waiter.called());
    f.runner.run_until(|| waiter.called());
    f.unlock_dummy_endpoint(1);
    drop(endpoint_lock1);
    drop(endpoint_lock2);
}

/// `UnlockEndpointIsDelayed`: the unlock is posted with the unlock delay. The
/// C++ test measures the elapsed time, and this one checks the posted delay.
#[test]
fn unlock_endpoint_is_delayed() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let unlock_delay = TimeDelta::from_millis(1);
    f.manager.set_unlock_delay_for_testing(unlock_delay);
    let waiter = FakeWaiter::default();
    let mut endpoint_lock1 = f.lock(&nak);
    assert_eq!(OK, endpoint_lock1.lock_endpoint(waiter.get_callback()));
    let mut endpoint_lock2 = f.lock(&nak);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock2.lock_endpoint(waiter.get_callback())
    );
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak);
    let posted = f.runner.tasks.borrow().front().map(|(delay, _)| *delay);
    assert_eq!(Some(unlock_delay), posted);
    f.runner.run_until(|| waiter.called());
    f.manager.set_unlock_delay_for_testing(TimeDelta::default());
    f.unlock_dummy_endpoint(1);
    drop(endpoint_lock1);
    drop(endpoint_lock2);
}

/// `Partitioning`: endpoints with different network anonymization keys are
/// locked separately.
#[test]
fn partitioning() {
    let f = Fixture::new();
    let nak1 = NetworkAnonymizationKey::create_transient();
    let nak2 = NetworkAnonymizationKey::create_transient();
    let waiters = [FakeWaiter::default(), FakeWaiter::default()];
    let mut endpoint_lock1 = f.lock(&nak1);
    assert_eq!(OK, endpoint_lock1.lock_endpoint(waiters[0].get_callback()));
    let mut endpoint_lock2 = f.lock(&nak2);
    assert_eq!(OK, endpoint_lock2.lock_endpoint(waiters[1].get_callback()));
    let waiter3 = FakeWaiter::default();
    let mut endpoint_lock3 = f.lock(&nak1);
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock3.lock_endpoint(waiter3.get_callback())
    );
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak1);
    f.runner.run_until(|| waiter3.called());
    assert!(waiter3.called());
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak1);
    f.manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak2);
    drop(endpoint_lock1);
    drop(endpoint_lock2);
    drop(endpoint_lock3);
}

/// `NoPartitioningWhenDisabled`: without partitioning, the network anonymization
/// key is not part of the lock.
#[test]
fn no_partitioning_when_disabled() {
    let runner = Rc::new(FakeTaskRunner::default());
    let manager = WebSocketEndpointLockManager::new(runner.clone(), false);
    manager.set_unlock_delay_for_testing(TimeDelta::default());
    let nak1 = NetworkAnonymizationKey::create_transient();
    let nak2 = NetworkAnonymizationKey::create_transient();
    let waiters = [FakeWaiter::default(), FakeWaiter::default()];
    let mut endpoint_lock1 = EndpointLock::new(&manager, Fixture::dummy_endpoint(), nak1.clone());
    assert_eq!(OK, endpoint_lock1.lock_endpoint(waiters[0].get_callback()));
    let mut endpoint_lock2 = EndpointLock::new(&manager, Fixture::dummy_endpoint(), nak2.clone());
    assert_eq!(
        ERR_IO_PENDING,
        endpoint_lock2.lock_endpoint(waiters[1].get_callback())
    );
    manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak1);
    runner.run_until(|| waiters[1].called());
    assert!(waiters[1].called());
    manager.unlock_endpoint(&Fixture::dummy_endpoint(), &nak2);
    runner.run_until_idle();
    drop(endpoint_lock1);
    drop(endpoint_lock2);
    runner.run_until_idle();
    assert!(manager.is_empty());
}

/// Not in C++. A callback may own a lock of the same manager. Dropping an
/// unused callback, or a waiter with its callback, must leave the manager in a
/// good state.
#[test]
fn a_dropped_callback_may_own_a_lock() {
    let f = Fixture::new();
    let nak = f.nak.clone();
    let owned = |f: &Fixture| {
        let mut lock = f.lock(&nak);
        lock.lock_endpoint(Box::new(|| panic!("this lock is dropped first")));
        Box::new(move || drop(lock)) as Box<dyn FnOnce()>
    };
    let mut holder = f.lock(&nak);
    // The callback is not needed, since the lock is free. It is dropped with
    // its own lock, which never had a request.
    let unused = f.lock(&nak);
    assert_eq!(OK, holder.lock_endpoint(Box::new(move || drop(unused))));
    let mut waiter = f.lock(&nak);
    assert_eq!(ERR_IO_PENDING, waiter.lock_endpoint(owned(&f)));
    // The waiter leaves the queue, and so does the lock of its callback.
    drop(waiter);
    drop(holder);
    assert_eq!(1, f.manager.pending_unlock_count());
    f.runner.run_until_idle();
    assert!(f.manager.is_empty());
}
