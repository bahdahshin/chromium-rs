// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/visited_url_ranking/public/fetch_options.h` and `.cc`.
//!
//! The C++ reads feature flags and parameters from the global
//! `base::FeatureList` and the current time from `base::Time::Now()`. Here the
//! feature list and the clock are passed to the functions that read them.
//!
//! Platform differences: the C++ code that is only built for Android is left
//! out, and the ChromeOS branch is chosen with `is_chromeos`. Where the C++
//! sets a `URLType` that the Rust enum does not have, nothing is set.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::feature::FeatureList;
use chromium_base::strings::{string_to_int, trim_ascii_whitespace};
use chromium_base::time::{Clock, Time, TimeDelta};
use components_domain_reliability_s2::features;

use crate::url_visit::{Fetcher, URLType, URLTypeSet, URLVisitSource};

/// `visited_url_ranking::URLVisitAggregatesTransformType`. Values are never
/// renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum URLVisitAggregatesTransformType {
    /// Do not use! Internal purposes only.
    Unspecified = 0,
    /// Set bookmark related fields.
    BookmarkData = 1,
    /// Set shopping related fields.
    ShoppingData = 2,
    /// Filter based on visibility score field.
    HistoryVisibilityScoreFilter = 3,
    /// Filter based on categories field.
    HistoryCategoriesFilter = 4,
    /// Filter based on whether the URL can be opened by default apps.
    DefaultAppUrlFilter = 5,
    /// Filter based on last active timestamp.
    RecencyFilter = 6,
    /// Set segmenation metrics related fields.
    SegmentationMetricsData = 7,
    /// Filter based on browser type, on Android only (for now).
    HistoryBrowserTypeFilter = 8,
    /// Set tab events related data in the visits.
    TabEventsData = 9,
}

/// `FetchOptions::FetchSources`: `base::EnumSet<Source>`.
pub type FetchSources = BTreeSet<URLVisitSource>;

/// `FetchOptions::ResultSourceOptions`.
pub type ResultSourceOptions = BTreeMap<URLType, ResultOption>;

/// `FetchOptions::ResultOption`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultOption {
    /// Any visit within the `age_limit` will be retained.
    pub age_limit: TimeDelta,
    /// Any visit with visit duration is longer than the limit will be retained.
    pub visit_duration_limit: Option<TimeDelta>,
}

/// `FetchOptions::kOriginSources`: the sources that correspond to an origin.
pub fn origin_sources() -> FetchSources {
    BTreeSet::from([URLVisitSource::Local, URLVisitSource::Foreign])
}

/// `FetchOptions`: the options of a URL visit fetch.
#[derive(Clone, Debug, PartialEq)]
pub struct FetchOptions {
    /// The source of expected results. A visit can have multiple types, if any
    /// of the types match the `result_sources`, then the visit can be returned.
    pub result_sources: ResultSourceOptions,
    /// A visit can have multiple types, if any of the types matches the
    /// `exclude_result_sources`, the visit will be discarded.
    pub exclude_results_containing_types: URLTypeSet,
    /// The set of data fetchers that should participate in the data fetching and
    /// computation of URLVisit data, including their data source
    /// characteristics.
    pub fetcher_sources: BTreeMap<Fetcher, FetchSources>,
    /// The earliest visit associated time to consider when fetching data.
    pub begin_time: Time,
    /// A series of transformations to apply on the `URVisitAggregate` object
    /// collection.
    pub transforms: Vec<URLVisitAggregatesTransformType>,
    /// The count limit of the URL aggregates.
    pub aggregate_count_limit: usize,
}

impl FetchOptions {
    /// `FetchOptions(result_sources, fetcher_sources, begin_time, transforms,
    /// aggregate_count_limit)`. The C++ checks that the result sources and the
    /// fetcher sources are not empty, and that the begin time is not null.
    pub fn new(
        result_sources: ResultSourceOptions,
        fetcher_sources: BTreeMap<Fetcher, FetchSources>,
        begin_time: Time,
        transforms: Vec<URLVisitAggregatesTransformType>,
        aggregate_count_limit: usize,
    ) -> Self {
        debug_assert!(!result_sources.is_empty());
        debug_assert!(!fetcher_sources.is_empty());
        debug_assert!(!begin_time.is_null());
        Self {
            result_sources,
            exclude_results_containing_types: URLTypeSet::new(),
            fetcher_sources,
            begin_time,
            transforms,
            aggregate_count_limit,
        }
    }

    /// `FetchOptions(...)` with the default `aggregate_count_limit`, which is
    /// `features::kURLAggregateCountLimitDefaultValue`.
    pub fn with_default_aggregate_count_limit(
        result_sources: ResultSourceOptions,
        fetcher_sources: BTreeMap<Fetcher, FetchSources>,
        begin_time: Time,
        transforms: Vec<URLVisitAggregatesTransformType>,
    ) -> Self {
        Self::new(
            result_sources,
            fetcher_sources,
            begin_time,
            transforms,
            default_aggregate_count_limit(),
        )
    }

    /// `FetchOptions::GetFetchResultURLTypes`: the types named by the feature
    /// parameter, or the defaults when it names none. Entries that are not
    /// numbers are skipped, and so are numbers that are not a `URLType`.
    pub fn get_fetch_result_url_types(features: &FeatureList) -> URLTypeSet {
        let entries_text = features::VISITED_URL_RANKING_RESULT_TYPES_PARAM.get_string(features);
        let url_type_entries: Vec<&str> = entries_text
            .split([',', ':', ';'])
            .map(trim_ascii_whitespace)
            .filter(|entry| !entry.is_empty())
            .collect();
        if url_type_entries.is_empty() {
            // The Android and iOS default also has kActiveLocalTab, and the
            // Android default also has kCCTVisit. Neither is in this set.
            return BTreeSet::from([
                URLType::ActiveRemoteTab,
                URLType::LocalVisit,
                URLType::RemoteVisit,
            ]);
        }
        as_url_type_set(&url_type_entries)
    }

    /// `FetchOptions::CreateDefaultFetchOptionsForTabResumption`.
    pub fn create_default_fetch_options_for_tab_resumption(
        features: &FeatureList,
        clock: &dyn Clock,
        is_chromeos: bool,
    ) -> Self {
        Self::create_fetch_options_for_tab_resumption(
            features,
            clock,
            &Self::get_fetch_result_url_types(features),
            is_chromeos,
        )
    }

    /// `FetchOptions::CreateFetchOptionsForTabResumption`. `is_chromeos` selects
    /// the ChromeOS branch, which leaves out the segmentation metrics transform.
    pub fn create_fetch_options_for_tab_resumption(
        features: &FeatureList,
        clock: &dyn Clock,
        result_sources: &URLTypeSet,
        is_chromeos: bool,
    ) -> Self {
        let mut transforms = vec![
            URLVisitAggregatesTransformType::RecencyFilter,
            URLVisitAggregatesTransformType::BookmarkData,
        ];
        if features.is_enabled(&features::VISITED_URL_RANKING_HISTORY_VISIBILITY_SCORE_FILTER) {
            transforms.push(URLVisitAggregatesTransformType::HistoryVisibilityScoreFilter);
        }
        if !is_chromeos
            && features.is_enabled(&features::VISITED_URL_RANKING_SEGMENTATION_METRICS_DATA)
        {
            transforms.push(URLVisitAggregatesTransformType::SegmentationMetricsData);
        }

        let mut fetcher_sources = BTreeMap::new();
        // Always useful for signals.
        fetcher_sources.insert(Fetcher::History, origin_sources());
        if result_sources.contains(&URLType::ActiveRemoteTab) {
            // The C++ notes here that the recency filter and signal aggregation
            // should detect the local tabs from sync correctly. Fixing that would
            // allow fetching local tabs from sync.
            fetcher_sources.insert(Fetcher::Session, BTreeSet::from([URLVisitSource::Foreign]));
        }
        // Required to make sure the module can resume an active tab with the URL.
        let disable_local_fetcher =
            field_trial_param_as_int(features, "disable_local_tab_model", 0) != 0
                && !result_sources.contains(&URLType::ActiveLocalTab);
        if !disable_local_fetcher {
            fetcher_sources.insert(Fetcher::TabModel, BTreeSet::from([URLVisitSource::Local]));
        }

        let query_duration = field_trial_param_as_int(
            features,
            features::K_VISITED_URL_RANKING_FETCH_DURATION_IN_HOURS_PARAM,
            168,
        );
        let aggregate_count_limit = field_trial_param_as_int(
            features,
            features::K_URL_AGGREGATE_COUNT_LIMIT,
            features::K_URL_AGGREGATE_COUNT_LIMIT_DEFAULT_VALUE,
        );

        let mut result_map = ResultSourceOptions::new();
        for &url_type in result_sources {
            result_map.insert(
                url_type,
                ResultOption {
                    age_limit: default_age_limit(features, url_type),
                    visit_duration_limit: None,
                },
            );
        }
        // `size_t` from `int`: a negative count wraps, as in the C++.
        Self::new(
            result_map,
            fetcher_sources,
            clock.now() - TimeDelta::from_hours(i64::from(query_duration)),
            transforms,
            aggregate_count_limit as usize,
        )
    }
}

/// The default of `aggregate_count_limit`.
fn default_aggregate_count_limit() -> usize {
    features::K_URL_AGGREGATE_COUNT_LIMIT_DEFAULT_VALUE as usize
}

/// `base::GetFieldTrialParamByFeatureAsInt` for a parameter that is not a
/// `FeatureParam`. The default is used when the feature is off, the parameter is
/// not set, or its value is not an integer.
fn field_trial_param_as_int(features: &FeatureList, name: &str, default: i32) -> i32 {
    features
        .param(&features::VISITED_URL_RANKING_SERVICE, name)
        .and_then(string_to_int::<i32>)
        .unwrap_or(default)
}

/// `GetDefaultAgeLimit`: the age limit of a URL type, from the feature
/// parameters. `kUnknown` has no age limit.
fn default_age_limit(features: &FeatureList, url_type: URLType) -> TimeDelta {
    match url_type {
        URLType::ActiveLocalTab | URLType::ActiveRemoteTab => {
            TimeDelta::from_hours(i64::from(field_trial_param_as_int(
                features,
                features::K_TAB_AGE_THRESHOLD_HOURS,
                features::K_TAB_AGE_THRESHOLD_HOURS_DEFAULT_VALUE,
            )))
        }
        URLType::LocalVisit | URLType::RemoteVisit | URLType::CCTVisit => {
            TimeDelta::from_hours(i64::from(field_trial_param_as_int(
                features,
                features::K_HISTORY_AGE_THRESHOLD_HOURS,
                features::K_HISTORY_AGE_THRESHOLD_HOURS_DEFAULT_VALUE,
            )))
        }
        URLType::Unknown => TimeDelta::from_secs(0),
    }
}

/// `AsURLTypeSet`: the types named by the numbers in `url_type_entries`. A
/// number that is not a `URLType` is skipped.
fn as_url_type_set(url_type_entries: &[&str]) -> URLTypeSet {
    let mut result_url_types = URLTypeSet::new();
    for entry in url_type_entries {
        let Some(url_type) = string_to_int::<i32>(entry).and_then(url_type_from_int) else {
            continue;
        };
        result_url_types.insert(url_type);
    }
    result_url_types
}

fn url_type_from_int(value: i32) -> Option<URLType> {
    match value {
        0 => Some(URLType::Unknown),
        1 => Some(URLType::ActiveLocalTab),
        2 => Some(URLType::ActiveRemoteTab),
        3 => Some(URLType::LocalVisit),
        4 => Some(URLType::RemoteVisit),
        5 => Some(URLType::CCTVisit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TestClock;

    use super::*;

    /// A feature list where the result types parameter is `value`.
    fn features_with_result_types(value: &str) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&features::VISITED_URL_RANKING_SERVICE, true);
        features.set_param(
            &features::VISITED_URL_RANKING_SERVICE,
            "visited_url_ranking_url_types",
            value,
        );
        features
    }

    fn clock() -> TestClock {
        TestClock::default()
    }

    #[test]
    fn transform_and_fetcher_values_match_cpp() {
        assert_eq!(URLVisitAggregatesTransformType::Unspecified as i32, 0);
        assert_eq!(URLVisitAggregatesTransformType::BookmarkData as i32, 1);
        assert_eq!(URLVisitAggregatesTransformType::ShoppingData as i32, 2);
        assert_eq!(
            URLVisitAggregatesTransformType::HistoryVisibilityScoreFilter as i32,
            3
        );
        assert_eq!(
            URLVisitAggregatesTransformType::HistoryCategoriesFilter as i32,
            4
        );
        assert_eq!(
            URLVisitAggregatesTransformType::DefaultAppUrlFilter as i32,
            5
        );
        assert_eq!(URLVisitAggregatesTransformType::RecencyFilter as i32, 6);
        assert_eq!(
            URLVisitAggregatesTransformType::SegmentationMetricsData as i32,
            7
        );
        assert_eq!(
            URLVisitAggregatesTransformType::HistoryBrowserTypeFilter as i32,
            8
        );
        assert_eq!(URLVisitAggregatesTransformType::TabEventsData as i32, 9);
    }

    #[test]
    fn origin_sources_are_local_and_foreign() {
        assert_eq!(
            BTreeSet::from([URLVisitSource::Local, URLVisitSource::Foreign]),
            origin_sources()
        );
    }

    #[test]
    fn empty_parameter_gives_the_default_types() {
        let features = features_with_result_types("");
        assert_eq!(
            BTreeSet::from([
                URLType::ActiveRemoteTab,
                URLType::LocalVisit,
                URLType::RemoteVisit,
            ]),
            FetchOptions::get_fetch_result_url_types(&features)
        );
    }

    #[test]
    fn parameter_lists_types_with_any_separator() {
        let features = features_with_result_types(" 1 , 3:4;5 ");
        assert_eq!(
            BTreeSet::from([
                URLType::ActiveLocalTab,
                URLType::LocalVisit,
                URLType::RemoteVisit,
                URLType::CCTVisit,
            ]),
            FetchOptions::get_fetch_result_url_types(&features)
        );
    }

    #[test]
    fn numbers_that_are_not_types_are_skipped() {
        let features = features_with_result_types("9,x,2");
        assert_eq!(
            BTreeSet::from([URLType::ActiveRemoteTab]),
            FetchOptions::get_fetch_result_url_types(&features)
        );
    }

    #[test]
    fn default_age_limits_use_the_parameters() {
        let features = FeatureList::default();
        assert_eq!(
            TimeDelta::from_hours(168),
            default_age_limit(&features, URLType::ActiveRemoteTab)
        );
        assert_eq!(
            TimeDelta::from_hours(24),
            default_age_limit(&features, URLType::LocalVisit)
        );
        assert_eq!(
            TimeDelta::from_hours(24),
            default_age_limit(&features, URLType::CCTVisit)
        );
        assert_eq!(
            TimeDelta::from_secs(0),
            default_age_limit(&features, URLType::Unknown)
        );
    }

    #[test]
    fn tab_resumption_options_on_linux() {
        let mut features = FeatureList::default();
        features.set_enabled(&features::VISITED_URL_RANKING_SERVICE, true);
        let test_clock = clock();
        let result_sources = BTreeSet::from([URLType::ActiveRemoteTab, URLType::LocalVisit]);
        let options = FetchOptions::create_fetch_options_for_tab_resumption(
            &features,
            &test_clock,
            &result_sources,
            false,
        );
        assert_eq!(
            vec![
                URLVisitAggregatesTransformType::RecencyFilter,
                URLVisitAggregatesTransformType::BookmarkData,
                URLVisitAggregatesTransformType::HistoryVisibilityScoreFilter,
                URLVisitAggregatesTransformType::SegmentationMetricsData,
            ],
            options.transforms
        );
        assert_eq!(
            BTreeMap::from([
                (Fetcher::History, origin_sources()),
                (Fetcher::Session, BTreeSet::from([URLVisitSource::Foreign])),
                (Fetcher::TabModel, BTreeSet::from([URLVisitSource::Local])),
            ]),
            options.fetcher_sources
        );
        assert_eq!(2, options.result_sources.len());
        assert_eq!(
            Some(TimeDelta::from_hours(168)),
            options
                .result_sources
                .get(&URLType::ActiveRemoteTab)
                .map(|o| o.age_limit)
        );
        assert_eq!(
            options.aggregate_count_limit,
            usize::try_from(features::K_URL_AGGREGATE_COUNT_LIMIT_DEFAULT_VALUE).unwrap_or(0)
        );
        assert_eq!(
            test_clock.now() - TimeDelta::from_hours(168),
            options.begin_time
        );
        assert!(options.exclude_results_containing_types.is_empty());
    }

    #[test]
    fn chromeos_leaves_out_segmentation_metrics() {
        let features = FeatureList::default();
        let test_clock = clock();
        let options = FetchOptions::create_default_fetch_options_for_tab_resumption(
            &features,
            &test_clock,
            true,
        );
        assert!(!options
            .transforms
            .contains(&URLVisitAggregatesTransformType::SegmentationMetricsData));
        assert!(options
            .transforms
            .contains(&URLVisitAggregatesTransformType::HistoryVisibilityScoreFilter));
    }

    #[test]
    fn disabling_local_tab_model_drops_the_fetcher() {
        let mut features = FeatureList::default();
        features.set_param(
            &features::VISITED_URL_RANKING_SERVICE,
            "disable_local_tab_model",
            "1",
        );
        let test_clock = clock();
        let options = FetchOptions::create_fetch_options_for_tab_resumption(
            &features,
            &test_clock,
            &BTreeSet::from([URLType::LocalVisit]),
            false,
        );
        assert!(!options.fetcher_sources.contains_key(&Fetcher::TabModel));
        assert!(options.fetcher_sources.contains_key(&Fetcher::History));
    }
}
