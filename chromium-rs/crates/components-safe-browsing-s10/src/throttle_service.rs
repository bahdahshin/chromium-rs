// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/throttle/throttle_service.{h,cc}`.
//!
//! The C++ `ThrottleInstance` and `RecordCpuRestrictionDisabledUMA` are virtual
//! and pure or overridden by a subclass. Here they are the
//! [`ThrottleTarget`] trait, which the caller gives to [`ThrottleService::new`].
//! The C++ `TimeTicks::Now()` is read from the [`Clock`] given to `new`.

use super::throttle_observer::{
    ObserverStateChangedCallback, ThrottleObserver, ThrottleObserverBase,
};
use chromium_base::observers::ObserverList;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use std::any::Any;
use std::cell::{Cell, Ref, RefCell};
use std::rc::{Rc, Weak};

/// `ThrottleService::ServiceObserver`.
pub trait ThrottleServiceObserver {
    /// Notifies that throttling has been changed. `throttled` is true if the
    /// target is now throttled.
    fn on_throttle(&self, throttled: bool);
}

/// The target that a [`ThrottleService`] throttles: the C++ derived class's
/// `ThrottleInstance` and `RecordCpuRestrictionDisabledUMA`.
pub trait ThrottleTarget {
    /// Called whenever the target should be throttled or unthrottled.
    fn throttle_instance(&self, should_throttle: bool);

    /// Called on every change of the effective observer, with the name of the
    /// previously effective observer and how long it was effective. The default
    /// records nothing.
    fn record_cpu_restriction_disabled_uma(&self, _observer_name: &str, _delta: TimeDelta) {}
}

/// `ThrottleService`.
pub struct ThrottleService {
    self_weak: Weak<ThrottleService>,
    // The browser context. The C++ pointer is not owned here.
    context: Weak<dyn Any>,
    target: Rc<dyn ThrottleTarget>,
    clock: Rc<dyn Clock>,
    observers: RefCell<Vec<Rc<dyn ThrottleObserver>>>,
    service_observers: ObserverList<dyn ThrottleServiceObserver>,
    // True when the target should be throttled. `None` until an observer has
    // changed for the first time, so that `ThrottleInstance` is always called then.
    should_throttle: Cell<Option<bool>>,
    // The effective observer and its name. The name is kept so that the UMA can
    // be recorded after the observer is gone.
    last_effective_observer: RefCell<Option<Weak<dyn ThrottleObserver>>>,
    last_effective_name: RefCell<Option<String>>,
    last_throttle_transition: Cell<TimeTicks>,
}

impl ThrottleService {
    /// `ThrottleService(content::BrowserContext* context)`, with the target and
    /// the clock.
    pub fn new(
        context: &Rc<dyn Any>,
        target: Rc<dyn ThrottleTarget>,
        clock: Rc<dyn Clock>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            context: Rc::downgrade(context),
            target,
            clock,
            observers: RefCell::new(Vec::new()),
            service_observers: ObserverList::default(),
            should_throttle: Cell::new(None),
            last_effective_observer: RefCell::new(None),
            last_effective_name: RefCell::new(None),
            last_throttle_transition: Cell::new(TimeTicks::default()),
        })
    }

    /// `AddServiceObserver`.
    pub fn add_service_observer(&self, observer: &Rc<dyn ThrottleServiceObserver>) {
        self.service_observers.add(observer);
    }

    /// `RemoveServiceObserver`.
    pub fn remove_service_observer(&self, observer: &Rc<dyn ThrottleServiceObserver>) {
        self.service_observers.remove(observer);
    }

    /// `GetObserverByName`: the observer whose name is `name`, or `None`.
    pub fn get_observer_by_name(&self, name: &str) -> Option<Rc<dyn ThrottleObserver>> {
        self.observers
            .borrow()
            .iter()
            .find(|observer| observer.name() == name)
            .cloned()
    }

    /// `should_throttle()`. Before the first change the target is throttled,
    /// which is the safer choice for Chrome.
    pub fn should_throttle(&self) -> bool {
        self.should_throttle.get().unwrap_or(true)
    }

    /// `observers()`, as the protected accessor.
    pub fn observers(&self) -> Ref<'_, Vec<Rc<dyn ThrottleObserver>>> {
        self.observers.borrow()
    }

    /// `observers_for_testing()`.
    pub fn observers_for_testing(&self) -> Ref<'_, Vec<Rc<dyn ThrottleObserver>>> {
        self.observers.borrow()
    }

    /// `context()`, as the protected accessor. `None` once the context is gone.
    pub fn context(&self) -> Option<Rc<dyn Any>> {
        self.context.upgrade()
    }

    /// `AddObserver(std::unique_ptr<ThrottleObserver>)`, as the protected
    /// method. Observers added here are started by `start_observers`.
    pub fn add_observer(&self, observer: Rc<dyn ThrottleObserver>) {
        self.observers.borrow_mut().push(observer);
    }

    /// `StartObservers`: calls `start_observing` on every observer, with a
    /// callback that reaches this service through a weak reference.
    pub fn start_observers(&self) {
        let weak = self.self_weak.clone();
        let callback: ObserverStateChangedCallback =
            Rc::new(move |changed: &ThrottleObserverBase| {
                if let Some(service) = weak.upgrade() {
                    service.on_observer_state_changed(Some(changed.name()));
                }
            });
        // Clone the list, so that observers can be changed while they start.
        let observers = self.observers.borrow().clone();
        for observer in &observers {
            observer.start_observing(self.context.clone(), Rc::clone(&callback));
        }
    }

    /// `StopObservers`: calls `stop_observing` on every observer.
    pub fn stop_observers(&self) {
        let observers = self.observers.borrow().clone();
        for observer in &observers {
            observer.stop_observing();
        }
    }

    /// `OnObserverStateChanged`. `changed` is the name of the observer whose
    /// state changed, or `None` when it is not known (only for logging).
    ///
    /// Finds the effective observer, records the UMA of the change of effective
    /// observer, and throttles the target if the result changed.
    pub fn on_observer_state_changed(&self, changed: Option<&str>) {
        let _ = changed;
        // Clone the list, so that no borrow is held while the target or the
        // service observers run.
        let observers = self.observers.borrow().clone();
        let mut effective: Option<Rc<dyn ThrottleObserver>> = None;
        let mut should_throttle = true;

        // Check if there is an enforcing observer.
        for observer in &observers {
            if !observer.enforced() {
                continue;
            }
            should_throttle = !observer.active();
            effective = Some(Rc::clone(observer));
            break;
        }
        if effective.is_none() {
            // No enforcing observer. Check if there are one (or more) active
            // observers. The first one is the effective observer.
            for observer in &observers {
                if !observer.active() {
                    continue;
                }
                should_throttle = false;
                if effective.is_none() {
                    effective = Some(Rc::clone(observer));
                }
            }
        }

        let now = self.clock.now_ticks();
        if !self.is_same_effective_observer(effective.as_ref()) {
            // A new effective observer: record how long the last one was effective.
            let last_name = self.last_effective_name.borrow().clone();
            if let Some(last_name) = last_name {
                let delta = now - self.last_throttle_transition.get();
                self.target
                    .record_cpu_restriction_disabled_uma(&last_name, delta);
            }
            self.last_throttle_transition.set(now);
            *self.last_effective_name.borrow_mut() = effective
                .as_ref()
                .map(|observer| observer.name().to_string());
            *self.last_effective_observer.borrow_mut() = effective.as_ref().map(Rc::downgrade);
        }

        if self.should_throttle.get() == Some(should_throttle) {
            return;
        }
        // Do the actual throttling.
        self.should_throttle.set(Some(should_throttle));
        self.target.throttle_instance(should_throttle);
        self.service_observers
            .notify(|observer| observer.on_throttle(should_throttle));
    }

    /// `NotifyObserverStateChangedForTesting`.
    pub fn notify_observer_state_changed_for_testing(&self) {
        self.on_observer_state_changed(None);
    }

    /// `SetObserversForTesting`: stops the observers, replaces them and starts
    /// the new ones.
    pub fn set_observers_for_testing(&self, observers: Vec<Rc<dyn ThrottleObserver>>) {
        self.stop_observers();
        *self.observers.borrow_mut() = observers;
        self.start_observers();
    }

    /// `HasServiceObserverForTesting`.
    pub fn has_service_observer_for_testing(
        &self,
        candidate: &Rc<dyn ThrottleServiceObserver>,
    ) -> bool {
        self.service_observers.has(candidate)
    }

    /// `reset_should_throttle_for_testing`.
    pub fn reset_should_throttle_for_testing(&self) {
        self.should_throttle.set(None);
    }

    /// Whether `effective` is the last effective observer, by identity.
    fn is_same_effective_observer(&self, effective: Option<&Rc<dyn ThrottleObserver>>) -> bool {
        let last = self.last_effective_observer.borrow();
        match (effective, last.as_ref().and_then(Weak::upgrade)) {
            (None, None) => last.is_none(),
            (Some(current), Some(previous)) => Rc::ptr_eq(current, &previous),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    const FIRST_OBSERVER_NAME: &str = "o1";
    const SECOND_OBSERVER_NAME: &str = "o2";

    /// A throttle observer that only has the base behaviour.
    struct TestThrottleObserver(ThrottleObserverBase);

    impl ThrottleObserver for TestThrottleObserver {
        fn base(&self) -> &ThrottleObserverBase {
            &self.0
        }
    }

    /// A target that counts the calls it gets.
    #[derive(Default)]
    struct TestTarget {
        throttle_instance_count: Cell<usize>,
        uma_count: Cell<usize>,
        last_should_throttle: Cell<bool>,
        last_recorded_observer_name: RefCell<String>,
    }

    impl ThrottleTarget for TestTarget {
        fn throttle_instance(&self, should_throttle: bool) {
            self.throttle_instance_count
                .set(self.throttle_instance_count.get() + 1);
            self.last_should_throttle.set(should_throttle);
        }

        fn record_cpu_restriction_disabled_uma(&self, observer_name: &str, _delta: TimeDelta) {
            self.uma_count.set(self.uma_count.get() + 1);
            *self.last_recorded_observer_name.borrow_mut() = observer_name.to_string();
        }
    }

    /// A service observer that counts the updates.
    #[derive(Default)]
    struct TestServiceObserver {
        update_count: Cell<i32>,
        last_was_throttled: Cell<bool>,
    }

    impl TestServiceObserver {
        fn get_update_count_and_reset(&self) -> i32 {
            self.update_count.replace(0)
        }
    }

    impl ThrottleServiceObserver for TestServiceObserver {
        fn on_throttle(&self, was_throttled: bool) {
            self.last_was_throttled.set(was_throttled);
            self.update_count.set(self.update_count.get() + 1);
        }
    }

    struct Fixture {
        // Kept alive: the service holds only a weak reference to the context.
        _context: Rc<dyn Any>,
        target: Rc<TestTarget>,
        service: Rc<ThrottleService>,
    }

    impl Fixture {
        fn new() -> Self {
            let context: Rc<dyn Any> = Rc::new(());
            let target = Rc::new(TestTarget::default());
            let service =
                ThrottleService::new(&context, target.clone(), Rc::new(TestClock::default()));
            let observers: Vec<Rc<dyn ThrottleObserver>> = vec![
                Rc::new(TestThrottleObserver(ThrottleObserverBase::new(
                    FIRST_OBSERVER_NAME,
                ))),
                Rc::new(TestThrottleObserver(ThrottleObserverBase::new(
                    SECOND_OBSERVER_NAME,
                ))),
            ];
            service.set_observers_for_testing(observers);
            Self {
                _context: context,
                target,
                service,
            }
        }

        /// `observers_for_testing()[index]`.
        fn observer(&self, index: usize) -> Rc<dyn ThrottleObserver> {
            Rc::clone(&self.service.observers()[index])
        }
    }

    #[test]
    fn test_construct_destruct() {
        let _fixture = Fixture::new();
    }

    #[test]
    fn test_on_observer_state_changed() {
        let fixture = Fixture::new();
        let service = &fixture.service;
        let target = &fixture.target;
        assert_eq!(0, target.throttle_instance_count.get());

        // Initially, it is throttled.
        service.notify_observer_state_changed_for_testing();
        assert_eq!(1, target.throttle_instance_count.get());
        assert!(target.last_should_throttle.get());

        // Activate one of two observers. Verify it is unthrottled.
        fixture.observer(0).set_active(true);
        assert_eq!(2, target.throttle_instance_count.get());
        assert!(!target.last_should_throttle.get());

        // Activate the other observer too. ThrottleInstance() is not called.
        fixture.observer(1).set_active(true);
        assert_eq!(2, target.throttle_instance_count.get());
        assert!(!target.last_should_throttle.get());

        // Deactivate one observer. ThrottleInstance() is not called.
        fixture.observer(1).set_active(false);
        assert_eq!(2, target.throttle_instance_count.get());
        assert!(!target.last_should_throttle.get());

        // Deactivate the other observer too. ThrottleInstance() is called.
        fixture.observer(0).set_active(false);
        assert_eq!(3, target.throttle_instance_count.get());
        assert!(target.last_should_throttle.get());
    }

    #[test]
    fn record_cpu_restriction_disabled_uma() {
        let fixture = Fixture::new();
        let target = &fixture.target;
        assert_eq!(0, target.uma_count.get());

        // The effective observer goes from none to the first one; no UMA yet.
        fixture.observer(0).set_active(true);
        assert_eq!(0, target.uma_count.get());

        // The effective observer is still the first one.
        fixture.observer(1).set_active(true);
        assert_eq!(0, target.uma_count.get());

        // From the first observer to the second one: UMA for the first one.
        fixture.observer(0).set_active(false);
        assert_eq!(1, target.uma_count.get());
        assert_eq!(
            fixture.observer(0).name(),
            target.last_recorded_observer_name.borrow().as_str()
        );

        // From the second observer to the first one: UMA for the second one.
        fixture.observer(0).set_active(true);
        assert_eq!(2, target.uma_count.get());
        assert_eq!(
            fixture.observer(1).name(),
            target.last_recorded_observer_name.borrow().as_str()
        );

        // From the first observer to none: UMA for the first one.
        fixture.observer(1).set_active(false);
        fixture.observer(0).set_active(false);
        assert_eq!(3, target.uma_count.get());
        assert_eq!(
            fixture.observer(0).name(),
            target.last_recorded_observer_name.borrow().as_str()
        );
    }

    #[test]
    fn test_enforced() {
        let fixture = Fixture::new();
        let service = &fixture.service;
        fixture.observer(0).set_active(false);
        fixture.observer(1).set_active(true);
        assert!(!service.should_throttle());

        // Enforce the first observer, which is not active: throttled.
        fixture.observer(0).set_enforced(true);
        assert!(service.should_throttle());

        // Stop enforcing it: unthrottled.
        fixture.observer(0).set_enforced(false);
        assert!(!service.should_throttle());
    }

    #[test]
    fn test_observers() {
        let fixture = Fixture::new();
        let service = &fixture.service;
        let test_observer = Rc::new(TestServiceObserver::default());
        let test_observer_dyn: Rc<dyn ThrottleServiceObserver> = test_observer.clone();
        service.add_service_observer(&test_observer_dyn);

        // Activate the second observer: OnThrottle() is called.
        assert_eq!(0, test_observer.get_update_count_and_reset());
        fixture.observer(1).set_active(true);
        assert!(!service.should_throttle());
        assert!(!test_observer.last_was_throttled.get());
        assert_eq!(1, test_observer.get_update_count_and_reset());

        // Activate the first observer too: OnThrottle() is not called.
        fixture.observer(0).set_active(true);
        assert!(!service.should_throttle());
        assert!(!test_observer.last_was_throttled.get());
        assert_eq!(0, test_observer.get_update_count_and_reset());

        // Deactivate both: OnThrottle() is called.
        fixture.observer(0).set_active(false);
        assert_eq!(0, test_observer.get_update_count_and_reset());
        fixture.observer(1).set_active(false);
        assert!(service.should_throttle());
        assert!(test_observer.last_was_throttled.get());
        assert_eq!(1, test_observer.get_update_count_and_reset());

        // Remove the observer: OnThrottle() is no longer called.
        service.remove_service_observer(&test_observer_dyn);
        fixture.observer(1).set_active(true);
        assert!(!service.should_throttle());
        assert_eq!(0, test_observer.get_update_count_and_reset());
    }

    #[test]
    fn test_get_observer_by_name() {
        let fixture = Fixture::new();
        let service = &fixture.service;
        let first = service.get_observer_by_name(FIRST_OBSERVER_NAME);
        let second = service.get_observer_by_name(SECOND_OBSERVER_NAME);
        assert!(first.is_some());
        assert!(second.is_some());
        assert!(!Rc::ptr_eq(&first.unwrap(), &second.unwrap()));
        assert!(service
            .get_observer_by_name("NonExistentObserverName")
            .is_none());
    }
}
