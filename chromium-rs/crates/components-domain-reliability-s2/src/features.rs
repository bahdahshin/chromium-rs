// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/visited_url_ranking/public/features.{h,cc}.
//!
//! The C++ names (`kVisitedURLRankingService` and so on) are the names of
//! `base::Feature` and `base::FeatureParam`s, without the `k`. Constants keep
//! the `K_` prefix.
//!
//! The Android default of `kVisitedURLRankingHistoryFetcherDiscardZeroDurationVisits`
//! is not ported: this port has the default of the other systems, which is true.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kVisitedURLRankingService`. Enabled by default.
pub static VISITED_URL_RANKING_SERVICE: Feature = Feature {
    name: "VisitedURLRankingService",
    enabled_by_default: true,
};

/// `kVisitedURLRankingHistoryFetcherDiscardZeroDurationVisits`. The default is the one for the
/// systems other than Android.
pub static VISITED_URL_RANKING_HISTORY_FETCHER_DISCARD_ZERO_DURATION_VISITS: FeatureParam<bool> =
    FeatureParam {
        feature: &VISITED_URL_RANKING_SERVICE,
        name: "history_fetcher_discard_zero_duration_visits",
        default: true,
    };
pub static VISITED_URL_RANKING_HISTORY_VISIBILITY_SCORE_FILTER: Feature = Feature {
    name: "VisitedURLRankingHistoryVisibilityScoreFilter",
    enabled_by_default: true,
};
pub static VISITED_URL_RANKING_SEGMENTATION_METRICS_DATA: Feature = Feature {
    name: "VisitedURLRankingSegmentationMetricsData",
    enabled_by_default: true,
};
pub static VISITED_URL_RANKING_DEDUPLICATION: Feature = Feature {
    name: "VisitedURLRankingDeduplication",
    enabled_by_default: true,
};
pub static VISITED_URL_RANKING_DECORATIONS: Feature = Feature {
    name: "VisitedURLRankingDecorations",
    enabled_by_default: true,
};
pub static VISITED_URL_RANKING_SCORE_THRESHOLD: Feature = Feature {
    name: "VisitedURLRankingScoreThreshold",
    enabled_by_default: true,
};
pub static GROUP_SUGGESTION_SERVICE: Feature = Feature {
    name: "GroupSuggestionService",
    enabled_by_default: false,
};
pub static VISITED_URL_RANKING_RESULT_TYPES_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &VISITED_URL_RANKING_SERVICE,
    name: "visited_url_ranking_url_types",
    default: "",
};
pub static VISITED_URL_RANKING_RECORD_ACTIONS: FeatureParam<bool> = FeatureParam {
    feature: &VISITED_URL_RANKING_SERVICE,
    name: "visited_url_ranking_record_actions",
    default: false,
};
pub static VISITED_URL_RANKING_DEDUPLICATION_DOCS: FeatureParam<bool> = FeatureParam {
    feature: &VISITED_URL_RANKING_DEDUPLICATION,
    name: "url_deduplication_docs",
    default: true,
};
pub static VISITED_URL_RANKING_DEDUPLICATION_SEARCH_ENGINE: FeatureParam<bool> = FeatureParam {
    feature: &VISITED_URL_RANKING_DEDUPLICATION,
    name: "url_deduplication_search_engine",
    default: true,
};
pub static VISITED_URL_RANKING_DEDUPLICATION_FALLBACK: FeatureParam<bool> = FeatureParam {
    feature: &VISITED_URL_RANKING_DEDUPLICATION,
    name: "url_deduplication_fallback",
    default: true,
};
pub static VISITED_URL_RANKING_DEDUPLICATION_UPDATE_SCHEME: FeatureParam<bool> = FeatureParam {
    feature: &VISITED_URL_RANKING_DEDUPLICATION,
    name: "url_deduplication_update_scheme",
    default: true,
};
pub static VISITED_URL_RANKING_DEDUPLICATION_CLEAR_PATH: FeatureParam<bool> = FeatureParam {
    feature: &VISITED_URL_RANKING_DEDUPLICATION,
    name: "url_deduplication_clear_path",
    default: true,
};
pub static VISITED_URL_RANKING_DEDUPLICATION_INCLUDE_TITLE: FeatureParam<bool> = FeatureParam {
    feature: &VISITED_URL_RANKING_DEDUPLICATION,
    name: "url_deduplication_include_title",
    default: true,
};
pub static VISITED_URL_RANKING_DEDUPLICATION_EXCLUDED_PREFIXES: FeatureParam<&'static str> =
    FeatureParam {
        feature: &VISITED_URL_RANKING_DEDUPLICATION,
        name: "url_deduplication_excluded_prefixes",
        default: "www.; login.corp.; myaccount.; accounts.;",
    };
pub static VISITED_URL_RANKING_DECORATION_TIME_OF_DAY: FeatureParam<i32> = FeatureParam {
    feature: &VISITED_URL_RANKING_DECORATIONS,
    name: "decorations_time_of_day_threshold",
    default: 5,
};
pub static VISITED_URL_RANKING_FREQUENTLY_VISITED_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &VISITED_URL_RANKING_DECORATIONS,
    name: "decorations_frequently_visited_threshold",
    default: 5,
};
pub static VISITED_URL_RANKING_DECORATION_RECENTLY_VISITED_MINUTES_THRESHOLD: FeatureParam<i32> =
    FeatureParam {
        feature: &VISITED_URL_RANKING_DECORATIONS,
        name: "decorations_recently_visited_minutes_threshold",
        default: 1,
    };
pub static VISITED_URL_RANKING_SCORE_THRESHOLD_ACTIVE_LOCAL_TAB: FeatureParam<f64> = FeatureParam {
    feature: &VISITED_URL_RANKING_SCORE_THRESHOLD,
    name: "active_local_tab_score_threshold",
    default: 0.0,
};
pub static VISITED_URL_RANKING_SCORE_THRESHOLD_ACTIVE_REMOTE_TAB: FeatureParam<f64> =
    FeatureParam {
        feature: &VISITED_URL_RANKING_SCORE_THRESHOLD,
        name: "active_remote_tab_score_threshold",
        default: 0.0,
    };
pub static VISITED_URL_RANKING_SCORE_THRESHOLD_LOCAL_VISIT: FeatureParam<f64> = FeatureParam {
    feature: &VISITED_URL_RANKING_SCORE_THRESHOLD,
    name: "local_visit_score_threshold",
    default: 0.0,
};
pub static VISITED_URL_RANKING_SCORE_THRESHOLD_REMOTE_VISIT: FeatureParam<f64> = FeatureParam {
    feature: &VISITED_URL_RANKING_SCORE_THRESHOLD,
    name: "remote_visit_score_threshold",
    default: 0.0,
};
pub static VISITED_URL_RANKING_SCORE_THRESHOLD_CCT_VISIT: FeatureParam<f64> = FeatureParam {
    feature: &VISITED_URL_RANKING_SCORE_THRESHOLD,
    name: "cct_visit_score_threshold",
    default: 0.0,
};
pub static GROUP_SUGGESTION_ENABLE_RECENTLY_OPENED: FeatureParam<bool> = FeatureParam {
    feature: &GROUP_SUGGESTION_SERVICE,
    name: "group_suggestion_enable_recently_opened",
    default: false,
};
pub static GROUP_SUGGESTION_ENABLE_SWITCH_BETWEEN: FeatureParam<bool> = FeatureParam {
    feature: &GROUP_SUGGESTION_SERVICE,
    name: "group_suggestion_enable_switch_between",
    default: true,
};
pub static GROUP_SUGGESTION_ENABLE_SIMILAR_SOURCE: FeatureParam<bool> = FeatureParam {
    feature: &GROUP_SUGGESTION_SERVICE,
    name: "group_suggestion_enable_similar_source",
    default: true,
};
pub static GROUP_SUGGESTION_ENABLE_SAME_ORIGIN: FeatureParam<bool> = FeatureParam {
    feature: &GROUP_SUGGESTION_SERVICE,
    name: "group_suggestion_enable_same_origin",
    default: false,
};
pub static GROUP_SUGGESTION_ENABLE_TAB_SWITCHER_ONLY: FeatureParam<bool> = FeatureParam {
    feature: &GROUP_SUGGESTION_SERVICE,
    name: "group_suggestion_enable_tab_switcher_only",
    default: false,
};
pub static GROUP_SUGGESTION_ENABLE_VISIBILITY_CHECK: FeatureParam<bool> = FeatureParam {
    feature: &GROUP_SUGGESTION_SERVICE,
    name: "group_suggestion_enable_visibility_check",
    default: false,
};
pub static GROUP_SUGGESTION_TRIGGER_CALCULATION_ON_PAGE_LOAD: FeatureParam<bool> = FeatureParam {
    feature: &GROUP_SUGGESTION_SERVICE,
    name: "group_suggestion_trigger_calculation_on_page_load",
    default: true,
};
pub static GROUP_SUGGESTION_THROTTLE_AGE_LIMIT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &GROUP_SUGGESTION_SERVICE,
    name: "group_suggestion_throttle_age_limit",
    default: TimeDelta::from_days(1),
};
pub const K_VISITED_URL_RANKING_FETCH_DURATION_IN_HOURS_PARAM: &str =
    "VisitedURLRankingFetchDurationInHoursParam";
pub const K_HISTORY_AGE_THRESHOLD_HOURS: &str = "history_age_threshold_hours";
pub const K_TAB_AGE_THRESHOLD_HOURS: &str = "tab_age_threshold_hours";
pub const K_URL_AGGREGATE_COUNT_LIMIT: &str = "aggregate_count_limit";
pub const K_HISTORY_AGE_THRESHOLD_HOURS_DEFAULT_VALUE: i32 = 24;
pub const K_TAB_AGE_THRESHOLD_HOURS_DEFAULT_VALUE: i32 = 168;
pub const K_URL_AGGREGATE_COUNT_LIMIT_DEFAULT_VALUE: i32 = 50;

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn feature_defaults() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&VISITED_URL_RANKING_SERVICE));
        assert!(features.is_enabled(&VISITED_URL_RANKING_DEDUPLICATION));
        assert!(features.is_enabled(&VISITED_URL_RANKING_DECORATIONS));
        assert!(features.is_enabled(&VISITED_URL_RANKING_SCORE_THRESHOLD));
        assert!(!features.is_enabled(&GROUP_SUGGESTION_SERVICE));
    }

    #[test]
    fn feature_names() {
        assert_eq!(VISITED_URL_RANKING_SERVICE.name, "VisitedURLRankingService");
        assert_eq!(GROUP_SUGGESTION_SERVICE.name, "GroupSuggestionService");
    }

    #[test]
    fn param_defaults() {
        let features = FeatureList::default();
        assert!(VISITED_URL_RANKING_HISTORY_FETCHER_DISCARD_ZERO_DURATION_VISITS.get(&features));
        assert!(!VISITED_URL_RANKING_RECORD_ACTIONS.get(&features));
        assert_eq!(
            VISITED_URL_RANKING_RESULT_TYPES_PARAM.get_string(&features),
            ""
        );
        assert_eq!(
            VISITED_URL_RANKING_DEDUPLICATION_EXCLUDED_PREFIXES.get_string(&features),
            "www.; login.corp.; myaccount.; accounts.;"
        );
        assert_eq!(VISITED_URL_RANKING_DECORATION_TIME_OF_DAY.get(&features), 5);
        assert_eq!(
            VISITED_URL_RANKING_DECORATION_RECENTLY_VISITED_MINUTES_THRESHOLD.get(&features),
            1
        );
        assert_eq!(
            VISITED_URL_RANKING_SCORE_THRESHOLD_CCT_VISIT.get(&features),
            0.0
        );
        assert!(GROUP_SUGGESTION_TRIGGER_CALCULATION_ON_PAGE_LOAD.get(&features));
        assert_eq!(
            GROUP_SUGGESTION_THROTTLE_AGE_LIMIT.get(&features),
            TimeDelta::from_days(1)
        );
    }

    #[test]
    fn constant_values() {
        assert_eq!(K_HISTORY_AGE_THRESHOLD_HOURS_DEFAULT_VALUE, 24);
        assert_eq!(K_TAB_AGE_THRESHOLD_HOURS_DEFAULT_VALUE, 168);
        assert_eq!(K_URL_AGGREGATE_COUNT_LIMIT_DEFAULT_VALUE, 50);
        assert_eq!(K_URL_AGGREGATE_COUNT_LIMIT, "aggregate_count_limit");
    }
}
