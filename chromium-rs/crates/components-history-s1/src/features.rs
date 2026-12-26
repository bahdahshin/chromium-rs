// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/features.{h,cc}`.
//!
//! The build flags are the Linux values: `IS_ANDROID` is false, `IS_IOS`
//! is false.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

use crate::top_sites_constants::TOP_SITES_NUMBER;

/// `kOrganicRepeatableQueries`.
pub static ORGANIC_REPEATABLE_QUERIES: Feature = Feature {
    name: "OrganicRepeatableQueries",
    enabled_by_default: false,
};
/// `kMaxNumRepeatableQueries`. Default: `kTopSitesNumber` (not Android).
pub static MAX_NUM_REPEATABLE_QUERIES: FeatureParam<i32> = FeatureParam {
    feature: &ORGANIC_REPEATABLE_QUERIES,
    name: "MaxNumRepeatableQueries",
    default: TOP_SITES_NUMBER as i32,
};
/// `kScaleRepeatableQueriesScores`. Default: false (not Android).
pub static SCALE_REPEATABLE_QUERIES_SCORES: FeatureParam<bool> = FeatureParam {
    feature: &ORGANIC_REPEATABLE_QUERIES,
    name: "ScaleRepeatableQueriesScores",
    default: false,
};
/// `kPrivilegeRepeatableQueries`. Default: false.
pub static PRIVILEGE_REPEATABLE_QUERIES: FeatureParam<bool> = FeatureParam {
    feature: &ORGANIC_REPEATABLE_QUERIES,
    name: "PrivilegeRepeatableQueries",
    default: false,
};
/// `kRepeatableQueriesIgnoreDuplicateVisits`. Default: false (not Android).
pub static REPEATABLE_QUERIES_IGNORE_DUPLICATE_VISITS: FeatureParam<bool> = FeatureParam {
    feature: &ORGANIC_REPEATABLE_QUERIES,
    name: "RepeatableQueriesIgnoreDuplicateVisits",
    default: false,
};
/// `kRepeatableQueriesMaxAgeDays`. Default: 90.
pub static REPEATABLE_QUERIES_MAX_AGE_DAYS: FeatureParam<i32> = FeatureParam {
    feature: &ORGANIC_REPEATABLE_QUERIES,
    name: "RepeatableQueriesMaxAgeDays",
    default: 90,
};
/// `kRepeatableQueriesMinVisitCount`. Default: 1 (not Android).
pub static REPEATABLE_QUERIES_MIN_VISIT_COUNT: FeatureParam<i32> = FeatureParam {
    feature: &ORGANIC_REPEATABLE_QUERIES,
    name: "RepeatableQueriesMinVisitCount",
    default: 1,
};

/// `kPopulateVisitedLinkDatabase`: enabled by default.
pub static POPULATE_VISITED_LINK_DATABASE: Feature = Feature {
    name: "PopulateVisitedLinkDatabase",
    enabled_by_default: true,
};

/// `kMostVisitedTilesNewScoring`: disabled by default (not Android).
pub static MOST_VISITED_TILES_NEW_SCORING: Feature = Feature {
    name: "MostVisitedTilesNewScoring",
    enabled_by_default: false,
};

/// `kMvtScoringParamRecencyFactor_Classic`.
pub const MVT_SCORING_PARAM_RECENCY_FACTOR_CLASSIC: &str = "default";
/// `kMvtScoringParamRecencyFactor_Decay`.
pub const MVT_SCORING_PARAM_RECENCY_FACTOR_DECAY: &str = "decay";
/// `kMvtScoringParamRecencyFactor_DecayStaircase`.
pub const MVT_SCORING_PARAM_RECENCY_FACTOR_DECAY_STAIRCASE: &str = "decay_staircase";

/// `kMvtScoringParamRecencyFactor`. Default: "default" (not Android).
pub static MVT_SCORING_PARAM_RECENCY_FACTOR: FeatureParam<&'static str> = FeatureParam {
    feature: &MOST_VISITED_TILES_NEW_SCORING,
    name: "recency_factor",
    default: MVT_SCORING_PARAM_RECENCY_FACTOR_CLASSIC,
};
/// `kMvtScoringParamDecayPerDay`. Default: 1.0.
pub static MVT_SCORING_PARAM_DECAY_PER_DAY: FeatureParam<f64> = FeatureParam {
    feature: &MOST_VISITED_TILES_NEW_SCORING,
    name: "decay_per_day",
    default: 1.0,
};
/// `kMvtScoringParamDailyVisitCountCap`. Default: `INT_MAX` (not Android).
pub static MVT_SCORING_PARAM_DAILY_VISIT_COUNT_CAP: FeatureParam<i32> = FeatureParam {
    feature: &MOST_VISITED_TILES_NEW_SCORING,
    name: "daily_visit_count_cap",
    default: i32::MAX,
};

/// `kRazeOldHistoryDatabase`: enabled by default.
pub static RAZE_OLD_HISTORY_DATABASE: Feature = Feature {
    name: "RazeOldHistoryDatabase",
    enabled_by_default: true,
};

/// `kBrowsingHistoryCollapsibleDayCards`: disabled by default.
pub static BROWSING_HISTORY_COLLAPSIBLE_DAY_CARDS: Feature = Feature {
    name: "BrowsingHistoryCollapsibleDayCards",
    enabled_by_default: false,
};

/// `kBrowsingHistorySimilarVisitsGrouping`: enabled by default.
pub static BROWSING_HISTORY_SIMILAR_VISITS_GROUPING: Feature = Feature {
    name: "BrowsingHistorySimilarVisitsGrouping",
    enabled_by_default: true,
};

/// `kBrowsingHistoryFilterByDevice`: enabled by default (not iOS).
pub static BROWSING_HISTORY_FILTER_BY_DEVICE: Feature = Feature {
    name: "BrowsingHistoryFilterByDevice",
    enabled_by_default: true,
};

/// `kBrowsingHistoryFilterByDomain`: disabled by default.
pub static BROWSING_HISTORY_FILTER_BY_DOMAIN: Feature = Feature {
    name: "BrowsingHistoryFilterByDomain",
    enabled_by_default: false,
};

/// `kBrowsingHistoryFilterByDomainV2`: disabled by default.
pub static BROWSING_HISTORY_FILTER_BY_DOMAIN_V2: Feature = Feature {
    name: "BrowsingHistoryFilterByDomainV2",
    enabled_by_default: false,
};

/// `kBrowsingHistoryFilterByTime`: disabled by default.
pub static BROWSING_HISTORY_FILTER_BY_TIME: Feature = Feature {
    name: "BrowsingHistoryFilterByTime",
    enabled_by_default: false,
};

/// `kBrowsingHistoryFilterSelectChip`: disabled by default.
pub static BROWSING_HISTORY_FILTER_SELECT_CHIP: Feature = Feature {
    name: "BrowsingHistoryFilterSelectChip",
    enabled_by_default: false,
};

/// `kBrowsingHistoryFilterByActor`: enabled by default (not iOS).
pub static BROWSING_HISTORY_FILTER_BY_ACTOR: Feature = Feature {
    name: "BrowsingHistoryFilterByActor",
    enabled_by_default: true,
};

/// `IsBrowsingHistoryFilterByDeviceEnabled()`.
pub fn is_browsing_history_filter_by_device_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BROWSING_HISTORY_FILTER_BY_DEVICE)
}

/// `kHistoryDatabaseWriteAheadLogging`: disabled by default.
pub static HISTORY_DATABASE_WRITE_AHEAD_LOGGING: Feature = Feature {
    name: "HistoryDatabaseWriteAheadLogging",
    enabled_by_default: false,
};

/// `kDeferHistoryBackendInit`: disabled by default.
pub static DEFER_HISTORY_BACKEND_INIT: Feature = Feature {
    name: "DeferHistoryBackendInit",
    enabled_by_default: false,
};

/// `kHistoryReportClusterDatabaseMetrics`: disabled by default.
pub static HISTORY_REPORT_CLUSTER_DATABASE_METRICS: Feature = Feature {
    name: "HistoryReportClusterDatabaseMetrics",
    enabled_by_default: false,
};

/// `kHistoryQueryBatchedLookups`: disabled by default.
pub static HISTORY_QUERY_BATCHED_LOOKUPS: Feature = Feature {
    name: "HistoryQueryBatchedLookups",
    enabled_by_default: false,
};

/// `kBrowsingHistoryRetryWebHistory`: enabled by default.
pub static BROWSING_HISTORY_RETRY_WEB_HISTORY: Feature = Feature {
    name: "BrowsingHistoryRetryWebHistory",
    enabled_by_default: true,
};

/// `kBrowsingHistoryRetryWebHistoryInitialDelay`. Default: 2 seconds.
pub static BROWSING_HISTORY_RETRY_WEB_HISTORY_INITIAL_DELAY: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &BROWSING_HISTORY_RETRY_WEB_HISTORY,
        name: "initial_delay",
        default: TimeDelta::from_secs(2),
    };

/// `kBrowsingHistoryRetryWebHistoryMaxDelay`. Default: 4 hours.
pub static BROWSING_HISTORY_RETRY_WEB_HISTORY_MAX_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BROWSING_HISTORY_RETRY_WEB_HISTORY,
    name: "max_delay",
    default: TimeDelta::from_hours(4),
};

/// `kBrowsingHistoryRetryWebHistoryEmptyFirstPage`. Default: true.
pub static BROWSING_HISTORY_RETRY_WEB_HISTORY_EMPTY_FIRST_PAGE: FeatureParam<bool> = FeatureParam {
    feature: &BROWSING_HISTORY_RETRY_WEB_HISTORY,
    name: "retry_empty_first_page",
    default: true,
};

/// `kTopSitesUserBlockingInit`: disabled by default.
pub static TOP_SITES_USER_BLOCKING_INIT: Feature = Feature {
    name: "TopSitesUserBlockingInit",
    enabled_by_default: false,
};

/// `kHistoryQueryTextEarlyTermination`: disabled by default.
pub static HISTORY_QUERY_TEXT_EARLY_TERMINATION: Feature = Feature {
    name: "HistoryQueryTextEarlyTermination",
    enabled_by_default: false,
};
