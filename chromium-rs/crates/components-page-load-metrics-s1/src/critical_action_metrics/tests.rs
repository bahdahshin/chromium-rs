// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `critical_action_metrics`, ported from
//! `critical_action_metrics_unittest.cc`. `ExpectUniqueSample` becomes a check
//! that the histogram has exactly one sample, with the given value.

use chromium_base::metrics::Histograms;
use components_critical_actions_s1::critical_action_types::{ActionSource, ActionType};

use super::*;

fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64) {
    assert_eq!(histograms.total(name), 1, "samples of {name}");
    assert_eq!(histograms.count(name, sample), 1, "sample of {name}");
}

#[test]
fn action_source_to_histogram_suffix_names() {
    assert_eq!(
        action_source_to_histogram_suffix(ActionSource::PasswordManager),
        "PasswordManager"
    );
    assert_eq!(
        action_source_to_histogram_suffix(ActionSource::Actor),
        "Actor"
    );
    assert_eq!(
        action_source_to_histogram_suffix(ActionSource::Autofill),
        "Autofill"
    );
    assert_eq!(
        action_source_to_histogram_suffix(ActionSource::Unknown),
        "Unknown"
    );
}

#[test]
fn record_visit_id_resolution_outcome_records_sample() {
    let histograms = Histograms::default();
    record_visit_id_resolution_outcome(
        &histograms,
        ActionSource::Autofill,
        VisitIdResolutionOutcome::EvictedNavigatedAway,
    );

    expect_unique_sample(
        &histograms,
        "CriticalActions.VisitIdResolutionOutcome.Autofill",
        VisitIdResolutionOutcome::EvictedNavigatedAway as i64,
    );
}

#[test]
fn record_conversation_anchor_resolution_outcome_records_sample() {
    let histograms = Histograms::default();
    record_conversation_anchor_resolution_outcome(
        &histograms,
        ActionSource::Actor,
        ConversationAnchorResolutionOutcome::ResolvedFromCache,
    );

    expect_unique_sample(
        &histograms,
        "CriticalActions.ConversationAnchorResolutionOutcome.Actor",
        ConversationAnchorResolutionOutcome::ResolvedFromCache as i64,
    );
}

#[test]
fn record_conversation_id_resolution_outcome_records_sample() {
    let histograms = Histograms::default();
    record_conversation_id_resolution_outcome(
        &histograms,
        ActionSource::Actor,
        ConversationIdResolutionOutcome::MissingTaskId,
    );

    expect_unique_sample(
        &histograms,
        "CriticalActions.ConversationIdResolutionOutcome.Actor",
        ConversationIdResolutionOutcome::MissingTaskId as i64,
    );
}

#[test]
fn record_conversation_id_deferred_resolution_outcome_records_sample() {
    let histograms = Histograms::default();
    record_conversation_id_deferred_resolution_outcome(
        &histograms,
        ActionSource::PasswordManager,
        ConversationIdDeferredResolutionOutcome::Backfilled,
    );

    expect_unique_sample(
        &histograms,
        "CriticalActions.ConversationIdDeferredResolutionOutcome.PasswordManager",
        ConversationIdDeferredResolutionOutcome::Backfilled as i64,
    );
}

#[test]
fn record_event_logged_records_sample() {
    let histograms = Histograms::default();
    record_event_logged(&histograms, ActionSource::Actor, ActionType::FederatedLogin);

    expect_unique_sample(
        &histograms,
        "CriticalActions.EventLogged.Actor",
        ActionType::FederatedLogin as i64,
    );
}
