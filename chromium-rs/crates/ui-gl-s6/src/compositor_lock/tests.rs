// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/compositor/compositor_lock_unittest.cc`.
//!
//! `MockCompositorLockClient` is the [`FakeClient`] of this file. Like a
//! `StrictMock`, it fails on a call that no expectation allows.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

use super::*;

/// A client that counts the timeouts it is told of. `expect_timed_out` sets
/// how many more calls are allowed, as `EXPECT_CALL(...).Times(n)` does. The
/// expectation must be met when the client is dropped.
#[derive(Default)]
struct FakeClient {
    allowed_calls: Cell<u32>,
}

impl FakeClient {
    fn expect_timed_out(&self, times: u32) {
        self.allowed_calls.set(times);
    }

    fn verify_satisfied(&self) {
        assert_eq!(
            self.allowed_calls.get(),
            0,
            "the expected CompositorLockTimedOut calls did not happen"
        );
    }
}

impl CompositorLockClient for FakeClient {
    fn compositor_lock_timed_out(&self) {
        let allowed = self.allowed_calls.get();
        assert!(allowed > 0, "unexpected call of CompositorLockTimedOut");
        self.allowed_calls.set(allowed - 1);
    }
}

impl Drop for FakeClient {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.verify_satisfied();
        }
    }
}

/// A client that is held by a test, and the same client as the trait object
/// that a lock takes.
struct ClientHandle {
    fake: Rc<FakeClient>,
    dyn_client: Rc<dyn CompositorLockClient>,
}

fn new_client() -> ClientHandle {
    let fake = Rc::new(FakeClient::default());
    let dyn_client: Rc<dyn CompositorLockClient> = fake.clone();
    ClientHandle { fake, dyn_client }
}

/// The fixture of the tests (`CompositorLockTest`). Time is controlled by the
/// task queue, which plays the role of the mock time task runner.
struct Fixture {
    task_runner: TaskQueue,
    lock_manager: Option<CompositorLockManager>,
    num_releases: Rc<Cell<u32>>,
}

impl Fixture {
    fn new() -> Self {
        let task_runner = TaskQueue::default();
        let lock_manager = Some(CompositorLockManager::new(task_runner.clone()));
        Self {
            task_runner,
            lock_manager,
            num_releases: Rc::new(Cell::new(0)),
        }
    }

    fn lock_manager(&self) -> &CompositorLockManager {
        self.lock_manager.as_ref().expect("the lock manager exists")
    }

    fn destroy_lock_manager(&mut self) {
        self.lock_manager = None;
    }

    /// `CreateReleaseCallback()`: counts the releases of the locks.
    fn create_release_callback(&self) -> impl FnOnce() + 'static {
        let num_releases = self.num_releases.clone();
        move || num_releases.set(num_releases.get() + 1)
    }

    fn get_lock(&self, client: &ClientHandle, timeout: TimeDelta) -> Box<CompositorLock> {
        self.lock_manager().get_compositor_lock(
            Some(&client.dyn_client),
            timeout,
            self.create_release_callback(),
        )
    }

    fn fast_forward_by(&self, delta: TimeDelta) {
        self.task_runner.fast_forward_by(delta);
        self.task_runner.run_until_idle();
    }

    fn is_locked(&self) -> bool {
        self.lock_manager().is_locked()
    }
}

#[test]
fn locks_time_out() {
    let fixture = Fixture::new();
    let timeout = TimeDelta::from_millis(100);

    {
        let client = new_client();
        // This lock has a timeout.
        let _lock = fixture.get_lock(&client, timeout);
        assert!(fixture.is_locked());
        client.fake.expect_timed_out(1);
        fixture.fast_forward_by(timeout);
        assert!(!fixture.is_locked());
        assert_eq!(1, fixture.num_releases.get());
    }

    {
        let client = new_client();
        // This lock has no timeout.
        let _lock = fixture.get_lock(&client, TimeDelta::ZERO);
        assert!(fixture.is_locked());
        client.fake.expect_timed_out(0);
        fixture.fast_forward_by(timeout);
        assert!(fixture.is_locked());
        assert_eq!(1, fixture.num_releases.get());
    }
}

#[test]
fn multiple_lock_clients() {
    let fixture = Fixture::new();
    let client1 = new_client();
    let client2 = new_client();

    let timeout = TimeDelta::from_millis(1);
    // Both locks are grabbed from the Compositor with a separate client.
    let _lock1 = fixture.get_lock(&client1, timeout);
    let _lock2 = fixture.get_lock(&client2, timeout);
    assert!(fixture.is_locked());
    // Both clients get notified of timeout.
    client1.fake.expect_timed_out(1);
    client2.fake.expect_timed_out(1);
    fixture.fast_forward_by(timeout);
    assert!(!fixture.is_locked());
    assert_eq!(2, fixture.num_releases.get());
}

#[test]
fn extending_life_of_lock_doesnt_use_dead_client() {
    let fixture = Fixture::new();
    let client1 = new_client();
    let client2 = new_client();

    let timeout = TimeDelta::from_millis(1);

    // One lock is grabbed from the compositor with a client. The other
    // extends its lifetime past that of the first.
    let mut lock1 = Some(fixture.get_lock(&client1, timeout));
    assert!(fixture.is_locked());

    // This also locks the compositor and will do so past |lock1| ending.
    let _lock2 = fixture.get_lock(&client2, timeout);
    // |lock1| is destroyed, so it won't timeout but |lock2| will.
    drop(lock1.take());
    assert_eq!(1, fixture.num_releases.get());
    assert!(lock1.is_none());

    client1.fake.expect_timed_out(0);
    client2.fake.expect_timed_out(1);
    fixture.fast_forward_by(timeout);

    assert!(!fixture.is_locked());
    assert_eq!(2, fixture.num_releases.get());
}

#[test]
fn adding_locks_does_not_extend_timeout() {
    let fixture = Fixture::new();
    let client1 = new_client();
    let client2 = new_client();

    let timeout1 = TimeDelta::from_millis(1);
    let timeout2 = TimeDelta::from_millis(10);

    // The first lock has a short timeout.
    let _lock1 = fixture.get_lock(&client1, timeout1);
    assert!(fixture.is_locked());

    // The second lock has a longer timeout, but since a lock is active, the
    // first one is used for both.
    let _lock2 = fixture.get_lock(&client2, timeout2);

    client1.fake.expect_timed_out(1);
    client2.fake.expect_timed_out(1);
    fixture.fast_forward_by(timeout1);
    assert!(!fixture.is_locked());
    assert_eq!(2, fixture.num_releases.get());
}

#[test]
fn allow_and_extend_timeout() {
    let fixture = Fixture::new();
    let client1 = new_client();
    let client2 = new_client();

    let timeout1 = TimeDelta::from_millis(1);
    let timeout2 = TimeDelta::from_millis(10);

    // The first lock has a short timeout.
    let _lock1 = fixture.get_lock(&client1, timeout1);
    assert!(fixture.is_locked());

    // Allow locks to extend timeout.
    fixture
        .lock_manager()
        .set_allow_locks_to_extend_timeout(true);
    // The second lock has a longer timeout, so the second one is used for both.
    let _lock2 = fixture.get_lock(&client2, timeout2);
    fixture
        .lock_manager()
        .set_allow_locks_to_extend_timeout(false);

    client1.fake.expect_timed_out(0);
    client2.fake.expect_timed_out(0);
    fixture.fast_forward_by(timeout1);
    assert!(fixture.is_locked());
    assert_eq!(0, fixture.num_releases.get());

    client1.fake.expect_timed_out(1);
    client2.fake.expect_timed_out(1);
    fixture.fast_forward_by(timeout2 - timeout1);
    assert!(!fixture.is_locked());
    assert_eq!(2, fixture.num_releases.get());
}

#[test]
fn extending_timeout_starting_created_time() {
    let fixture = Fixture::new();
    let client1 = new_client();
    let client2 = new_client();

    let timeout1 = TimeDelta::from_millis(5);
    let timeout2 = TimeDelta::from_millis(10);

    // The first lock has a short timeout.
    let _lock1 = fixture.get_lock(&client1, timeout1);
    assert!(fixture.is_locked());

    let time_elapse = TimeDelta::from_millis(1);
    fixture.fast_forward_by(time_elapse);

    // Allow locks to extend timeout.
    fixture
        .lock_manager()
        .set_allow_locks_to_extend_timeout(true);
    // The second lock has a longer timeout, so the second one is used for both
    // and start from the time second lock created.
    let _lock2 = fixture.get_lock(&client2, timeout2);
    fixture
        .lock_manager()
        .set_allow_locks_to_extend_timeout(false);

    client1.fake.expect_timed_out(0);
    client2.fake.expect_timed_out(0);
    fixture.fast_forward_by(timeout1 - time_elapse);
    assert!(fixture.is_locked());
    assert_eq!(0, fixture.num_releases.get());

    client1.fake.expect_timed_out(1);
    client2.fake.expect_timed_out(1);
    fixture.fast_forward_by(timeout2 - (timeout1 - time_elapse));
    assert!(!fixture.is_locked());
    assert_eq!(2, fixture.num_releases.get());
}

#[test]
fn allow_but_not_extend_timeout() {
    let fixture = Fixture::new();
    let client1 = new_client();
    let client2 = new_client();

    let timeout1 = TimeDelta::from_millis(10);
    let timeout2 = TimeDelta::from_millis(1);

    // The first lock has a longer timeout.
    let _lock1 = fixture.get_lock(&client1, timeout1);
    assert!(fixture.is_locked());

    // Allow locks to extend timeout.
    fixture
        .lock_manager()
        .set_allow_locks_to_extend_timeout(true);
    // The second lock has a short timeout, so the first one is used for both.
    let _lock2 = fixture.get_lock(&client2, timeout2);
    fixture
        .lock_manager()
        .set_allow_locks_to_extend_timeout(false);

    client1.fake.expect_timed_out(0);
    client2.fake.expect_timed_out(0);
    fixture.fast_forward_by(timeout2);
    assert!(fixture.is_locked());
    assert_eq!(0, fixture.num_releases.get());

    client1.fake.expect_timed_out(1);
    client2.fake.expect_timed_out(1);
    fixture.fast_forward_by(timeout1 - timeout2);
    assert!(!fixture.is_locked());
    assert_eq!(2, fixture.num_releases.get());
}

#[test]
fn allowing_extend_does_not_use_dead_client() {
    let fixture = Fixture::new();
    let client1 = new_client();
    let client2 = new_client();

    let timeout1 = TimeDelta::from_millis(1);
    let timeout2 = TimeDelta::from_millis(10);

    let _lock1 = fixture.get_lock(&client1, timeout1);
    assert!(fixture.is_locked());
    client1.fake.expect_timed_out(1);
    client2.fake.expect_timed_out(0);
    fixture.fast_forward_by(timeout1);
    assert!(!fixture.is_locked());
    assert_eq!(1, fixture.num_releases.get());

    // Allow locks to extend timeout.
    fixture
        .lock_manager()
        .set_allow_locks_to_extend_timeout(true);
    // |lock1| is timed out already. The second lock can timeout on its own.
    let _lock2 = fixture.get_lock(&client2, timeout2);
    fixture
        .lock_manager()
        .set_allow_locks_to_extend_timeout(false);
    assert!(fixture.is_locked());
    client1.fake.expect_timed_out(0);
    client2.fake.expect_timed_out(1);
    fixture.fast_forward_by(timeout2);
    assert!(!fixture.is_locked());
    assert_eq!(2, fixture.num_releases.get());
}

#[test]
fn lock_is_destroyed_doesnt_timeout() {
    let fixture = Fixture::new();
    let timeout = TimeDelta::from_millis(1);

    let client1 = new_client();
    let mut lock1 = Some(fixture.get_lock(&client1, timeout));
    assert!(fixture.is_locked());
    // The CompositorLockClient is destroyed when |lock1| is released.
    drop(lock1.take());
    assert_eq!(1, fixture.num_releases.get());
    // The client isn't called as a result.
    client1.fake.expect_timed_out(0);
    fixture.fast_forward_by(timeout);
    assert!(!fixture.is_locked());
    assert!(lock1.is_none());
}

#[test]
fn timeout_ends_when_lock_ends() {
    let fixture = Fixture::new();
    let client1 = new_client();
    let client2 = new_client();

    let timeout1 = TimeDelta::from_millis(1);
    let timeout2 = TimeDelta::from_millis(10);

    // The first lock has a short timeout.
    let mut lock1 = Some(fixture.get_lock(&client1, timeout1));
    assert!(fixture.is_locked());
    // But the first lock is ended before timeout.
    drop(lock1.take());
    assert!(!fixture.is_locked());
    assert_eq!(1, fixture.num_releases.get());
    assert!(lock1.is_none());

    // The second lock has a longer timeout, and it should use that timeout,
    // since the first lock is done.
    let _lock2 = fixture.get_lock(&client2, timeout2);
    assert!(fixture.is_locked());

    // The second lock doesn't timeout from the first lock which has ended.
    client2.fake.expect_timed_out(0);
    fixture.fast_forward_by(timeout1);

    // The second lock can still timeout on its own though.
    client2.fake.expect_timed_out(1);
    fixture.fast_forward_by(timeout2 - timeout1);

    assert!(!fixture.is_locked());
    assert_eq!(2, fixture.num_releases.get());
}

#[test]
fn compositor_lock_outlives_manager() {
    let mut fixture = Fixture::new();
    let client1 = new_client();

    let mut lock1 = Some(fixture.get_lock(&client1, TimeDelta::ZERO));
    // The compositor is destroyed before the lock.
    fixture.destroy_lock_manager();
    // This doesn't crash.
    drop(lock1.take());
    assert_eq!(1, fixture.num_releases.get());
    assert!(lock1.is_none());
}

/// Not in the C++ tests: the release callbacks run in the order of the locks,
/// and a lock that has timed out does not release again when it is dropped.
#[test]
fn release_callback_runs_once_per_lock() {
    let fixture = Fixture::new();
    let order = Rc::new(RefCell::new(Vec::new()));
    let client = new_client();

    let order_a = order.clone();
    let lock_a = fixture.lock_manager().get_compositor_lock(
        Some(&client.dyn_client),
        TimeDelta::from_millis(1),
        move || order_a.borrow_mut().push("a"),
    );
    let order_b = order.clone();
    let _lock_b = fixture.lock_manager().get_compositor_lock(
        Some(&client.dyn_client),
        TimeDelta::from_millis(5),
        move || order_b.borrow_mut().push("b"),
    );

    // The second lock does not extend the timeout, so both locks time out at
    // the first timeout.
    client.fake.expect_timed_out(2);
    fixture.fast_forward_by(TimeDelta::from_millis(1));
    assert_eq!(vec!["a", "b"], *order.borrow());
    assert!(!fixture.is_locked());

    drop(lock_a);
    assert_eq!(vec!["a", "b"], *order.borrow());
}
