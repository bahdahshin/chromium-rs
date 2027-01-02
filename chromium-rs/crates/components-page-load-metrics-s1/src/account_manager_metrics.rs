// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/account_manager_core/account_manager_metrics.{h,cc}`.
//! The C++ records with `base::UmaHistogramEnumeration`. Here the sample goes
//! to the `Histograms` that the caller passes in.

use chromium_base::metrics::Histograms;

use crate::account_upsertion_result::Status;

pub const ACCOUNT_ADDITION_SOURCE_HISTOGRAM_NAME: &str = "AccountManager.AccountAdditionSource";
pub const ACCOUNT_UPSERTION_RESULT_STATUS_HISTOGRAM_NAME: &str =
    "AccountManager.AccountUpsertionResultStatus";

/// The source UI surface used for launching the account addition /
/// re-authentication dialog. This should be as specific as possible.
/// The values are persisted to logs, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AccountAdditionSource {
    /// OS Settings > Add account button.
    SettingsAddAccountButton = 0,
    /// OS Settings > Sign in again button.
    SettingsReauthAccountButton = 1,
    /// Launched from an ARC application.
    Arc = 2,
    /// Launched automatically from Chrome content area. As of now, this is
    /// possible only when an account requires re-authentication.
    ContentAreaReauth = 3,
    /// Print Preview dialog.
    PrintPreviewDialogUnused = 4,
    /// Account Manager migration welcome screen.
    AccountManagerMigrationWelcomeScreen = 5,
    /// Onboarding.
    Onboarding = 6,
    /// At profile creation, main account of secondary profile.
    ChromeProfileCreation = 7,
    /// Account addition flow launched by the user from One Google Bar.
    OgbAddAccount = 8,
    /// Avatar bubble -> Sign in again button.
    AvatarBubbleReauthAccountButton = 9,
    /// A Chrome extension required account re-authentication.
    ChromeExtensionReauth = 10,
    /// Sync promo with an account that requires re-authentication.
    ChromeSyncPromoReauth = 11,
    /// Chrome Settings > Sign in again button.
    ChromeSettingsReauthAccountButton = 12,
    /// Avatar bubble -> Turn on sync button.
    AvatarBubbleTurnOnSyncAddAccount = 13,
    /// A Chrome extension required a new account.
    ChromeExtensionAddAccount = 14,
    /// Sync promo with a new account.
    ChromeSyncPromoAddAccount = 15,
    /// Chrome Settings > Turn on Sync.
    ChromeSettingsTurnOnSyncButton = 16,
    /// Launched from ChromeOS Projector App for re-authentication.
    ChromeOSProjectorAppReauth = 17,
    /// Chrome Menu -> Turn on Sync.
    ChromeMenuTurnOnSync = 18,
    /// Sign-in promo with a new account.
    ChromeSigninPromoAddAccount = 19,
    /// Gemini in Chrome re-authentication.
    GeminiInChromeReauth = 20,
}

impl AccountAdditionSource {
    /// `kMaxValue`.
    pub const MAX_VALUE: AccountAdditionSource = AccountAdditionSource::GeminiInChromeReauth;
}

/// `RecordAccountAdditionSource`.
pub fn record_account_addition_source(histograms: &Histograms, source: AccountAdditionSource) {
    histograms.record(
        ACCOUNT_ADDITION_SOURCE_HISTOGRAM_NAME,
        i64::from(source as i32),
    );
}

/// `RecordAccountUpsertionResultStatus`.
pub fn record_account_upsertion_result_status(histograms: &Histograms, status: Status) {
    histograms.record(
        ACCOUNT_UPSERTION_RESULT_STATUS_HISTOGRAM_NAME,
        i64::from(status as i32),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_source_and_status() {
        let histograms = Histograms::default();
        record_account_addition_source(&histograms, AccountAdditionSource::Arc);
        record_account_upsertion_result_status(&histograms, Status::BlockedByPolicy);
        assert_eq!(
            histograms.count(ACCOUNT_ADDITION_SOURCE_HISTOGRAM_NAME, 2),
            1
        );
        assert_eq!(
            histograms.count(ACCOUNT_UPSERTION_RESULT_STATUS_HISTOGRAM_NAME, 5),
            1
        );
    }
}
