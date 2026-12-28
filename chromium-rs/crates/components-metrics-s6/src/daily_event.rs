// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/daily_event.{h,cc}`.
//!
//! The C++ reads `base::Time::Now()` and records to the global UMA histograms.
//! Here the time comes from a [`Clock`], and the histogram samples go to a
//! [`Histograms`] that the caller passes in.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s2::pref_service::PrefService;

use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `DailyEvent::IntervalType`: the reasons that `Observer::OnDailyEvent()` is
/// called. The values are recorded in histograms and must not be renumbered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i64)]
pub enum IntervalType {
    FirstRun = 0,
    DayElapsed = 1,
    ClockChanged = 2,
}

impl IntervalType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ClockChanged;
}

/// `DailyEvent::Observer`. Observers are owned by the `DailyEvent`.
pub trait DailyEventObserver {
    /// Called when the daily event is fired.
    fn on_daily_event(&mut self, interval_type: IntervalType);
}

/// `DailyEvent::AddObserverClosure`'s observer: it runs a closure and ignores
/// the reason.
struct CallbackObserver {
    closure: Box<dyn Fn()>,
}

impl DailyEventObserver for CallbackObserver {
    fn on_daily_event(&mut self, _interval_type: IntervalType) {
        (self.closure)();
    }
}

/// `metrics::DailyEvent`: fires once a day, and also when the clock is set
/// back or forward by more than a day. The time it last fired is stored in a
/// preference.
pub struct DailyEvent {
    /// The preferences that store the last fired time. The caller keeps the
    /// service alive for as long as the event exists.
    pref_service: Rc<PrefService>,
    /// The preference that stores the last fired time.
    pref_name: String,
    /// The UMA histogram that records the intervals. Empty means that
    /// intervals are not recorded.
    histogram_name: String,
    /// The owned observers, called in the order they were added.
    observers: Vec<Box<dyn DailyEventObserver>>,
    /// The time that the daily event was last fired. Null until the first check.
    last_fired: Time,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
}

impl DailyEvent {
    /// Constructs a monitor that stores the time it last fired in the
    /// preference `pref_name`. The preference must be registered with
    /// [`DailyEvent::register_pref`] before the event is used.
    pub fn new(
        pref_service: Rc<PrefService>,
        pref_name: &str,
        histogram_name: &str,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        Self {
            pref_service,
            pref_name: pref_name.to_owned(),
            histogram_name: histogram_name.to_owned(),
            observers: Vec::new(),
            last_fired: Time::default(),
            clock,
            histograms,
        }
    }

    /// Adds an observer to be notified when a day elapses. All observers should
    /// be registered before the event starts checking time.
    pub fn add_observer(&mut self, observer: Box<dyn DailyEventObserver>) {
        debug_assert!(self.last_fired.is_null());
        self.observers.push(observer);
    }

    /// Registers a closure that is called when the event is emitted.
    pub fn add_observer_closure(&mut self, closure: Box<dyn Fn()>) {
        self.add_observer(Box::new(CallbackObserver { closure }));
    }

    /// Checks whether a day has elapsed. If it has, `on_daily_event` is called
    /// on all observers.
    pub fn check_interval(&mut self) {
        let now = self.clock.now();
        if self.last_fired.is_null() {
            // The first time we call check_interval, we read the time stored in
            // prefs.
            let stored = self.pref_service.get_int64(&self.pref_name);
            self.last_fired = Time::from_origin(TimeDelta::from_micros(stored));
            if self.last_fired.is_null() {
                self.record_interval_type(IntervalType::FirstRun);
                self.on_interval(now, IntervalType::FirstRun);
                return;
            }
        }

        let days_elapsed = (now - self.last_fired).in_days();
        if days_elapsed >= 1 {
            self.record_interval_type(IntervalType::DayElapsed);
            self.on_interval(now, IntervalType::DayElapsed);
        } else if days_elapsed <= -1 {
            // The "last fired" time is more than a day in the future, so the
            // clock must have been changed.
            self.record_interval_type(IntervalType::ClockChanged);
            self.on_interval(now, IntervalType::ClockChanged);
        }
    }

    /// Registers the preference used by this interval, with the default 0.
    pub fn register_pref(registry: &PrefRegistrySimple, pref_name: &str) {
        registry.register_int64_pref(pref_name, 0, NO_REGISTRATION_FLAGS);
    }

    fn record_interval_type(&self, interval_type: IntervalType) {
        if self.histogram_name.is_empty() {
            return;
        }
        // `base::UmaHistogramEnumeration`.
        self.histograms
            .record(&self.histogram_name, interval_type as i64);
    }

    /// Handles an interval elapsing because of `interval_type`.
    fn on_interval(&mut self, now: Time, interval_type: IntervalType) {
        debug_assert!(!now.is_null());
        self.last_fired = now;
        self.pref_service
            .set_int64(&self.pref_name, self.last_fired.since_origin().in_micros());
        for observer in &mut self.observers {
            observer.on_daily_event(interval_type);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::time::TestClock;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::{RegisteredPrefType, NO_REGISTRATION_FLAGS};
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s2::value_conv::int64_to_value;

    use super::*;
    use crate::test_support::make_service;

    const TEST_PREF_NAME: &str = "TestPref";
    const TEST_METRIC_NAME: &str = "TestMetric";

    /// Keeps the last type it was told about.
    struct TestDailyObserver {
        type_: Rc<RefCell<Option<IntervalType>>>,
    }

    impl DailyEventObserver for TestDailyObserver {
        fn on_daily_event(&mut self, interval_type: IntervalType) {
            *self.type_.borrow_mut() = Some(interval_type);
        }
    }

    struct Fixture {
        prefs: Rc<PrefService>,
        event: DailyEvent,
        clock: TestClock,
        histograms: Histograms,
        observed: Rc<RefCell<Option<IntervalType>>>,
    }

    impl Fixture {
        fn new() -> Self {
            let (prefs, _store) = make_service(|registry| {
                registry.register_preference(
                    TEST_PREF_NAME,
                    int64_to_value(0),
                    NO_REGISTRATION_FLAGS,
                    RegisteredPrefType::Int64,
                );
            });
            let clock = TestClock::default();
            let histograms = Histograms::default();
            let mut event = DailyEvent::new(
                prefs.clone(),
                TEST_PREF_NAME,
                TEST_METRIC_NAME,
                Rc::new(clock.clone()),
                histograms.clone(),
            );
            let observed = Rc::new(RefCell::new(None));
            event.add_observer(Box::new(TestDailyObserver {
                type_: observed.clone(),
            }));
            Self {
                prefs,
                event,
                clock,
                histograms,
                observed,
            }
        }

        fn set_last_fired(&self, time: Time) {
            self.prefs
                .set_int64(TEST_PREF_NAME, time.since_origin().in_micros());
        }

        fn fired(&self) -> bool {
            self.observed.borrow().is_some()
        }

        fn observed_type(&self) -> IntervalType {
            self.observed.borrow().expect("observer was not called")
        }
    }

    #[test]
    fn test_new_fires() {
        let mut f = Fixture::new();
        f.event.check_interval();
        assert!(f.fired());
        assert_eq!(IntervalType::FirstRun, f.observed_type());
    }

    #[test]
    fn test_old_fires() {
        let mut f = Fixture::new();
        f.set_last_fired(f.clock.now() - TimeDelta::from_hours(25));
        f.event.check_interval();
        assert!(f.fired());
        assert_eq!(IntervalType::DayElapsed, f.observed_type());
    }

    #[test]
    fn test_future_fires() {
        let mut f = Fixture::new();
        f.set_last_fired(f.clock.now() + TimeDelta::from_hours(25));
        f.event.check_interval();
        assert!(f.fired());
        assert_eq!(IntervalType::ClockChanged, f.observed_type());
    }

    #[test]
    fn test_recent_not_fired() {
        let mut f = Fixture::new();
        f.set_last_fired(f.clock.now() - TimeDelta::from_minutes(2));
        f.event.check_interval();
        assert!(!f.fired());
    }

    #[test]
    fn test_soon_not_fired() {
        let mut f = Fixture::new();
        f.set_last_fired(f.clock.now() + TimeDelta::from_minutes(2));
        f.event.check_interval();
        assert!(!f.fired());
    }

    #[test]
    fn test_closure_fired() {
        let mut f = Fixture::new();
        // Verify the event fires on the first check.
        let fired = Rc::new(Cell::new(false));
        let flag = fired.clone();
        f.event
            .add_observer_closure(Box::new(move || flag.set(true)));
        f.event.check_interval();
        assert!(fired.get());
        assert_eq!(IntervalType::FirstRun, f.observed_type());

        // Reset the flag. A check on the same day should not fire the event.
        fired.set(false);
        f.event.check_interval();
        assert!(!fired.get());

        // Advance time by 25 hours to verify the event fires again.
        f.clock.advance(TimeDelta::from_hours(25));
        f.event.check_interval();
        assert!(fired.get());
        assert_eq!(IntervalType::DayElapsed, f.observed_type());
    }

    #[test]
    fn test_interval_type_is_recorded_when_named() {
        let mut f = Fixture::new();
        f.event.check_interval();
        assert_eq!(
            vec![IntervalType::FirstRun as i64],
            f.histograms.samples(TEST_METRIC_NAME)
        );
    }

    #[test]
    fn test_no_histogram_when_name_is_empty() {
        let (prefs, _store) = make_service(|registry| {
            registry.register_preference(
                TEST_PREF_NAME,
                int64_to_value(0),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Int64,
            );
        });
        let histograms = Histograms::default();
        let mut event = DailyEvent::new(
            prefs,
            TEST_PREF_NAME,
            "",
            Rc::new(TestClock::default()),
            histograms.clone(),
        );
        event.check_interval();
        assert_eq!(0, histograms.total(""));
    }

    #[test]
    fn register_pref_registers_an_int64_with_default_zero() {
        let registry = PrefRegistrySimple::new();
        DailyEvent::register_pref(&registry, TEST_PREF_NAME);
        assert_eq!(
            Some(RegisteredPrefType::Int64),
            registry.registry().get_registered_pref_type(TEST_PREF_NAME)
        );
        assert_eq!(
            Some(Value::String("0".to_owned())),
            registry.registry().defaults().get_value(TEST_PREF_NAME)
        );
    }

    /// `DailyEventDanglingPtrTest.SingletonPatternReset`: the event is destroyed
    /// before the preferences it uses, so nothing dangles.
    #[test]
    fn singleton_pattern_reset() {
        let (prefs, _store) = make_service(|registry| {
            registry.register_preference(
                TEST_PREF_NAME,
                int64_to_value(0),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Int64,
            );
        });
        // The event lives on the heap, and is kept as long as it is needed.
        let mut event = Box::new(DailyEvent::new(
            prefs.clone(),
            TEST_PREF_NAME,
            TEST_METRIC_NAME,
            Rc::new(TestClock::default()),
            Histograms::default(),
        ));
        event.check_interval();

        // The event is destroyed first, then the preferences.
        drop(event);
        drop(prefs);
    }
}
