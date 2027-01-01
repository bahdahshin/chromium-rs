// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/power_observer_helper.{h,cc}`.
//!
//! The C++ class posts the suspend and resume notifications to its task runner
//! when they come from another thread. A [`PowerSuspendObserver`] is not `Send`
//! here, so the notifications always arrive on the thread of the helper, and
//! the callbacks run at once.

use std::cell::Cell;
use std::rc::Rc;

use services_device_s2::power_monitor_message_broadcaster::{
    PowerMonitorSource, PowerSuspendObserver,
};

/// The observer that the power monitor holds. It is separate from
/// [`PowerObserverHelper`], which removes it again when it is dropped.
struct Observer {
    /// `is_suspending_`.
    is_suspending: Cell<bool>,
    /// `suspend_callback_`. A clone is taken before the call.
    suspend_callback: Rc<dyn Fn()>,
    /// `resume_callback_`.
    resume_callback: Rc<dyn Fn()>,
}

impl PowerSuspendObserver for Observer {
    /// `PowerObserverHelper::OnSuspend`.
    fn on_suspend(&self) {
        self.is_suspending.set(true);
        let callback = Rc::clone(&self.suspend_callback);
        callback();
    }

    /// `PowerObserverHelper::OnResume`.
    fn on_resume(&self) {
        self.is_suspending.set(false);
        let callback = Rc::clone(&self.resume_callback);
        callback();
    }
}

/// `media::PowerObserverHelper`: runs a suspend callback and a resume callback
/// when the system suspends and resumes. The registration with the power
/// monitor ends when this object is dropped.
pub struct PowerObserverHelper {
    monitor: Rc<dyn PowerMonitorSource>,
    observer: Rc<Observer>,
}

impl PowerObserverHelper {
    /// `PowerObserverHelper::PowerObserverHelper`. Registers with `monitor`.
    /// The callbacks are run on the thread of this object.
    pub fn new(
        monitor: Rc<dyn PowerMonitorSource>,
        suspend_callback: impl Fn() + 'static,
        resume_callback: impl Fn() + 'static,
    ) -> Self {
        let observer = Rc::new(Observer {
            is_suspending: Cell::new(false),
            suspend_callback: Rc::new(suspend_callback),
            resume_callback: Rc::new(resume_callback),
        });
        // The PowerMonitor requires significant setup (a CFRunLoop and
        // preallocated IO ports) so it's not available under unit tests.
        monitor.add_power_suspend_observer(Rc::clone(&observer) as Rc<dyn PowerSuspendObserver>);
        Self { monitor, observer }
    }

    /// `PowerObserverHelper::IsSuspending`: true between a suspend and the
    /// matching resume.
    pub fn is_suspending(&self) -> bool {
        self.observer.is_suspending.get()
    }

    /// `PowerObserverHelper::SuspendCallbackForTesting`: the suspend callback,
    /// which the C++ returns as a pointer. The clone calls the same closure.
    pub fn suspend_callback_for_testing(&self) -> Rc<dyn Fn()> {
        Rc::clone(&self.observer.suspend_callback)
    }

    /// `PowerObserverHelper::ResumeCallbackForTesting`: the resume callback,
    /// which the C++ returns as a pointer. The clone calls the same closure.
    pub fn resume_callback_for_testing(&self) -> Rc<dyn Fn()> {
        Rc::clone(&self.observer.resume_callback)
    }

    /// The `OnSuspend()` notification of the power monitor.
    pub fn on_suspend(&self) {
        PowerSuspendObserver::on_suspend(self.observer.as_ref());
    }

    /// The `OnResume()` notification of the power monitor.
    pub fn on_resume(&self) {
        PowerSuspendObserver::on_resume(self.observer.as_ref());
    }
}

impl Drop for PowerObserverHelper {
    /// `PowerObserverHelper::~PowerObserverHelper`: removes the registration.
    fn drop(&mut self) {
        let observer: Rc<dyn PowerSuspendObserver> = Rc::clone(&self.observer) as _;
        self.monitor.remove_power_suspend_observer(&observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::mojo::public::mojom::base::battery_power_status::BatteryPowerStatus;
    use services_device_s2::power_monitor_message_broadcaster::PowerStateObserver;
    use std::cell::RefCell;

    /// A power monitor that keeps the registered suspend observers.
    #[derive(Default)]
    struct FakePowerMonitor {
        suspend_observers: RefCell<Vec<Rc<dyn PowerSuspendObserver>>>,
    }

    impl FakePowerMonitor {
        fn observer_count(&self) -> usize {
            self.suspend_observers.borrow().len()
        }

        /// Delivers a suspend notification to every registered observer.
        fn notify_suspend(&self) {
            let observers: Vec<_> = self.suspend_observers.borrow().clone();
            for observer in observers {
                observer.on_suspend();
            }
        }

        /// Delivers a resume notification to every registered observer.
        fn notify_resume(&self) {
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

    /// The helper under test, with counters for the two callbacks.
    struct Fixture {
        monitor: Rc<FakePowerMonitor>,
        suspend_count: Rc<std::cell::Cell<usize>>,
        resume_count: Rc<std::cell::Cell<usize>>,
        helper: Option<PowerObserverHelper>,
    }

    impl Fixture {
        fn new() -> Self {
            let monitor = Rc::new(FakePowerMonitor::default());
            let suspend_count = Rc::new(std::cell::Cell::new(0));
            let resume_count = Rc::new(std::cell::Cell::new(0));
            let suspend_counter = Rc::clone(&suspend_count);
            let resume_counter = Rc::clone(&resume_count);
            let helper = PowerObserverHelper::new(
                Rc::clone(&monitor) as Rc<dyn PowerMonitorSource>,
                move || suspend_counter.set(suspend_counter.get() + 1),
                move || resume_counter.set(resume_counter.get() + 1),
            );
            Self {
                monitor,
                suspend_count,
                resume_count,
                helper: Some(helper),
            }
        }

        fn helper(&self) -> &PowerObserverHelper {
            self.helper.as_ref().expect("helper is alive")
        }
    }

    #[test]
    fn suspend_and_resume_notifications_twice() {
        let fixture = Fixture::new();
        assert!(!fixture.helper().is_suspending());
        fixture.helper().on_suspend();
        assert_eq!(fixture.suspend_count.get(), 1);
        assert!(fixture.helper().is_suspending());
        fixture.helper().on_resume();
        assert_eq!(fixture.resume_count.get(), 1);
        assert!(!fixture.helper().is_suspending());
        fixture.helper().on_suspend();
        assert_eq!(fixture.suspend_count.get(), 2);
        assert!(fixture.helper().is_suspending());
        fixture.helper().on_resume();
        assert_eq!(fixture.resume_count.get(), 2);
        assert!(!fixture.helper().is_suspending());
    }

    #[test]
    fn two_suspend_and_two_resume_notifications() {
        let fixture = Fixture::new();
        assert!(!fixture.helper().is_suspending());
        fixture.helper().on_suspend();
        assert_eq!(fixture.suspend_count.get(), 1);
        assert!(fixture.helper().is_suspending());
        fixture.helper().on_suspend();
        assert_eq!(fixture.suspend_count.get(), 2);
        assert!(fixture.helper().is_suspending());
        fixture.helper().on_resume();
        assert_eq!(fixture.resume_count.get(), 1);
        assert!(!fixture.helper().is_suspending());
        fixture.helper().on_resume();
        assert_eq!(fixture.resume_count.get(), 2);
        assert!(!fixture.helper().is_suspending());
    }

    #[test]
    fn monitor_notifications_reach_the_callbacks() {
        let fixture = Fixture::new();
        assert_eq!(fixture.monitor.observer_count(), 1);
        fixture.monitor.notify_suspend();
        assert_eq!(fixture.suspend_count.get(), 1);
        assert!(fixture.helper().is_suspending());
        fixture.monitor.notify_resume();
        assert_eq!(fixture.resume_count.get(), 1);
        assert!(!fixture.helper().is_suspending());
    }

    #[test]
    fn callbacks_for_testing_run_the_registered_closures() {
        let fixture = Fixture::new();
        (fixture.helper().suspend_callback_for_testing())();
        assert_eq!(fixture.suspend_count.get(), 1);
        assert_eq!(fixture.resume_count.get(), 0);
        (fixture.helper().resume_callback_for_testing())();
        assert_eq!(fixture.suspend_count.get(), 1);
        assert_eq!(fixture.resume_count.get(), 1);
    }

    #[test]
    fn dropping_the_helper_unregisters_it() {
        let mut fixture = Fixture::new();
        assert_eq!(fixture.monitor.observer_count(), 1);
        fixture.helper.take();
        assert_eq!(fixture.monitor.observer_count(), 0);
        fixture.monitor.notify_suspend();
        assert_eq!(fixture.suspend_count.get(), 0);
    }
}
