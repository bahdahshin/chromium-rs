// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `one_time_permissions_condition_tracker_unittest.cc`.
//!
//! The C++ `StrictMock` of the callback is a list of the origins that the
//! callback received. Each step checks the list, so a call that is not
//! expected fails, and an expected call that does not come fails too.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use url_parse_s1::{gurl, Url};
use url_s3::origin::Origin;

use crate::one_time_permissions_condition_tracker::{
    Factory, OnAllReferencesReleased, OneTimePermissionsConditionTracker,
};

const DELAY: TimeDelta = TimeDelta::from_secs(10);

fn origin(spec: &str) -> Origin {
    Origin::create(&Url::default(), &gurl(spec))
}

/// The origins that the callback received, in order.
type Calls = Rc<RefCell<Vec<Origin>>>;

fn recording_callback(calls: &Calls) -> OnAllReferencesReleased {
    let calls = Rc::clone(calls);
    Rc::new(move |origin: &Origin| calls.borrow_mut().push(origin.clone()))
}

struct Fixture {
    queue: TaskQueue,
    calls: Calls,
    origin_a: Origin,
    origin_b: Origin,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            calls: Rc::new(RefCell::new(Vec::new())),
            origin_a: origin("https://a.com"),
            origin_b: origin("https://b.com"),
        }
    }

    fn factory(&self, delay: TimeDelta) -> Factory {
        Factory::new(recording_callback(&self.calls), delay, self.queue.clone())
    }

    fn fast_forward(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }

    fn calls(&self) -> Vec<Origin> {
        self.calls.borrow().clone()
    }
}

#[test]
fn destruction_callback_invoked_on_release() {
    let destructions = Rc::new(Cell::new(0));
    let counter = Rc::clone(&destructions);
    let tracker = OneTimePermissionsConditionTracker::new(Some(Box::new(move || {
        counter.set(counter.get() + 1);
    })));
    let second_ref = Rc::clone(&tracker);
    drop(tracker);
    assert_eq!(destructions.get(), 0);
    drop(second_ref);
    assert_eq!(destructions.get(), 1);
}

#[test]
fn null_callback_on_destruction_does_not_crash() {
    let tracker = OneTimePermissionsConditionTracker::new(None);
    drop(tracker);
}

#[test]
fn single_reference_zero_delay() {
    let fixture = Fixture::new();
    let factory = fixture.factory(TimeDelta::from_secs(0));
    let tracker = factory.new_tracker(&fixture.origin_a);
    drop(tracker);

    // The callback should not be invoked synchronously, but on the task runner.
    assert!(fixture.calls().is_empty());
    fixture.queue.run_until_idle();
    assert_eq!(fixture.calls(), vec![fixture.origin_a.clone()]);
}

#[test]
fn single_reference_with_delay() {
    let fixture = Fixture::new();
    let factory = fixture.factory(DELAY);
    let tracker = factory.new_tracker(&fixture.origin_a);
    drop(tracker);

    fixture.fast_forward(TimeDelta::from_millis(5000));
    assert!(fixture.calls().is_empty());
    fixture.fast_forward(TimeDelta::from_millis(5000));
    assert_eq!(fixture.calls(), vec![fixture.origin_a.clone()]);
}

#[test]
fn multiple_references_to_same_origin_share_tracker() {
    let fixture = Fixture::new();
    let factory = fixture.factory(DELAY);
    let tracker1 = factory.new_tracker(&fixture.origin_a);
    let tracker2 = factory.new_tracker(&fixture.origin_a);
    assert!(Rc::ptr_eq(&tracker1, &tracker2));

    drop(tracker1);
    // Timer should not start while tracker2 is still alive.
    fixture.fast_forward(TimeDelta::from_secs(20));
    assert!(fixture.calls().is_empty());

    drop(tracker2);
    fixture.fast_forward(TimeDelta::from_millis(5000));
    assert!(fixture.calls().is_empty());
    fixture.fast_forward(TimeDelta::from_millis(5000));
    assert_eq!(fixture.calls(), vec![fixture.origin_a.clone()]);
}

#[test]
fn renew_reference_before_timer_expires_cancels_timer() {
    let fixture = Fixture::new();
    let factory = fixture.factory(DELAY);
    let tracker1 = factory.new_tracker(&fixture.origin_a);
    drop(tracker1);

    // Half of the delay passes.
    fixture.fast_forward(TimeDelta::from_millis(5000));

    // Acquire a new reference for the same origin. This should cancel the
    // pending timer.
    let tracker2 = factory.new_tracker(&fixture.origin_a);

    // Fast-forward past the original expiration time. Callback should not be
    // invoked.
    fixture.fast_forward(DELAY);
    assert!(fixture.calls().is_empty());

    // Now release tracker2. A new timer should start.
    drop(tracker2);
    fixture.fast_forward(TimeDelta::from_millis(5000));
    assert!(fixture.calls().is_empty());
    fixture.fast_forward(TimeDelta::from_millis(5000));
    assert_eq!(fixture.calls(), vec![fixture.origin_a.clone()]);
}

#[test]
fn multiple_origins_tracked_independently() {
    let fixture = Fixture::new();
    let factory = fixture.factory(DELAY);
    let tracker_a = factory.new_tracker(&fixture.origin_a);
    let tracker_b = factory.new_tracker(&fixture.origin_b);
    assert!(!Rc::ptr_eq(&tracker_a, &tracker_b));

    drop(tracker_a);
    // After kDelay, only origin A should be notified.
    fixture.fast_forward(DELAY);
    assert_eq!(fixture.calls(), vec![fixture.origin_a.clone()]);

    drop(tracker_b);
    // After kDelay, origin B should be notified.
    fixture.fast_forward(DELAY);
    assert_eq!(
        fixture.calls(),
        vec![fixture.origin_a.clone(), fixture.origin_b.clone()]
    );
}

#[test]
fn factory_destruction_cancels_pending_timers() {
    let fixture = Fixture::new();
    let factory = fixture.factory(DELAY);
    let tracker = factory.new_tracker(&fixture.origin_a);
    drop(tracker);

    // Destroy the factory while the timer is running.
    drop(factory);

    // Callback should not be invoked even after delay passes.
    fixture.fast_forward(DELAY);
    assert!(fixture.calls().is_empty());
}

#[test]
fn factory_destruction_while_reference_alive_does_not_crash() {
    let fixture = Fixture::new();
    let factory = fixture.factory(DELAY);
    let tracker = factory.new_tracker(&fixture.origin_a);

    // Destroy the factory first.
    drop(factory);

    // Releasing the tracker afterward should not crash or invoke the callback.
    drop(tracker);
    fixture.fast_forward(DELAY);
    assert!(fixture.calls().is_empty());
}

#[test]
fn recreate_tracker_after_timer_expires() {
    let fixture = Fixture::new();
    let factory = fixture.factory(DELAY);
    let tracker = factory.new_tracker(&fixture.origin_a);
    drop(tracker);
    fixture.fast_forward(DELAY);
    assert_eq!(fixture.calls(), vec![fixture.origin_a.clone()]);

    // Create a new tracker for the same origin after the previous one expired.
    let tracker = factory.new_tracker(&fixture.origin_a);
    drop(tracker);
    fixture.fast_forward(DELAY);
    assert_eq!(
        fixture.calls(),
        vec![fixture.origin_a.clone(), fixture.origin_a.clone()]
    );
}

#[test]
fn recreate_tracker_in_callback() {
    // The callback takes a new tracker of the same origin, once, and stores it.
    let fixture = Fixture::new();
    let slot: Rc<RefCell<Option<Rc<OneTimePermissionsConditionTracker>>>> =
        Rc::new(RefCell::new(None));
    let handle_slot: Rc<
        RefCell<Option<crate::one_time_permissions_condition_tracker::FactoryHandle>>,
    > = Rc::new(RefCell::new(None));
    let recreate = Rc::new(Cell::new(true));
    let callback: OnAllReferencesReleased = {
        let calls = Rc::clone(&fixture.calls);
        let slot = Rc::clone(&slot);
        let handle_slot = Rc::clone(&handle_slot);
        let recreate = Rc::clone(&recreate);
        Rc::new(move |origin: &Origin| {
            calls.borrow_mut().push(origin.clone());
            if recreate.replace(false) {
                let handle = handle_slot.borrow().clone().expect("the factory exists");
                *slot.borrow_mut() = handle.new_tracker(origin);
            }
        })
    };
    let factory = Factory::new(callback, DELAY, fixture.queue.clone());
    *handle_slot.borrow_mut() = Some(factory.handle());

    let tracker = factory.new_tracker(&fixture.origin_a);
    drop(tracker);
    fixture.fast_forward(DELAY);
    assert_eq!(fixture.calls(), vec![fixture.origin_a.clone()]);

    let tracker = slot
        .borrow_mut()
        .take()
        .expect("the callback made a tracker");
    drop(tracker);
    fixture.fast_forward(DELAY);
    assert_eq!(
        fixture.calls(),
        vec![fixture.origin_a.clone(), fixture.origin_a.clone()]
    );
}

#[test]
fn set_task_runner_for_testing() {
    let fixture = Fixture::new();
    let factory = fixture.factory(DELAY);
    factory.set_task_runner_for_testing(fixture.queue.clone());
    let tracker = factory.new_tracker(&fixture.origin_a);
    drop(tracker);
    fixture.fast_forward(DELAY);
    assert_eq!(fixture.calls(), vec![fixture.origin_a.clone()]);
}
