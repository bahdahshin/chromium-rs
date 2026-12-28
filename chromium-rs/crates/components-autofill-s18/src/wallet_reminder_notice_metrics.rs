// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/wallet_reminder_notice_metrics.h`
//! and `.cc`: the histograms of the Wallet Reminder Notice.
//!
//! The `UmaHistogram*` calls are taken as a [`Histograms`] argument, which
//! stands in for the global histogram recorder.

use chromium_base::metrics::Histograms;
use components_autofill_s12::payments_request_details::LegalReminderFlowType;

/// The user's interaction on the Wallet Reminder Notice bottom sheet or dialog.
///
/// The values are persisted to logs. They are never renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WalletReminderNoticeInteraction {
    /// User clicked the primary "Got it" button.
    AcknowledgedCta = 0,
    /// User clicked a link in the legal disclaimer and navigated away.
    ClickedLink = 1,
    /// User dismissed the notice by clicking outside or swiping down.
    Dismissed = 2,
}

impl WalletReminderNoticeInteraction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Dismissed;
}

/// The outcome of attempting to show the Wallet Reminder Notice.
///
/// The values are persisted to logs. They are never renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WalletReminderNoticeShowResult {
    /// Notice was successfully displayed to the user.
    Shown = 0,
    /// Not shown because the user already acknowledged the notice according to
    /// the server.
    NotShownAlreadyAcknowledgedAccordingToServer = 1,
    /// Not shown because the user already acknowledged the notice according to
    /// the pref, meaning a server call was not made.
    NotShownAlreadyAcknowledgedAccordingToPref = 2,
    /// Not shown because the user is ineligible according to the server (or a
    /// network/server error).
    NotShownNetworkOrServerError = 3,
    /// Not shown due to Mandatory Reauth.
    NotShownDueToMandatoryReauth = 4,
    /// Not shown due to VCN Enrollment.
    NotShownDueToVcnEnrollment = 5,
    /// Not shown due to card or CVC save.
    NotShownDueToCardOrCvcSave = 6,
    /// Not shown due to the cardholder name update.
    NotShownDueToCardholderNameUpdate = 7,
    /// Not shown due to Autofill AI save/update/migration prompt.
    NotShownDueToAutofillAi = 8,
    /// Not shown due to IBAN save.
    NotShownDueToIbanSave = 9,
    /// Not shown due to address save/update/migration prompt.
    NotShownDueToAddressSave = 10,
}

impl WalletReminderNoticeShowResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotShownDueToAddressSave;
}

/// Returns the suffix of the per-flow histogram name.
///
/// # Panics
///
/// Panics for [`LegalReminderFlowType::Unknown`], which the C++ `NOTREACHED()`s.
fn flow_type_suffix(flow_type: LegalReminderFlowType) -> &'static str {
    match flow_type {
        LegalReminderFlowType::ChromeDownstream => "ChromeDownstream",
        LegalReminderFlowType::WalletPass => "WalletPass",
        LegalReminderFlowType::Unknown => panic!("NOTREACHED: unknown flow type"),
    }
}

/// Logs the user interaction with the Wallet Reminder Notice.
pub fn log_wallet_reminder_notice_interaction(
    histograms: &Histograms,
    interaction: WalletReminderNoticeInteraction,
) {
    histograms.record(
        "Autofill.WalletReminderNotice.Interaction",
        interaction as i64,
    );
}

/// Logs the outcome of attempting to show the Wallet Reminder Notice, both in
/// aggregate and broken down by `flow_type`.
///
/// # Panics
///
/// Panics if `flow_type` is [`LegalReminderFlowType::Unknown`].
pub fn log_wallet_reminder_notice_show_result(
    histograms: &Histograms,
    show_result: WalletReminderNoticeShowResult,
    flow_type: LegalReminderFlowType,
) {
    histograms.record(
        "Autofill.WalletReminderNotice.ShowResult",
        show_result as i64,
    );
    let name = format!(
        "Autofill.WalletReminderNotice.ShowResult.{}",
        flow_type_suffix(flow_type)
    );
    histograms.record(&name, show_result as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERACTION: &str = "Autofill.WalletReminderNotice.Interaction";
    const SHOW_RESULT: &str = "Autofill.WalletReminderNotice.ShowResult";

    fn flow_histogram(flow_type: LegalReminderFlowType) -> String {
        format!("{SHOW_RESULT}.{}", flow_type_suffix(flow_type))
    }

    #[test]
    fn logs_interaction() {
        let histograms = Histograms::default();

        log_wallet_reminder_notice_interaction(
            &histograms,
            WalletReminderNoticeInteraction::AcknowledgedCta,
        );
        assert_eq!(1, histograms.count(INTERACTION, 0));

        log_wallet_reminder_notice_interaction(
            &histograms,
            WalletReminderNoticeInteraction::ClickedLink,
        );
        assert_eq!(1, histograms.count(INTERACTION, 1));

        log_wallet_reminder_notice_interaction(
            &histograms,
            WalletReminderNoticeInteraction::Dismissed,
        );
        assert_eq!(1, histograms.count(INTERACTION, 2));

        assert_eq!(3, histograms.total(INTERACTION));
    }

    #[test]
    fn logs_show_result() {
        let all_results = [
            WalletReminderNoticeShowResult::Shown,
            WalletReminderNoticeShowResult::NotShownAlreadyAcknowledgedAccordingToServer,
            WalletReminderNoticeShowResult::NotShownAlreadyAcknowledgedAccordingToPref,
            WalletReminderNoticeShowResult::NotShownNetworkOrServerError,
            WalletReminderNoticeShowResult::NotShownDueToMandatoryReauth,
            WalletReminderNoticeShowResult::NotShownDueToVcnEnrollment,
            WalletReminderNoticeShowResult::NotShownDueToCardOrCvcSave,
            WalletReminderNoticeShowResult::NotShownDueToCardholderNameUpdate,
            WalletReminderNoticeShowResult::NotShownDueToAutofillAi,
            WalletReminderNoticeShowResult::NotShownDueToIbanSave,
            WalletReminderNoticeShowResult::NotShownDueToAddressSave,
        ];
        assert_eq!(
            all_results.len(),
            WalletReminderNoticeShowResult::MAX_VALUE as usize + 1
        );

        for flow_type in [
            LegalReminderFlowType::ChromeDownstream,
            LegalReminderFlowType::WalletPass,
        ] {
            let histograms = Histograms::default();
            let flow_histogram = flow_histogram(flow_type);
            for result in all_results {
                log_wallet_reminder_notice_show_result(&histograms, result, flow_type);
                assert_eq!(1, histograms.count(SHOW_RESULT, result as i64));
                assert_eq!(1, histograms.count(&flow_histogram, result as i64));
            }
            assert_eq!(all_results.len(), histograms.total(SHOW_RESULT));
            assert_eq!(all_results.len(), histograms.total(&flow_histogram));
        }
    }

    #[test]
    fn flow_type_suffixes() {
        assert_eq!(
            flow_type_suffix(LegalReminderFlowType::ChromeDownstream),
            "ChromeDownstream"
        );
        assert_eq!(
            flow_type_suffix(LegalReminderFlowType::WalletPass),
            "WalletPass"
        );
    }
}
