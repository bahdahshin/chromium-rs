// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `navigation_monitor_impl`, on a [`TaskQueue`] with mock time.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_download_s1::config::DEFAULT_NAVIGATION_TIMEOUT_DELAY;
use components_signin_s13::navigation_monitor::{NavigationMonitor, NavigationMonitorObserver};

use super::*;

/// `TestNavigationMonitorObserver`.
struct TestObserver {
    queue: TaskQueue,
    monitor: Rc<NavigationMonitorImpl>,
    navigation_in_progress: Cell<bool>,
    navigation_completed_count: Cell<i32>,
}

impl TestObserver {
    fn verify_navigation_state(&self, expected: bool) {
        assert_eq!(expected, self.navigation_in_progress.get());
    }

    /// `VerifyNavigationStateAt`: checks the state `millis` from now.
    fn verify_navigation_state_at(self: &Rc<Self>, expected: bool, millis: i64) {
        let observer = Rc::clone(self);
        self.queue
            .post_delayed(TimeDelta::from_millis(millis), move || {
                observer.verify_navigation_state(expected);
            });
    }

    fn navigation_completed_count(&self) -> i32 {
        self.navigation_completed_count.get()
    }
}

impl NavigationMonitorObserver for TestObserver {
    fn on_navigation_event(&self) {
        self.navigation_in_progress
            .set(self.monitor.is_navigation_in_progress());
    }

    fn on_navigation_completed(&self) {
        self.navigation_completed_count
            .set(self.navigation_completed_count.get() + 1);
    }
}

struct Fixture {
    queue: TaskQueue,
    monitor: Rc<NavigationMonitorImpl>,
    observer: Rc<TestObserver>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let monitor = NavigationMonitorImpl::new(queue.clone());
        let observer = Rc::new(TestObserver {
            queue: queue.clone(),
            monitor: Rc::clone(&monitor),
            navigation_in_progress: Cell::new(false),
            navigation_completed_count: Cell::new(0),
        });
        monitor.configure(TimeDelta::from_millis(20), TimeDelta::from_millis(200));
        Self {
            queue,
            monitor,
            observer,
        }
    }

    /// `navigation_monitor_->SetObserver(observer_.get())`.
    fn set_observer(&self) {
        let weak: Weak<TestObserver> = Rc::downgrade(&self.observer);
        let observer: Weak<dyn NavigationMonitorObserver> = weak;
        self.monitor.set_observer(Some(observer));
    }

    /// `WaitUntilDone`: runs the tasks until none is left.
    fn wait_until_done(&self) {
        self.queue.fast_forward_by(TimeDelta::from_secs(3600));
    }

    fn send_navigation_event_at(&self, event: NavigationEvent, millis: i64) {
        let monitor = Rc::clone(&self.monitor);
        self.queue
            .post_delayed(TimeDelta::from_millis(millis), move || {
                monitor.on_navigation_event(event);
            });
    }
}

/// The observer for the tests that use the fixture's observer.
fn observer_of(fixture: &Fixture) -> Rc<TestObserver> {
    Rc::clone(&fixture.observer)
}

#[test]
fn no_observer() {
    let fixture = Fixture::new();
    fixture.send_navigation_event_at(NavigationEvent::StartNavigation, 5);
    let observer = observer_of(&fixture);
    observer.verify_navigation_state_at(false, 0);
    observer.verify_navigation_state_at(false, 10);
    observer.verify_navigation_state_at(false, 100);
    fixture.wait_until_done();
}

#[test]
fn navigation_timeout() {
    let fixture = Fixture::new();
    fixture.set_observer();
    fixture.send_navigation_event_at(NavigationEvent::StartNavigation, 5);
    let observer = observer_of(&fixture);
    observer.verify_navigation_state_at(false, 0);
    observer.verify_navigation_state_at(true, 10);
    observer.verify_navigation_state_at(true, 50);
    observer.verify_navigation_state_at(true, 190);
    observer.verify_navigation_state_at(false, 210);
    observer.verify_navigation_state_at(false, 300);
    fixture.wait_until_done();
}

#[test]
fn unexpected_navigation_end_calls() {
    let fixture = Fixture::new();
    fixture.set_observer();
    fixture.send_navigation_event_at(NavigationEvent::NavigationComplete, 5);
    fixture.send_navigation_event_at(NavigationEvent::NavigationComplete, 10);
    let observer = observer_of(&fixture);
    observer.verify_navigation_state_at(false, 0);
    observer.verify_navigation_state_at(false, 7);
    observer.verify_navigation_state_at(false, 15);
    observer.verify_navigation_state_at(false, 50);
    observer.verify_navigation_state_at(false, 300);
    fixture.wait_until_done();
}

#[test]
fn overlapping_navigations() {
    let fixture = Fixture::new();
    fixture.set_observer();
    fixture.send_navigation_event_at(NavigationEvent::StartNavigation, 5);
    fixture.send_navigation_event_at(NavigationEvent::StartNavigation, 27);
    fixture.send_navigation_event_at(NavigationEvent::NavigationComplete, 50);
    fixture.send_navigation_event_at(NavigationEvent::NavigationComplete, 55);
    let observer = observer_of(&fixture);
    observer.verify_navigation_state_at(false, 0);
    observer.verify_navigation_state_at(true, 20);
    observer.verify_navigation_state_at(true, 40);
    observer.verify_navigation_state_at(true, 60);
    observer.verify_navigation_state_at(false, 80);
    observer.verify_navigation_state_at(false, 300);
    fixture.wait_until_done();
}

#[test]
fn two_navigations_shortly_one_after_another() {
    let fixture = Fixture::new();
    fixture.set_observer();
    fixture.send_navigation_event_at(NavigationEvent::StartNavigation, 5);
    fixture.send_navigation_event_at(NavigationEvent::NavigationComplete, 10);
    fixture.send_navigation_event_at(NavigationEvent::StartNavigation, 27);
    fixture.send_navigation_event_at(NavigationEvent::NavigationComplete, 50);
    let observer = observer_of(&fixture);
    observer.verify_navigation_state_at(false, 0);
    observer.verify_navigation_state_at(true, 7);
    observer.verify_navigation_state_at(true, 20);
    observer.verify_navigation_state_at(true, 40);
    observer.verify_navigation_state_at(true, 60);
    observer.verify_navigation_state_at(false, 80);
    observer.verify_navigation_state_at(false, 300);
    fixture.wait_until_done();
}

#[test]
fn navigation_spaced_apart_long_time() {
    let fixture = Fixture::new();
    fixture.set_observer();
    fixture.send_navigation_event_at(NavigationEvent::StartNavigation, 5);
    fixture.send_navigation_event_at(NavigationEvent::NavigationComplete, 10);
    fixture.send_navigation_event_at(NavigationEvent::StartNavigation, 60);
    fixture.send_navigation_event_at(NavigationEvent::NavigationComplete, 70);
    let observer = observer_of(&fixture);
    observer.verify_navigation_state_at(false, 0);
    observer.verify_navigation_state_at(true, 7);
    observer.verify_navigation_state_at(true, 15);
    observer.verify_navigation_state_at(false, 40);
    observer.verify_navigation_state_at(true, 65);
    observer.verify_navigation_state_at(true, 80);
    observer.verify_navigation_state_at(false, 100);
    fixture.wait_until_done();
}

#[test]
fn navigation_started_before_configure() {
    let fixture = Fixture::new();
    let unconfigured_monitor = NavigationMonitorImpl::new(fixture.queue.clone());
    unconfigured_monitor.on_navigation_event(NavigationEvent::StartNavigation);
    fixture.queue.run_until_idle();
    assert!(unconfigured_monitor.is_navigation_in_progress());
    fixture
        .queue
        .fast_forward_by(DEFAULT_NAVIGATION_TIMEOUT_DELAY);
    assert!(!unconfigured_monitor.is_navigation_in_progress());
}

#[test]
fn on_navigation_completed_fires_immediately_when_last_navigation_ends() {
    let fixture = Fixture::new();
    fixture.set_observer();
    fixture
        .monitor
        .on_navigation_event(NavigationEvent::StartNavigation);
    fixture
        .monitor
        .on_navigation_event(NavigationEvent::StartNavigation);
    fixture
        .monitor
        .on_navigation_event(NavigationEvent::NavigationComplete);
    assert_eq!(0, fixture.observer.navigation_completed_count());
    fixture
        .monitor
        .on_navigation_event(NavigationEvent::NavigationComplete);
    assert_eq!(1, fixture.observer.navigation_completed_count());
    assert!(!fixture.monitor.is_navigation_in_progress());
}

#[test]
fn shutdown_invalidates_weak_ptr() {
    let fixture = Fixture::new();
    let weak_monitor: Weak<dyn NavigationMonitor> = fixture.monitor.weak_anchor();
    assert!(weak_monitor.upgrade().is_some());
    fixture.monitor.shutdown();
    assert!(weak_monitor.upgrade().is_none());
}
