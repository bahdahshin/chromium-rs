// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `clusterer.rs`, ported from `clusterer_unittest.cc`. The C++
//! `base::Time::Now()` is a fixed clock here, as the tests use only differences
//! of times.

use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use components_history_s2::history_types::{Cluster, ClusterVisit, InteractionState};

use crate::clusterer::Clusterer;
use crate::clustering_test_utils::{
    create_cluster_visit, create_default_annotated_visit, to_visit_results, VisitResult,
};

fn now() -> Time {
    TestClock::default().now()
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `CreateInitialClustersFromVisits` of a new `Clusterer`.
fn create_initial_clusters_from_visits(visits: Vec<ClusterVisit>) -> Vec<Cluster> {
    Clusterer::new().create_initial_clusters_from_visits(visits)
}

/// A cluster visit with the default interaction state and the given score.
fn cluster_visit(annotated: &components_history_s2::history_types::AnnotatedVisit) -> ClusterVisit {
    create_cluster_visit(annotated, None, 1.0, InteractionState::Default)
}

#[test]
fn cluster_one_visit() {
    let mut visits = Vec::new();
    // Fill in the visits vector with 1 visit.
    let visit = create_default_annotated_visit(1, "https://google.com/", Time::from_time_t(1));
    visits.push(cluster_visit(&visit));

    let result_clusters = create_initial_clusters_from_visits(visits);

    assert_eq!(
        to_visit_results(&result_clusters),
        vec![vec![VisitResult::new(1, 1.0)]]
    );
}

#[test]
fn cluster_two_visits_tied_by_referring_visit() {
    let mut visits = Vec::new();
    // Visit2's referrer is visit 1 and are close together.
    let visit = create_default_annotated_visit(1, "https://google.com/", Time::from_time_t(1));
    visits.push(cluster_visit(&visit));

    let mut visit2 = create_default_annotated_visit(2, "https://foo.com/", Time::from_time_t(2));
    visit2.referring_visit_of_redirect_chain_start = 1;
    visits.push(cluster_visit(&visit2));

    let result_clusters = create_initial_clusters_from_visits(visits);

    assert_eq!(
        to_visit_results(&result_clusters),
        vec![vec![VisitResult::new(1, 1.0), VisitResult::new(2, 1.0)]]
    );
}

#[test]
fn cluster_two_visits_tied_by_opener_visit_over_referrer() {
    let mut visits = Vec::new();
    let visit = create_default_annotated_visit(1, "https://google.com/", Time::from_time_t(1));
    visits.push(cluster_visit(&visit));

    // Visit2's referrer is visit 5 and are close together. Have the visit IDs
    // be misordered to ensure that the visits are sorted by visit time rather
    // than by ID.
    let visit5 = create_default_annotated_visit(5, "https://somepage.com/", Time::from_time_t(2));
    visits.push(cluster_visit(&visit5));

    let mut visit2 =
        create_default_annotated_visit(2, "https://google.com/next", Time::from_time_t(3));
    visit2.referring_visit_of_redirect_chain_start = 1;
    visit2.opener_visit_of_redirect_chain_start = 5;
    visits.push(cluster_visit(&visit2));

    let result_clusters = create_initial_clusters_from_visits(visits);

    assert_eq!(
        to_visit_results(&result_clusters),
        vec![
            vec![VisitResult::new(1, 1.0)],
            vec![VisitResult::new(5, 1.0), VisitResult::new(2, 1.0)],
        ]
    );
}

#[test]
fn cluster_two_visits_tied_by_opener_visit() {
    let mut visits = Vec::new();
    // Visit2's opener is visit 5 and are close together. Have the visit IDs be
    // misordered to ensure that the visits are sorted by visit time rather than
    // by ID.
    let visit = create_default_annotated_visit(5, "https://google.com/", Time::from_time_t(1));
    visits.push(cluster_visit(&visit));

    let mut visit2 = create_default_annotated_visit(2, "https://foo.com/", Time::from_time_t(2));
    visit2.opener_visit_of_redirect_chain_start = 5;
    visits.push(cluster_visit(&visit2));

    let result_clusters = create_initial_clusters_from_visits(visits);

    assert_eq!(
        to_visit_results(&result_clusters),
        vec![vec![VisitResult::new(5, 1.0), VisitResult::new(2, 1.0)]]
    );
}

#[test]
fn cluster_two_visits_tied_by_similar_visit() {
    let mut visits = Vec::new();
    // Visit2 has the same URL as Visit1.
    let visit =
        create_default_annotated_visit(1, "https://google.com/#stripped", Time::from_time_t(1));
    visits.push(cluster_visit(&visit));

    let visit2 = create_default_annotated_visit(2, "https://google.com/", Time::from_time_t(2));
    visits.push(cluster_visit(&visit2));

    let result_clusters = create_initial_clusters_from_visits(visits);

    assert_eq!(
        to_visit_results(&result_clusters),
        vec![vec![VisitResult::new(1, 1.0), VisitResult::new(2, 1.0)]]
    );
}

#[test]
fn cluster_two_visits_tied_by_normalized_url() {
    let mut visits = Vec::new();
    // Visit2 has the same normalized URL as Visit1.
    let visit = create_default_annotated_visit(
        1,
        "https://example.com/normalized?q=whatever",
        Time::from_time_t(1),
    );
    visits.push(create_cluster_visit(
        &visit,
        Some("https://example.com/normalized"),
        1.0,
        InteractionState::Default,
    ));

    let visit2 =
        create_default_annotated_visit(2, "https://example.com/normalized", Time::from_time_t(2));
    visits.push(cluster_visit(&visit2));

    let result_clusters = create_initial_clusters_from_visits(visits);

    assert_eq!(
        to_visit_results(&result_clusters),
        vec![vec![VisitResult::new(1, 1.0), VisitResult::new(2, 1.0)]]
    );
}

#[test]
fn multiple_clusters() {
    let mut visits = Vec::new();
    // Visit2's referrer is visit 1 and visit 4 is a back navigation from visit
    // 2. Visit 3 is a different journey altogether. Visit 10 is referring to a
    // missing visit and should be considered as in its own cluster. Also, make
    // sure these aren't sorted so we test that we are sorting the visits by
    // time.
    let visit = create_default_annotated_visit(1, "https://github.com/", Time::from_time_t(1));
    visits.push(cluster_visit(&visit));

    let mut visit2 = create_default_annotated_visit(2, "https://google.com/", Time::from_time_t(2));
    visit2.referring_visit_of_redirect_chain_start = 1;
    // Set the visit duration to be 2x the default so it has the same duration
    // after `visit` and `visit4` are deduped.
    visit2.visit_row.visit_duration = TimeDelta::from_secs(20);
    visits.push(cluster_visit(&visit2));

    let visit4 = create_default_annotated_visit(4, "https://github.com/", Time::from_time_t(4));
    visits.push(cluster_visit(&visit4));

    let mut visit5 = create_default_annotated_visit(
        10,
        "https://nonexistentreferrer.com/",
        Time::from_time_t(10),
    );
    visit5.referring_visit_of_redirect_chain_start = 6;
    visits.push(cluster_visit(&visit5));

    let visit3 = create_default_annotated_visit(3, "https://whatever.com/", Time::from_time_t(3));
    visits.push(cluster_visit(&visit3));

    let result_clusters = create_initial_clusters_from_visits(visits);

    assert_eq!(
        to_visit_results(&result_clusters),
        vec![
            vec![
                VisitResult::new(1, 1.0),
                VisitResult::new(2, 1.0),
                VisitResult::new(4, 1.0),
            ],
            vec![VisitResult::new(3, 1.0)],
            vec![VisitResult::new(10, 1.0)],
        ]
    );
}

#[test]
fn split_cluster_on_navigation_time() {
    let mut visits = Vec::new();
    let mut visit = create_default_annotated_visit(1, "https://google.com/", Time::default());
    visit.visit_row.visit_time = now();
    visits.push(cluster_visit(&visit));

    // Visit2 has a different URL but is linked by referring id to visit.
    let mut visit2 = create_default_annotated_visit(2, "https://bar.com/", Time::default());
    visit2.referring_visit_of_redirect_chain_start = 1;
    visit2.visit_row.visit_time = now() + TimeDelta::from_minutes(5);
    visits.push(cluster_visit(&visit2));

    // Visit3 has a different URL but is linked by referring id to visit but the
    // cutoff has passed so it should be in a different cluster.
    let mut visit3 = create_default_annotated_visit(3, "https://foo.com/", Time::default());
    visit3.referring_visit_of_redirect_chain_start = 1;
    visit3.visit_row.visit_time = now() + TimeDelta::from_hours(2);
    visits.push(cluster_visit(&visit3));

    let result_clusters = create_initial_clusters_from_visits(visits);

    assert_eq!(
        to_visit_results(&result_clusters),
        vec![
            vec![VisitResult::new(1, 1.0), VisitResult::new(2, 1.0)],
            vec![VisitResult::new(3, 1.0)],
        ]
    );
}

#[test]
fn split_cluster_on_search_visit() {
    let mut visits = Vec::new();
    let mut visit = create_default_annotated_visit(1, "https://google.com/", Time::default());
    visit.visit_row.visit_time = now();
    visits.push(cluster_visit(&visit));

    // Visit2 has a different URL but is linked by referring id to visit.
    let mut visit2 = create_default_annotated_visit(2, "https://bar.com/", Time::default());
    visit2.referring_visit_of_redirect_chain_start = 1;
    visit2.visit_row.visit_time = now() + TimeDelta::from_minutes(5);
    visits.push(cluster_visit(&visit2));

    // Visit3 has a different URL but is linked by referring id to visit but the
    // cutoff has passed so it should be in a different cluster.
    let mut visit3 = create_default_annotated_visit(3, "https://foo.com/", Time::default());
    visit3.referring_visit_of_redirect_chain_start = 1;
    visit3.visit_row.visit_time = now() + TimeDelta::from_hours(2);
    visits.push(cluster_visit(&visit3));

    // Visit4 was referred by visit 3 but is a search visit.
    let mut visit4 = create_default_annotated_visit(4, "https://search.com/", Time::default());
    visit4.referring_visit_of_redirect_chain_start = 3;
    visit4.visit_row.visit_time = now() + TimeDelta::from_hours(2) + TimeDelta::from_minutes(1);
    let mut cluster_visit4 = cluster_visit(&visit4);
    cluster_visit4
        .annotated_visit
        .content_annotations
        .search_terms = utf16("whatever");
    visits.push(cluster_visit4);

    // Visit5 was referred by visit 4.
    let mut visit5 = create_default_annotated_visit(5, "https://resultlink.com/", Time::default());
    visit5.referring_visit_of_redirect_chain_start = 4;
    visit5.visit_row.visit_time = now() + TimeDelta::from_hours(2) + TimeDelta::from_minutes(1);
    visits.push(cluster_visit(&visit5));

    // Visit6 is a search visit (back-forward) and has the same search terms as
    // visit 4.
    let mut visit6 = create_default_annotated_visit(6, "https://search.com/", Time::default());
    visit6.visit_row.visit_time = now() + TimeDelta::from_hours(2) + TimeDelta::from_minutes(2);
    let mut cluster_visit6 = cluster_visit(&visit6);
    cluster_visit6
        .annotated_visit
        .content_annotations
        .search_terms = utf16("whatever");
    visits.push(cluster_visit6);

    // Visit7 was referred by visit 6, is a search visit but has different
    // search terms as visit 6.
    let mut visit7 = create_default_annotated_visit(7, "https://search.com/", Time::default());
    visit7.referring_visit_of_redirect_chain_start = 6;
    visit7.visit_row.visit_time = now() + TimeDelta::from_hours(2) + TimeDelta::from_minutes(3);
    let mut cluster_visit7 = cluster_visit(&visit7);
    cluster_visit7
        .annotated_visit
        .content_annotations
        .search_terms = utf16("different");
    visits.push(cluster_visit7);

    let result_clusters = create_initial_clusters_from_visits(visits);

    assert_eq!(
        to_visit_results(&result_clusters),
        vec![
            vec![VisitResult::new(1, 1.0), VisitResult::new(2, 1.0)],
            vec![VisitResult::new(3, 1.0)],
            vec![
                VisitResult::with_details(4, 1.0, vec![], "whatever"),
                VisitResult::new(5, 1.0),
                VisitResult::with_details(6, 1.0, vec![], "whatever"),
            ],
            vec![VisitResult::with_details(7, 1.0, vec![], "different")],
        ]
    );
}
