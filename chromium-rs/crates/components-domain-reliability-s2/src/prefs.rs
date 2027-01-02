// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/performance_manager/public/user_tuning/prefs.h: the
//! preference names, their values, the enums and the functions. The functions
//! are defined in prefs.cc, which is in no crate, so they are the trait
//! [`UserTuningPrefs`], which the implementation provides.

use chromium_base::time::{Time, TimeDelta};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_registry_syncable::PrefRegistrySyncable;
use components_prefs_s2::pref_service::PrefService;

/// `MemorySaverModeState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MemorySaverModeState {
    Disabled = 0,
    /// This option is now deprecated. It was only ever available behind an
    /// unlaunched experiment.
    Deprecated = 1,
    Enabled = 2,
}

/// `MemorySaverModeAggressiveness`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MemorySaverModeAggressiveness {
    Conservative = 0,
    Medium = 1,
    Aggressive = 2,
}

impl MemorySaverModeAggressiveness {
    /// `kMaxValue`, the last value of the enum.
    pub const MAX_VALUE: Self = Self::Aggressive;
}

/// `BatterySaverModeState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BatterySaverModeState {
    Disabled = 0,
    EnabledBelowThreshold = 1,
    EnabledOnBattery = 2,
    Enabled = 3,
}

/// The preference names and values, in the order of the C++ header. The
/// names are the same as in the C++ code, so that stored values stay valid.
pub const K_MEMORY_SAVER_MODE_ENABLED: &str = "performance_tuning.high_efficiency_mode.enabled";
pub const K_MEMORY_SAVER_MODE_STATE: &str = "performance_tuning.high_efficiency_mode.state";
pub const K_MEMORY_SAVER_MODE_TIME_BEFORE_DISCARD_IN_MINUTES: &str =
    "performance_tuning.high_efficiency_mode.time_before_discard_in_minutes";
pub const K_MEMORY_SAVER_MODE_AGGRESSIVENESS: &str =
    "performance_tuning.high_efficiency_mode.aggressiveness";
pub const K_BATTERY_SAVER_MODE_STATE: &str = "performance_tuning.battery_saver_mode.state";
pub const K_LAST_BATTERY_USE_TIMESTAMP: &str = "performance_tuning.last_battery_use.timestamp";
pub const K_TAB_DISCARDING_EXCEPTIONS: &str = "performance_tuning.tab_discarding.exceptions";
pub const K_TAB_DISCARDING_EXCEPTIONS_WITH_TIME: &str =
    "performance_tuning.tab_discarding.exceptions_with_time";
pub const K_MANAGED_TAB_DISCARDING_EXCEPTIONS: &str =
    "performance_tuning.tab_discarding.exceptions_managed";
pub const K_FORCE_FOREGROUND_PRIORITY_FOR_ALL_TABS: &str =
    "performance_tuning.force_foreground_priority_for_all_tabs";
pub const K_FORCE_FOREGROUND_PRIORITY_FOR_URLS: &str =
    "performance_tuning.force_foreground_priority_for_urls";
pub const K_DISCARD_RING_TREATMENT_ENABLED: &str =
    "performance_tuning.discard_ring_treatment.enabled";
pub const K_TAB_FREEZING_ENABLED: &str = "performance_tuning.tab_freezing.enabled";
pub const K_PERFORMANCE_INTERVENTION_NOTIFICATION_ENABLED: &str =
    "performance_tuning.intervention_notification.enabled";
pub const K_PERFORMANCE_INTERVENTION_NOTIFICATION_LAST_SHOWN: &str =
    "performance_tuning.intervention_notification.last_shown";
pub const K_PERFORMANCE_INTERVENTION_NOTIFICATION_ACCEPT_HISTORY: &str =
    "performance_tuning.intervention_notification.accept_history2";
pub const K_DEFAULT_MEMORY_SAVER_MODE_TIME_BEFORE_DISCARD_IN_MINUTES: i32 = 120;

/// The functions declared in `prefs.h`. They have no receiver: the C++ functions
/// are free functions that take the `PrefService` (or a registry) as their first
/// argument. The implementation in prefs.cc is not in any crate.
pub trait UserTuningPrefs {
    /// `IsForceForegroundPriorityForAllTabsEnabled`.
    fn is_force_foreground_priority_for_all_tabs_enabled(pref_service: &PrefService) -> bool;

    /// `RegisterLocalStatePrefs`. Desktop-only preferences are omitted on Android.
    fn register_local_state_prefs(registry: &mut PrefRegistrySimple);

    /// `RegisterProfilePrefs`.
    fn register_profile_prefs(registry: &mut PrefRegistrySyncable);

    /// `GetCurrentMemorySaverModeState`.
    fn get_current_memory_saver_mode_state(pref_service: &PrefService) -> MemorySaverModeState;

    /// `GetCurrentMemorySaverMode`.
    fn get_current_memory_saver_mode(pref_service: &PrefService) -> MemorySaverModeAggressiveness;

    /// `GetCurrentMemorySaverModeTimeBeforeDiscard`.
    fn get_current_memory_saver_mode_time_before_discard(pref_service: &PrefService) -> TimeDelta;

    /// `GetCurrentBatterySaverModeState`.
    fn get_current_battery_saver_mode_state(pref_service: &PrefService) -> BatterySaverModeState;

    /// `ShouldShowDiscardRingTreatment`.
    fn should_show_discard_ring_treatment(pref_service: &PrefService) -> bool;

    /// `ShouldShowPerformanceInterventionNotification`.
    fn should_show_performance_intervention_notification(pref_service: &PrefService) -> bool;

    /// `MigrateMemorySaverModePref`: migrates the old boolean preference to the
    /// integer one. Done once at startup.
    fn migrate_memory_saver_mode_pref(pref_service: &mut PrefService);

    /// `MigrateMultiStateMemorySaverModePref`: migrates `kDeprecated` to `kEnabled`.
    fn migrate_multi_state_memory_saver_mode_pref(pref_service: &mut PrefService);

    /// `IsSiteInTabDiscardExceptionsList`.
    fn is_site_in_tab_discard_exceptions_list(pref_service: &PrefService, site: &str) -> bool;

    /// `AddSiteToTabDiscardExceptionsList`.
    fn add_site_to_tab_discard_exceptions_list(pref_service: &mut PrefService, site: &str);

    /// `GetTabDiscardExceptionsBetween`: the patterns of the exceptions that were
    /// modified or created during the time range.
    fn get_tab_discard_exceptions_between(
        pref_service: &PrefService,
        period_start: Time,
        period_end: Time,
    ) -> Vec<String>;

    /// `ClearTabDiscardExceptions`: clears the exceptions modified or created
    /// during the time range.
    fn clear_tab_discard_exceptions(
        pref_service: &mut PrefService,
        delete_begin: Time,
        delete_end: Time,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values() {
        assert_eq!(MemorySaverModeState::Disabled as i32, 0);
        assert_eq!(MemorySaverModeState::Deprecated as i32, 1);
        assert_eq!(MemorySaverModeState::Enabled as i32, 2);
        assert_eq!(MemorySaverModeAggressiveness::Conservative as i32, 0);
        assert_eq!(
            MemorySaverModeAggressiveness::MAX_VALUE,
            MemorySaverModeAggressiveness::Aggressive
        );
        assert_eq!(BatterySaverModeState::Disabled as i32, 0);
        assert_eq!(BatterySaverModeState::Enabled as i32, 3);
    }

    #[test]
    fn default_discard_time() {
        assert_eq!(
            K_DEFAULT_MEMORY_SAVER_MODE_TIME_BEFORE_DISCARD_IN_MINUTES,
            120
        );
        assert_eq!(
            K_MEMORY_SAVER_MODE_TIME_BEFORE_DISCARD_IN_MINUTES,
            "performance_tuning.high_efficiency_mode.time_before_discard_in_minutes"
        );
    }
}
