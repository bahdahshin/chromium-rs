// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/scoped_variations_ids_provider.{h,cc}`, the
//! test helper that makes a `VariationsIdsProvider` for the duration of a test.
//!
//! The C++ constructor takes only the mode. The Rust provider also needs the
//! obsolete primitives and the field trial source, so the constructor takes
//! them too.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromeos_ash_s23::variations_ids_provider::{FieldTrialSource, Mode, VariationsIdsProvider};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// The clock of a scoped provider. It returns the time set on the scope, if
/// any, and otherwise the current time (`base::Time::Now()`).
struct ScopedClock {
    time_for_testing: Rc<Cell<Option<Time>>>,
}

impl Clock for ScopedClock {
    fn now(&self) -> Time {
        self.time_for_testing.get().unwrap_or_else(time_now)
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default() + TimeDelta::from_micros(process_ticks_micros())
    }
}

/// `base::Time::Now()`, from the system clock.
fn time_now() -> Time {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    Time::UNIX_EPOCH + TimeDelta::from_secs_f64(since_epoch)
}

/// The time that has passed since the first call in this process, in
/// microseconds (`base::TimeTicks::Now()`).
fn process_ticks_micros() -> i64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let start = START.get_or_init(Instant::now);
    i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX)
}

/// Holds a `VariationsIdsProvider` as the global instance for one test scope.
///
/// Dropping the scope makes the previous instance the global one again. The
/// instance of the scope is destroyed then, unless something else holds it.
pub struct ScopedVariationsIdsProvider {
    /// The time used by the provider. `None` means the current time. C++ uses
    /// the public field `time_for_testing`; see [`Self::time_for_testing`].
    time_for_testing: Rc<Cell<Option<Time>>>,
    /// The previous global instance, restored on drop.
    previous_instance: Option<Rc<VariationsIdsProvider>>,
    /// The instance of this scope. It matches the global instance while the
    /// scope lives.
    current_instance: Option<Rc<VariationsIdsProvider>>,
}

impl ScopedVariationsIdsProvider {
    /// Adopts the existing global `VariationsIdsProvider` and destroys it on
    /// scope exit (resetting the global instance to none). Requires a global
    /// instance to exist and no previous instance to have been displaced. The
    /// time used by the provider stays the clock it was created with.
    ///
    /// # Panics
    ///
    /// Panics if there is no global instance (`CHECK(current_instance_)`).
    pub fn adopt_current_instance_for_testing() -> Self {
        Self::adopt_current_instance()
    }

    /// Makes a new global instance with `mode`, and the given primitives and
    /// field trial source. The previous instance is restored on drop.
    pub fn new(
        mode: Mode,
        primitives: Rc<dyn ObsoletePrimitives>,
        field_trials: Rc<dyn FieldTrialSource>,
    ) -> Self {
        let time_for_testing = Rc::new(Cell::new(None));
        let clock: Rc<dyn Clock> = Rc::new(ScopedClock {
            time_for_testing: Rc::clone(&time_for_testing),
        });
        let previous_instance = VariationsIdsProvider::create_instance_for_testing(
            mode,
            clock,
            primitives,
            field_trials,
        );
        Self {
            time_for_testing,
            previous_instance,
            current_instance: VariationsIdsProvider::get_instance(),
        }
    }

    /// `time_for_testing`: the time the provider uses. `None` means the current
    /// time (`base::Time::Now()`).
    pub fn time_for_testing(&self) -> Option<Time> {
        self.time_for_testing.get()
    }

    /// Sets `time_for_testing`. See [`Self::time_for_testing`].
    pub fn set_time_for_testing(&self, time: Option<Time>) {
        self.time_for_testing.set(time);
    }

    /// The provider of this scope. The C++ `operator->` and `operator*` CHECK
    /// that the scope still holds the global instance.
    ///
    /// # Panics
    ///
    /// Panics if the global instance is not the one of this scope.
    pub fn provider(&self) -> &VariationsIdsProvider {
        self.checked_instance()
    }

    fn adopt_current_instance() -> Self {
        let current_instance = VariationsIdsProvider::get_instance();
        assert!(
            current_instance.is_some(),
            "no global VariationsIdsProvider"
        );
        Self {
            time_for_testing: Rc::new(Cell::new(None)),
            previous_instance: None,
            current_instance,
        }
    }

    /// `CHECK_EQ(current_instance_, VariationsIdsProvider::GetInstance())`.
    fn checked_instance(&self) -> &VariationsIdsProvider {
        let current = self
            .current_instance
            .as_ref()
            .expect("the scope has an instance until it is dropped");
        let global_is_current = VariationsIdsProvider::get_instance()
            .is_some_and(|global| Rc::ptr_eq(&global, current));
        assert!(
            global_is_current,
            "the global VariationsIdsProvider was replaced while a scope held it"
        );
        current
    }
}

impl std::ops::Deref for ScopedVariationsIdsProvider {
    type Target = VariationsIdsProvider;

    fn deref(&self) -> &VariationsIdsProvider {
        self.checked_instance()
    }
}

impl Drop for ScopedVariationsIdsProvider {
    fn drop(&mut self) {
        let global_is_current = {
            let global = VariationsIdsProvider::get_instance();
            match (&global, &self.current_instance) {
                (Some(global), Some(current)) => Rc::ptr_eq(global, current),
                _ => false,
            }
        };
        assert!(
            global_is_current,
            "the global VariationsIdsProvider was replaced while a scope held it"
        );
        // Release the pointer to the current instance before the global one is
        // replaced, as in C++.
        self.current_instance = None;
        VariationsIdsProvider::reset_instance_for_testing(self.previous_instance.take());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// The primitives of the tests. These tests do not hash anything.
    struct NoPrimitives;

    impl ObsoletePrimitives for NoPrimitives {
        fn sha1_start(&self) -> Box<dyn crypto_s1::primitives::HashState> {
            panic!("hashing is not used by these tests")
        }

        fn md5_start(&self) -> Box<dyn crypto_s1::primitives::HashState> {
            panic!("hashing is not used by these tests")
        }

        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn crypto_s1::primitives::HmacState> {
            panic!("hashing is not used by these tests")
        }
    }

    /// A field trial list with no active groups.
    #[derive(Default)]
    struct NoFieldTrials {
        subscribed: RefCell<bool>,
    }

    impl FieldTrialSource for NoFieldTrials {
        fn active_groups(&self) -> Vec<(String, String)> {
            Vec::new()
        }

        fn add_observer(&self) -> bool {
            *self.subscribed.borrow_mut() = true;
            true
        }

        fn remove_observer(&self) {
            *self.subscribed.borrow_mut() = false;
        }
    }

    fn fake_time() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_days(3000)
    }

    #[test]
    fn scope_makes_a_global_instance_and_drop_restores_none() {
        assert!(VariationsIdsProvider::get_instance().is_none());
        {
            let scope = ScopedVariationsIdsProvider::new(
                Mode::IgnoreSignedInState,
                Rc::new(NoPrimitives),
                Rc::new(NoFieldTrials::default()),
            );
            assert_eq!(scope.mode(), Mode::IgnoreSignedInState);
            assert!(VariationsIdsProvider::get_instance().is_some());
        }
        assert!(VariationsIdsProvider::get_instance().is_none());
    }

    #[test]
    fn nested_scope_restores_the_previous_instance() {
        let outer = ScopedVariationsIdsProvider::new(
            Mode::IgnoreSignedInState,
            Rc::new(NoPrimitives),
            Rc::new(NoFieldTrials::default()),
        );
        let outer_instance = VariationsIdsProvider::get_instance().expect("outer instance");
        {
            let inner = ScopedVariationsIdsProvider::new(
                Mode::DontSendSignedInVariations,
                Rc::new(NoPrimitives),
                Rc::new(NoFieldTrials::default()),
            );
            assert_eq!(inner.mode(), Mode::DontSendSignedInVariations);
            let global = VariationsIdsProvider::get_instance().expect("inner instance");
            assert!(!Rc::ptr_eq(&global, &outer_instance));
        }
        let restored = VariationsIdsProvider::get_instance().expect("restored instance");
        assert!(Rc::ptr_eq(&restored, &outer_instance));
        assert_eq!(outer.mode(), Mode::IgnoreSignedInState);
        drop(restored);
        drop(outer_instance);
        drop(outer);
        assert!(VariationsIdsProvider::get_instance().is_none());
    }

    #[test]
    fn time_for_testing_is_used_by_the_provider_clock() {
        let scope = ScopedVariationsIdsProvider::new(
            Mode::IgnoreSignedInState,
            Rc::new(NoPrimitives),
            Rc::new(NoFieldTrials::default()),
        );
        assert_eq!(scope.time_for_testing(), None);
        scope.set_time_for_testing(Some(fake_time()));
        assert_eq!(scope.time_for_testing(), Some(fake_time()));
        assert_eq!(scope.get_current_time(), fake_time());
    }

    #[test]
    fn adopt_takes_over_the_global_instance_and_destroys_it() {
        let clock: Rc<dyn Clock> = Rc::new(chromium_base::time::TestClock::default());
        let _created = VariationsIdsProvider::create_instance(
            Mode::IgnoreSignedInState,
            clock,
            Rc::new(NoPrimitives),
            Rc::new(NoFieldTrials::default()),
        );
        {
            let adopted = ScopedVariationsIdsProvider::adopt_current_instance_for_testing();
            assert_eq!(adopted.mode(), Mode::IgnoreSignedInState);
        }
        assert!(VariationsIdsProvider::get_instance().is_none());
    }

    #[test]
    fn adopt_panics_without_a_global_instance() {
        let result = std::panic::catch_unwind(|| {
            let _ = ScopedVariationsIdsProvider::adopt_current_instance_for_testing();
        });
        assert!(result.is_err());
    }
}
