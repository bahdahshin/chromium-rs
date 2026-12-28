// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/payments_window_metrics.{h,cc}`.
//!
//! The C++ functions record UMA histograms. The port records each sample into
//! the [`Histograms`] that the caller passes in.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// Histogram names of this file, as the C++ writes them.
const VCN_3DS_FLOW_EVENTS: &str = "Autofill.Vcn3ds.FlowEvents";
const VCN_3DS_FLOW_EVENTS_CONSENT_ALREADY_GIVEN: &str =
    "Autofill.Vcn3ds.FlowEvents.ConsentAlreadyGiven";
const VCN_3DS_FLOW_EVENTS_CONSENT_NOT_GIVEN_YET: &str =
    "Autofill.Vcn3ds.FlowEvents.ConsentNotGivenYet";
const VCN_3DS_PAYMENTS_WINDOW_USER_CONSENT_DIALOG_RESULT: &str =
    "Autofill.Vcn3ds.PaymentsWindowUserConsentDialogResult";
const VCN_3DS_PAYMENTS_WINDOW_USER_CONSENT_DIALOG_SHOWN: &str =
    "Autofill.Vcn3ds.PaymentsWindowUserConsentDialogShown";
const VCN_3DS_LATENCY_SUCCESS: &str = "Autofill.Vcn3ds.Latency.Success";
const VCN_3DS_LATENCY_FAILURE: &str = "Autofill.Vcn3ds.Latency.Failure";

/// `Vcn3dsFlowEvent`: metrics to track the flow events for a VCN 3DS
/// authentication flow.
///
/// Ideally, where enum buckets are concerned:
///
/// Buckets 1+2+3 should approximately add up to bucket 0 (the flow started
/// bucket), because any time the flow starts, the automatic next step is either
/// the consent dialog being skipped, the user declining the consent dialog, or
/// the user accepting the consent dialog.
///
/// Buckets 3+4+5+6+7+8+9 should approximately add up to bucket 0 (the flow
/// started bucket) because these buckets are related to events that terminate
/// the flow.
///
/// These values should add up approximately because the user closing the tab or
/// browser will not be logged in this histogram. So any slight discrepancies
/// will be due to that.
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum Vcn3dsFlowEvent {
    /// The flow has started, and the consent dialog or a pop-up are about to be
    /// shown.
    FlowStarted = 0,
    /// The consent dialog was skipped, as consent was given previously.
    UserConsentDialogSkipped = 1,
    /// The consent dialog was accepted.
    UserConsentDialogAccepted = 2,
    /// The consent dialog was declined.
    UserConsentDialogDeclined = 3,
    /// The pop-up was not able to be shown when a show was attempted.
    PopupNotShown = 4,
    /// The user cancelled the flow by closing the pop-up before authentication
    /// has finished.
    FlowCancelledUserClosedPopup = 5,
    /// The authentication inside of the pop-up failed.
    AuthenticationInsidePopupFailed = 6,
    /// The user cancelled the progress dialog while retrieving the VCN.
    ProgressDialogCancelled = 7,
    /// The flow failed after pop-up closed while retrieving the VCN.
    FlowFailedWhileRetrievingVcn = 8,
    /// The flow has successfully completed and retrieved a VCN.
    FlowSucceeded = 9,
}

impl Vcn3dsFlowEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FlowSucceeded;
}

/// `PaymentsWindowUserConsentDialogResult`: the result of a
/// `PaymentsWindowUserConsentDialog` that was shown.
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum PaymentsWindowUserConsentDialogResult {
    /// The tab or browser was closed.
    TabOrBrowserClosed = 0,
    /// The escape key was pressed, closing the dialog.
    EscapeKeyPressed = 1,
    /// The cancel button was pressed, closing the dialog.
    CancelButtonClicked = 2,
    /// The accept button was pressed, closing the dialog.
    AcceptButtonClicked = 3,
}

impl PaymentsWindowUserConsentDialogResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AcceptButtonClicked;
}

/// `LogVcn3dsFlowEvent`: logs the flow event for a VCN 3DS authentication.
pub fn log_vcn_3ds_flow_event(
    histograms: &Histograms,
    flow_event: Vcn3dsFlowEvent,
    user_consent_already_given: bool,
) {
    histograms.record(VCN_3DS_FLOW_EVENTS, flow_event as i64);
    let name = if user_consent_already_given {
        VCN_3DS_FLOW_EVENTS_CONSENT_ALREADY_GIVEN
    } else {
        VCN_3DS_FLOW_EVENTS_CONSENT_NOT_GIVEN_YET
    };
    histograms.record(name, flow_event as i64);
}

/// `LogPaymentsWindowUserConsentDialogResult`: logs events related to the
/// `PaymentsWindowUserConsentDialog`.
pub fn log_payments_window_user_consent_dialog_result(
    histograms: &Histograms,
    result: PaymentsWindowUserConsentDialogResult,
) {
    histograms.record(
        VCN_3DS_PAYMENTS_WINDOW_USER_CONSENT_DIALOG_RESULT,
        result as i64,
    );
}

/// `LogPaymentsWindowUserConsentDialogShown`: logs when a
/// `PaymentsWindowUserConsentDialog` is shown. The boolean sample is `true`.
pub fn log_payments_window_user_consent_dialog_shown(histograms: &Histograms) {
    histograms.record(VCN_3DS_PAYMENTS_WINDOW_USER_CONSENT_DIALOG_SHOWN, 1);
}

/// `LogVcn3dsAuthLatency`: logs the duration that a VCN 3DS auth flow took.
/// `duration` is the time between when the pop-up was displayed to the user,
/// and when the pop-up closed. `success` is whether the auth was a success or
/// failure. The sample is in milliseconds, as `UmaHistogramLongTimes` records.
pub fn log_vcn_3ds_auth_latency(histograms: &Histograms, duration: TimeDelta, success: bool) {
    let name = if success {
        VCN_3DS_LATENCY_SUCCESS
    } else {
        VCN_3DS_LATENCY_FAILURE
    };
    histograms.record(name, duration.in_millis());
}
