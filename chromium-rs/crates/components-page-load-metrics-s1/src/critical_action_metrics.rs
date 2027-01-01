// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/critical_actions/core/browser/critical_action_metrics.{h,cc}`.
//!
//! The C++ records with `base::UmaHistogramEnumeration`. Here each function
//! records the value into the `Histograms` that the caller passes in.

use chromium_base::metrics::Histograms;
use components_critical_actions_s1::critical_action_types::{ActionSource, ActionType};

/// `ConversationAnchorResolutionOutcome`. The values are recorded, so they are
/// not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ConversationAnchorResolutionOutcome {
    AlreadyPresent = 0,
    ResolvedFromCache = 1,
    MissingTaskId = 2,
    CacheMiss = 3,
    DroppedTooLong = 4,
}

impl ConversationAnchorResolutionOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DroppedTooLong;
}

/// `ConversationIdResolutionOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ConversationIdResolutionOutcome {
    AlreadyPresent = 0,
    ResolvedFromCache = 1,
    MissingTaskId = 2,
    DeferredCacheMiss = 3,
}

impl ConversationIdResolutionOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DeferredCacheMiss;
}

/// `ConversationIdDeferredResolutionOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ConversationIdDeferredResolutionOutcome {
    Backfilled = 0,
    EvictedServiceShutdown = 1,
    EvictedCapacityExceeded = 2,
}

impl ConversationIdDeferredResolutionOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::EvictedCapacityExceeded;
}

/// `VisitIdResolutionOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum VisitIdResolutionOutcome {
    Success = 0,
    EvictedCapacityExceeded = 1,
    EvictedNavigatedAway = 2,
    DroppedNoNavigationId = 3,
    EvictedServiceShutdown = 4,
}

impl VisitIdResolutionOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::EvictedServiceShutdown;
}

/// `ActionSourceToHistogramSuffix`: the name of `source` as used in
/// `CriticalActions.*` histogram suffixes.
pub fn action_source_to_histogram_suffix(source: ActionSource) -> &'static str {
    match source {
        ActionSource::PasswordManager => "PasswordManager",
        ActionSource::Actor => "Actor",
        ActionSource::Autofill => "Autofill",
        ActionSource::Unknown => "Unknown",
    }
}

/// Records `CriticalActions.VisitIdResolutionOutcome.{ActionSource}`.
pub fn record_visit_id_resolution_outcome(
    histograms: &Histograms,
    source: ActionSource,
    outcome: VisitIdResolutionOutcome,
) {
    histograms.record(
        &format!(
            "CriticalActions.VisitIdResolutionOutcome.{}",
            action_source_to_histogram_suffix(source)
        ),
        i64::from(outcome as i32),
    );
}

/// Records `CriticalActions.ConversationAnchorResolutionOutcome.{ActionSource}`.
pub fn record_conversation_anchor_resolution_outcome(
    histograms: &Histograms,
    source: ActionSource,
    outcome: ConversationAnchorResolutionOutcome,
) {
    histograms.record(
        &format!(
            "CriticalActions.ConversationAnchorResolutionOutcome.{}",
            action_source_to_histogram_suffix(source)
        ),
        i64::from(outcome as i32),
    );
}

/// Records `CriticalActions.ConversationIdResolutionOutcome.{ActionSource}`.
pub fn record_conversation_id_resolution_outcome(
    histograms: &Histograms,
    source: ActionSource,
    outcome: ConversationIdResolutionOutcome,
) {
    histograms.record(
        &format!(
            "CriticalActions.ConversationIdResolutionOutcome.{}",
            action_source_to_histogram_suffix(source)
        ),
        i64::from(outcome as i32),
    );
}

/// Records `CriticalActions.ConversationIdDeferredResolutionOutcome.{ActionSource}`.
pub fn record_conversation_id_deferred_resolution_outcome(
    histograms: &Histograms,
    source: ActionSource,
    outcome: ConversationIdDeferredResolutionOutcome,
) {
    histograms.record(
        &format!(
            "CriticalActions.ConversationIdDeferredResolutionOutcome.{}",
            action_source_to_histogram_suffix(source)
        ),
        i64::from(outcome as i32),
    );
}

/// Records `CriticalActions.EventLogged.{ActionSource}`.
pub fn record_event_logged(histograms: &Histograms, source: ActionSource, action_type: ActionType) {
    histograms.record(
        &format!(
            "CriticalActions.EventLogged.{}",
            action_source_to_histogram_suffix(source)
        ),
        i64::from(action_type as i32),
    );
}

#[cfg(test)]
mod tests;
