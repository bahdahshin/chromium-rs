// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/webauthn/webauthn_metrics_util.{h,cc}`.
//!
//! The C++ functions record to the global UMA and UKM recorders. Here the UMA
//! samples go to a [`Histograms`] that the caller passes in, and the UKM
//! entries go to an `Option<&dyn UkmRecorder>`: `None` is a missing global
//! recorder, where C++ `UkmRecorder::Get()` returns null.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use services_metrics_s1::ukm_source_id::{SourceId, INVALID_SOURCE_ID};
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder::UkmRecorder;

/// `webauthn::metrics::OnboardingEvents`. Persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnboardingEvents {
    Started = 0,
    Succeeded = 1,
    CreateGpmPasskeySheetCancelled = 2,
    CreateGpmPasskeySheetSaveAnotherWaySelected = 3,
    AuthenticatorGpmPinSheetCancelled = 4,
    Failure = 5,
}

/// `webauthn::metrics::WebAuthenticationGPMRecoveryEvent`. The value 5 is not
/// used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebAuthenticationGpmRecoveryEvent {
    StoreKeysFromExplicitFlowStarted = 0,
    StoreKeysFromExplicitFlowSucceeded = 1,
    StoreKeysFromOpportunisticFlowStarted = 2,
    StoreKeysFromOpportunisticFlowSucceeded = 3,
    StoreKeysFromOpportunisticFlowIgnoredRedundant = 4,
    StoreKeysFromOpportunisticFlowFailed = 6,
    StoreKeysFromOpportunisticFlowCachedKeysBecauseAccountDoesNotMatch = 7,
}

/// `webauthn::metrics::WebAuthenticationGPMCachedOpportunisticallyRetrievedKeyEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebAuthenticationGpmCachedOpportunisticallyRetrievedKeyEvent {
    StoreKeysFromOpportunisticFlowCachedKeysRemovedAfterTimeout = 0,
    StoreKeysFromOpportunisticFlowCachedKeysStoringAfterSignIn = 1,
    StoreKeysFromOpportunisticFlowCachedKeysHaveBeenOverwritten = 2,
}

/// `webauthn::metrics::AmbientDisplayOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmbientDisplayOutcome {
    Shown = 0,
    NoCredentials = 1,
    NotPrimaryPage = 2,
    NoPermissionRequestManager = 3,
    AnotherRequestPending = 4,
}

/// `webauthn::metrics::AmbientInitialUiMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmbientInitialUiMode {
    Bubble = 0,
    ChipOnlyRequestedBySite = 1,
    ChipOnlyCooldownActive = 2,
}

/// `webauthn::metrics::AmbientBubbleResolution`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmbientBubbleResolution {
    CredentialSelected = 0,
    Dismissed = 1,
    Ignored = 2,
}

/// `webauthn::metrics::AmbientCredentialSelectionMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmbientCredentialSelectionMethod {
    SignInButtonClicked = 0,
    ExpandedDefaultCredentialClicked = 1,
    ExpandedNonDefaultCredentialClicked = 2,
}

/// `webauthn::metrics::AmbientChipOnlyOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmbientChipOnlyOutcome {
    BubbleActivated = 0,
    Ignored = 1,
}

/// `webauthn::metrics::AmbientUkmDisplayOutcome`: the UKM value of
/// [`AmbientDisplayOutcome`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmbientUkmDisplayOutcome {
    Shown = 0,
    NoCredentials = 1,
    NotShownOther = 2,
}

/// `webauthn::metrics::AmbientUkmBubbleOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmbientUkmBubbleOutcome {
    Dismissed = 0,
    SelectedDefaultInUnexpandedBubble = 1,
    SelectedInExpandedBubble = 2,
    DestroyedWithoutInteraction = 3,
}

/// `webauthn::metrics::AmbientBubbleCloseReason`. Not persisted to logs. It
/// selects which `BubbleShownDuration` histogram is recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmbientBubbleCloseReason {
    /// The request ended while the bubble was open.
    RequestEnded,
    /// The user dismissed the bubble without selecting a credential.
    Dismissed,
    /// The user selected a credential.
    CredentialSelected,
}

/// The `CombinedSelectorAction` of the .cc file, the histogram values of
/// `WebAuthentication.GetCredentials.Immediate.CombinedSelectorActions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CombinedSelectorAction {
    AcceptWithSingleCredential = 0,
    AcceptWithDefaultCredential = 1,
    AcceptWithNonDefaultCredential = 2,
    CancelButtonClicked = 3,
}

const COMBINED_SELECTOR_ACTION_HISTOGRAM: &str =
    "WebAuthentication.GetCredentials.Immediate.CombinedSelectorActions";
const COMBINED_SELECTOR_CREDENTIAL_COUNT_HISTOGRAM: &str =
    "WebAuthentication.GetCredentials.Immediate.CredentialCount";
const RECOVERY_EVENT_TYPE_HISTOGRAM: &str = "WebAuthentication.GPM.RecoveryEvent";
const CACHED_OPPORTUNISTICALLY_RETRIEVED_KEY_EVENT_TYPE_HISTOGRAM: &str =
    "WebAuthentication.GPM.CachedOpportunisticallyRetrievedKeyEvent";

/// The UKM event `ukm::builders::WebAuthn_AmbientSignIn`.
const AMBIENT_SIGN_IN_EVENT: &str = "WebAuthn.AmbientSignIn";

fn to_ukm_display_outcome(outcome: AmbientDisplayOutcome) -> AmbientUkmDisplayOutcome {
    match outcome {
        AmbientDisplayOutcome::Shown => AmbientUkmDisplayOutcome::Shown,
        AmbientDisplayOutcome::NoCredentials => AmbientUkmDisplayOutcome::NoCredentials,
        AmbientDisplayOutcome::NotPrimaryPage
        | AmbientDisplayOutcome::NoPermissionRequestManager
        | AmbientDisplayOutcome::AnotherRequestPending => AmbientUkmDisplayOutcome::NotShownOther,
    }
}

/// Records one UKM entry of `WebAuthn.AmbientSignIn` with one metric, as the
/// generated `ukm::builders::WebAuthn_AmbientSignIn(source_id).SetX(v).Record()`
/// does. Nothing is recorded for an invalid source id.
fn record_ambient_sign_in(
    ukm: Option<&dyn UkmRecorder>,
    source_id: SourceId,
    metric: &str,
    value: i64,
) {
    if source_id != INVALID_SOURCE_ID {
        UkmEntryBuilder::new(source_id, AMBIENT_SIGN_IN_EVENT)
            .set_metric(metric, value)
            .record(ukm);
    }
}

/// `RecordGPMRecoveryEvent`.
pub fn record_gpm_recovery_event(
    histograms: &Histograms,
    event: WebAuthenticationGpmRecoveryEvent,
) {
    histograms.record(RECOVERY_EVENT_TYPE_HISTOGRAM, event as i64);
}

/// `RecordGPMCachedOpportunisticallyRetrievedKeyEvent`.
pub fn record_gpm_cached_opportunistically_retrieved_key_event(
    histograms: &Histograms,
    event: WebAuthenticationGpmCachedOpportunisticallyRetrievedKeyEvent,
) {
    histograms.record(
        CACHED_OPPORTUNISTICALLY_RETRIEVED_KEY_EVENT_TYPE_HISTOGRAM,
        event as i64,
    );
}

/// `RecordCombinedSelectorShown`.
pub fn record_combined_selector_shown(histograms: &Histograms, credential_count: i32) {
    histograms.record(
        COMBINED_SELECTOR_CREDENTIAL_COUNT_HISTOGRAM,
        credential_count as i64,
    );
}

/// `RecordCombinedSelectorAccept`.
pub fn record_combined_selector_accept(
    histograms: &Histograms,
    credential_count: i32,
    default_selected: bool,
) {
    let action = if credential_count == 1 {
        CombinedSelectorAction::AcceptWithSingleCredential
    } else if default_selected {
        CombinedSelectorAction::AcceptWithDefaultCredential
    } else {
        CombinedSelectorAction::AcceptWithNonDefaultCredential
    };
    histograms.record(COMBINED_SELECTOR_ACTION_HISTOGRAM, action as i64);
}

/// `RecordCombinedSelectorCancelButtonClicked`.
pub fn record_combined_selector_cancel_button_clicked(histograms: &Histograms) {
    histograms.record(
        COMBINED_SELECTOR_ACTION_HISTOGRAM,
        CombinedSelectorAction::CancelButtonClicked as i64,
    );
}

/// `RecordAmbientDisplayOutcome`.
pub fn record_ambient_display_outcome(
    histograms: &Histograms,
    ukm: Option<&dyn UkmRecorder>,
    source_id: SourceId,
    outcome: AmbientDisplayOutcome,
) {
    histograms.record("WebAuthentication.Ambient.DisplayOutcome", outcome as i64);
    record_ambient_sign_in(
        ukm,
        source_id,
        "DisplayOutcome",
        to_ukm_display_outcome(outcome) as i64,
    );
}

/// `RecordAmbientInitialUiMode`.
pub fn record_ambient_initial_ui_mode(
    histograms: &Histograms,
    ukm: Option<&dyn UkmRecorder>,
    source_id: SourceId,
    mode: AmbientInitialUiMode,
) {
    histograms.record("WebAuthentication.Ambient.InitialUiMode", mode as i64);
    record_ambient_sign_in(ukm, source_id, "InitialUiMode", mode as i64);
}

/// `RecordAmbientBubbleCredentialCount`. The count is saturated to `i32::MAX`,
/// like `base::saturated_cast<int>`.
pub fn record_ambient_bubble_credential_count(histograms: &Histograms, credential_count: usize) {
    let sample = i32::try_from(credential_count).unwrap_or(i32::MAX);
    histograms.record(
        "WebAuthentication.Ambient.BubbleCredentialCount",
        sample as i64,
    );
}

/// `RecordAmbientBubbleResolution`.
pub fn record_ambient_bubble_resolution(
    histograms: &Histograms,
    bubble_initially_shown: bool,
    resolution: AmbientBubbleResolution,
) {
    let name = if bubble_initially_shown {
        "WebAuthentication.Ambient.BubbleResolution.InitiallyShown"
    } else {
        "WebAuthentication.Ambient.BubbleResolution.OpenedFromChip"
    };
    histograms.record(name, resolution as i64);
}

/// `RecordAmbientCredentialSelectionMethod`.
pub fn record_ambient_credential_selection_method(
    histograms: &Histograms,
    method: AmbientCredentialSelectionMethod,
) {
    histograms.record(
        "WebAuthentication.Ambient.CredentialSelectionMethod",
        method as i64,
    );
}

/// `RecordAmbientChipOnlyOutcome`.
pub fn record_ambient_chip_only_outcome(
    histograms: &Histograms,
    ukm: Option<&dyn UkmRecorder>,
    source_id: SourceId,
    outcome: AmbientChipOnlyOutcome,
) {
    histograms.record("WebAuthentication.Ambient.ChipOnlyOutcome", outcome as i64);
    record_ambient_sign_in(ukm, source_id, "ChipOnlyOutcome", outcome as i64);
}

/// `RecordAmbientUkmBubbleOutcome`. Only a UKM entry, no histogram.
pub fn record_ambient_ukm_bubble_outcome(
    ukm: Option<&dyn UkmRecorder>,
    source_id: SourceId,
    outcome: AmbientUkmBubbleOutcome,
) {
    record_ambient_sign_in(ukm, source_id, "BubbleOutcome", outcome as i64);
}

/// `RecordAmbientBubbleShownDuration`. The duration is recorded in whole
/// milliseconds, like `UmaHistogramLongTimes100`.
pub fn record_ambient_bubble_shown_duration(
    histograms: &Histograms,
    reason: AmbientBubbleCloseReason,
    duration: TimeDelta,
) {
    let suffix = match reason {
        AmbientBubbleCloseReason::RequestEnded => "RequestEnded",
        AmbientBubbleCloseReason::Dismissed => "Dismissed",
        AmbientBubbleCloseReason::CredentialSelected => "CredentialSelected",
    };
    histograms.record(
        &format!("WebAuthentication.Ambient.BubbleShownDuration.{suffix}"),
        duration.in_millis(),
    );
}

/// `RecordOnboardingEvent`.
pub fn record_onboarding_event(histograms: &Histograms, event: OnboardingEvents) {
    histograms.record("WebAuthentication.OnboardingEvents", event as i64);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    use chromium_base::metrics_hashes::hash_metric_name;
    use chromium_base::observers::ObserverList;
    use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
    use services_network_s8::metrics::public::cpp::ukm_recorder::{AppType, Observer};
    use services_tracing_s4::ukm_source::NavigationData;
    use url_s2::gurl::GURL;

    use super::*;

    /// A UKM recorder that keeps the entries. The other methods are not used by
    /// the functions under test, so they panic if called.
    #[derive(Default)]
    struct FakeUkm {
        entries: RefCell<Vec<UkmEntry>>,
        observers: ObserverList<dyn Observer>,
    }

    impl UkmRecorder for FakeUkm {
        fn observers(&self) -> &ObserverList<dyn Observer> {
            &self.observers
        }
        fn add_entry(&self, entry: Box<UkmEntry>) {
            self.entries.borrow_mut().push(*entry);
        }
        fn record_web_dx_features(&self, _: SourceId, _: &BTreeSet<i32>, _: usize) {
            panic!("not used by the webauthn metrics");
        }
        fn update_source_url(&self, _: SourceId, _: &GURL) {
            panic!("not used by the webauthn metrics");
        }
        fn update_app_url(&self, _: SourceId, _: &GURL, _: AppType) {
            panic!("not used by the webauthn metrics");
        }
        fn record_navigation(&self, _: SourceId, _: &NavigationData) {
            panic!("not used by the webauthn metrics");
        }
        fn mark_source_for_deletion(&self, _: SourceId) {
            panic!("not used by the webauthn metrics");
        }
    }

    fn metric_hash(name: &str) -> u64 {
        hash_metric_name(name)
    }

    #[test]
    fn combined_selector_accept_actions() {
        let histograms = Histograms::default();
        record_combined_selector_accept(&histograms, 1, false);
        record_combined_selector_accept(&histograms, 3, true);
        record_combined_selector_accept(&histograms, 3, false);
        record_combined_selector_cancel_button_clicked(&histograms);
        record_combined_selector_shown(&histograms, 3);
        assert_eq!(
            histograms.samples(COMBINED_SELECTOR_ACTION_HISTOGRAM),
            vec![0, 1, 2, 3]
        );
        assert_eq!(
            histograms.samples(COMBINED_SELECTOR_CREDENTIAL_COUNT_HISTOGRAM),
            vec![3]
        );
    }

    #[test]
    fn gpm_recovery_event_values_skip_five() {
        let histograms = Histograms::default();
        record_gpm_recovery_event(
            &histograms,
            WebAuthenticationGpmRecoveryEvent::StoreKeysFromOpportunisticFlowFailed,
        );
        record_gpm_recovery_event(
            &histograms,
            WebAuthenticationGpmRecoveryEvent::StoreKeysFromOpportunisticFlowCachedKeysBecauseAccountDoesNotMatch,
        );
        assert_eq!(
            histograms.samples(RECOVERY_EVENT_TYPE_HISTOGRAM),
            vec![6, 7]
        );
    }

    #[test]
    fn cached_key_event_values() {
        let histograms = Histograms::default();
        record_gpm_cached_opportunistically_retrieved_key_event(
            &histograms,
            WebAuthenticationGpmCachedOpportunisticallyRetrievedKeyEvent::StoreKeysFromOpportunisticFlowCachedKeysHaveBeenOverwritten,
        );
        assert_eq!(
            histograms.samples(CACHED_OPPORTUNISTICALLY_RETRIEVED_KEY_EVENT_TYPE_HISTOGRAM),
            vec![2]
        );
    }

    #[test]
    fn ambient_display_outcome_uma_and_ukm() {
        let histograms = Histograms::default();
        let ukm = FakeUkm::default();
        let source_id: SourceId = 42;
        record_ambient_display_outcome(
            &histograms,
            Some(&ukm),
            source_id,
            AmbientDisplayOutcome::NotPrimaryPage,
        );
        assert_eq!(
            histograms.samples("WebAuthentication.Ambient.DisplayOutcome"),
            vec![2]
        );
        let entries = ukm.entries.borrow();
        assert_eq!(entries.len(), 1);
        let entry = entries.first().expect("one entry");
        assert_eq!(entry.event_hash, metric_hash(AMBIENT_SIGN_IN_EVENT));
        assert_eq!(entry.source_id, source_id);
        assert_eq!(
            entry.metrics,
            [(metric_hash("DisplayOutcome"), 2)].into_iter().collect()
        );
    }

    #[test]
    fn ambient_display_outcome_maps_to_ukm_values() {
        assert_eq!(
            to_ukm_display_outcome(AmbientDisplayOutcome::Shown),
            AmbientUkmDisplayOutcome::Shown
        );
        assert_eq!(
            to_ukm_display_outcome(AmbientDisplayOutcome::NoCredentials),
            AmbientUkmDisplayOutcome::NoCredentials
        );
        assert_eq!(
            to_ukm_display_outcome(AmbientDisplayOutcome::AnotherRequestPending),
            AmbientUkmDisplayOutcome::NotShownOther
        );
    }

    #[test]
    fn no_ukm_for_invalid_source_or_missing_recorder() {
        let histograms = Histograms::default();
        let ukm = FakeUkm::default();
        record_ambient_initial_ui_mode(
            &histograms,
            Some(&ukm),
            INVALID_SOURCE_ID,
            AmbientInitialUiMode::Bubble,
        );
        record_ambient_chip_only_outcome(&histograms, None, 42, AmbientChipOnlyOutcome::Ignored);
        record_ambient_ukm_bubble_outcome(None, 42, AmbientUkmBubbleOutcome::Dismissed);
        assert!(ukm.entries.borrow().is_empty());
        assert_eq!(
            histograms.samples("WebAuthentication.Ambient.InitialUiMode"),
            vec![0]
        );
        assert_eq!(
            histograms.samples("WebAuthentication.Ambient.ChipOnlyOutcome"),
            vec![1]
        );
    }

    #[test]
    fn ukm_bubble_outcome_metric_name() {
        let ukm = FakeUkm::default();
        record_ambient_ukm_bubble_outcome(
            Some(&ukm),
            7,
            AmbientUkmBubbleOutcome::DestroyedWithoutInteraction,
        );
        let entries = ukm.entries.borrow();
        let entry = entries.first().expect("one entry");
        assert_eq!(
            entry.metrics,
            [(metric_hash("BubbleOutcome"), 3)].into_iter().collect()
        );
    }

    #[test]
    fn bubble_credential_count_saturates() {
        let histograms = Histograms::default();
        record_ambient_bubble_credential_count(&histograms, 5);
        record_ambient_bubble_credential_count(&histograms, usize::MAX);
        assert_eq!(
            histograms.samples("WebAuthentication.Ambient.BubbleCredentialCount"),
            vec![5, i32::MAX as i64]
        );
    }

    #[test]
    fn bubble_resolution_histogram_depends_on_initial_display() {
        let histograms = Histograms::default();
        record_ambient_bubble_resolution(&histograms, true, AmbientBubbleResolution::Dismissed);
        record_ambient_bubble_resolution(&histograms, false, AmbientBubbleResolution::Ignored);
        assert_eq!(
            histograms.samples("WebAuthentication.Ambient.BubbleResolution.InitiallyShown"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("WebAuthentication.Ambient.BubbleResolution.OpenedFromChip"),
            vec![2]
        );
    }

    #[test]
    fn bubble_shown_duration_uses_milliseconds_and_suffix() {
        let histograms = Histograms::default();
        record_ambient_bubble_shown_duration(
            &histograms,
            AmbientBubbleCloseReason::RequestEnded,
            TimeDelta::from_secs_f64(1.5),
        );
        record_ambient_bubble_shown_duration(
            &histograms,
            AmbientBubbleCloseReason::CredentialSelected,
            TimeDelta::from_secs_f64(0.0019),
        );
        assert_eq!(
            histograms.samples("WebAuthentication.Ambient.BubbleShownDuration.RequestEnded"),
            vec![1500]
        );
        assert_eq!(
            histograms.samples("WebAuthentication.Ambient.BubbleShownDuration.CredentialSelected"),
            vec![1]
        );
        assert_eq!(
            histograms.total("WebAuthentication.Ambient.BubbleShownDuration.Dismissed"),
            0
        );
    }

    #[test]
    fn onboarding_event_values() {
        let histograms = Histograms::default();
        record_onboarding_event(&histograms, OnboardingEvents::Failure);
        record_onboarding_event(&histograms, OnboardingEvents::Started);
        assert_eq!(
            histograms.samples("WebAuthentication.OnboardingEvents"),
            vec![5, 0]
        );
    }

    #[test]
    fn enum_values_match_the_cc_file() {
        assert_eq!(
            AmbientCredentialSelectionMethod::ExpandedNonDefaultCredentialClicked as i64,
            2
        );
        assert_eq!(AmbientChipOnlyOutcome::Ignored as i64, 1);
        assert_eq!(
            AmbientUkmBubbleOutcome::DestroyedWithoutInteraction as i64,
            3
        );
        assert_eq!(AmbientInitialUiMode::ChipOnlyCooldownActive as i64, 2);
        assert_eq!(AmbientUkmDisplayOutcome::NotShownOther as i64, 2);
        assert_eq!(CombinedSelectorAction::CancelButtonClicked as i64, 3);
    }
}
