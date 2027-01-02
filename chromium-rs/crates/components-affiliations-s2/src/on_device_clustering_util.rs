// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history_clusters/core/on_device_clustering_util.{h,cc}`.
//!
//! The C++ `GetConfig()` is read here as the configuration of the current
//! thread, as in [`crate::clusterer`].

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use components_history_s2::history_types::{Cluster, ClusterVisit, DuplicateClusterVisit};
use components_language_detection_s1::config::get_config;

/// `MergeDuplicateVisitIntoCanonicalVisit`: folds `duplicate_visit` into
/// `canonical_visit`. The canonical visit takes the flags, searches, model
/// annotations, durations and the later visit time of the duplicate, and
/// records the duplicate in `duplicate_visits`.
pub fn merge_duplicate_visit_into_canonical_visit(
    duplicate_visit: ClusterVisit,
    canonical_visit: &mut ClusterVisit,
) {
    // Upgrade the canonical visit's annotations (i.e. is-bookmarked) with those
    // of the duplicate visits.
    let canonical_context = &mut canonical_visit.annotated_visit.context_annotations;
    let duplicate_context = &duplicate_visit.annotated_visit.context_annotations;
    canonical_context.is_existing_bookmark |= duplicate_context.is_existing_bookmark;
    canonical_context.is_existing_part_of_tab_group |=
        duplicate_context.is_existing_part_of_tab_group;
    canonical_context.is_new_bookmark |= duplicate_context.is_new_bookmark;
    canonical_context.is_placed_in_tab_group |= duplicate_context.is_placed_in_tab_group;
    canonical_context.is_ntp_custom_link |= duplicate_context.is_ntp_custom_link;
    canonical_context.omnibox_url_copied |= duplicate_context.omnibox_url_copied;

    let canonical_content = &mut canonical_visit.annotated_visit.content_annotations;
    let duplicate_content = &duplicate_visit.annotated_visit.content_annotations;
    for query in &duplicate_content.related_searches {
        // This is an n^2 algorithm, but in practice the list of related searches
        // should be on the order of 10 elements long at maximum.
        if !canonical_content.related_searches.contains(query) {
            canonical_content.related_searches.push(query.clone());
        }
    }

    // Merge over the model annotations (categories and entities) too.
    canonical_content
        .model_annotations
        .merge_from(&duplicate_content.model_annotations);

    // Roll up the visit duration from the duplicate visit into the canonical
    // visit.
    canonical_visit.annotated_visit.visit_row.visit_duration +=
        duplicate_visit.annotated_visit.visit_row.visit_duration;

    // Only add the foreground duration if it is populated and roll it up.
    let duplicate_foreground_duration = duplicate_visit
        .annotated_visit
        .context_annotations
        .total_foreground_duration;
    // Check for > 0 since the default for total_foreground_duration is -1.
    if duplicate_foreground_duration > TimeDelta::from_secs(0) {
        let canonical_foreground_duration = canonical_visit
            .annotated_visit
            .context_annotations
            .total_foreground_duration;
        canonical_visit
            .annotated_visit
            .context_annotations
            .total_foreground_duration = if canonical_foreground_duration > TimeDelta::from_secs(0)
        {
            canonical_foreground_duration + duplicate_foreground_duration
        } else {
            duplicate_foreground_duration
        };
    }

    // Update the canonical_visit with the more recent timestamp.
    let duplicate_time = duplicate_visit.annotated_visit.visit_row.visit_time;
    canonical_visit.annotated_visit.visit_row.visit_time = canonical_visit
        .annotated_visit
        .visit_row
        .visit_time
        .max(duplicate_time);

    canonical_visit
        .duplicate_visits
        .push(DuplicateClusterVisit {
            visit_id: duplicate_visit.annotated_visit.visit_row.visit_id,
            url: duplicate_visit.annotated_visit.url_row.url().clone(),
            visit_time: duplicate_time,
        });

    // If duplicate visit is 0, make sure that it is maintained.
    if duplicate_visit.score == 0.0 {
        canonical_visit.score = 0.0;
    }
}

/// `IsNoisyVisit`: the engagement is above the threshold, and the visit is not
/// a search.
pub fn is_noisy_visit(visit: &ClusterVisit) -> bool {
    let threshold = get_config(&FeatureList::default(), &CommandLine::default())
        .noisy_cluster_visits_engagement_threshold;
    visit.engagement_score > threshold
        && visit
            .annotated_visit
            .content_annotations
            .search_terms
            .is_empty()
}

/// `AppendClusterVisits`: moves the visits of `cluster2` to the end of `cluster1`.
pub fn append_cluster_visits(cluster1: &mut Cluster, cluster2: &mut Cluster) {
    cluster1.visits.append(&mut cluster2.visits);
}

/// `RemoveEmptyClusters`: removes the clusters without visits.
pub fn remove_empty_clusters(clusters: &mut Vec<Cluster>) {
    clusters.retain(|cluster| !cluster.visits.is_empty());
}
