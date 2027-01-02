// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `service_worker_startup_deferral.rs`: the TESTs of
//! `service_worker_startup_deferral_unittest.cc` that are about the deferral
//! itself. The C++ tests drive the deferral through
//! `ChromeExtensionsBrowserClient`, which is in no slice, so each of them calls
//! the deferral directly. See the crate documentation for the tests that are
//! not ported.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

use crate::service_worker_startup_deferral::{
    DeferralWebContents, ServiceWorkerStartupDeferral, StartupDeferralObserver,
};

/// A stand-in for `content::WebContents` with the paint and destruction of a
/// `WebContentsTester`.
#[derive(Default)]
struct FakeWebContents {
    being_destroyed: Cell<bool>,
    completed_paint: Cell<bool>,
    observer: RefCell<Option<Weak<dyn StartupDeferralObserver>>>,
}

impl FakeWebContents {
    /// The observer that is set, if it is still alive. The `RefCell` is not
    /// borrowed while the observer runs, as the deferral can change it then.
    fn observer(&self) -> Option<Rc<dyn StartupDeferralObserver>> {
        self.observer.borrow().as_ref().and_then(Weak::upgrade)
    }

    fn has_observer(&self) -> bool {
        self.observer().is_some()
    }

    /// `WebContentsTester::TestDidFirstVisuallyNonEmptyPaint()`.
    fn test_did_first_visually_non_empty_paint(&self) {
        self.completed_paint.set(true);
        if let Some(observer) = self.observer() {
            observer.did_first_visually_non_empty_paint();
        }
    }

    /// `DeleteContents()`: the contents are destroyed.
    fn delete_contents(&self) {
        self.being_destroyed.set(true);
        if let Some(observer) = self.observer() {
            observer.web_contents_destroyed();
        }
    }
}

impl DeferralWebContents for FakeWebContents {
    fn is_being_destroyed(&self) -> bool {
        self.being_destroyed.get()
    }

    fn completed_first_visually_non_empty_paint(&self) -> bool {
        self.completed_paint.get()
    }

    fn set_observer(&self, observer: Option<Weak<dyn StartupDeferralObserver>>) {
        *self.observer.borrow_mut() = observer;
    }
}

fn counter_callback(count: &Rc<Cell<i32>>) -> impl FnOnce() + 'static {
    let count = Rc::clone(count);
    move || count.set(count.get() + 1)
}

#[test]
fn deferral_state_transitions_and_callbacks() {
    let queue = TaskQueue::default();
    let contents = Rc::new(FakeWebContents::default());
    let deferral: ServiceWorkerStartupDeferral<FakeWebContents> =
        ServiceWorkerStartupDeferral::new(queue.clone(), TimeDelta::from_secs(2));
    assert!(deferral.is_deferring());

    let active_count = Rc::new(Cell::new(0));
    let cancelled_count = Rc::new(Cell::new(0));
    let active_sub = deferral.register_callback(counter_callback(&active_count));
    let cancelled_sub = deferral.register_callback(counter_callback(&cancelled_count));
    drop(cancelled_sub);

    // Passing nothing completes deferral at once. The callbacks run later.
    deferral.monitor_web_contents(None);
    assert!(!deferral.is_deferring());
    assert_eq!(active_count.get(), 0);
    queue.run_until_idle();
    assert_eq!(active_count.get(), 1);
    assert_eq!(cancelled_count.get(), 0);

    // Monitoring after completion does nothing.
    deferral.monitor_web_contents(Some(&contents));
    assert!(!deferral.is_deferring());
    assert!(!contents.has_observer());
    drop(active_sub);
}

#[test]
#[should_panic(expected = "CHECK(timeout_.is_positive())")]
fn non_positive_timeout_does_not_arm_deferral() {
    let _deferral: ServiceWorkerStartupDeferral<FakeWebContents> =
        ServiceWorkerStartupDeferral::new(TaskQueue::default(), TimeDelta::from_micros(0));
}

#[test]
#[should_panic(expected = "CHECK(timeout_.is_positive())")]
fn negative_timeout_does_not_arm_deferral() {
    let _deferral: ServiceWorkerStartupDeferral<FakeWebContents> =
        ServiceWorkerStartupDeferral::new(TaskQueue::default(), TimeDelta::from_secs(-1));
}

#[test]
fn timeout_before_monitoring_completes_deferral_and_makes_monitor_no_op() {
    let queue = TaskQueue::default();
    let contents = Rc::new(FakeWebContents::default());
    let deferral: ServiceWorkerStartupDeferral<FakeWebContents> =
        ServiceWorkerStartupDeferral::new(queue.clone(), TimeDelta::from_millis(500));
    assert!(deferral.is_deferring());

    let callback_count = Rc::new(Cell::new(0));
    let sub = deferral.register_callback(counter_callback(&callback_count));

    queue.fast_forward_by(TimeDelta::from_millis(499));
    assert!(deferral.is_deferring());
    assert_eq!(callback_count.get(), 0);

    queue.fast_forward_by(TimeDelta::from_millis(1));
    assert!(!deferral.is_deferring());
    queue.run_until_idle();
    assert_eq!(callback_count.get(), 1);

    // Subsequent monitoring after early timeout is a safe no-op.
    deferral.monitor_web_contents(Some(&contents));
    assert!(!deferral.is_deferring());
    assert!(!contents.has_observer());
    drop(sub);
}

#[test]
fn first_visually_non_empty_paint_completes_deferral() {
    let queue = TaskQueue::default();
    let contents = Rc::new(FakeWebContents::default());
    let other = Rc::new(FakeWebContents::default());
    let deferral: ServiceWorkerStartupDeferral<FakeWebContents> =
        ServiceWorkerStartupDeferral::new(queue.clone(), TimeDelta::from_secs(2));
    deferral.monitor_web_contents(Some(&contents));
    assert!(deferral.is_deferring());
    assert!(contents.has_observer());

    // Subsequent monitoring calls while already observing `contents` are
    // ignored rather than switching targets or completing early on nothing.
    deferral.monitor_web_contents(None);
    deferral.monitor_web_contents(Some(&other));
    assert!(deferral.is_deferring());
    assert!(!other.has_observer());

    let callback_count = Rc::new(Cell::new(0));
    let sub = deferral.register_callback(counter_callback(&callback_count));
    contents.test_did_first_visually_non_empty_paint();
    assert!(!deferral.is_deferring());
    assert!(!contents.has_observer());
    queue.run_until_idle();
    assert_eq!(callback_count.get(), 1);
    drop(sub);
}

#[test]
fn already_painted_web_contents_completes_immediately() {
    let contents = Rc::new(FakeWebContents::default());
    contents.test_did_first_visually_non_empty_paint();
    assert!(contents.completed_first_visually_non_empty_paint());

    let deferral: ServiceWorkerStartupDeferral<FakeWebContents> =
        ServiceWorkerStartupDeferral::new(TaskQueue::default(), TimeDelta::from_secs(2));
    deferral.monitor_web_contents(Some(&contents));
    assert!(!deferral.is_deferring());
    assert!(!contents.has_observer());
}

#[test]
fn web_contents_destruction_completes_deferral() {
    let contents = Rc::new(FakeWebContents::default());
    let deferral: ServiceWorkerStartupDeferral<FakeWebContents> =
        ServiceWorkerStartupDeferral::new(TaskQueue::default(), TimeDelta::from_secs(2));
    deferral.monitor_web_contents(Some(&contents));
    assert!(deferral.is_deferring());

    contents.delete_contents();
    assert!(!deferral.is_deferring());
    assert!(!contents.has_observer());
}

#[test]
fn configurable_timeout_completes_deferral_and_notifies_callbacks() {
    let queue = TaskQueue::default();
    let contents = Rc::new(FakeWebContents::default());
    let deferral: ServiceWorkerStartupDeferral<FakeWebContents> =
        ServiceWorkerStartupDeferral::new(queue.clone(), TimeDelta::from_millis(500));
    deferral.monitor_web_contents(Some(&contents));
    assert!(deferral.is_deferring());

    let callback_count = Rc::new(Cell::new(0));
    let sub = deferral.register_callback(counter_callback(&callback_count));

    queue.fast_forward_by(TimeDelta::from_millis(499));
    assert!(deferral.is_deferring());
    assert_eq!(callback_count.get(), 0);

    queue.fast_forward_by(TimeDelta::from_millis(1));
    assert!(!deferral.is_deferring());
    queue.run_until_idle();
    assert_eq!(callback_count.get(), 1);
    drop(sub);
}

#[test]
fn monitoring_restarts_failsafe_timeout() {
    let queue = TaskQueue::default();
    let contents = Rc::new(FakeWebContents::default());
    let deferral: ServiceWorkerStartupDeferral<FakeWebContents> =
        ServiceWorkerStartupDeferral::new(queue.clone(), TimeDelta::from_millis(500));
    queue.fast_forward_by(TimeDelta::from_millis(400));
    deferral.monitor_web_contents(Some(&contents));

    // The pre-monitoring timer would have fired at 500ms.
    queue.fast_forward_by(TimeDelta::from_millis(499));
    assert!(deferral.is_deferring());
    queue.fast_forward_by(TimeDelta::from_millis(1));
    assert!(!deferral.is_deferring());
}

#[test]
fn dropping_deferral_disarms_it_without_notifying() {
    let queue = TaskQueue::default();
    let contents = Rc::new(FakeWebContents::default());
    let deferral: ServiceWorkerStartupDeferral<FakeWebContents> =
        ServiceWorkerStartupDeferral::new(queue.clone(), TimeDelta::from_secs(2));
    deferral.monitor_web_contents(Some(&contents));

    let callback_count = Rc::new(Cell::new(0));
    let sub = deferral.register_callback(counter_callback(&callback_count));

    // The owner drops the deferral at teardown.
    drop(deferral);
    assert!(!contents.has_observer());
    queue.fast_forward_by(TimeDelta::from_secs(2));
    queue.run_until_idle();
    assert_eq!(callback_count.get(), 0);
    drop(sub);
}

#[test]
fn teardown_during_callback_notification_is_safe() {
    let queue = TaskQueue::default();
    let slot: Rc<RefCell<Option<ServiceWorkerStartupDeferral<FakeWebContents>>>> =
        Rc::new(RefCell::new(Some(ServiceWorkerStartupDeferral::new(
            queue.clone(),
            TimeDelta::from_secs(2),
        ))));

    // The first callback drops the deferral, as the client's teardown does.
    let teardown_slot = Rc::clone(&slot);
    let teardown_sub = {
        let guard = slot.borrow();
        guard
            .as_ref()
            .expect("the deferral is set")
            .register_callback(move || {
                let taken = teardown_slot.borrow_mut().take();
                drop(taken);
            })
    };
    let second_count = Rc::new(Cell::new(0));
    let second_sub = {
        let guard = slot.borrow();
        guard
            .as_ref()
            .expect("the deferral is set")
            .register_callback(counter_callback(&second_count))
    };

    slot.borrow()
        .as_ref()
        .expect("the deferral is set")
        .monitor_web_contents(None);
    queue.run_until_idle();
    assert!(slot.borrow().is_none());
    // The second callback still runs, as in the C++ notification.
    assert_eq!(second_count.get(), 1);
    drop(teardown_sub);
    drop(second_sub);
}
