// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/human_presence/human_presence_configuration.{h,cc}`.
//!
//! Two things that the C++ takes from other code are passed in here:
//!
//! - `hps::FeatureConfig` is a protocol buffer in `hps_service.proto`, which
//!   is not in the source tree. [`FeatureConfig`] has the fields that this
//!   file reads and sets. The filter cases [`FILTER_CONFIG_BASIC`],
//!   [`FILTER_CONFIG_CONSECUTIVE_RESULTS`] and [`FILTER_CONFIG_AVERAGE`] are
//!   the values 1, 2 and 3 that the C++ tests give for `filter_config_case`
//!   (`"1"` is the basic filter). The proto file is not in the source tree, so
//!   the numbers of its oneof cannot be compared.
//! - The field trial API (`base::GetFieldTrialParamsByFeature` and the
//!   `GetFieldTrialParamByFeatureAs*` functions) reads the parameters of a
//!   feature only when the feature is enabled. [`FeatureTrial`] holds the
//!   feature, whether it is enabled, and its parameters, and gives these
//!   reads. The `FeatureList` of `chromium-base` does not show all of a
//!   feature's parameters, so the caller gives them.

use std::collections::BTreeMap;

use chromium_base::feature::Feature;
use chromium_base::time::TimeDelta;

use ash_constants_s1::ash_features::{QUICK_DIM, SNOOPING_PROTECTION};

/// `hps::FeatureConfig::kBasicFilterConfig`.
pub const FILTER_CONFIG_BASIC: i32 = 1;
/// `hps::FeatureConfig::kConsecutiveResultsFilterConfig`.
pub const FILTER_CONFIG_CONSECUTIVE_RESULTS: i32 = 2;
/// `hps::FeatureConfig::kAverageFilterConfig`.
pub const FILTER_CONFIG_AVERAGE: i32 = 3;

/// `hps::ConsecutiveResultsFilterConfig`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConsecutiveResultsFilterConfig {
    pub positive_count_threshold: i32,
    pub negative_count_threshold: i32,
    pub uncertain_count_threshold: i32,
    pub positive_score_threshold: i32,
    pub negative_score_threshold: i32,
}

/// `hps::AverageFilterConfig`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AverageFilterConfig {
    pub average_window_size: i32,
    pub positive_score_threshold: i32,
    pub negative_score_threshold: i32,
    pub default_uncertain_score: i32,
}

/// The `oneof filter_config` of `hps::FeatureConfig`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterConfig {
    /// `mutable_basic_filter_config()`: the basic filter has no fields.
    Basic,
    ConsecutiveResults(ConsecutiveResultsFilterConfig),
    Average(AverageFilterConfig),
}

/// `hps::FeatureConfig`, with the fields that this file uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FeatureConfig {
    /// `None` when no filter is set, which is the `FILTER_CONFIG_NOT_SET` case.
    pub filter_config: Option<FilterConfig>,
}

impl FeatureConfig {
    /// `filter_config_case()`: the number of the set case, or `0`.
    pub fn filter_config_case(&self) -> i32 {
        match self.filter_config {
            None => 0,
            Some(FilterConfig::Basic) => FILTER_CONFIG_BASIC,
            Some(FilterConfig::ConsecutiveResults(_)) => FILTER_CONFIG_CONSECUTIVE_RESULTS,
            Some(FilterConfig::Average(_)) => FILTER_CONFIG_AVERAGE,
        }
    }
}

/// The state of one feature, as the field trial API reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureTrial {
    pub feature: Feature,
    pub enabled: bool,
    /// The parameters, by their full name, such as `QuickDim_filter_config_case`.
    pub params: BTreeMap<String, String>,
}

impl FeatureTrial {
    /// `GetFieldTrialParamsByFeature`: the parameters, which are empty when
    /// the feature is off.
    fn params_if_enabled(&self) -> &BTreeMap<String, String> {
        static EMPTY: BTreeMap<String, String> = BTreeMap::new();
        if self.enabled {
            &self.params
        } else {
            &EMPTY
        }
    }

    /// `GetFieldTrialParamByFeatureAsInt`: the int value, or `default_value`
    /// when the feature is off, the parameter is not set, or it is not an int.
    pub fn param_as_int(&self, param_name: &str, default_value: i32) -> i32 {
        self.params_if_enabled()
            .get(param_name)
            .and_then(|value| value.parse::<i32>().ok())
            .unwrap_or(default_value)
    }

    /// `GetFieldTrialParamByFeatureAsBool`: `"true"` and `"false"` are read,
    /// and anything else gives `default_value`.
    pub fn param_as_bool(&self, param_name: &str, default_value: bool) -> bool {
        match self.params_if_enabled().get(param_name).map(String::as_str) {
            Some("true") => true,
            Some("false") => false,
            _ => default_value,
        }
    }

    /// `GetIntParam`: the parameter named `feature name + "_" + param name`.
    fn get_int_param(&self, param_name: &str) -> Option<i32> {
        let full_param_name = format!("{}_{}", self.feature.name, param_name);
        self.params_if_enabled()
            .get(&full_param_name)
            .and_then(|value| value.parse::<i32>().ok())
    }
}

/// `GetDefaultSnoopingProtectionConfig`.
fn get_default_snooping_protection_config() -> FeatureConfig {
    // Three consecutive positive/negative/unknown frames are required to change
    // the second person presence state to reduce noise.
    FeatureConfig {
        filter_config: Some(FilterConfig::ConsecutiveResults(
            ConsecutiveResultsFilterConfig {
                positive_count_threshold: 3,
                negative_count_threshold: 3,
                uncertain_count_threshold: 3,
                positive_score_threshold: 40,
                negative_score_threshold: 40,
            },
        )),
    }
}

/// `GetDefaultLockOnLeaveConfig`.
fn get_default_lock_on_leave_config() -> FeatureConfig {
    FeatureConfig {
        filter_config: Some(FilterConfig::ConsecutiveResults(
            ConsecutiveResultsFilterConfig {
                // Any positive result will undim the screen.
                positive_count_threshold: 1,
                // Only dim if at least two consecutive negative result.
                negative_count_threshold: 2,
                // UNKNOWN will not undim, but it will block quick dim, so it
                // should also be fired with confidence.
                uncertain_count_threshold: 2,
                positive_score_threshold: 0,
                negative_score_threshold: 0,
            },
        )),
    }
}

/// `ConstructFilterConfigFromFeatureParams`. When the feature has no
/// parameters, the default is returned. A missing or unknown case, or a
/// missing parameter of a case, gives `None`.
fn construct_filter_config_from_feature_params(
    trial: &FeatureTrial,
    default_value: FeatureConfig,
) -> Option<FeatureConfig> {
    // Returns the default if no params are set.
    if trial.params_if_enabled().is_empty() {
        return Some(default_value);
    }

    let Some(filter_config_case) = trial.get_int_param("filter_config_case") else {
        // Filter config error: missing param filter_config_case.
        return None;
    };

    match filter_config_case {
        FILTER_CONFIG_BASIC => Some(FeatureConfig {
            filter_config: Some(FilterConfig::Basic),
        }),
        FILTER_CONFIG_CONSECUTIVE_RESULTS => {
            let positive_count_threshold = trial.get_int_param("positive_count_threshold");
            let negative_count_threshold = trial.get_int_param("negative_count_threshold");
            let uncertain_count_threshold = trial.get_int_param("uncertain_count_threshold");
            let positive_score_threshold = trial.get_int_param("positive_score_threshold");
            let negative_score_threshold = trial.get_int_param("negative_score_threshold");
            // Filter config error: missing params for ConsecutiveResultsFilterConfig.
            Some(FeatureConfig {
                filter_config: Some(FilterConfig::ConsecutiveResults(
                    ConsecutiveResultsFilterConfig {
                        positive_count_threshold: positive_count_threshold?,
                        negative_count_threshold: negative_count_threshold?,
                        uncertain_count_threshold: uncertain_count_threshold?,
                        positive_score_threshold: positive_score_threshold?,
                        negative_score_threshold: negative_score_threshold?,
                    },
                )),
            })
        }
        FILTER_CONFIG_AVERAGE => {
            let average_window_size = trial.get_int_param("average_window_size");
            let positive_score_threshold = trial.get_int_param("positive_score_threshold");
            let negative_score_threshold = trial.get_int_param("negative_score_threshold");
            let default_uncertain_score = trial.get_int_param("default_uncertain_score");
            // Filter config error: missing params for AverageFilterConfig.
            Some(FeatureConfig {
                filter_config: Some(FilterConfig::Average(AverageFilterConfig {
                    average_window_size: average_window_size?,
                    positive_score_threshold: positive_score_threshold?,
                    negative_score_threshold: negative_score_threshold?,
                    default_uncertain_score: default_uncertain_score?,
                })),
            })
        }
        _ => None,
    }
}

/// `GetEnableLockOnLeaveConfig`: the filter config of the QuickDim feature.
pub fn get_enable_lock_on_leave_config(quick_dim: &FeatureTrial) -> Option<FeatureConfig> {
    construct_filter_config_from_feature_params(quick_dim, get_default_lock_on_leave_config())
}

/// `GetEnableSnoopingProtectionConfig`: the filter config of the snooping
/// protection feature.
pub fn get_enable_snooping_protection_config(
    snooping_protection: &FeatureTrial,
) -> Option<FeatureConfig> {
    construct_filter_config_from_feature_params(
        snooping_protection,
        get_default_snooping_protection_config(),
    )
}

/// `GetQuickDimDelay`.
pub fn get_quick_dim_delay(quick_dim: &FeatureTrial) -> TimeDelta {
    let default_ms = TimeDelta::from_secs(10).in_millis();
    let quick_dim_ms = quick_dim.param_as_int("QuickDim_quick_dim_ms", default_ms as i32);
    TimeDelta::from_millis(i64::from(quick_dim_ms))
}

/// `GetQuickLockDelay`.
pub fn get_quick_lock_delay(quick_dim: &FeatureTrial) -> TimeDelta {
    let default_ms = TimeDelta::from_secs(130).in_millis();
    let quick_lock_ms = quick_dim.param_as_int("QuickDim_quick_lock_ms", default_ms as i32);
    TimeDelta::from_millis(i64::from(quick_lock_ms))
}

/// `GetQuickDimFeedbackEnabled`.
pub fn get_quick_dim_feedback_enabled(quick_dim: &FeatureTrial) -> bool {
    quick_dim.param_as_bool("QuickDim_send_feedback_if_undimmed", false)
}

/// `GetSnoopingProtectionPositiveWindow`.
pub fn get_snooping_protection_positive_window(snooping_protection: &FeatureTrial) -> TimeDelta {
    let default_ms = TimeDelta::from_secs(3).in_millis();
    let pos_window_ms =
        snooping_protection.param_as_int("SnoopingProtection_pos_window_ms", default_ms as i32);
    TimeDelta::from_millis(i64::from(pos_window_ms))
}

/// The state of the QuickDim feature, enabled or not, with its parameters.
pub fn quick_dim_trial(enabled: bool, params: BTreeMap<String, String>) -> FeatureTrial {
    FeatureTrial {
        feature: QUICK_DIM,
        enabled,
        params,
    }
}

/// The state of the SnoopingProtection feature, enabled or not, with its
/// parameters.
pub fn snooping_protection_trial(enabled: bool, params: BTreeMap<String, String>) -> FeatureTrial {
    FeatureTrial {
        feature: SNOOPING_PROTECTION,
        enabled,
        params,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    fn consecutive(values: [i32; 5]) -> FeatureConfig {
        FeatureConfig {
            filter_config: Some(FilterConfig::ConsecutiveResults(
                ConsecutiveResultsFilterConfig {
                    positive_count_threshold: values[0],
                    negative_count_threshold: values[1],
                    uncertain_count_threshold: values[2],
                    positive_score_threshold: values[3],
                    negative_score_threshold: values[4],
                },
            )),
        }
    }

    #[test]
    fn empty_params_valid() {
        let quick_dim = quick_dim_trial(true, BTreeMap::new());
        let snooping = snooping_protection_trial(true, BTreeMap::new());
        assert_eq!(
            get_enable_lock_on_leave_config(&quick_dim).map(|config| config.filter_config_case()),
            Some(FILTER_CONFIG_CONSECUTIVE_RESULTS)
        );
        assert_eq!(
            get_enable_snooping_protection_config(&snooping)
                .map(|config| config.filter_config_case()),
            Some(FILTER_CONFIG_CONSECUTIVE_RESULTS)
        );
        assert_eq!(
            get_enable_lock_on_leave_config(&quick_dim_trial(true, BTreeMap::new())),
            Some(consecutive([1, 2, 2, 0, 0]))
        );
        assert_eq!(
            get_enable_snooping_protection_config(&snooping),
            Some(consecutive([3, 3, 3, 40, 40]))
        );
    }

    #[test]
    fn disabled_feature_gives_the_default_config() {
        let quick_dim = quick_dim_trial(false, params(&[("QuickDim_filter_config_case", "1")]));
        assert_eq!(
            get_enable_lock_on_leave_config(&quick_dim),
            Some(consecutive([1, 2, 2, 0, 0]))
        );
    }

    #[test]
    fn return_null_if_type_is_not_recognizable_lock_on_leave() {
        let quick_dim = quick_dim_trial(true, params(&[("QuickDim_filter_config_case", "0")]));
        assert_eq!(get_enable_lock_on_leave_config(&quick_dim), None);
    }

    #[test]
    fn return_null_if_type_is_not_recognizable_snooping_protection() {
        let snooping = snooping_protection_trial(
            true,
            params(&[("SnoopingProtection_filter_config_case", "0")]),
        );
        assert_eq!(get_enable_snooping_protection_config(&snooping), None);
    }

    #[test]
    fn missing_filter_config_case_gives_null() {
        let quick_dim =
            quick_dim_trial(true, params(&[("QuickDim_positive_count_threshold", "3")]));
        assert_eq!(get_enable_lock_on_leave_config(&quick_dim), None);
    }

    #[test]
    fn verify_basic_filter_config_lock_on_leave() {
        let quick_dim = quick_dim_trial(true, params(&[("QuickDim_filter_config_case", "1")]));
        let expected = FeatureConfig {
            filter_config: Some(FilterConfig::Basic),
        };
        assert_eq!(get_enable_lock_on_leave_config(&quick_dim), Some(expected));
    }

    #[test]
    fn verify_basic_filter_config_snooping_protection() {
        let snooping = snooping_protection_trial(
            true,
            params(&[("SnoopingProtection_filter_config_case", "1")]),
        );
        let expected = FeatureConfig {
            filter_config: Some(FilterConfig::Basic),
        };
        assert_eq!(
            get_enable_snooping_protection_config(&snooping),
            Some(expected)
        );
    }

    #[test]
    fn verify_consecutive_results_filter_config_lock_on_leave() {
        let quick_dim = quick_dim_trial(
            true,
            params(&[
                ("QuickDim_filter_config_case", "2"),
                ("QuickDim_positive_count_threshold", "3"),
                ("QuickDim_negative_count_threshold", "4"),
                ("QuickDim_uncertain_count_threshold", "5"),
                ("QuickDim_positive_score_threshold", "7"),
                ("QuickDim_negative_score_threshold", "6"),
            ]),
        );
        assert_eq!(
            get_enable_lock_on_leave_config(&quick_dim),
            Some(consecutive([3, 4, 5, 7, 6]))
        );
    }

    #[test]
    fn verify_consecutive_results_filter_config_snooping_protection() {
        let snooping = snooping_protection_trial(
            true,
            params(&[
                ("SnoopingProtection_filter_config_case", "2"),
                ("SnoopingProtection_positive_count_threshold", "3"),
                ("SnoopingProtection_negative_count_threshold", "4"),
                ("SnoopingProtection_uncertain_count_threshold", "5"),
                ("SnoopingProtection_positive_score_threshold", "7"),
                ("SnoopingProtection_negative_score_threshold", "6"),
            ]),
        );
        assert_eq!(
            get_enable_snooping_protection_config(&snooping),
            Some(consecutive([3, 4, 5, 7, 6]))
        );
    }

    #[test]
    fn verify_average_filter_config_lock_on_leave() {
        let quick_dim = quick_dim_trial(
            true,
            params(&[
                ("QuickDim_filter_config_case", "3"),
                ("QuickDim_average_window_size", "4"),
                ("QuickDim_positive_score_threshold", "5"),
                ("QuickDim_negative_score_threshold", "6"),
                ("QuickDim_default_uncertain_score", "7"),
            ]),
        );
        let expected = FeatureConfig {
            filter_config: Some(FilterConfig::Average(AverageFilterConfig {
                average_window_size: 4,
                positive_score_threshold: 5,
                negative_score_threshold: 6,
                default_uncertain_score: 7,
            })),
        };
        assert_eq!(get_enable_lock_on_leave_config(&quick_dim), Some(expected));
    }

    #[test]
    fn verify_average_filter_config_snooping_protection() {
        let snooping = snooping_protection_trial(
            true,
            params(&[
                ("SnoopingProtection_filter_config_case", "3"),
                ("SnoopingProtection_average_window_size", "4"),
                ("SnoopingProtection_positive_score_threshold", "5"),
                ("SnoopingProtection_negative_score_threshold", "6"),
                ("SnoopingProtection_default_uncertain_score", "7"),
            ]),
        );
        let expected = FeatureConfig {
            filter_config: Some(FilterConfig::Average(AverageFilterConfig {
                average_window_size: 4,
                positive_score_threshold: 5,
                negative_score_threshold: 6,
                default_uncertain_score: 7,
            })),
        };
        assert_eq!(
            get_enable_snooping_protection_config(&snooping),
            Some(expected)
        );
    }

    #[test]
    fn delays_and_flags_use_the_defaults_and_the_params() {
        let quick_dim = quick_dim_trial(true, BTreeMap::new());
        assert_eq!(get_quick_dim_delay(&quick_dim), TimeDelta::from_secs(10));
        assert_eq!(get_quick_lock_delay(&quick_dim), TimeDelta::from_secs(130));
        assert!(!get_quick_dim_feedback_enabled(&quick_dim));
        let snooping = snooping_protection_trial(true, BTreeMap::new());
        assert_eq!(
            get_snooping_protection_positive_window(&snooping),
            TimeDelta::from_secs(3)
        );

        let quick_dim = quick_dim_trial(
            true,
            params(&[
                ("QuickDim_quick_dim_ms", "2500"),
                ("QuickDim_quick_lock_ms", "bad"),
                ("QuickDim_send_feedback_if_undimmed", "true"),
            ]),
        );
        assert_eq!(
            get_quick_dim_delay(&quick_dim),
            TimeDelta::from_millis(2500)
        );
        assert_eq!(get_quick_lock_delay(&quick_dim), TimeDelta::from_secs(130));
        assert!(get_quick_dim_feedback_enabled(&quick_dim));

        // A disabled feature gives the defaults, whatever its parameters.
        let disabled = quick_dim_trial(false, params(&[("QuickDim_quick_dim_ms", "2500")]));
        assert_eq!(get_quick_dim_delay(&disabled), TimeDelta::from_secs(10));
    }
}
