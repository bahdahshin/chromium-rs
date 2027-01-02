// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `alive_checker_unittest.cc`.
//!
//! The C++ fixture runs the checker on a real thread and waits in wall-clock
//! time. These tests run it on a [`TaskQueue`] and advance the fake clock with
//! `fast_forward_by`, so the timing is exact. The margins of the C++ waits are
//! kept as the times that are advanced.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::mojo::public::mojom::base::battery_power_status::BatteryPowerStatus;
use services_device_s2::power_monitor_message_broadcaster::{
    PowerMonitorSource, PowerStateObserver, PowerSuspendObserver,
};

use super::*;

const K_CHECK_INTERVAL_MS: i64 = 10;
const K_TIMEOUT_MS: i64 = 50;

/// The power monitor of the tests. The test delivers the suspend and resume
/// notifications to the observers that are registered.
#[derive(Default)]
struct FakePowerMonitor {
    suspend_observers: RefCell<Vec<Rc<dyn PowerSuspendObserver>>>,
}

impl FakePowerMonitor {
    /// Delivers a suspend notification to every registered observer.
    fn suspend(&self) {
        let observers: Vec<_> = self.suspend_observers.borrow().clone();
        for observer in observers {
            observer.on_suspend();
        }
    }

    /// Delivers a resume notification to every registered observer.
    fn resume(&self) {
        let observers: Vec<_> = self.suspend_observers.borrow().clone();
        for observer in observers {
            observer.on_resume();
        }
    }
}

impl PowerMonitorSource for FakePowerMonitor {
    fn is_initialized(&self) -> bool {
        true
    }
    fn battery_power_status(&self) -> BatteryPowerStatus {
        BatteryPowerStatus::default()
    }
    fn add_power_state_observer(&self, _observer: Rc<dyn PowerStateObserver>) {}
    fn remove_power_state_observer(&self, _observer: &Rc<dyn PowerStateObserver>) {}
    fn add_power_suspend_observer(&self, observer: Rc<dyn PowerSuspendObserver>) {
        self.suspend_observers.borrow_mut().push(observer);
    }
    fn remove_power_suspend_observer(&self, observer: &Rc<dyn PowerSuspendObserver>) {
        self.suspend_observers
            .borrow_mut()
            .retain(|registered| !Rc::ptr_eq(registered, observer));
    }
}

/// The fixture: a queue, a checker, and the count of dead detections.
struct Fixture {
    queue: TaskQueue,
    monitor: Rc<FakePowerMonitor>,
    dead_count: Rc<Cell<usize>>,
    checker: Option<Rc<AliveChecker>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            monitor: Rc::new(FakePowerMonitor::default()),
            dead_count: Rc::new(Cell::new(0)),
            checker: None,
        }
    }

    /// `CreateAliveChecker`.
    fn create(&mut self, stop_at_first_alive_notification: bool, pause_check_during_suspend: bool) {
        let dead_count = Rc::clone(&self.dead_count);
        let monitor: Option<Rc<dyn PowerMonitorSource>> = if pause_check_during_suspend {
            Some(Rc::clone(&self.monitor) as Rc<dyn PowerMonitorSource>)
        } else {
            None
        };
        let checker = AliveChecker::new(
            self.queue.clone(),
            move || dead_count.set(dead_count.get() + 1),
            TimeDelta::from_millis(K_CHECK_INTERVAL_MS),
            TimeDelta::from_millis(K_TIMEOUT_MS),
            stop_at_first_alive_notification,
            pause_check_during_suspend,
            monitor,
        );
        self.checker = Some(Rc::new(checker));
    }

    fn checker(&self) -> &Rc<AliveChecker> {
        self.checker.as_ref().expect("the checker is created")
    }

    /// `StartAliveChecker`.
    fn start(&self) {
        self.checker().start();
    }

    /// Runs the queue for `millis`, which is the C++ wait with the timeout.
    fn run_for_millis(&self, millis: i64) {
        self.queue.fast_forward_by(TimeDelta::from_millis(millis));
    }

    /// The margin of the C++ waits: the timeout, the check interval, and 10 ms.
    fn detection_window_millis() -> i64 {
        K_TIMEOUT_MS + K_CHECK_INTERVAL_MS + 10
    }
}

/// `NotifyAliveMultipleTimes`. Notifies now, then posts itself `delay` later
/// with one less notification to come.
fn notify_alive_multiple_times(
    queue: &TaskQueue,
    checker: Rc<AliveChecker>,
    remaining_notifications: u32,
    delay: TimeDelta,
) {
    checker.notify_alive();
    if remaining_notifications > 1 {
        let next_queue = queue.clone();
        queue.post_delayed(delay, move || {
            notify_alive_multiple_times(&next_queue, checker, remaining_notifications - 1, delay)
        });
    }
}

// Starts the checker, does not send alive notifications, and runs until it
// detects dead. It detects only once.
#[test]
fn no_alive_notifications_detect_once() {
    let mut fixture = Fixture::new();
    fixture.create(false, false);
    fixture.start();
    assert_eq!(0, fixture.dead_count.get());
    fixture.run_for_millis(K_TIMEOUT_MS + K_CHECK_INTERVAL_MS);
    assert_eq!(1, fixture.dead_count.get());
    assert!(fixture.checker().detected_dead());
    // No second detection, even after the detection window.
    fixture.run_for_millis(Fixture::detection_window_millis());
    assert_eq!(1, fixture.dead_count.get());
    assert!(fixture.checker().detected_dead());
}

// Stops at the first alive notification. One notification means no dead
// detection.
#[test]
fn stop_at_first_alive_notification_do_notify() {
    let mut fixture = Fixture::new();
    fixture.create(true, false);
    fixture.start();
    fixture.checker().notify_alive();
    fixture.run_for_millis(Fixture::detection_window_millis());
    assert_eq!(0, fixture.dead_count.get());
    assert!(!fixture.checker().detected_dead());
}

// Stops at the first alive notification, with no notification, so it detects
// dead.
#[test]
fn stop_at_first_alive_notification_dont_notify() {
    let mut fixture = Fixture::new();
    fixture.create(true, false);
    fixture.start();
    fixture.run_for_millis(K_TIMEOUT_MS + K_CHECK_INTERVAL_MS);
    assert_eq!(1, fixture.dead_count.get());
    assert!(fixture.checker().detected_dead());
}

// Suspends before the start. No dead detection while suspended. After resume,
// detects dead.
#[test]
fn suspend_resume_start_between_suspend_and_resume() {
    let mut fixture = Fixture::new();
    fixture.create(false, true);
    fixture.monitor.suspend();
    fixture.start();
    fixture.run_for_millis(Fixture::detection_window_millis());
    assert_eq!(0, fixture.dead_count.get());
    assert!(!fixture.checker().detected_dead());

    fixture.monitor.resume();
    fixture.run_for_millis(K_TIMEOUT_MS + K_CHECK_INTERVAL_MS);
    assert_eq!(1, fixture.dead_count.get());
    assert!(fixture.checker().detected_dead());
}

// Stops at the first notification and pauses during suspend. A notification
// before the suspend means no dead detection through suspend and resume.
#[test]
fn suspend_resume_with_auto_stop_notify_before_suspend() {
    let mut fixture = Fixture::new();
    fixture.create(true, true);
    fixture.start();
    fixture.checker().notify_alive();
    fixture.run_for_millis(Fixture::detection_window_millis());
    assert_eq!(0, fixture.dead_count.get());

    fixture.monitor.suspend();
    fixture.run_for_millis(Fixture::detection_window_millis());
    assert_eq!(0, fixture.dead_count.get());

    fixture.monitor.resume();
    fixture.run_for_millis(Fixture::detection_window_millis());
    assert_eq!(0, fixture.dead_count.get());
}

// Stops at the first notification and pauses during suspend. A notification
// between suspend and resume means no dead detection.
#[test]
fn suspend_resume_with_auto_stop_notify_between_suspend_and_resume() {
    let mut fixture = Fixture::new();
    fixture.create(true, true);
    fixture.start();
    fixture.monitor.suspend();
    fixture.checker().notify_alive();
    fixture.run_for_millis(Fixture::detection_window_millis());
    assert_eq!(0, fixture.dead_count.get());

    fixture.monitor.resume();
    fixture.run_for_millis(Fixture::detection_window_millis());
    assert_eq!(0, fixture.dead_count.get());
}

// Stops at the first notification and pauses during suspend. A notification
// after resume means no dead detection.
#[test]
fn suspend_resume_with_auto_stop_notify_after_resume() {
    let mut fixture = Fixture::new();
    fixture.create(true, true);
    fixture.start();
    fixture.monitor.suspend();
    fixture.monitor.resume();
    fixture.checker().notify_alive();
    fixture.run_for_millis(Fixture::detection_window_millis());
    assert_eq!(0, fixture.dead_count.get());
}

// Stops at the first notification and pauses during suspend. With no
// notification, it detects dead after the resume, not during the suspend.
#[test]
fn suspend_resume_with_auto_stop_dont_notify() {
    let mut fixture = Fixture::new();
    fixture.create(true, true);
    fixture.start();
    fixture.monitor.suspend();
    fixture.run_for_millis(Fixture::detection_window_millis());
    assert_eq!(0, fixture.dead_count.get());
    assert!(!fixture.checker().detected_dead());

    fixture.monitor.resume();
    fixture.run_for_millis(K_TIMEOUT_MS + K_CHECK_INTERVAL_MS);
    assert_eq!(1, fixture.dead_count.get());
    assert!(fixture.checker().detected_dead());
}

// Notifies 6 times, 15 ms apart. The gaps are shorter than the timeout, so it
// stays alive. After the last notification it detects dead.
#[test]
fn continuous_notifications_stay_alive_then_detect_dead() {
    let mut fixture = Fixture::new();
    fixture.create(false, false);
    fixture.start();
    assert!(!fixture.checker().detected_dead());
    notify_alive_multiple_times(
        &fixture.queue,
        Rc::clone(fixture.checker()),
        6,
        TimeDelta::from_millis(15),
    );
    // The notifications are at 0, 15, 30, 45, 60 and 75 ms.
    fixture.run_for_millis(75);
    assert_eq!(0, fixture.dead_count.get());
    assert!(!fixture.checker().detected_dead());

    fixture.run_for_millis(K_TIMEOUT_MS + K_CHECK_INTERVAL_MS + 10 + 10);
    assert_eq!(1, fixture.dead_count.get());
    assert!(fixture.checker().detected_dead());
}

// The power observer factory is run in the constructor, and its suspend and
// resume callbacks are used.
#[test]
fn power_observer_factory_is_run_in_the_constructor() {
    let runs = Rc::new(Cell::new(0));
    let runs_in_factory = Rc::clone(&runs);
    let monitor = Rc::new(FakePowerMonitor::default());
    let factory_monitor = Rc::clone(&monitor) as Rc<dyn PowerMonitorSource>;
    let dead_count = Rc::new(Cell::new(0));
    let dead_in_callback = Rc::clone(&dead_count);
    let checker = AliveChecker::with_power_observer_factory(
        TaskQueue::default(),
        move || dead_in_callback.set(dead_in_callback.get() + 1),
        TimeDelta::from_millis(K_CHECK_INTERVAL_MS),
        TimeDelta::from_millis(K_TIMEOUT_MS),
        false,
        Box::new(move |suspend, resume| {
            runs_in_factory.set(runs_in_factory.get() + 1);
            PowerObserverHelper::new(factory_monitor, suspend, resume)
        }),
    );
    assert_eq!(1, runs.get());
    drop(checker);
    assert_eq!(0, dead_count.get());
}

// Not ported: the C++ test blocks the checker's thread for 60 ms, with a task
// that it cannot interrupt, so that a timer tick cannot run. This port runs the
// checks on a single-threaded `TaskQueue`, which cannot block its own timer.
