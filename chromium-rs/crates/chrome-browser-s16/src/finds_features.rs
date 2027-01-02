// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/finds/core/finds_features.{h,cc}`.
//!
//! The feature names are the C++ identifiers without the leading `k`. Each
//! parameter has the name and the default of its C++ `FeatureParam`.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kChromeFinds`.
pub const CHROME_FINDS: Feature = Feature {
    name: "ChromeFinds",
    enabled_by_default: false,
};

/// `kChromeFindsInternals`.
pub const CHROME_FINDS_INTERNALS: Feature = Feature {
    name: "ChromeFindsInternals",
    enabled_by_default: false,
};

/// `kModelExecutionCooldownDurationInDays`.
pub const MODEL_EXECUTION_COOLDOWN_DURATION_IN_DAYS: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "model_execution_cooldown_duration_in_days",
    default: 7,
};

/// `kHistoryTimeWindowInDays`.
pub const HISTORY_TIME_WINDOW_IN_DAYS: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "history_time_window_in_days",
    default: 7,
};

/// `kThemeCooldownDurationInDays`.
pub const THEME_COOLDOWN_DURATION_IN_DAYS: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "theme_cooldown_duration_in_days",
    default: 28,
};

/// `kNotificationStartTimeMinutes`.
pub const NOTIFICATION_START_TIME_MINUTES: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "finds_notification_schedule_start_time_minutes",
    default: 120,
};

/// `kNotificationWindowTimeMinutes`.
pub const NOTIFICATION_WINDOW_TIME_MINUTES: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "finds_notification_schedule_window_time_minutes",
    default: 120,
};

/// `kFindsOptInPromoMaxInteractedCount`.
pub const FINDS_OPT_IN_PROMO_MAX_INTERACTED_COUNT: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "finds_opt_in_promo_max_interacted_count",
    default: 2,
};

/// `kFindsOptInPromoCooldownInDays`.
pub const FINDS_OPT_IN_PROMO_COOLDOWN_IN_DAYS: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "finds_opt_in_promo_cooldown_in_days",
    default: 7,
};

/// `kThemeUrlVisitCountForOptIn`.
pub const THEME_URL_VISIT_COUNT_FOR_OPT_IN: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "finds_theme_url_visit_count_for_opt_in",
    default: 3,
};

/// `kMaxHistoryEntries`.
pub const MAX_HISTORY_ENTRIES: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "max_history_entries",
    default: 0,
};

/// `kSRPReturnCountThreshold`.
pub const SRP_RETURN_COUNT_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "srp_return_count_threshold",
    default: 2,
};

/// `kEnableSrpReturnCountOptIn`.
pub const ENABLE_SRP_RETURN_COUNT_OPT_IN: FeatureParam<bool> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "enable_srp_return_count_opt_in",
    default: true,
};

/// `kEnableThemeUrlVisitCountOptIn`.
pub const ENABLE_THEME_URL_VISIT_COUNT_OPT_IN: FeatureParam<bool> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "enable_theme_url_visit_count_opt_in",
    default: true,
};

/// `kBlockModelExecution`.
pub const BLOCK_MODEL_EXECUTION: FeatureParam<bool> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "block_model_execution",
    default: false,
};

/// `kEnableOmniboxRecentSearchSuggestionOptIn`.
pub const ENABLE_OMNIBOX_RECENT_SEARCH_SUGGESTION_OPT_IN: FeatureParam<bool> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "enable_omnibox_recent_search_suggestion_opt_in",
    default: true,
};

/// `kOmniboxRecentSearchSuggestionCountThreshold`.
pub const OMNIBOX_RECENT_SEARCH_SUGGESTION_COUNT_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "omnibox_recent_search_suggestion_count_threshold",
    default: 2,
};

/// `kModelExecutionRequestTimeout`.
pub const MODEL_EXECUTION_REQUEST_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CHROME_FINDS,
    name: "finds_model_execution_request_timeout",
    default: TimeDelta::from_secs(300),
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults_when_feature_is_off() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&CHROME_FINDS));
        assert_eq!(MODEL_EXECUTION_COOLDOWN_DURATION_IN_DAYS.get(&features), 7);
        assert_eq!(THEME_COOLDOWN_DURATION_IN_DAYS.get(&features), 28);
        assert!(ENABLE_SRP_RETURN_COUNT_OPT_IN.get(&features));
        assert!(!BLOCK_MODEL_EXECUTION.get(&features));
        assert_eq!(
            MODEL_EXECUTION_REQUEST_TIMEOUT.get(&features),
            TimeDelta::from_secs(300)
        );
    }

    #[test]
    fn parameters_are_read_when_enabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&CHROME_FINDS, true);
        features.set_param(&CHROME_FINDS, "history_time_window_in_days", "3");
        features.set_param(&CHROME_FINDS, "block_model_execution", "true");
        assert_eq!(HISTORY_TIME_WINDOW_IN_DAYS.get(&features), 3);
        assert!(BLOCK_MODEL_EXECUTION.get(&features));
    }

    #[test]
    fn feature_names_are_the_cpp_names() {
        assert_eq!(CHROME_FINDS.name, "ChromeFinds");
        assert_eq!(CHROME_FINDS_INTERNALS.name, "ChromeFindsInternals");
    }
}
