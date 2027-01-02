// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history_clusters/core/history_clusters_types.h` and
//! `.cc`.

use chromium_base::time::Time;
use components_history_s1::url_row::URLRow;
use components_history_s2::history_types::{Cluster, VisitContextAnnotations, VisitRow};
use std::collections::{BTreeMap, BTreeSet};

/// `history_clusters::ClusteringRequestSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClusteringRequestSource {
    AllKeywordCacheRefresh = 0,
    ShortKeywordCacheRefresh = 1,
    JourneysPage = 2,
    NewTabPage = 3,
}

impl ClusteringRequestSource {
    /// `ClusteringRequestSource::kMaxValue`.
    pub const MAX_VALUE: Self = Self::NewTabPage;
}

/// `history_clusters::QueryClustersFilterParams`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryClustersFilterParams {
    pub min_visits: i32,
    pub min_visits_with_images: i32,
    pub categories_allowlist: BTreeSet<String>,
    pub categories_blocklist: BTreeSet<String>,
    pub is_search_initiated: bool,
    pub has_related_searches: bool,
    pub is_shown_on_prominent_ui_surfaces: bool,
    pub filter_done_clusters: bool,
    pub filter_hidden_visits: bool,
    pub include_synced_visits: bool,
    pub group_clusters_by_content: bool,
}

impl Default for QueryClustersFilterParams {
    fn default() -> Self {
        Self {
            min_visits: 0,
            min_visits_with_images: 0,
            categories_allowlist: BTreeSet::new(),
            categories_blocklist: BTreeSet::new(),
            is_search_initiated: false,
            has_related_searches: false,
            is_shown_on_prominent_ui_surfaces: false,
            filter_done_clusters: false,
            filter_hidden_visits: false,
            include_synced_visits: true,
            group_clusters_by_content: false,
        }
    }
}

/// `history_clusters::QueryClustersContinuationParams`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueryClustersContinuationParams {
    pub continuation_time: Time,
    pub is_continuation: bool,
    pub is_partial_day: bool,
    pub exhausted_unclustered_visits: bool,
    pub exhausted_all_visits: bool,
}

impl QueryClustersContinuationParams {
    /// `QueryClustersContinuationParams(base::Time, bool, bool, bool, bool)`.
    pub fn new(
        continuation_time: Time,
        is_continuation: bool,
        is_partial_day: bool,
        exhausted_unclustered_visits: bool,
        exhausted_all_visits: bool,
    ) -> Self {
        Self {
            continuation_time,
            is_continuation,
            is_partial_day,
            exhausted_unclustered_visits,
            exhausted_all_visits,
        }
    }

    /// `QueryClustersContinuationParams::DoneParams()`: the parameters that
    /// say that there is nothing left to query.
    pub fn done_params() -> Self {
        Self::new(Time::default(), true, false, true, true)
    }
}

/// `history_clusters::QueryClustersCallback`.
pub type QueryClustersCallback = Box<dyn FnOnce(Vec<Cluster>, QueryClustersContinuationParams)>;

/// `history_clusters::RecordingStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecordingStatus {
    pub history_rows: bool,
    pub navigation_ended: bool,
    pub navigation_end_signals: bool,
    pub expect_ukm_page_end_signals: bool,
    pub ukm_page_end_signals: bool,
}

/// `history_clusters::IncompleteVisitContextAnnotations`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IncompleteVisitContextAnnotations {
    pub status: RecordingStatus,
    pub url_row: URLRow,
    pub visit_row: VisitRow,
    pub context_annotations: VisitContextAnnotations,
}

/// `history_clusters::IncompleteVisitMap`: by visit id.
pub type IncompleteVisitMap = BTreeMap<i64, IncompleteVisitContextAnnotations>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_params_defaults() {
        let params = QueryClustersFilterParams::default();
        assert_eq!(params.min_visits, 0);
        assert_eq!(params.min_visits_with_images, 0);
        assert!(params.categories_allowlist.is_empty());
        assert!(params.categories_blocklist.is_empty());
        assert!(!params.is_search_initiated);
        assert!(!params.has_related_searches);
        assert!(!params.is_shown_on_prominent_ui_surfaces);
        assert!(!params.filter_done_clusters);
        assert!(!params.filter_hidden_visits);
        assert!(params.include_synced_visits);
        assert!(!params.group_clusters_by_content);
    }

    #[test]
    fn done_params_say_everything_is_exhausted() {
        let done = QueryClustersContinuationParams::done_params();
        assert_eq!(done.continuation_time, Time::default());
        assert!(done.is_continuation);
        assert!(!done.is_partial_day);
        assert!(done.exhausted_unclustered_visits);
        assert!(done.exhausted_all_visits);
    }

    #[test]
    fn continuation_params_default_to_nothing_set() {
        let params = QueryClustersContinuationParams::default();
        assert!(params.continuation_time.is_null());
        assert!(!params.is_continuation);
        assert!(!params.exhausted_all_visits);
    }

    #[test]
    fn clustering_request_source_max_is_new_tab_page() {
        assert_eq!(
            ClusteringRequestSource::MAX_VALUE,
            ClusteringRequestSource::NewTabPage
        );
        assert_eq!(ClusteringRequestSource::MAX_VALUE as i32, 3);
    }
}
