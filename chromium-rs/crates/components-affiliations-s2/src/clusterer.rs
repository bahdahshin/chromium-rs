// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history_clusters/core/clusterer.{h,cc}`.
//!
//! The C++ `GetConfig()` is a process global. Here it is the configuration of
//! the current thread, built from the default feature list and command line
//! on first use. Tests can replace it with `set_config_for_testing`.

use std::collections::BTreeMap;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use components_history_s1::url_row::VisitId;
use components_history_s2::history_types::{Cluster, ClusterVisit};
use components_language_detection_s1::config::get_config;
use components_payments_s3::similar_visit::{similar_visit_equals, SimilarVisit};

/// `Clusterer`: groups visits into clusters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clusterer;

/// A map from `SimilarVisit` to a cluster index, as the C++
/// `std::unordered_map` with `SimilarVisit::Hash` and `SimilarVisit::Equals`.
///
/// The C++ hash is the same for every visit, so all entries share one bucket.
/// There, a new entry goes to the front of the bucket, and a lookup returns the
/// first equal entry that it meets. This map searches from the newest entry to
/// the oldest, which gives the same answer.
#[derive(Debug, Default)]
struct SimilarVisitMap {
    entries: Vec<(SimilarVisit, usize)>,
}

impl SimilarVisitMap {
    /// `find(key)`: the cluster index of the newest equal entry.
    fn find(&self, key: &SimilarVisit) -> Option<usize> {
        self.entries
            .iter()
            .rev()
            .find(|(entry, _)| similar_visit_equals(entry, key))
            .map(|(_, index)| *index)
    }

    /// `map[key] = index`: sets the value of the equal entry, or adds one.
    fn set(&mut self, key: SimilarVisit, index: usize) {
        match self
            .entries
            .iter_mut()
            .rev()
            .find(|(entry, _)| similar_visit_equals(entry, &key))
        {
            Some(entry) => entry.1 = index,
            None => self.entries.push((key, index)),
        }
    }

    /// `erase(key)`: removes every equal entry.
    fn erase(&mut self, key: &SimilarVisit) {
        self.entries
            .retain(|(entry, _)| !similar_visit_equals(entry, key));
    }
}

/// `ShouldAddVisitToCluster`.
fn should_add_visit_to_cluster(
    visit: &ClusterVisit,
    cluster: &Cluster,
    navigation_time_cutoff: TimeDelta,
) -> bool {
    if let Some(last) = cluster.visits.last() {
        let elapsed =
            visit.annotated_visit.visit_row.visit_time - last.annotated_visit.visit_row.visit_time;
        if elapsed > navigation_time_cutoff {
            return false;
        }
    }
    let search_terms = &visit.annotated_visit.content_annotations.search_terms;
    if !search_terms.is_empty() {
        // A search visit joins the cluster only when the last search visit of
        // the cluster has the same terms. A cluster without a search visit is
        // split here.
        for existing in cluster.visits.iter().rev() {
            let existing_terms = &existing.annotated_visit.content_annotations.search_terms;
            if !existing_terms.is_empty() {
                return existing_terms == search_terms;
            }
        }
        return false;
    }
    true
}

impl Clusterer {
    /// `Clusterer()`.
    pub fn new() -> Self {
        Self
    }

    /// `CreateInitialClustersFromVisits`: groups `visits` into clusters. The
    /// visits are sorted by visit time first. Each visit gets a score of 1.0
    /// until it is scored later.
    pub fn create_initial_clusters_from_visits(
        &self,
        mut visits: Vec<ClusterVisit>,
    ) -> Vec<Cluster> {
        let navigation_time_cutoff = get_config(&FeatureList::default(), &CommandLine::default())
            .cluster_navigation_time_cutoff;

        // Sort visits by visit time.
        visits.sort_by(|a, b| {
            a.annotated_visit
                .visit_row
                .visit_time
                .cmp(&b.annotated_visit.visit_row.visit_time)
        });

        let mut similar_visit_to_cluster_map = SimilarVisitMap::default();
        let mut visit_id_to_cluster_map: BTreeMap<VisitId, usize> = BTreeMap::new();
        let mut clusters: Vec<Cluster> = Vec::new();

        for mut visit in visits {
            let mut cluster_idx: Option<usize> = None;
            let mut previous_visit_ids_to_check: Vec<VisitId> = Vec::new();
            let opener = visit.annotated_visit.opener_visit_of_redirect_chain_start;
            if opener != 0 {
                previous_visit_ids_to_check.push(opener);
            }
            let referrer = visit
                .annotated_visit
                .referring_visit_of_redirect_chain_start;
            if referrer != 0 {
                previous_visit_ids_to_check.push(referrer);
            }

            if !previous_visit_ids_to_check.is_empty() {
                // See if a previous visit is clustered, with the opener taking
                // precedence.
                for previous_visit_id in &previous_visit_ids_to_check {
                    if let Some(index) = visit_id_to_cluster_map.get(previous_visit_id) {
                        cluster_idx = Some(*index);
                        break;
                    }
                }
            } else {
                // See if the URL is clustered already (forward-back, reload, etc.).
                cluster_idx =
                    similar_visit_to_cluster_map.find(&SimilarVisit::from_cluster_visit(&visit));
            }

            // Even when a cluster was found, the visit joins it only if the
            // cluster and the visit agree.
            if let Some(index) = cluster_idx {
                if let Some(in_progress_cluster) = clusters.get(index) {
                    if !should_add_visit_to_cluster(
                        &visit,
                        in_progress_cluster,
                        navigation_time_cutoff,
                    ) {
                        // The cluster is finished, so none of its visits can
                        // be a referrer any more.
                        for finalized_visit in &in_progress_cluster.visits {
                            visit_id_to_cluster_map
                                .remove(&finalized_visit.annotated_visit.visit_row.visit_id);
                            similar_visit_to_cluster_map
                                .erase(&SimilarVisit::from_cluster_visit(finalized_visit));
                        }
                        cluster_idx = None;
                    }
                }
            }

            let index = match cluster_idx {
                Some(index) => index,
                None => {
                    clusters.push(Cluster::default());
                    clusters.len() - 1
                }
            };

            visit_id_to_cluster_map.insert(visit.annotated_visit.visit_row.visit_id, index);
            similar_visit_to_cluster_map.set(SimilarVisit::from_cluster_visit(&visit), index);

            // The current visit gets the maximum score of 1.0 until it is scored.
            visit.score = 1.0;

            if let Some(cluster) = clusters.get_mut(index) {
                cluster.visits.push(visit);
            }
        }
        clusters
    }
}
