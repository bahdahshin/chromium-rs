// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/signin/signin_ui_chromeos_util.{h,cc}`.

use components_page_load_metrics_s1::account_manager_metrics::AccountAdditionSource;
use components_signin_s2::signin_metrics::AccessPoint;

/// `signin_ui_util::GetAddAccountSourceFromAccessPoint()`. An access point
/// that has no source is a `NOTREACHED()`, which panics.
pub fn get_add_account_source_from_access_point(
    access_point: AccessPoint,
) -> AccountAdditionSource {
    match access_point {
        AccessPoint::Settings
        | AccessPoint::SettingsYourSavedInfo
        | AccessPoint::SettingsAutofillAndPasswords => {
            AccountAdditionSource::ChromeSettingsTurnOnSyncButton
        }
        AccessPoint::ProfileMenuPrimaryButton => {
            AccountAdditionSource::AvatarBubbleTurnOnSyncAddAccount
        }
        AccessPoint::Extensions => AccountAdditionSource::ChromeExtensionAddAccount,
        AccessPoint::BookmarkBubble
        | AccessPoint::PasswordBubble
        | AccessPoint::ExtensionInstallBubble
        | AccessPoint::RecentTabs
        | AccessPoint::WebauthnModalDialog => AccountAdditionSource::ChromeSyncPromoAddAccount,
        AccessPoint::Menu => AccountAdditionSource::ChromeMenuTurnOnSync,
        AccessPoint::AutofillDropdown => AccountAdditionSource::ChromeSigninPromoAddAccount,
        AccessPoint::GlicLaunchButton | AccessPoint::Skills => {
            AccountAdditionSource::GeminiInChromeReauth
        }
        other => panic!(
            "Add account is requested from an unknown access point {}",
            other as i32
        ),
    }
}

/// `signin_ui_util::GetAccountReauthSourceFromAccessPoint()`. An access point
/// that has no source is a `NOTREACHED()`, which panics.
pub fn get_account_reauth_source_from_access_point(
    access_point: AccessPoint,
) -> AccountAdditionSource {
    match access_point {
        AccessPoint::Settings
        | AccessPoint::SettingsYourSavedInfo
        | AccessPoint::SettingsAutofillAndPasswords => {
            AccountAdditionSource::ChromeSettingsReauthAccountButton
        }
        AccessPoint::ProfileMenuPrimaryButton => {
            AccountAdditionSource::AvatarBubbleReauthAccountButton
        }
        AccessPoint::Extensions => AccountAdditionSource::ChromeExtensionReauth,
        AccessPoint::BookmarkBubble
        | AccessPoint::PasswordBubble
        | AccessPoint::ExtensionInstallBubble
        | AccessPoint::RecentTabs
        | AccessPoint::WebauthnModalDialog => AccountAdditionSource::ChromeSyncPromoReauth,
        AccessPoint::WebSignin => AccountAdditionSource::ContentAreaReauth,
        AccessPoint::Menu => AccountAdditionSource::ChromeMenuTurnOnSync,
        AccessPoint::GlicLaunchButton | AccessPoint::Skills => {
            AccountAdditionSource::GeminiInChromeReauth
        }
        other => panic!(
            "Reauth is requested from an unknown access point {}",
            other as i32
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_account_sources() {
        assert_eq!(
            get_add_account_source_from_access_point(AccessPoint::Menu),
            AccountAdditionSource::ChromeMenuTurnOnSync
        );
        assert_eq!(
            get_add_account_source_from_access_point(AccessPoint::AutofillDropdown),
            AccountAdditionSource::ChromeSigninPromoAddAccount
        );
        assert_eq!(
            get_add_account_source_from_access_point(AccessPoint::Skills),
            AccountAdditionSource::GeminiInChromeReauth
        );
    }

    #[test]
    fn reauth_sources() {
        assert_eq!(
            get_account_reauth_source_from_access_point(AccessPoint::WebSignin),
            AccountAdditionSource::ContentAreaReauth
        );
        assert_eq!(
            get_account_reauth_source_from_access_point(AccessPoint::RecentTabs),
            AccountAdditionSource::ChromeSyncPromoReauth
        );
        assert_eq!(
            get_account_reauth_source_from_access_point(AccessPoint::Settings),
            AccountAdditionSource::ChromeSettingsReauthAccountButton
        );
    }

    #[test]
    #[should_panic(expected = "unknown access point")]
    fn add_account_from_unknown_access_point_panics() {
        let _ = get_add_account_source_from_access_point(AccessPoint::StartPage);
    }
}
