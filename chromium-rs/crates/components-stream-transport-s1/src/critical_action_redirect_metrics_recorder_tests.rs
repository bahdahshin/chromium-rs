// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `critical_action_redirect_metrics_recorder.rs`, from
//! `critical_action_redirect_metrics_recorder_unittest.cc`.

use std::collections::BTreeSet;

use components_critical_actions_s1::critical_action_types::{ActionSource, ActionType};
use components_history_s1::url_row::{VisitId, INVALID_VISIT_ID};
use components_history_s2::history_types::VisitRow;
use ui_base_s1::page_transition_types::{page_transition_from_int, PageTransition};

use crate::critical_action_redirect_metrics_recorder::{
    histograms, CriticalActionRedirectMetricsRecorder,
};

const SERVER_IN_REDIRECT_ACTOR: &str = "CriticalActions.EventLoggedInRedirect.ServerRedirect.Actor";
const CLIENT_IN_REDIRECT_ACTOR: &str = "CriticalActions.EventLoggedInRedirect.ClientRedirect.Actor";
const CACHE_CAPACITY: usize = 2;

/// `kNewChain`.
fn new_chain() -> i32 {
    (PageTransition::LINK | PageTransition::CHAIN_START | PageTransition::CHAIN_END).bits()
}

/// `kServerRedirectChainEnd`.
fn server_redirect_chain_end() -> i32 {
    (PageTransition::LINK | PageTransition::SERVER_REDIRECT | PageTransition::CHAIN_END).bits()
}

/// `kClientRedirectChainEnd`.
fn client_redirect_chain_end() -> i32 {
    (PageTransition::LINK | PageTransition::CLIENT_REDIRECT | PageTransition::CHAIN_END).bits()
}

/// `MakeVisit`.
fn make_visit(visit_id: VisitId, transition: i32, referring_visit: VisitId) -> VisitRow {
    VisitRow {
        visit_id,
        referring_visit,
        transition: page_transition_from_int(transition).expect("a valid transition"),
        ..VisitRow::default()
    }
}

/// `MakeVisit` without a referring visit.
fn make_visit_without_referrer(visit_id: VisitId, transition: i32) -> VisitRow {
    make_visit(visit_id, transition, INVALID_VISIT_ID)
}

/// The count of `sample` in `name`, which the HistogramTester calls a bucket
/// count.
fn bucket_count(name: &str, sample: ActionType) -> usize {
    histograms().count(name, sample as i64)
}

/// `ExpectTotalCount`.
fn expect_total_count(name: &str, expected: usize) {
    assert_eq!(expected, histograms().total(name), "total of {name}");
}

/// `ExpectBucketCount`.
fn expect_bucket_count(name: &str, sample: ActionType, expected: usize) {
    assert_eq!(expected, bucket_count(name, sample), "bucket of {name}");
}

/// `ExpectUniqueSample`.
fn expect_unique_sample(name: &str, sample: ActionType) {
    expect_total_count(name, 1);
    expect_bucket_count(name, sample, 1);
}

fn recorder() -> CriticalActionRedirectMetricsRecorder {
    CriticalActionRedirectMetricsRecorder::new(CACHE_CAPACITY)
}

#[test]
fn critical_action_redirect_metrics_recorder_test_records_deferred_actions_when_server_redirect_seen(
) {
    let mut recorder = recorder();
    recorder.on_url_visited(&make_visit_without_referrer(10, new_chain()));
    recorder.on_action_resolved_to_visit(10, ActionSource::Actor, ActionType::FormFill);
    recorder.on_action_resolved_to_visit(10, ActionSource::Actor, ActionType::FederatedLogin);
    expect_total_count(SERVER_IN_REDIRECT_ACTOR, 0);

    recorder.on_url_visited(&make_visit(11, server_redirect_chain_end(), 10));
    expect_total_count(SERVER_IN_REDIRECT_ACTOR, 2);
    expect_bucket_count(SERVER_IN_REDIRECT_ACTOR, ActionType::FormFill, 1);
    expect_bucket_count(SERVER_IN_REDIRECT_ACTOR, ActionType::FederatedLogin, 1);
    expect_total_count(CLIENT_IN_REDIRECT_ACTOR, 0);
}

// V1 -> V2 -> V3 via client redirects. Actions on V1 and V2 are recorded per
// action source; actions on V3 are not.
#[test]
fn critical_action_redirect_metrics_recorder_test_client_chain_records_redirected_visits_only() {
    const V1: VisitId = 10;
    const V2: VisitId = 11;
    const V3: VisitId = 12;
    // A second redirect hop from V2.
    const V4: VisitId = 13;
    let mut recorder = recorder();

    recorder.on_url_visited(&make_visit_without_referrer(V1, new_chain()));
    recorder.on_action_resolved_to_visit(V1, ActionSource::Autofill, ActionType::FormFill);
    recorder.on_action_resolved_to_visit(V2, ActionSource::Actor, ActionType::FederatedLogin);
    recorder.on_url_visited(&make_visit(V2, client_redirect_chain_end(), V1));
    recorder.on_action_resolved_to_visit(
        V2,
        ActionSource::PasswordManager,
        ActionType::GooglePasswordManager,
    );
    recorder.on_url_visited(&make_visit(V3, client_redirect_chain_end(), V2));
    recorder.on_action_resolved_to_visit(V3, ActionSource::Actor, ActionType::SettingChange);
    // A second redirect hop from V2 must not record its actions again.
    recorder.on_url_visited(&make_visit(V4, client_redirect_chain_end(), V2));

    expect_unique_sample(
        "CriticalActions.EventLoggedInRedirect.ClientRedirect.Autofill",
        ActionType::FormFill,
    );
    expect_unique_sample(CLIENT_IN_REDIRECT_ACTOR, ActionType::FederatedLogin);
    expect_unique_sample(
        "CriticalActions.EventLoggedInRedirect.ClientRedirect.PasswordManager",
        ActionType::GooglePasswordManager,
    );
    expect_total_count(SERVER_IN_REDIRECT_ACTOR, 0);
}

#[test]
fn critical_action_redirect_metrics_recorder_test_ignores_new_chain_and_non_redirect_navigations() {
    let mut recorder = recorder();
    recorder.on_url_visited(&make_visit_without_referrer(10, new_chain()));
    recorder.on_action_resolved_to_visit(10, ActionSource::Actor, ActionType::FormFill);

    // A redirect with PAGE_TRANSITION_CHAIN_START starts a new chain and does
    // not continue the redirect chain from its referring visit.
    let new_chain_redirect = (PageTransition::RELOAD
        | PageTransition::CLIENT_REDIRECT
        | PageTransition::CHAIN_START
        | PageTransition::CHAIN_END)
        .bits();
    recorder.on_url_visited(&make_visit(11, new_chain_redirect, 10));

    // A non-redirect navigation from the visit.
    recorder.on_url_visited(&make_visit(12, new_chain(), 10));

    expect_total_count(SERVER_IN_REDIRECT_ACTOR, 0);
    expect_total_count(CLIENT_IN_REDIRECT_ACTOR, 0);
}

#[test]
fn critical_action_redirect_metrics_recorder_test_records_action_arriving_after_redirect() {
    let mut recorder = recorder();
    recorder.on_url_visited(&make_visit_without_referrer(10, new_chain()));
    recorder.on_url_visited(&make_visit(11, client_redirect_chain_end(), 10));

    // A late action for the already-redirected visit is still counted.
    recorder.on_action_resolved_to_visit(10, ActionSource::Actor, ActionType::FormFill);
    expect_unique_sample(CLIENT_IN_REDIRECT_ACTOR, ActionType::FormFill);
}

#[test]
fn critical_action_redirect_metrics_recorder_test_not_recorded_after_cache_eviction() {
    let mut recorder = recorder();
    for i in 0..=CACHE_CAPACITY as VisitId {
        recorder.on_action_resolved_to_visit(1000 + i, ActionSource::Actor, ActionType::FormFill);
    }

    // The first visit's actions were evicted by the last one.
    recorder.on_url_visited(&make_visit(2000, client_redirect_chain_end(), 1000));
    expect_total_count(CLIENT_IN_REDIRECT_ACTOR, 0);

    // The most recent visit's actions are still tracked.
    recorder.on_url_visited(&make_visit(
        2001,
        client_redirect_chain_end(),
        1000 + CACHE_CAPACITY as VisitId,
    ));
    expect_unique_sample(CLIENT_IN_REDIRECT_ACTOR, ActionType::FormFill);
}

#[test]
fn critical_action_redirect_metrics_recorder_test_clear_drops_deferred_actions_and_known_redirects()
{
    let mut recorder = recorder();
    recorder.on_action_resolved_to_visit(10, ActionSource::Actor, ActionType::FormFill);
    recorder.on_url_visited(&make_visit(21, client_redirect_chain_end(), 20));

    recorder.clear();

    recorder.on_url_visited(&make_visit(11, client_redirect_chain_end(), 10));
    recorder.on_action_resolved_to_visit(20, ActionSource::Actor, ActionType::FormFill);

    // Only the redirect seen after Clear() is remembered: visit 10 is now known
    // redirected, but its action was dropped. Visit 20's redirect was forgotten.
    expect_total_count(CLIENT_IN_REDIRECT_ACTOR, 0);
}

#[test]
fn critical_action_redirect_metrics_recorder_test_remove_visits_drops_only_matching_visits() {
    let mut recorder = recorder();
    recorder.on_action_resolved_to_visit(10, ActionSource::Actor, ActionType::FormFill);
    recorder.on_action_resolved_to_visit(12, ActionSource::Actor, ActionType::Download);
    recorder.on_url_visited(&make_visit(21, client_redirect_chain_end(), 20));
    recorder.on_url_visited(&make_visit(23, server_redirect_chain_end(), 22));

    recorder.remove_visits(&BTreeSet::from([10, 20, 999]));

    // Removed visits no longer record histograms.
    recorder.on_url_visited(&make_visit(11, client_redirect_chain_end(), 10));
    recorder.on_action_resolved_to_visit(20, ActionSource::Actor, ActionType::FormFill);
    expect_total_count(CLIENT_IN_REDIRECT_ACTOR, 0);
    expect_total_count(SERVER_IN_REDIRECT_ACTOR, 0);

    // Unrelated visits remain intact. Check visit 22 before visit 12's redirect
    // fills `visit_redirect_types_` (capacity 2) and evicts visit 22.
    recorder.on_action_resolved_to_visit(22, ActionSource::Actor, ActionType::SettingChange);
    recorder.on_url_visited(&make_visit(13, client_redirect_chain_end(), 12));
    expect_unique_sample(CLIENT_IN_REDIRECT_ACTOR, ActionType::Download);
    expect_unique_sample(SERVER_IN_REDIRECT_ACTOR, ActionType::SettingChange);
}

#[test]
#[should_panic(expected = "the cache capacity must be positive")]
fn critical_action_redirect_metrics_recorder_death_test_zero_capacity_crashes() {
    let _ = CriticalActionRedirectMetricsRecorder::new(0);
}
