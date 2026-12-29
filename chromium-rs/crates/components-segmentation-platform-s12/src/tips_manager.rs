// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/tips_manager/tips_manager.{h,cc}`.
//!
//! The C++ `TipsManager` is a `KeyedService` with a pure virtual
//! `HandleInteraction`. Here `TipsManager` is the non-virtual part. A type that
//! derives from it in C++ holds a `TipsManager` and implements
//! [`TipsManagerHandler`]. `Shutdown` is the method [`TipsManager::shutdown`].
//! The C++ sequence checks are not needed, since the type is not `Send`.

use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, LOSSY_PREF};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use components_segmentation_platform_s1::embedder::home_modules::tips_manager::constants::{
    TipIdentifier, TipPresentationContext, FIRST_OBSERVED_TIME, LAST_OBSERVED_TIME,
    TIPS_SIGNAL_HISTORY, TOTAL_OCCURRENCES,
};
use components_segmentation_platform_s8::embedder::home_modules::tips_manager::signal_constants::{
    LOCAL_SIGNAL_NAMES, PROFILE_SIGNAL_NAMES,
};

/// `base::Time::Now()`: the current wall-clock time.
pub(crate) fn wall_clock_now() -> Time {
    let since_unix_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_micros() as i64)
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(since_unix_epoch)
}

/// Whether `signal` is one of the signals stored in the local state.
fn is_local_signal(signal: &str) -> bool {
    LOCAL_SIGNAL_NAMES.contains(&signal)
}

/// Whether `signal` is one of the signals stored in the profile.
fn is_profile_signal(signal: &str) -> bool {
    PROFILE_SIGNAL_NAMES.contains(&signal)
}

/// The `PruneSignalHistory` of the C++ file. It removes the entries of signals
/// that are no longer used by the Tips Manager.
fn prune_signal_history(pref_service: &PrefService) {
    let mut update = ScopedDictPrefUpdate::new(pref_service, TIPS_SIGNAL_HISTORY);
    update.get(|history| {
        let signals_to_remove: Vec<String> = history
            .keys()
            .filter(|signal| !is_local_signal(signal) && !is_profile_signal(signal))
            .cloned()
            .collect();
        for signal_to_remove in signals_to_remove {
            history.remove(&signal_to_remove);
        }
    });
}

/// The part of `TipsManager` that the C++ subclasses implement.
pub trait TipsManagerHandler {
    /// `HandleInteraction(tip, context)`: called when a user interacts with a
    /// displayed tip.
    fn handle_interaction(&mut self, tip: TipIdentifier, context: TipPresentationContext);
}

/// `TipsManager`: records the signals of the tips, and answers whether a
/// signal has been fired.
pub struct TipsManager {
    /// The profile pref service. `None` after [`TipsManager::shutdown`].
    profile_pref_service: Option<Rc<PrefService>>,
    /// The local-state pref service. `None` after [`TipsManager::shutdown`].
    local_pref_service: Option<Rc<PrefService>>,
}

impl TipsManager {
    /// `TipsManager(pref_service, local_pref_service)`. It removes the stored
    /// data of the signals that are no longer used, from both services.
    pub fn new(profile_pref_service: Rc<PrefService>, local_pref_service: Rc<PrefService>) -> Self {
        // Remove the data of the signals that the Tips Manager no longer uses,
        // so that the stored history stays relevant.
        prune_signal_history(&profile_pref_service);
        prune_signal_history(&local_pref_service);
        Self {
            profile_pref_service: Some(profile_pref_service),
            local_pref_service: Some(local_pref_service),
        }
    }

    /// `RegisterProfilePrefs(registry)`.
    pub fn register_profile_prefs(registry: &PrefRegistry) {
        registry.register_preference(
            TIPS_SIGNAL_HISTORY,
            Value::Dict(Dict::new()),
            LOSSY_PREF,
            RegisteredPrefType::Other,
        );
    }

    /// `RegisterLocalPrefs(registry)`.
    pub fn register_local_prefs(registry: &PrefRegistry) {
        registry.register_preference(
            TIPS_SIGNAL_HISTORY,
            Value::Dict(Dict::new()),
            LOSSY_PREF,
            RegisteredPrefType::Other,
        );
    }

    /// `Shutdown()`: drops the pref services. The later calls find no pref
    /// service, see [`TipsManager::notify_signal`].
    pub fn shutdown(&mut self) {
        self.profile_pref_service = None;
        self.local_pref_service = None;
    }

    /// `NotifySignal(signal)`: records `signal` in the pref service of its
    /// scope. Returns `true` if the signal was handled.
    ///
    /// # Panics
    ///
    /// Panics if `signal` is a local and a profile signal at the same time, or
    /// if the pref service of its scope is gone after [`TipsManager::shutdown`].
    /// These are the C++ `CHECK`s.
    pub fn notify_signal(&mut self, signal: &str) -> bool {
        assert!(
            !is_local_signal(signal) || !is_profile_signal(signal),
            "a signal cannot be both a local and a profile signal"
        );
        if is_local_signal(signal) {
            let pref_service = self.local_pref_service.clone();
            assert!(pref_service.is_some(), "TipsManager used after Shutdown");
            if let Some(pref_service) = pref_service {
                Self::record_signal_to_pref(signal, &pref_service);
            }
            return true;
        }
        if is_profile_signal(signal) {
            let pref_service = self.profile_pref_service.clone();
            assert!(pref_service.is_some(), "TipsManager used after Shutdown");
            if let Some(pref_service) = pref_service {
                Self::record_signal_to_pref(signal, &pref_service);
            }
            return true;
        }
        false
    }

    /// `WasSignalFired(signal)`: `true` if `signal` has ever been fired. After
    /// [`TipsManager::shutdown`] there is no pref service, and the result is
    /// `false`.
    pub fn was_signal_fired(&self, signal: &str) -> bool {
        let Some(pref_service) = self.pref_service_for(signal) else {
            return false;
        };
        pref_service
            .get_dict(TIPS_SIGNAL_HISTORY)
            .contains_key(signal)
    }

    /// `WasSignalFiredWithin(signal, window)`: `true` if `signal` was last fired
    /// within `window` before now. After [`TipsManager::shutdown`] the result is
    /// `false`.
    pub fn was_signal_fired_within(&self, signal: &str, window: TimeDelta) -> bool {
        let Some(pref_service) = self.pref_service_for(signal) else {
            return false;
        };
        let history = pref_service.get_dict(TIPS_SIGNAL_HISTORY);
        let Some(Value::Dict(signal_data)) = history.get(signal) else {
            // Signal not found in history.
            return false;
        };
        let Some(last_observed_time) = signal_data.get(LAST_OBSERVED_TIME).and_then(value_to_time)
        else {
            // Invalid or missing timestamp.
            return false;
        };
        (wall_clock_now() - last_observed_time) <= window
    }

    /// The pref service that holds `signal`: the local state for local signals,
    /// the profile otherwise. `None` after [`TipsManager::shutdown`].
    fn pref_service_for(&self, signal: &str) -> Option<&PrefService> {
        if is_local_signal(signal) {
            self.local_pref_service.as_deref()
        } else {
            self.profile_pref_service.as_deref()
        }
    }

    /// `RecordSignalToPref(signal, pref_service)`: counts one occurrence of
    /// `signal` at the current time. Returns `false` when the stored count of an
    /// existing entry is not an integer.
    fn record_signal_to_pref(signal: &str, pref_service: &PrefService) -> bool {
        let now = wall_clock_now();
        let mut update = ScopedDictPrefUpdate::new(pref_service, TIPS_SIGNAL_HISTORY);
        update.get(|history| {
            let entry = history
                .entry(signal.to_owned())
                .or_insert_with(|| Value::Dict(Dict::new()));
            // `EnsureDict`: an entry that is not a dictionary is replaced.
            if entry.as_dict().is_none() {
                *entry = Value::Dict(Dict::new());
            }
            let Some(signal_history) = entry.as_dict_mut() else {
                return false;
            };

            if signal_history.is_empty() {
                signal_history.insert(FIRST_OBSERVED_TIME.to_owned(), time_to_value(now));
                signal_history.insert(LAST_OBSERVED_TIME.to_owned(), time_to_value(now));
                signal_history.insert(TOTAL_OCCURRENCES.to_owned(), Value::Int(1));
                return true;
            }

            // This indicates that the stored data of `signal` is corrupt.
            let Some(Value::Int(occurrences)) = signal_history.get(TOTAL_OCCURRENCES) else {
                return false;
            };
            let occurrences = occurrences.saturating_add(1);
            signal_history.insert(LAST_OBSERVED_TIME.to_owned(), time_to_value(now));
            signal_history.insert(TOTAL_OCCURRENCES.to_owned(), Value::Int(occurrences));
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::make_profile_prefs;
    use components_segmentation_platform_s8::embedder::home_modules::tips_manager::signal_constants::{
        AI_MODE_USED, ADDRESS_BAR_POSITION_CHOICE_SCREEN_DISPLAYED, GEMINI_USED, LENS_USED,
    };
    use components_segmentation_platform_s1::embedder::home_modules::tips_manager::constants::{
        name_for_tip_identifier, tip_identifier_for_name,
    };

    const TEST_SIGNAL_NAME: &str = "test_signal";

    /// Stands in for a derived class of `TipsManager` in C++.
    struct TipsManagerStub {
        base: TipsManager,
    }

    impl TipsManagerStub {
        fn base(&mut self) -> &mut TipsManager {
            &mut self.base
        }
    }

    impl TipsManagerHandler for TipsManagerStub {
        fn handle_interaction(&mut self, _tip: TipIdentifier, _context: TipPresentationContext) {}
    }

    /// Writes `signal` with one occurrence at the current time, as
    /// `PopulatePrefsWithUnusedSignalData`.
    fn populate_prefs_with_unused_signal_data(pref_service: &PrefService) {
        let mut update = ScopedDictPrefUpdate::new(pref_service, TIPS_SIGNAL_HISTORY);
        update.get(|history| {
            let mut signal_history = Dict::new();
            signal_history.insert(
                FIRST_OBSERVED_TIME.to_owned(),
                time_to_value(wall_clock_now()),
            );
            signal_history.insert(
                LAST_OBSERVED_TIME.to_owned(),
                time_to_value(wall_clock_now()),
            );
            signal_history.insert(TOTAL_OCCURRENCES.to_owned(), Value::Int(1));
            history.insert(TEST_SIGNAL_NAME.to_owned(), Value::Dict(signal_history));
        });
    }

    /// `SignalHasExpectedCount`: whether `signal` has the count `expected_count`.
    fn signal_has_expected_count(
        signal: &str,
        expected_count: i32,
        pref_service: &PrefService,
    ) -> bool {
        let history = pref_service.get_dict(TIPS_SIGNAL_HISTORY);
        let Some(Value::Dict(signal_history)) = history.get(signal) else {
            return false;
        };
        matches!(
            signal_history.get(TOTAL_OCCURRENCES),
            Some(Value::Int(count)) if *count == expected_count
        )
    }

    /// Sets the last observed time of `signal` to `time`.
    fn set_last_observed_time(pref_service: &PrefService, signal: &str, time: Time) {
        let mut update = ScopedDictPrefUpdate::new(pref_service, TIPS_SIGNAL_HISTORY);
        update.get(|history| {
            if let Some(Value::Dict(signal_history)) = history.get_mut(signal) {
                signal_history.insert(LAST_OBSERVED_TIME.to_owned(), time_to_value(time));
            }
        });
    }

    struct Fixture {
        profile: Rc<PrefService>,
        local: Rc<PrefService>,
        manager: Option<TipsManagerStub>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                profile: make_profile_prefs(TipsManager::register_profile_prefs),
                local: make_profile_prefs(TipsManager::register_local_prefs),
                manager: None,
            }
        }

        fn create_tips_manager(&mut self) {
            self.manager = Some(TipsManagerStub {
                base: TipsManager::new(self.profile.clone(), self.local.clone()),
            });
        }

        fn manager(&mut self) -> &mut TipsManager {
            self.manager
                .as_mut()
                .expect("create_tips_manager was called")
                .base()
        }
    }

    #[test]
    fn notify_profile_signal_first_time() {
        let mut fixture = Fixture::new();
        fixture.create_tips_manager();
        assert!(fixture.manager().notify_signal(LENS_USED));
        assert!(signal_has_expected_count(LENS_USED, 1, &fixture.profile));
        assert!(!signal_has_expected_count(LENS_USED, 1, &fixture.local));
    }

    #[test]
    fn notify_profile_signal_multiple_times() {
        let mut fixture = Fixture::new();
        fixture.create_tips_manager();
        assert!(fixture.manager().notify_signal(LENS_USED));
        assert!(fixture.manager().notify_signal(LENS_USED));
        assert!(signal_has_expected_count(LENS_USED, 2, &fixture.profile));
        assert!(!signal_has_expected_count(LENS_USED, 2, &fixture.local));
    }

    #[test]
    fn notify_local_signal_first_time() {
        let mut fixture = Fixture::new();
        fixture.create_tips_manager();
        assert!(fixture
            .manager()
            .notify_signal(ADDRESS_BAR_POSITION_CHOICE_SCREEN_DISPLAYED));
        assert!(signal_has_expected_count(
            ADDRESS_BAR_POSITION_CHOICE_SCREEN_DISPLAYED,
            1,
            &fixture.local
        ));
        assert!(!signal_has_expected_count(
            ADDRESS_BAR_POSITION_CHOICE_SCREEN_DISPLAYED,
            1,
            &fixture.profile
        ));
    }

    #[test]
    fn notify_local_signal_multiple_times() {
        let mut fixture = Fixture::new();
        fixture.create_tips_manager();
        assert!(fixture
            .manager()
            .notify_signal(ADDRESS_BAR_POSITION_CHOICE_SCREEN_DISPLAYED));
        assert!(fixture
            .manager()
            .notify_signal(ADDRESS_BAR_POSITION_CHOICE_SCREEN_DISPLAYED));
        assert!(signal_has_expected_count(
            ADDRESS_BAR_POSITION_CHOICE_SCREEN_DISPLAYED,
            2,
            &fixture.local
        ));
        assert!(!signal_has_expected_count(
            ADDRESS_BAR_POSITION_CHOICE_SCREEN_DISPLAYED,
            2,
            &fixture.profile
        ));
    }

    #[test]
    fn remove_unused_signals_from_local_prefs() {
        let mut fixture = Fixture::new();
        populate_prefs_with_unused_signal_data(&fixture.local);
        assert!(!fixture
            .local
            .get_dict(TIPS_SIGNAL_HISTORY)
            .get(TEST_SIGNAL_NAME)
            .and_then(Value::as_dict)
            .is_some_and(Dict::is_empty));
        fixture.create_tips_manager();
        assert!(!fixture
            .local
            .get_dict(TIPS_SIGNAL_HISTORY)
            .contains_key(TEST_SIGNAL_NAME));
    }

    #[test]
    fn remove_unused_signals_from_profile_prefs() {
        let mut fixture = Fixture::new();
        populate_prefs_with_unused_signal_data(&fixture.profile);
        assert!(!fixture
            .profile
            .get_dict(TIPS_SIGNAL_HISTORY)
            .get(TEST_SIGNAL_NAME)
            .and_then(Value::as_dict)
            .is_some_and(Dict::is_empty));
        fixture.create_tips_manager();
        assert!(!fixture
            .profile
            .get_dict(TIPS_SIGNAL_HISTORY)
            .contains_key(TEST_SIGNAL_NAME));
    }

    #[test]
    fn was_signal_fired_returns_true_for_fired_signal() {
        let mut fixture = Fixture::new();
        fixture.create_tips_manager();
        assert!(fixture.manager().notify_signal(LENS_USED));
        assert!(fixture.manager().was_signal_fired(LENS_USED));
    }

    #[test]
    fn was_signal_fired_returns_false_for_unfired_signal() {
        let mut fixture = Fixture::new();
        fixture.create_tips_manager();
        assert!(!fixture.manager().was_signal_fired(LENS_USED));
    }

    #[test]
    fn was_signal_fired_within_returns_true_for_signal_within_window() {
        let mut fixture = Fixture::new();
        fixture.create_tips_manager();
        assert!(fixture.manager().notify_signal(LENS_USED));
        // Within 1 minute.
        assert!(fixture
            .manager()
            .was_signal_fired_within(LENS_USED, TimeDelta::from_minutes(1)));
    }

    #[test]
    fn was_signal_fired_within_returns_false_for_signal_outside_window() {
        let mut fixture = Fixture::new();
        fixture.create_tips_manager();
        assert!(fixture.manager().notify_signal(LENS_USED));
        // Simulate the signal being fired a long time ago.
        set_last_observed_time(
            &fixture.profile,
            LENS_USED,
            wall_clock_now() - TimeDelta::from_days(1),
        );
        // Within 1 minute.
        assert!(!fixture
            .manager()
            .was_signal_fired_within(LENS_USED, TimeDelta::from_minutes(1)));
    }

    #[test]
    fn was_signal_fired_within_returns_false_for_unfired_signal() {
        let mut fixture = Fixture::new();
        fixture.create_tips_manager();
        // Within 1 minute.
        assert!(!fixture
            .manager()
            .was_signal_fired_within(LENS_USED, TimeDelta::from_minutes(1)));
    }

    #[test]
    fn gemini_and_ai_mode_signals_are_profile_scoped() {
        let mut fixture = Fixture::new();
        fixture.create_tips_manager();
        assert!(!fixture
            .manager()
            .was_signal_fired_within(GEMINI_USED, TimeDelta::from_days(30)));
        assert!(!fixture
            .manager()
            .was_signal_fired_within(AI_MODE_USED, TimeDelta::from_days(30)));
        assert!(fixture.manager().notify_signal(GEMINI_USED));
        assert!(fixture.manager().notify_signal(AI_MODE_USED));
        assert!(signal_has_expected_count(GEMINI_USED, 1, &fixture.profile));
        assert!(!signal_has_expected_count(GEMINI_USED, 1, &fixture.local));
        assert!(signal_has_expected_count(AI_MODE_USED, 1, &fixture.profile));
        assert!(!signal_has_expected_count(AI_MODE_USED, 1, &fixture.local));
        assert!(fixture
            .manager()
            .was_signal_fired_within(GEMINI_USED, TimeDelta::from_days(30)));
        assert!(fixture
            .manager()
            .was_signal_fired_within(AI_MODE_USED, TimeDelta::from_days(30)));

        // Move both signals past the 30-day recency window and verify that they
        // expire.
        let past = wall_clock_now() - TimeDelta::from_days(31);
        set_last_observed_time(&fixture.profile, GEMINI_USED, past);
        set_last_observed_time(&fixture.profile, AI_MODE_USED, past);
        assert!(!fixture
            .manager()
            .was_signal_fired_within(GEMINI_USED, TimeDelta::from_days(30)));
        assert!(!fixture
            .manager()
            .was_signal_fired_within(AI_MODE_USED, TimeDelta::from_days(30)));
    }

    #[test]
    fn gemini_tip_identifier_name_round_trip() {
        assert_eq!("Gemini", name_for_tip_identifier(TipIdentifier::Gemini));
        assert_eq!(TipIdentifier::Gemini, tip_identifier_for_name(b"Gemini"));
        assert_eq!(
            TipIdentifier::Gemini,
            tip_identifier_for_name(name_for_tip_identifier(TipIdentifier::Gemini).as_bytes())
        );
    }
}
