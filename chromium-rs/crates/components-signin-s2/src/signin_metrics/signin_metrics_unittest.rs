// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/signin_metrics_unittest.cc`.

use super::*;

const ACCESS_POINTS_THAT_SUPPORT_USER_ACTION: &[AccessPoint] = &[
    AccessPoint::StartPage,
    AccessPoint::Menu,
    AccessPoint::Settings,
    AccessPoint::SettingsYourSavedInfo,
    AccessPoint::ExtensionInstallBubble,
    AccessPoint::Extensions,
    AccessPoint::BookmarkBubble,
    AccessPoint::BookmarkManager,
    AccessPoint::UserManager,
    AccessPoint::FullscreenSigninPromo,
    AccessPoint::RecentTabs,
    AccessPoint::PasswordBubble,
    AccessPoint::AutofillDropdown,
    AccessPoint::ResigninInfobar,
    AccessPoint::MachineLogon,
    AccessPoint::NtpFeedTopPromo,
    AccessPoint::PostDeviceRestoreSigninPromo,
    AccessPoint::NtpFeedCardMenuPromo,
    AccessPoint::NtpFeedBottomPromo,
    AccessPoint::CreatorFeedFollow,
    AccessPoint::ReadingList,
    AccessPoint::SetUpList,
    AccessPoint::ChromeSigninInterceptBubble,
    AccessPoint::NotificationsOptInScreenContentToggle,
    AccessPoint::ProfileMenuPrimaryButton,
    AccessPoint::ProductSpecifications,
    AccessPoint::AddressBubble,
    AccessPoint::GlicLaunchButton,
    AccessPoint::HistoryPage,
    AccessPoint::NonModalSigninPasswordPromo,
    AccessPoint::NonModalSigninBookmarkPromo,
    AccessPoint::UserManagerWithPrefilledEmail,
    AccessPoint::EnterpriseDialogAfterSigninInterception,
    AccessPoint::CredentialExchangeImport,
    AccessPoint::IosPageActionMenu,
    AccessPoint::IosGeminiButtonToolbar,
    AccessPoint::SettingsAutofillAndPasswords,
    AccessPoint::Indigo,
    AccessPoint::Skills,
    AccessPoint::PasswordManagerCard,
    AccessPoint::OtherDeviceTabsMenu,
    AccessPoint::AccountSwitchingPromo,
    AccessPoint::ProfileMenuSwitchAccount,
    AccessPoint::GeminiMagicStackTip,
    AccessPoint::TtcEntryPoint,
    AccessPoint::AppSwitcherAISummarizationV2,
];

const ACCESS_POINTS_THAT_SUPPORT_IMPRESSION: &[AccessPoint] = &[
    AccessPoint::StartPage,
    AccessPoint::Menu,
    AccessPoint::Settings,
    AccessPoint::SettingsYourSavedInfo,
    AccessPoint::ExtensionInstallBubble,
    AccessPoint::BookmarkBubble,
    AccessPoint::BookmarkManager,
    AccessPoint::FullscreenSigninPromo,
    AccessPoint::RecentTabs,
    AccessPoint::PasswordBubble,
    AccessPoint::AutofillDropdown,
    AccessPoint::ResigninInfobar,
    AccessPoint::NtpFeedTopPromo,
    AccessPoint::PostDeviceRestoreSigninPromo,
    AccessPoint::NtpFeedCardMenuPromo,
    AccessPoint::NtpFeedBottomPromo,
    AccessPoint::CreatorFeedFollow,
    AccessPoint::ReadingList,
    AccessPoint::SetUpList,
    AccessPoint::ChromeSigninInterceptBubble,
    AccessPoint::NotificationsOptInScreenContentToggle,
    AccessPoint::AddressBubble,
    AccessPoint::EnterpriseDialogAfterSigninInterception,
    AccessPoint::CredentialExchangeImport,
    AccessPoint::IosGeminiButtonToolbar,
    AccessPoint::SettingsAutofillAndPasswords,
    AccessPoint::PasswordManagerCard,
];

/// `SigninMetricsTest::GetAccessPointDescription`.
fn get_access_point_description(access_point: AccessPoint) -> &'static str {
    match access_point {
        AccessPoint::StartPage => "StartPage",
        AccessPoint::Menu => "Menu",
        AccessPoint::Settings => "Settings",
        AccessPoint::SettingsYourSavedInfo => "YourSavedInfo",
        AccessPoint::ExtensionInstallBubble => "ExtensionInstallBubble",
        AccessPoint::Extensions => "Extensions",
        AccessPoint::BookmarkBubble => "BookmarkBubble",
        AccessPoint::BookmarkManager => "BookmarkManager",
        AccessPoint::UserManager => "UserManager",
        AccessPoint::FullscreenSigninPromo => "SigninPromo",
        AccessPoint::RecentTabs => "RecentTabs",
        AccessPoint::PasswordBubble => "PasswordBubble",
        AccessPoint::AutofillDropdown => "AutofillDropdown",
        AccessPoint::ResigninInfobar => "ReSigninInfobar",
        AccessPoint::MachineLogon => "MachineLogon",
        AccessPoint::ForcedSignin => "ForcedSignin",
        AccessPoint::WebSignin => "WebSignIn",
        AccessPoint::SafetyCheck => "SafetyCheck",
        AccessPoint::SigninInterceptFirstRunExperience => "SigninInterceptFirstRunExperience",
        AccessPoint::SendTabToSelfPromo => "SendTabToSelfPromo",
        AccessPoint::NtpFeedTopPromo => "NTPFeedTopPromo",
        AccessPoint::SettingsSyncOffRow => "SettingsSyncOffRow",
        AccessPoint::PostDeviceRestoreSigninPromo => "PostDeviceRestoreSigninPromo",
        AccessPoint::PostDeviceRestoreBackgroundSignin => "PostDeviceRestoreBackgroundSignin",
        AccessPoint::NtpSignedOutIcon => "NTPSignedOutIcon",
        AccessPoint::NtpFeedCardMenuPromo => "NTPFeedCardMenuSigninPromo",
        AccessPoint::NtpFeedBottomPromo => "NTPFeedBottomSigninPromo",
        AccessPoint::DesktopSigninManager => "DesktopSigninManager",
        AccessPoint::ForYouFre => "ForYouFre",
        AccessPoint::CreatorFeedFollow => "CreatorFeedFollow",
        AccessPoint::ReadingList => "ReadingList",
        AccessPoint::ReauthInfoBar => "ReauthInfoBar",
        AccessPoint::AccountConsistencyService => "AccountConsistencyService",
        AccessPoint::SetUpList => "SetUpList",
        AccessPoint::SaveToDriveIos => "SaveToDrive",
        AccessPoint::SaveToPhotosIos => "SaveToPhotos",
        AccessPoint::ChromeSigninInterceptBubble => "ChromeSigninInterceptBubble",
        AccessPoint::RestorePrimaryAccountOnProfileLoad => "RestorePrimaryAccountinfoOnProfileLoad",
        AccessPoint::TipsNotification => "TipsNotification",
        AccessPoint::NotificationsOptInScreenContentToggle => {
            "NotificationsOptInScreenContentToggle"
        }
        AccessPoint::SigninChoiceRemembered => "SigninChoiceRemembered",
        AccessPoint::ProfileMenuSignoutConfirmationPrompt => "ProfileMenuSignoutConfirmationPrompt",
        AccessPoint::SettingsSignoutConfirmationPrompt => "SettingsSignoutConfirmationPrompt",
        AccessPoint::OidcRedirectionInterception => "OidcRedirectionInterception",
        AccessPoint::WebauthnModalDialog => "WebAuthnModalDialog",
        AccessPoint::ProfileMenuPrimaryButton => "ProfileMenuPrimaryButton",
        AccessPoint::AccountMenuSwitchAccount => "AccountMenu",
        AccessPoint::AccountMenuSwitchAccountFailed => "AccountMenuFailedSwitch",
        AccessPoint::ProductSpecifications => "ProductSpecifications",
        AccessPoint::AddressBubble => "AddressBubble",
        AccessPoint::CctAccountMismatchNotification => "CctAccountMismatchNotification",
        AccessPoint::DriveFilePickerIos => "DriveFilePickerIOS",
        AccessPoint::CollaborationShareTabGroup => "CollaborationShareTabGroup",
        AccessPoint::GlicLaunchButton => "GlicLaunchButton",
        AccessPoint::HistoryPage => "HistoryPage",
        AccessPoint::CollaborationJoinTabGroup => "CollaborationJoinTabGroup",
        AccessPoint::HistorySyncOptinExpansionPillOnStartup => {
            "HistorySyncOptinExpansionPillOnStartup"
        }
        AccessPoint::Widget => "Widget",
        AccessPoint::CollaborationLeaveOrDeleteTabGroup => "CollaborationLeaveOrDeleteTabGroup",
        AccessPoint::HistorySyncEducationalTip => "HistorySyncEducationalTip",
        AccessPoint::ManagedProfileAutoSigninIos => "ManagedProfileAutoSigninIos",
        AccessPoint::NonModalSigninPasswordPromo => "NonModalSigninPasswordPromo",
        AccessPoint::NonModalSigninBookmarkPromo => "NonModalSigninBookmarkPromo",
        AccessPoint::UserManagerWithPrefilledEmail => "UserManagerWithPrefilledEmail",
        AccessPoint::EnterpriseManagementDisclaimerAtStartup => {
            "EnterpriseManagementDisclaimerAtStartup"
        }
        AccessPoint::EnterpriseManagementDisclaimerAfterBrowserFocus => {
            "EnterpriseManagementDisclaimerAfterBrowserFocus"
        }
        AccessPoint::EnterpriseManagementDisclaimerAfterSignin => {
            "EnterpriseManagementDisclaimerAfterSignin"
        }
        AccessPoint::NtpFeaturePromo => "NtpFeaturePromo",
        AccessPoint::EnterpriseDialogAfterSigninInterception => {
            "EnterpriseDialogAfterSigninInterception"
        }
        AccessPoint::CredentialExchangeImport => "CredentialExchangeImport",
        AccessPoint::SetSyncConsentFromSyncInternals => "SetSyncConsentFromSyncInternals",
        AccessPoint::IosChromeWebView => "IosChromeWebView",
        AccessPoint::AshChromeSessionManager => "AshChromeSessionManager",
        AccessPoint::AshUserSessionManager => "AshUserSessionManager",
        AccessPoint::AvatarPillExpandPromo => "AvatarPillExpandPromo",
        AccessPoint::SearchAIModeBubble => "SearchAIModeBubble",
        AccessPoint::IosAppBar => "IOSAppBar",
        AccessPoint::IosGeminiButtonToolbar => "IOSGeminiButtonToolbar",
        AccessPoint::IosPageActionMenu => "PageActionMenu",
        AccessPoint::SettingsAutofillAndPasswords => "SettingsAutofillAndPasswords",
        AccessPoint::DeepLinkDefault => "DeepLinkDefault",
        AccessPoint::AgeMismatchSignout => "AgeMismatchSignout",
        AccessPoint::Indigo => "Indigo",
        AccessPoint::OverflowMenu => "OverflowMenu",
        AccessPoint::LevelUp => "LevelUp",
        AccessPoint::SignoutUndoSnackbar => "SignoutUndoSnackbar",
        AccessPoint::ComposeboxDriveContextMenuOptionBubble => {
            "ComposeboxDriveContextMenuOptionBubble"
        }
        AccessPoint::Skills => "Skills",
        AccessPoint::AccountMenuSignedOutState => "AccountMenuSignedOutState",
        AccessPoint::AppSwitcherAISummarization => "AppSwitcherAISummarization",
        AccessPoint::GeminiExternalAppStoreEvent => "GeminiExternalAppStoreEvent",
        AccessPoint::PasswordManagerCard => "PasswordManagerCard",
        AccessPoint::EnterpriseProxy => "EnterpriseProxy",
        AccessPoint::OtherDeviceTabsMenu => "OtherDeviceTabsMenu",
        AccessPoint::AccountSwitchingPromo => "AccountSwitchingPromo",
        AccessPoint::ProfileMenuSwitchAccount => "ProfileMenuSwitchAccount",
        AccessPoint::GeminiMagicStackTip => "GeminiMagicStackTip",
        AccessPoint::TtcEntryPoint => "TtcEntryPoint",
        AccessPoint::AppSwitcherAISummarizationV2 => "AppSwitcherAISummarizationV2",
    }
}

/// `UserActionTester::GetActionCount`.
fn action_count(name: &str) -> usize {
    user_actions()
        .iter()
        .filter(|action| action.as_str() == name)
        .count()
}

/// `HistogramTester::ExpectUniqueSample`: every sample recorded under `name` is
/// `sample`, and there are `expected_count` of them.
fn expect_unique_sample(name: &str, sample: i64, expected_count: usize) {
    let samples = histograms().samples(name);
    assert_eq!(samples.len(), expected_count, "{name}: {samples:?}");
    assert!(
        samples.iter().all(|&recorded| recorded == sample),
        "{name}: {samples:?}"
    );
}

#[test]
fn test_record_signin_user_action_for_access_point() {
    reset_for_test();
    for &access_point in ACCESS_POINTS_THAT_SUPPORT_USER_ACTION {
        let name = format!(
            "Signin_Signin_From{}",
            get_access_point_description(access_point)
        );
        let before = action_count(&name);
        record_signin_user_action_for_access_point(access_point);
        assert_eq!(action_count(&name), before + 1, "{name}");
    }
}

#[test]
fn test_record_signin_impression_user_action() {
    reset_for_test();
    for &access_point in ACCESS_POINTS_THAT_SUPPORT_IMPRESSION {
        let name = format!(
            "Signin_Impression_From{}",
            get_access_point_description(access_point)
        );
        let before = action_count(&name);
        record_signin_impression_user_action_for_access_point(access_point);
        assert_eq!(action_count(&name), before + 1, "{name}");
    }
}

#[test]
fn test_access_point_from_int() {
    assert_eq!(access_point_from_int(0), Some(AccessPoint::StartPage));
    assert_eq!(access_point_from_int(-1), None);
    // Deprecated access point kNtpLink.
    assert_eq!(access_point_from_int(1), None);
}

#[test]
fn test_log_sync_opt_in_offered_records_histogram() {
    reset_for_test();
    let access_point = AccessPoint::HistorySyncOptinExpansionPillOnStartup;
    log_sync_opt_in_offered(access_point);
    log_sync_opt_in_offered(access_point);
    expect_unique_sample("Signin.SyncOptIn.Offered", access_point as i64, 2);
}

#[test]
fn test_log_sign_in_started_with_no_profile_context() {
    reset_for_test();
    let access_point = AccessPoint::UserManager;
    let metrics_service = ProfileMetricsService::new(None, histograms());
    log_sign_in_started(access_point, &metrics_service);
    expect_unique_sample("Signin.SignIn.Started", access_point as i64, 1);
    // No per-profile histogram is recorded without a profile.
    assert_eq!(histograms().total("Signin.SignIn.Started"), 1);
}

#[test]
fn test_log_sign_in_started_with_profile_context() {
    reset_for_test();
    let access_point = AccessPoint::UserManager;
    // Recording for the first context.
    {
        let metrics_service = ProfileMetricsService::new(Some(1), histograms());
        log_sign_in_started(access_point, &metrics_service);
        expect_unique_sample("Signin.SignIn.Started", access_point as i64, 1);
        // Logs the separate profile as well.
        expect_unique_sample("Signin.SignIn.Started.Profile1", access_point as i64, 1);
        assert_eq!(
            histograms().total("Signin.SignIn.Started")
                + histograms().total("Signin.SignIn.Started.Profile1"),
            2
        );
    }
    // Recording for the second context.
    {
        let metrics_service = ProfileMetricsService::new(Some(2), histograms());
        log_sign_in_started(access_point, &metrics_service);
        // Contains the previous context's logging.
        expect_unique_sample("Signin.SignIn.Started", access_point as i64, 2);
        expect_unique_sample("Signin.SignIn.Started.Profile2", access_point as i64, 1);
        assert_eq!(
            histograms().total("Signin.SignIn.Started")
                + histograms().total("Signin.SignIn.Started.Profile1")
                + histograms().total("Signin.SignIn.Started.Profile2"),
            4
        );
    }
}

#[test]
fn test_log_signin_funnel_event_records_histogram_for_supported_access_point() {
    reset_for_test();
    log_signin_funnel_event(
        AccessPoint::StartPage,
        SigninFunnelEvent::PromoShownWithAccount,
    );
    log_signin_funnel_event(
        AccessPoint::FullscreenSigninPromo,
        SigninFunnelEvent::PromoShownNoAccount,
    );
    log_signin_funnel_event(
        AccessPoint::BookmarkManager,
        SigninFunnelEvent::SigninButtonClicked,
    );
    log_signin_funnel_event(
        AccessPoint::NtpFeedTopPromo,
        SigninFunnelEvent::ChooseOtherAccountClicked,
    );
    log_signin_funnel_event(
        AccessPoint::RecentTabs,
        SigninFunnelEvent::SigninDeclinedButtonClicked,
    );
    log_signin_funnel_event(
        AccessPoint::SettingsAutofillAndPasswords,
        SigninFunnelEvent::PromoShownWithAccount,
    );
    log_signin_funnel_event(
        AccessPoint::WebSignin,
        SigninFunnelEvent::PromoShownNoAccount,
    );
    log_signin_funnel_event(
        AccessPoint::EnterpriseProxy,
        SigninFunnelEvent::PromoShownWithAccount,
    );
    expect_unique_sample(
        "Signin.SigninFunnel.StartPage",
        SigninFunnelEvent::PromoShownWithAccount as i64,
        1,
    );
    expect_unique_sample(
        "Signin.SigninFunnel.FullscreenSigninPromo",
        SigninFunnelEvent::PromoShownNoAccount as i64,
        1,
    );
    expect_unique_sample(
        "Signin.SigninFunnel.BookmarkManager",
        SigninFunnelEvent::SigninButtonClicked as i64,
        1,
    );
    expect_unique_sample(
        "Signin.SigninFunnel.NtpFeedTopPromo",
        SigninFunnelEvent::ChooseOtherAccountClicked as i64,
        1,
    );
    expect_unique_sample(
        "Signin.SigninFunnel.RecentTabs",
        SigninFunnelEvent::SigninDeclinedButtonClicked as i64,
        1,
    );
    expect_unique_sample(
        "Signin.SigninFunnel.SettingsAutofillAndPasswords",
        SigninFunnelEvent::PromoShownWithAccount as i64,
        1,
    );
    expect_unique_sample(
        "Signin.SigninFunnel.WebSignin",
        SigninFunnelEvent::PromoShownNoAccount as i64,
        1,
    );
    expect_unique_sample(
        "Signin.SigninFunnel.EnterpriseProxy",
        SigninFunnelEvent::PromoShownWithAccount as i64,
        1,
    );
    // The histograms with the funnel prefix that this test records.
    let funnel_names = [
        "Signin.SigninFunnel.StartPage",
        "Signin.SigninFunnel.FullscreenSigninPromo",
        "Signin.SigninFunnel.BookmarkManager",
        "Signin.SigninFunnel.NtpFeedTopPromo",
        "Signin.SigninFunnel.RecentTabs",
        "Signin.SigninFunnel.SettingsAutofillAndPasswords",
        "Signin.SigninFunnel.WebSignin",
        "Signin.SigninFunnel.EnterpriseProxy",
    ];
    let total: usize = funnel_names
        .iter()
        .map(|name| histograms().total(name))
        .sum();
    assert_eq!(total, 8);
}

#[test]
#[should_panic(expected = "Unsupported access point")]
fn test_log_signin_funnel_event_checks_for_unsupported_access_point() {
    reset_for_test();
    log_signin_funnel_event(
        AccessPoint::PasswordBubble,
        SigninFunnelEvent::PromoShownWithAccount,
    );
}

// The C++ NOTREACHED() stops the program in every build, so these panic in
// every build too.
#[test]
#[should_panic(expected = "NOTREACHED")]
fn test_record_signin_user_action_for_not_allowed_access_point_panics() {
    reset_for_test();
    record_signin_user_action_for_access_point(AccessPoint::ForcedSignin);
}

#[test]
#[should_panic(expected = "NOTREACHED")]
fn test_record_signin_impression_user_action_for_not_allowed_access_point_panics() {
    reset_for_test();
    record_signin_impression_user_action_for_access_point(AccessPoint::ForcedSignin);
}
