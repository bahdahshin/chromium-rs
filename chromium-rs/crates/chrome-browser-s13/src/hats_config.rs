// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/hats/hats_config.{h,cc}`.
//!
//! The C++ file defines global `HatsConfig` constants. They are functions here,
//! because the constructors check the threshold at run time. Each function has
//! the C++ name in snake case, and returns the same values.

use ash_constants_s1::ash_features;
use ash_constants_s2::ash_pref_names as prefs;
use chromium_base::feature::Feature;
use chromium_base::time::TimeDelta;

/// `kMinDaysThreshold`: the HaTS onboarding experience is immediate.
const MIN_DAYS_THRESHOLD: i64 = 0;

/// `base::TimeDelta::InDaysFloored`: the whole days, rounded down.
fn in_days_floored(delta: TimeDelta) -> i64 {
    delta.in_secs_floored().div_euclid(SECONDS_PER_DAY)
}

const SECONDS_PER_DAY: i64 = 24 * 60 * 60;

/// `HatsConfig`: the settings of one survey.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HatsConfig {
    /// The Chrome OS feature that says whether the survey is enabled, and its
    /// parameters.
    pub feature: &'static Feature,
    /// The time after the initial login or OOBE after which the notification
    /// may be shown.
    pub new_device_threshold: TimeDelta,
    /// The name of the boolean pref that stores whether the device was
    /// selected for the current survey cycle.
    pub is_selected_pref_name: &'static str,
    /// The name of the int64 pref with the current survey cycle end.
    pub cycle_end_timestamp_pref_name: &'static str,
    /// The name of the int64 pref with the last interaction with this survey.
    /// Only set for prioritized surveys.
    pub survey_last_interaction_timestamp_pref_name: Option<&'static str>,
    /// The time after an interaction after which the survey may be shown again.
    /// Only for prioritized surveys.
    pub threshold_time: TimeDelta,
    /// A prioritized survey has its own, shorter, global cooldown.
    pub prioritized: bool,
}

impl HatsConfig {
    /// The constructor without prioritization.
    ///
    /// # Panics
    ///
    /// Panics if `new_device_threshold` is below the minimum of zero days.
    pub fn new(
        feature: &'static Feature,
        new_device_threshold: TimeDelta,
        is_selected_pref_name: &'static str,
        cycle_end_timestamp_pref_name: &'static str,
    ) -> Self {
        assert!(in_days_floored(new_device_threshold) >= MIN_DAYS_THRESHOLD);
        Self {
            feature,
            new_device_threshold,
            is_selected_pref_name,
            cycle_end_timestamp_pref_name,
            survey_last_interaction_timestamp_pref_name: None,
            threshold_time: TimeDelta::default(),
            prioritized: false,
        }
    }

    /// The constructor that makes the survey prioritized.
    ///
    /// # Panics
    ///
    /// Panics if `new_device_threshold` is below the minimum of zero days.
    pub fn new_prioritized(
        feature: &'static Feature,
        new_device_threshold: TimeDelta,
        is_selected_pref_name: &'static str,
        cycle_end_timestamp_pref_name: &'static str,
        survey_last_interaction_timestamp_pref_name: &'static str,
        threshold_time: TimeDelta,
    ) -> Self {
        assert!(in_days_floored(new_device_threshold) >= MIN_DAYS_THRESHOLD);
        Self {
            feature,
            new_device_threshold,
            is_selected_pref_name,
            cycle_end_timestamp_pref_name,
            survey_last_interaction_timestamp_pref_name: Some(
                survey_last_interaction_timestamp_pref_name,
            ),
            threshold_time,
            prioritized: true,
        }
    }
}

/// `kHatsGeneralSurvey`.
pub fn hats_general_survey() -> HatsConfig {
    HatsConfig::new(
        &ash_features::HAPPINESS_TRACKING_SYSTEM,
        TimeDelta::from_days(7),
        prefs::HATS_DEVICE_IS_SELECTED,
        prefs::HATS_SURVEY_CYCLE_END_TIMESTAMP,
    )
}

/// `kHatsStabilitySurvey`.
pub fn hats_stability_survey() -> HatsConfig {
    HatsConfig::new(
        &ash_features::HAPPINESS_TRACKING_SYSTEM_STABILITY,
        TimeDelta::from_days(7),
        prefs::HATS_STABILITY_DEVICE_IS_SELECTED,
        prefs::HATS_STABILITY_SURVEY_CYCLE_END_TS,
    )
}

/// `kHatsPerformanceSurvey`.
pub fn hats_performance_survey() -> HatsConfig {
    HatsConfig::new(
        &ash_features::HAPPINESS_TRACKING_SYSTEM_PERFORMANCE,
        TimeDelta::from_days(7),
        prefs::HATS_PERFORMANCE_DEVICE_IS_SELECTED,
        prefs::HATS_PERFORMANCE_SURVEY_CYCLE_END_TS,
    )
}

/// `kHatsAudioSurvey`.
pub fn hats_audio_survey() -> HatsConfig {
    HatsConfig::new(
        &ash_features::HAPPINESS_TRACKING_SYSTEM_AUDIO,
        TimeDelta::from_days(90),
        prefs::HATS_AUDIO_DEVICE_IS_SELECTED,
        prefs::HATS_AUDIO_SURVEY_CYCLE_END_TS,
    )
}

/// `kHatsBluetoothAudioSurvey`.
pub fn hats_bluetooth_audio_survey() -> HatsConfig {
    HatsConfig::new(
        &ash_features::HAPPINESS_TRACKING_SYSTEM_BLUETOOTH_AUDIO,
        TimeDelta::from_days(90),
        prefs::HATS_BLUETOOTH_AUDIO_DEVICE_IS_SELECTED,
        prefs::HATS_BLUETOOTH_AUDIO_SURVEY_CYCLE_END_TS,
    )
}

/// `kHatsCameraAppSurvey`.
pub fn hats_camera_app_survey() -> HatsConfig {
    HatsConfig::new(
        &ash_features::HAPPINESS_TRACKING_SYSTEM_CAMERA_APP,
        TimeDelta::from_days(90),
        prefs::HATS_CAMERA_APP_DEVICE_IS_SELECTED,
        prefs::HATS_CAMERA_APP_SURVEY_CYCLE_END_TS,
    )
}

/// `kHatsGeneralCameraSurvey`.
pub fn hats_general_camera_survey() -> HatsConfig {
    HatsConfig::new(
        &ash_features::HAPPINESS_TRACKING_GENERAL_CAMERA,
        TimeDelta::from_days(90),
        prefs::HATS_GENERAL_CAMERA_IS_SELECTED,
        prefs::HATS_GENERAL_CAMERA_SURVEY_CYCLE_END_TS,
    )
}

/// `kHatsGeneralCameraPrioritizedSurvey`.
pub fn hats_general_camera_prioritized_survey() -> HatsConfig {
    HatsConfig::new_prioritized(
        &ash_features::HAPPINESS_TRACKING_GENERAL_CAMERA_PRIORITIZED,
        TimeDelta::from_days(7),
        prefs::HATS_GENERAL_CAMERA_PRIORITIZED_IS_SELECTED,
        prefs::HATS_GENERAL_CAMERA_PRIORITIZED_SURVEY_CYCLE_END_TS,
        prefs::HATS_GENERAL_CAMERA_PRIORITIZED_LAST_INTERACTION_TIMESTAMP,
        TimeDelta::from_days(120),
    )
}

/// `kHatsBatteryLifeSurvey`.
pub fn hats_battery_life_survey() -> HatsConfig {
    HatsConfig::new(
        &ash_features::HAPPINESS_TRACKING_SYSTEM_BATTERY_LIFE,
        TimeDelta::from_days(7),
        prefs::HATS_BATTERY_LIFE_IS_SELECTED,
        prefs::HATS_BATTERY_LIFE_CYCLE_END_TS,
    )
}

/// `kHatsPeripheralsSurvey`.
pub fn hats_peripherals_survey() -> HatsConfig {
    HatsConfig::new(
        &ash_features::HAPPINESS_TRACKING_SYSTEM_PERIPHERALS,
        TimeDelta::from_days(7),
        prefs::HATS_PERIPHERALS_IS_SELECTED,
        prefs::HATS_PERIPHERALS_CYCLE_END_TS,
    )
}

/// `kHatsSlowAndLaggyDeepDive`.
pub fn hats_slow_and_laggy_deep_dive() -> HatsConfig {
    HatsConfig::new(
        &ash_features::HAPPINESS_TRACKING_SYSTEM_SLOW_AND_LAGGY_DEEP_DIVE,
        TimeDelta::from_days(7),
        prefs::HATS_SLOW_AND_LAGGY_DEEP_DIVE_SURVEY_IS_SELECTED,
        prefs::HATS_SLOW_AND_LAGGY_DEEP_DIVE_SURVEY_CYCLE_END_TS,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_survey_values() {
        let config = hats_general_survey();
        assert_eq!(config.feature.name, "HappinessTrackingSystem");
        assert_eq!(config.new_device_threshold, TimeDelta::from_days(7));
        assert_eq!(config.is_selected_pref_name, "hats_device_is_selected");
        assert!(!config.prioritized);
        assert_eq!(config.survey_last_interaction_timestamp_pref_name, None);
        assert_eq!(config.threshold_time, TimeDelta::default());
    }

    #[test]
    fn prioritized_survey_values() {
        let config = hats_general_camera_prioritized_survey();
        assert!(config.prioritized);
        assert_eq!(config.threshold_time, TimeDelta::from_days(120));
        assert_eq!(
            config.survey_last_interaction_timestamp_pref_name,
            Some(prefs::HATS_GENERAL_CAMERA_PRIORITIZED_LAST_INTERACTION_TIMESTAMP)
        );
    }

    #[test]
    #[should_panic]
    fn negative_threshold_is_rejected() {
        let _ = HatsConfig::new(
            &ash_features::HAPPINESS_TRACKING_SYSTEM,
            TimeDelta::from_days(-1),
            prefs::HATS_DEVICE_IS_SELECTED,
            prefs::HATS_SURVEY_CYCLE_END_TIMESTAMP,
        );
    }
}
