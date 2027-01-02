// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `on_device_clustering_util.rs`, ported from
//! `on_device_clustering_util_unittest.cc`.

use chromium_base::time::{Time, TimeDelta};
use components_history_s1::url_row::Category;
use components_history_s2::history_types::{Cluster, ClusterId, ClusterVisit};
use url_parse_s1::gurl;

use crate::clustering_test_utils::{
    create_cluster_visit, create_default_annotated_visit, to_visit_results, VisitResult,
};
use crate::on_device_clustering_util::{
    append_cluster_visits, is_noisy_visit, merge_duplicate_visit_into_canonical_visit,
    remove_empty_clusters,
};

#[test]
fn merge_duplicate_visit_into_canonical_visit_test() {
    // canonical_visit has the same normalized URL as duplicated_visit.
    let mut duplicate_visit = create_cluster_visit(
        &create_default_annotated_visit(
            1,
            "https://example.com/normalized?q=whatever",
            Time::default(),
        ),
        Some("https://example.com/normalized"),
        1.0,
        Default::default(),
    );
    {
        let annotated = &mut duplicate_visit.annotated_visit;
        annotated.content_annotations.related_searches = vec!["xyz".to_string()];
        annotated.context_annotations.omnibox_url_copied = true;
        annotated.context_annotations.is_existing_bookmark = true;
        annotated.context_annotations.is_existing_part_of_tab_group = true;
        annotated.context_annotations.is_new_bookmark = true;
        annotated.context_annotations.is_placed_in_tab_group = true;
        annotated.context_annotations.is_ntp_custom_link = true;
        annotated.context_annotations.total_foreground_duration = TimeDelta::from_secs(20);
        annotated
            .content_annotations
            .model_annotations
            .visibility_score = 0.6;
        annotated
            .content_annotations
            .model_annotations
            .categories
            .push(Category {
                id: "category1".to_string(),
                weight: 40,
            });
        annotated
            .content_annotations
            .model_annotations
            .entities
            .push(Category {
                id: "entity1".to_string(),
                weight: 20,
            });
    }

    let mut canonical_visit = create_cluster_visit(
        &create_default_annotated_visit(2, "https://example.com/normalized", Time::default()),
        None,
        1.0,
        Default::default(),
    );
    {
        let annotated = &mut canonical_visit.annotated_visit;
        annotated.content_annotations.related_searches = vec!["abc".to_string(), "xyz".to_string()];
        annotated.context_annotations.omnibox_url_copied = false;
        annotated.context_annotations.is_existing_bookmark = false;
        annotated.context_annotations.is_existing_part_of_tab_group = false;
        annotated.context_annotations.is_new_bookmark = false;
        annotated.context_annotations.is_placed_in_tab_group = false;
        annotated.context_annotations.is_ntp_custom_link = false;
        annotated.context_annotations.total_foreground_duration = TimeDelta::from_secs(20);
        annotated
            .content_annotations
            .model_annotations
            .visibility_score = 0.5;
        annotated
            .content_annotations
            .model_annotations
            .categories
            .push(Category {
                id: "category1".to_string(),
                weight: 20,
            });
    }

    merge_duplicate_visit_into_canonical_visit(duplicate_visit, &mut canonical_visit);

    let annotated = &canonical_visit.annotated_visit;
    assert!(annotated.context_annotations.omnibox_url_copied);
    assert!(annotated.context_annotations.is_existing_bookmark);
    assert!(annotated.context_annotations.is_existing_part_of_tab_group);
    assert!(annotated.context_annotations.is_new_bookmark);
    assert!(annotated.context_annotations.is_placed_in_tab_group);
    assert!(annotated.context_annotations.is_ntp_custom_link);
    let mut related = annotated.content_annotations.related_searches.clone();
    related.sort();
    assert_eq!(related, vec!["abc".to_string(), "xyz".to_string()]);
    assert_eq!(
        annotated.visit_row.visit_duration,
        TimeDelta::from_secs(10 * 2)
    );
    assert_eq!(
        annotated.context_annotations.total_foreground_duration,
        TimeDelta::from_secs(20 * 2)
    );
    let model = &annotated.content_annotations.model_annotations;
    assert!((model.visibility_score - 0.5).abs() < f32::EPSILON);
    assert_eq!(model.categories.len(), 1);
    assert_eq!(model.categories[0].id, "category1");
    assert_eq!(model.categories[0].weight, 40);
    assert_eq!(model.entities.len(), 1);
    assert_eq!(model.entities[0].id, "entity1");
    assert_eq!(model.entities[0].weight, 20);
    assert!((canonical_visit.score - 1.0).abs() < f32::EPSILON);
    assert_eq!(canonical_visit.duplicate_visits.len(), 1);
    assert_eq!(canonical_visit.duplicate_visits[0].visit_id, 1);
    assert_eq!(
        canonical_visit.duplicate_visits[0].url,
        gurl("https://example.com/normalized?q=whatever")
    );
}

#[test]
fn merge_duplicate_visit_into_canonical_visit_maintains_zero_score() {
    // canonical_visit has the same normalized URL as duplicated_visit.
    let mut duplicate_visit = create_cluster_visit(
        &create_default_annotated_visit(
            1,
            "https://example.com/normalized?q=whatever",
            Time::default(),
        ),
        Some("https://example.com/normalized"),
        1.0,
        Default::default(),
    );
    duplicate_visit.score = 0.0;
    let mut canonical_visit = create_cluster_visit(
        &create_default_annotated_visit(2, "https://example.com/normalized", Time::default()),
        None,
        1.0,
        Default::default(),
    );

    merge_duplicate_visit_into_canonical_visit(duplicate_visit, &mut canonical_visit);

    assert_eq!(canonical_visit.score, 0.0);
}

fn visit_with(search_terms: &str, engagement_score: f32) -> ClusterVisit {
    let mut visit = ClusterVisit::default();
    visit.annotated_visit.content_annotations.search_terms = search_terms.encode_utf16().collect();
    visit.engagement_score = engagement_score;
    visit
}

#[test]
fn is_noisy_visit_search_high_engagement_visit() {
    assert!(!is_noisy_visit(&visit_with("search", 90.0)));
}

#[test]
fn is_noisy_visit_not_search_high_engagement_visit() {
    assert!(is_noisy_visit(&visit_with("", 90.0)));
}

#[test]
fn is_noisy_visit_not_search_low_engagement_visit() {
    assert!(!is_noisy_visit(&visit_with("", 1.0)));
}

#[test]
fn is_noisy_visit_search_low_engagement_visit() {
    assert!(!is_noisy_visit(&visit_with("search", 1.0)));
}

#[test]
fn append_cluster_visits_test() {
    let mut cluster1 = Cluster {
        cluster_id: ClusterId::new(0),
        visits: vec![create_cluster_visit(
            &create_default_annotated_visit(1, "https://two.com/", Time::from_time_t(10)),
            None,
            0.1,
            Default::default(),
        )],
        ..Default::default()
    };
    let mut cluster2 = Cluster {
        cluster_id: ClusterId::new(0),
        visits: vec![create_cluster_visit(
            &create_default_annotated_visit(2, "https://two.com/", Time::from_time_t(10)),
            None,
            0.1,
            Default::default(),
        )],
        ..Default::default()
    };

    append_cluster_visits(&mut cluster1, &mut cluster2);

    assert_eq!(cluster1.visits.len(), 2);
    assert!(cluster2.visits.is_empty());
    assert_eq!(
        to_visit_results(std::slice::from_ref(&cluster1)),
        vec![vec![VisitResult::new(1, 0.1), VisitResult::new(2, 0.1)]]
    );
}

#[test]
fn remove_empty_clusters_test() {
    let mut clusters = vec![
        Cluster {
            cluster_id: ClusterId::new(0),
            visits: vec![create_cluster_visit(
                &create_default_annotated_visit(2, "https://two.com/", Time::from_time_t(10)),
                None,
                0.1,
                Default::default(),
            )],
            ..Default::default()
        },
        Cluster {
            cluster_id: ClusterId::new(0),
            ..Default::default()
        },
    ];

    remove_empty_clusters(&mut clusters);

    assert_eq!(clusters.len(), 1);
    assert_eq!(clusters[0].visits.len(), 1);
}
