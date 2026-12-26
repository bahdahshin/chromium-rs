// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/browser/tailored_security_service/
//! tailored_security_service_util.{h,cc}`.

use crate::tailored_security_notification_result::TailoredSecurityNotificationResult;
use crate::tailored_security_outcome::TailoredSecurityOutcome;
use chromium_base::metrics::Histograms;

pub const TAILORED_SECURITY_DISABLED_DIALOG_SHOWN: &str =
    "SafeBrowsing.AccountIntegration.DisabledDialog.Shown";
pub const TAILORED_SECURITY_DISABLED_DIALOG_OK_BUTTON_CLICKED: &str =
    "SafeBrowsing.AccountIntegration.DisabledDialog.OkButtonClicked";
pub const TAILORED_SECURITY_DISABLED_DIALOG_SETTINGS_BUTTON_CLICKED: &str =
    "SafeBrowsing.AccountIntegration.DisabledDialog.SettingsButtonClicked";
pub const TAILORED_SECURITY_DISABLED_DIALOG_DISMISSED: &str =
    "SafeBrowsing.AccountIntegration.DisabledDialog.Dismissed";
pub const TAILORED_SECURITY_ENABLED_DIALOG_SHOWN: &str =
    "SafeBrowsing.AccountIntegration.EnabledDialog.Shown";
pub const TAILORED_SECURITY_ENABLED_DIALOG_OK_BUTTON_CLICKED: &str =
    "SafeBrowsing.AccountIntegration.EnabledDialog.OkButtonClicked";
pub const TAILORED_SECURITY_ENABLED_DIALOG_SETTINGS_BUTTON_CLICKED: &str =
    "SafeBrowsing.AccountIntegration.EnabledDialog.SettingsButtonClicked";
pub const TAILORED_SECURITY_ENABLED_DIALOG_DISMISSED: &str =
    "SafeBrowsing.AccountIntegration.EnabledDialog.Dismissed";

/// The histogram that counts the results of notifying a sync user about
/// enhanced protection for the enable case.
pub const SYNC_PROMPT_ENABLED_NOTIFICATION_RESULT_HISTOGRAM: &str =
    "SafeBrowsing.TailoredSecurity.SyncPromptEnabledNotificationResult2";

/// Returns the user action string for `outcome` and `enable`.
///
/// The C++ hits `NOTREACHED()` for [`TailoredSecurityOutcome::Rejected`] and
/// [`TailoredSecurityOutcome::ClosedByAnotherDialog`], and returns an undefined
/// pointer. Here those outcomes give `None`, and the caller must handle it.
pub fn get_user_action_string(
    outcome: TailoredSecurityOutcome,
    enable: bool,
) -> Option<&'static str> {
    match outcome {
        TailoredSecurityOutcome::Shown => Some(if enable {
            TAILORED_SECURITY_ENABLED_DIALOG_SHOWN
        } else {
            TAILORED_SECURITY_DISABLED_DIALOG_SHOWN
        }),
        TailoredSecurityOutcome::Accepted => Some(if enable {
            TAILORED_SECURITY_ENABLED_DIALOG_OK_BUTTON_CLICKED
        } else {
            TAILORED_SECURITY_DISABLED_DIALOG_OK_BUTTON_CLICKED
        }),
        TailoredSecurityOutcome::Dismissed => Some(if enable {
            TAILORED_SECURITY_ENABLED_DIALOG_DISMISSED
        } else {
            TAILORED_SECURITY_DISABLED_DIALOG_DISMISSED
        }),
        TailoredSecurityOutcome::Settings => Some(if enable {
            TAILORED_SECURITY_ENABLED_DIALOG_SETTINGS_BUTTON_CLICKED
        } else {
            TAILORED_SECURITY_DISABLED_DIALOG_SETTINGS_BUTTON_CLICKED
        }),
        TailoredSecurityOutcome::Rejected | TailoredSecurityOutcome::ClosedByAnotherDialog => None,
    }
}

/// Records the result of trying to notify a sync user about enhanced protection
/// for the enable case.
pub fn record_enabled_notification_result(
    histograms: &Histograms,
    result: TailoredSecurityNotificationResult,
) {
    histograms.record(
        SYNC_PROMPT_ENABLED_NOTIFICATION_RESULT_HISTOGRAM,
        result as i64,
    );
}
