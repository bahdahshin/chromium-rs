// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history_clusters/core/clustering_test_utils.{h,cc}`.
//!
//! The C++ helpers use the global URL formatting state. Here they build a fake
//! formatter environment, which accepts only ASCII hosts and has no top
//! domains.

use std::collections::BTreeSet;

use chromium_base::time::{Time, TimeDelta};
use components_history_s1::url_row::VisitId;
use components_history_s2::history_types::{
    AnnotatedVisit, Cluster, ClusterVisit, DuplicateClusterVisit, InteractionState,
};
use components_regional_capabilities_s1::url_env::UrlEnv;
use components_sync_s3::idn_spoof_checker_types::{
    IdnSpoofCheckerResult, SkeletonType, TopDomainEntry,
};
use components_url_formatter_s2::url_formatter::{FormatterEnv, IdnSpoofChecker, Skeletons, Uidna};
use components_url_pattern_index_s1::history_clusters_util::{
    compute_url_for_deduping, compute_url_for_display,
};
use net_base_s1::registry_controlled_domain::RuleList;
use third_party_api::icu::Idna;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// The IDN conversion of the fake environment. Only ASCII hosts are accepted.
struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        host.iter().all(|&c| c < 0x80).then(|| host.to_vec())
    }
}

/// An IDN spoof checker that never flags a label and has no top domains.
struct NoIdnSpoofChecker;

impl IdnSpoofChecker for NoIdnSpoofChecker {
    fn safe_to_display_as_unicode(
        &self,
        _label: &[u16],
        _top_level_domain: &[u8],
        _top_level_domain_unicode: &[u16],
    ) -> IdnSpoofCheckerResult {
        IdnSpoofCheckerResult::None
    }

    fn get_similar_top_domain(&self, _host: &[u16]) -> TopDomainEntry {
        TopDomainEntry::default()
    }

    fn get_skeletons(&self, _host: &[u16]) -> Skeletons {
        BTreeSet::new()
    }

    fn is_top_domain(&self, _url: &GURL) -> bool {
        false
    }

    fn is_domain_and_registry_a_top_domain(&self, _domain_and_registry: &str) -> bool {
        false
    }

    fn lookup_skeleton_in_top_domains(
        &self,
        _skeleton: &str,
        _skeleton_type: SkeletonType,
    ) -> TopDomainEntry {
        TopDomainEntry::default()
    }

    fn maybe_remove_diacritics(&self, host: &[u16]) -> Vec<u16> {
        host.to_vec()
    }
}

/// ICU's UIDNA, which never converts a label in the fake environment.
struct NoUidna;

impl Uidna for NoUidna {
    fn label_to_unicode(&self, _label: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// Runs `f` with the fake formatter environment of the tests.
pub fn with_test_env<R>(f: impl FnOnce(&FormatterEnv<'_>) -> R) -> R {
    let idna = AsciiIdna;
    let rules = RuleList::new(&["com", "org", "uk", "co.uk"], &["appspot.com"]);
    let url = UrlEnv::new(&idna, &rules);
    let idn = NoIdnSpoofChecker;
    let uidna = NoUidna;
    f(&FormatterEnv {
        url,
        idn: &idn,
        uidna: &uidna,
    })
}

/// `VisitResult`: the visit ID, score, duplicate visits and search terms of a
/// visit, for comparisons in tests.
#[derive(Clone, Debug)]
pub struct VisitResult {
    visit_id: VisitId,
    score: f32,
    duplicate_visits: Vec<DuplicateClusterVisit>,
    search_terms: Vec<u16>,
}

impl VisitResult {
    /// `VisitResult(visit_id, score)`.
    pub fn new(visit_id: VisitId, score: f32) -> Self {
        Self {
            visit_id,
            score,
            duplicate_visits: Vec::new(),
            search_terms: Vec::new(),
        }
    }

    /// `VisitResult(visit_id, score, duplicate_visits, search_terms)`.
    pub fn with_details(
        visit_id: VisitId,
        score: f32,
        duplicate_visits: Vec<DuplicateClusterVisit>,
        search_terms: &str,
    ) -> Self {
        Self {
            visit_id,
            score,
            duplicate_visits,
            search_terms: search_terms.encode_utf16().collect(),
        }
    }

    /// `VisitResult(const history::ClusterVisit&)`.
    pub fn from_cluster_visit(visit: &ClusterVisit) -> Self {
        Self {
            visit_id: visit.annotated_visit.visit_row.visit_id,
            score: visit.score,
            duplicate_visits: visit.duplicate_visits.clone(),
            search_terms: visit
                .annotated_visit
                .content_annotations
                .search_terms
                .clone(),
        }
    }
}

impl PartialEq for VisitResult {
    /// `VisitResult::operator==`: the scores may differ by 1e-6.
    fn eq(&self, other: &Self) -> bool {
        const SCORE_TOLERANCE: f32 = 1e-6;
        let duplicate_ids = |visits: &[DuplicateClusterVisit]| -> Vec<VisitId> {
            visits.iter().map(|visit| visit.visit_id).collect()
        };
        self.visit_id == other.visit_id
            && (self.score - other.score).abs() <= SCORE_TOLERANCE
            && duplicate_ids(&self.duplicate_visits) == duplicate_ids(&other.duplicate_visits)
            && self.search_terms == other.search_terms
    }
}

/// `ToVisitResults`: the visits of each cluster.
pub fn to_visit_results(clusters: &[Cluster]) -> Vec<Vec<VisitResult>> {
    clusters
        .iter()
        .map(|cluster| {
            cluster
                .visits
                .iter()
                .map(VisitResult::from_cluster_visit)
                .collect()
        })
        .collect()
}

/// `CreateDefaultAnnotatedVisit`: a visit with a title and a 10 second duration.
pub fn create_default_annotated_visit(
    visit_id: VisitId,
    url: &str,
    visit_time: Time,
) -> AnnotatedVisit {
    let mut visit = AnnotatedVisit::default();
    visit.visit_row.visit_id = visit_id;
    visit.visit_row.visit_time = visit_time;
    visit.url_row.set_url(gurl(url));
    visit
        .url_row
        .set_title(&"sometitle".encode_utf16().collect::<Vec<u16>>());
    visit.visit_row.visit_duration = TimeDelta::from_secs(10);
    visit
}

/// `CreateClusterVisit`. `normalized_url` is the URL of the visit when it is
/// not the URL of the annotated visit.
pub fn create_cluster_visit(
    annotated_visit: &AnnotatedVisit,
    normalized_url: Option<&str>,
    score: f32,
    interaction_state: InteractionState,
) -> ClusterVisit {
    let normalized = match normalized_url {
        Some(url) => gurl(url),
        None => annotated_visit.url_row.url().clone(),
    };
    with_test_env(|env| ClusterVisit {
        annotated_visit: annotated_visit.clone(),
        score,
        normalized_url: normalized.clone(),
        url_for_deduping: compute_url_for_deduping(env, &normalized),
        url_for_display: compute_url_for_display(env, &normalized, false),
        interaction_state,
        ..Default::default()
    })
}

/// `ClusterVisitToDuplicateClusterVisit`.
pub fn cluster_visit_to_duplicate_cluster_visit(
    cluster_visit: &ClusterVisit,
) -> DuplicateClusterVisit {
    DuplicateClusterVisit {
        visit_id: cluster_visit.annotated_visit.visit_row.visit_id,
        url: cluster_visit.annotated_visit.url_row.url().clone(),
        visit_time: cluster_visit.annotated_visit.visit_row.visit_time,
    }
}

/// `CreateCluster`: a cluster with the given visits.
pub fn create_cluster(cluster_visits: Vec<ClusterVisit>) -> Cluster {
    Cluster {
        visits: cluster_visits,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_cluster_visit_keeps_id_url_and_time() {
        let visit =
            create_default_annotated_visit(7, "https://example.com/page", Time::from_time_t(100));
        let cluster_visit = create_cluster_visit(&visit, None, 1.0, InteractionState::Default);
        let duplicate = cluster_visit_to_duplicate_cluster_visit(&cluster_visit);
        assert_eq!(duplicate.visit_id, 7);
        assert_eq!(duplicate.url.spec(), b"https://example.com/page");
        assert_eq!(duplicate.visit_time, Time::from_time_t(100));
    }

    #[test]
    fn create_cluster_keeps_the_visits() {
        let visit = create_default_annotated_visit(1, "https://example.com/", Time::from_time_t(1));
        let cluster_visit = create_cluster_visit(&visit, None, 0.5, InteractionState::Hidden);
        let cluster = create_cluster(vec![cluster_visit]);
        assert_eq!(cluster.visits.len(), 1);
        assert_eq!(cluster.visits[0].score, 0.5);
        assert_eq!(
            cluster.visits[0].interaction_state,
            InteractionState::Hidden
        );
    }

    #[test]
    fn visit_result_tolerates_small_score_differences() {
        assert_eq!(VisitResult::new(1, 1.0), VisitResult::new(1, 1.0 + 1e-7));
        assert_ne!(VisitResult::new(1, 1.0), VisitResult::new(1, 1.1));
        assert_ne!(VisitResult::new(1, 1.0), VisitResult::new(2, 1.0));
    }
}
