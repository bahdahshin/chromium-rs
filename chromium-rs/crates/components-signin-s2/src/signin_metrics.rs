// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/signin_metrics.h` and
//! `components/signin/public/base/signin_metrics.cc`.
//!
//! The C++ code writes to the global UMA histograms and to the user action
//! log. Here they are thread-local: [`histograms`] returns the samples recorded
//! on the current thread, and [`user_actions`] the user actions, in order. Each
//! sample is stored as the number that C++ records (the enum value, 0 or 1 for a
//! boolean, milliseconds for a time). Bucket limits are not applied.
//!
//! The C++ `ProfileMetricsService` is passed in by the caller, as in the C++
//! code, and records to the histograms it was created with.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
    static USER_ACTIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The histogram samples that this thread has recorded. The clone shares the
/// same samples, so a test can read what the code under test records.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// The user actions that this thread has recorded, in order.
pub fn user_actions() -> Vec<String> {
    USER_ACTIONS.with(|actions| actions.borrow().clone())
}

/// Forgets the samples and user actions of this thread, so that a test starts
/// from nothing, as a new `base::HistogramTester` does.
#[cfg(test)]
pub fn reset_for_test() {
    HISTOGRAMS.with(|histograms| *histograms.borrow_mut() = Histograms::default());
    USER_ACTIONS.with(|actions| actions.borrow_mut().clear());
}

/// `base::UmaHistogram*`: records `sample` under `name`.
fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}

/// `base::RecordAction(base::UserMetricsAction(name))`.
fn record_action(name: &str) {
    USER_ACTIONS.with(|actions| actions.borrow_mut().push(name.to_owned()));
}

/// `NOTREACHED()`. The C++ macro is fatal in every build, so this panics in every
/// build too.
///
/// # Panics
///
/// Always panics, as the C++ `NOTREACHED()` stops the program.
fn not_reached(message: &str) -> ! {
    panic!("NOTREACHED: {message}");
}

/// `saturated_cast<int>`: the value, limited to the range of `int`.
fn saturated_cast_int(value: i64) -> i64 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))
}

/// The suffix of the histogram names for periodic and on-change reports.
fn reporting_type_suffix(reporting_type: ReportingType) -> &'static str {
    match reporting_type {
        ReportingType::Periodic => "_Periodic",
        ReportingType::OnChange => "_OnChange",
    }
}

// Enums of the header. `kMaxValue` and other aliases are associated constants.
// The `#if BUILDFLAG(IS_ANDROID) || BUILDFLAG(IS_IOS)` and iOS-only types are
// ported too: they are plain data, so they are compiled on every platform.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ProfileSignout {
    PrefChanged = 0,
    GoogleServiceNamePatternChanged = 1,
    UserClickedSignoutSettings = 3,
    AbortSignin = 4,
    ServerForcedDisable = 5,
    AuthenticationFailedWithForceSignin = 7,
    AccountRemovedFromDevice = 9,
    SigninNotAllowedOnProfileInit = 10,
    ForceSignoutAlwaysAllowedForTest = 11,
    IosAccountRemovedFromDeviceAfterRestore = 15,
    UserClickedSignoutProfileMenu = 17,
    SigninRetriggered = 18,
    UserClickedSignoutFromUserPolicyNotificationDialog = 19,
    AccountEmailUpdated = 20,
    UserClickedSignoutFromClearBrowsingDataPage = 21,
    SigninManagerUpdateUPA = 24,
    UserTappedUndoRightAfterSignIn = 26,
    UserDeclinedHistorySyncAfterDedicatedSignIn = 27,
    DeviceLockRemovedOnAutomotive = 28,
    RevokeSyncFromSettings = 29,
    CancelSyncConfirmationOnWebOnlySignedIn = 30,
    IdleTimeoutPolicyTriggeredSignOut = 31,
    CancelSyncConfirmationRemoveAccount = 32,
    MovePrimaryAccount = 33,
    SignoutDuringProfileDeletion = 34,
    SignoutForAccountSwitching = 35,
    UserClickedSignoutInAccountMenu = 36,
    UserDisabledAllowChromeSignIn = 37,
    SignoutBeforeSupervisedSignin = 38,
    SignoutFromWidgets = 39,
    UserDeclinedEnterpriseManagementDisclaimer = 40,
    ForcedDiceMigration = 41,
    UserTappedUndoRightAfterSignInFromBookmarks = 42,
    UserTappedUndoRightAfterSignInFromNtp = 43,
    UserTappedUndoRightAfterSignInFromRecentTabs = 44,
    SignoutFromCanSignInToChromeCapability = 45,
    UserTappedUndoRightAfterSignInFromAutofillAndPasswords = 46,
    UserDeclinedEnterpriseSignalsDisclaimer = 47,
}

impl ProfileSignout {
    pub const TEST: ProfileSignout = ProfileSignout::PrefChanged;
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: ProfileSignout = ProfileSignout::UserDeclinedEnterpriseSignalsDisclaimer;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AccessPoint {
    StartPage = 0,
    Menu = 2,
    Settings = 3,
    ExtensionInstallBubble = 5,
    Extensions = 6,
    BookmarkBubble = 8,
    BookmarkManager = 9,
    UserManager = 11,
    FullscreenSigninPromo = 15,
    RecentTabs = 16,
    PasswordBubble = 18,
    AutofillDropdown = 19,
    ResigninInfobar = 21,
    MachineLogon = 26,
    ForcedSignin = 29,
    WebSignin = 31,
    SafetyCheck = 32,
    SigninInterceptFirstRunExperience = 35,
    SendTabToSelfPromo = 36,
    NtpFeedTopPromo = 37,
    SettingsSyncOffRow = 38,
    PostDeviceRestoreSigninPromo = 39,
    PostDeviceRestoreBackgroundSignin = 40,
    NtpSignedOutIcon = 41,
    NtpFeedCardMenuPromo = 42,
    NtpFeedBottomPromo = 43,
    DesktopSigninManager = 44,
    ForYouFre = 45,
    CreatorFeedFollow = 46,
    ReadingList = 47,
    ReauthInfoBar = 48,
    AccountConsistencyService = 49,
    SetUpList = 51,
    SaveToPhotosIos = 53,
    ChromeSigninInterceptBubble = 54,
    RestorePrimaryAccountOnProfileLoad = 55,
    SaveToDriveIos = 57,
    TipsNotification = 58,
    NotificationsOptInScreenContentToggle = 59,
    SigninChoiceRemembered = 60,
    ProfileMenuSignoutConfirmationPrompt = 61,
    SettingsSignoutConfirmationPrompt = 62,
    OidcRedirectionInterception = 64,
    WebauthnModalDialog = 65,
    ProfileMenuPrimaryButton = 66,
    AccountMenuSwitchAccount = 67,
    ProductSpecifications = 68,
    AccountMenuSwitchAccountFailed = 69,
    AddressBubble = 70,
    CctAccountMismatchNotification = 71,
    DriveFilePickerIos = 72,
    CollaborationShareTabGroup = 73,
    GlicLaunchButton = 74,
    HistoryPage = 75,
    CollaborationJoinTabGroup = 76,
    HistorySyncOptinExpansionPillOnStartup = 77,
    Widget = 78,
    CollaborationLeaveOrDeleteTabGroup = 79,
    HistorySyncEducationalTip = 81,
    ManagedProfileAutoSigninIos = 82,
    NonModalSigninPasswordPromo = 83,
    NonModalSigninBookmarkPromo = 84,
    UserManagerWithPrefilledEmail = 85,
    EnterpriseManagementDisclaimerAtStartup = 86,
    EnterpriseManagementDisclaimerAfterBrowserFocus = 87,
    EnterpriseManagementDisclaimerAfterSignin = 88,
    NtpFeaturePromo = 89,
    EnterpriseDialogAfterSigninInterception = 90,
    SettingsYourSavedInfo = 91,
    CredentialExchangeImport = 92,
    SetSyncConsentFromSyncInternals = 93,
    IosChromeWebView = 94,
    AshUserSessionManager = 95,
    AshChromeSessionManager = 96,
    AvatarPillExpandPromo = 97,
    SearchAIModeBubble = 98,
    IosAppBar = 99,
    IosPageActionMenu = 100,
    SettingsAutofillAndPasswords = 101,
    DeepLinkDefault = 102,
    AgeMismatchSignout = 103,
    IosGeminiButtonToolbar = 104,
    Indigo = 105,
    OverflowMenu = 106,
    LevelUp = 107,
    SignoutUndoSnackbar = 108,
    ComposeboxDriveContextMenuOptionBubble = 109,
    Skills = 110,
    AccountMenuSignedOutState = 111,
    AppSwitcherAISummarization = 112,
    GeminiExternalAppStoreEvent = 113,
    PasswordManagerCard = 114,
    EnterpriseProxy = 115,
    OtherDeviceTabsMenu = 116,
    AccountSwitchingPromo = 117,
    ProfileMenuSwitchAccount = 118,
    GeminiMagicStackTip = 119,
    TtcEntryPoint = 120,
    AppSwitcherAISummarizationV2 = 121,
}

impl AccessPoint {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: AccessPoint = AccessPoint::AppSwitcherAISummarizationV2;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PromoAction {
    NoSigninPromo = 0,
    WithDefault = 1,
    NotDefault = 2,
    NewAccountNoExistingAccount = 3,
    NewAccountExistingAccount = 4,
}

impl PromoAction {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: PromoAction = PromoAction::NewAccountExistingAccount;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AccountConsistencyPromoAction {
    SuppressedNoAccounts = 0,
    DismissedBack = 1,
    AddAccountStarted = 2,
    SignedInWithDefaultAccount = 4,
    SignedInWithNonDefaultAccount = 5,
    Shown = 6,
    SuppressedSigninNotAllowed = 7,
    SignedInWithAddedAccount = 8,
    DismissedScrim = 9,
    DismissedSwipeDown = 10,
    DismissedOther = 11,
    AuthErrorShown = 12,
    GenericErrorShown = 13,
    DismissedButton = 14,
    AddAccountCompleted = 15,
    SuppressedConsecutiveDismissals = 16,
    TimeoutErrorShown = 17,
    SuppressedAlreadySignedIn = 18,
    IosAuthFlowCancelledOrFailed = 19,
    ShownWithNoDeviceAccount = 20,
    AddAccountStartedWithNoDeviceAccount = 21,
    AddAccountCompletedWithNoDeviceAccount = 22,
    SignedInWithNoDeviceAccount = 23,
    ConfirmManagementShown = 24,
    ConfirmManagementAccepted = 25,
    SigninStartedWithManagedAccount = 26,
    SigninStartedWithNonManagedAccount = 27,
}

impl AccountConsistencyPromoAction {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: AccountConsistencyPromoAction =
        AccountConsistencyPromoAction::SigninStartedWithNonManagedAccount;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Reason {
    SigninPrimaryAccount = 0,
    AddSecondaryAccount = 1,
    Reauthentication = 2,
    UnknownReason = 4,
    FetchLstOnly = 6,
}

impl Reason {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: Reason = Reason::FetchLstOnly;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AccountReconcilorState {
    Ok = 0,
    Running = 1,
    Error = 2,
    Scheduled = 3,
    Inactive = 4,
}

impl AccountReconcilorState {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: AccountReconcilorState = AccountReconcilorState::Inactive;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WebSigninLoadingDialogStatus {
    NotShown = 0,
    Shown = 1,
    DismissedByUser = 2,
}

impl WebSigninLoadingDialogStatus {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: WebSigninLoadingDialogStatus =
        WebSigninLoadingDialogStatus::DismissedByUser;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WebSigninWaitOutcome {
    CompletedWithoutDialog = 0,
    CompletedWithDialog = 1,
    AbortedWithoutDialog = 2,
    AbortedWithDialogCancelButton = 3,
    AbortedWithDialogTouchOutside = 4,
    AbortedWithDialogOther = 5,
    AuthErrorWithoutDialog = 6,
    AuthErrorWithDialog = 7,
    OtherErrorWithoutDialog = 8,
    OtherErrorWithDialog = 9,
}

impl WebSigninWaitOutcome {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: WebSigninWaitOutcome = WebSigninWaitOutcome::OtherErrorWithDialog;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WebSigninLoadingDurationResult {
    Success = 0,
    AuthError = 1,
    OtherError = 2,
    Aborted = 3,
}

impl WebSigninLoadingDurationResult {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: WebSigninLoadingDurationResult = WebSigninLoadingDurationResult::Aborted;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SourceForRefreshTokenOperation {
    Unknown = 0,
    TokenServiceLoadCredentials = 1,
    PrimaryAccountManagerClearAccount = 4,
    UserMenuSignOutAllAccounts = 7,
    SettingsSignout = 8,
    SettingsPauseSync = 9,
    AccountReconcilorGaiaCookiesDeletedByUser = 10,
    AccountReconcilorGaiaCookiesUpdated = 11,
    AccountReconcilorReconcile = 12,
    DiceResponseHandlerSignin = 13,
    DiceResponseHandlerSignout = 14,
    MachineLogonCredentialProvider = 16,
    TokenServiceExtractCredentials = 17,
    LogoutTabHelperPrimaryPageChanged = 19,
    ForceSigninReauthWithDifferentAccount = 20,
    AccountReconcilorRevokeTokensNotInCookies = 21,
    EnterpriseForcedProfileCreationUserDecline = 23,
    EnterprisePolicyAccountNotAllowedInContentArea = 24,
    DiceAccountReconcilorDelegateRefreshTokensBoundToDifferentKeys = 25,
}

impl SourceForRefreshTokenOperation {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: SourceForRefreshTokenOperation = SourceForRefreshTokenOperation::DiceAccountReconcilorDelegateRefreshTokensBoundToDifferentKeys;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FetchAccountCapabilitiesFromSystemLibraryResult {
    Success = 0,
    ErrorGeneric = 1,
    ApiRequestFailed = 10,
    ApiError = 11,
    ApiNotPermitted = 12,
    ApiUnknownCapability = 13,
    ApiFailedToSync = 14,
    ApiNotAvailable = 15,
    ErrorMissingCapability = 20,
    ErrorUnexpectedValue = 21,
    PartialSuccess = 22,
}

impl FetchAccountCapabilitiesFromSystemLibraryResult {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: FetchAccountCapabilitiesFromSystemLibraryResult =
        FetchAccountCapabilitiesFromSystemLibraryResult::PartialSuccess;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SyncButtonsType {
    SyncEqualWeighted = 0,
    SyncNotEqualWeighted = 1,
    HistorySyncNotEqualWeighted = 3,
    SyncEqualWeightedFromDeadline = 4,
    SyncEqualWeightedFromCapability = 5,
    HistorySyncEqualWeightedFromDeadline = 6,
    HistorySyncEqualWeightedFromCapability = 7,
}

impl SyncButtonsType {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: SyncButtonsType = SyncButtonsType::HistorySyncEqualWeightedFromCapability;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SigninFunnelEvent {
    PromoShownWithAccount = 0,
    PromoShownNoAccount = 1,
    ChooseOtherAccountClicked = 2,
    SigninButtonClicked = 3,
    SigninDeclinedButtonClicked = 4,
    AddAccountClicked = 5,
    AccountPickerAddAccountClicked = 6,
    AccountPickerShown = 7,
    NonDefaultAccountSelected = 8,
    DefaultAccountSelected = 9,
    AccountPickerDismissed = 10,
    AccountAdded = 11,
    ManagementNoticeShown = 12,
    ManagementNoticeAccepted = 13,
    ManagementNoticeDeclined = 14,
    BottomSheetShownWithAccount = 15,
    BottomSheetShownNoAccount = 16,
}

impl SigninFunnelEvent {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: SigninFunnelEvent = SigninFunnelEvent::BottomSheetShownNoAccount;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SigninAccountType {
    Regular = 0,
    Managed = 1,
}

impl SigninAccountType {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: SigninAccountType = SigninAccountType::Managed;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ReauthFlowEvent {
    Started = 0,
    Completed = 1,
    Error = 2,
    Cancelled = 3,
    Interrupted = 4,
}

impl ReauthFlowEvent {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: ReauthFlowEvent = ReauthFlowEvent::Interrupted;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ReauthAccessPoint {
    AccountMenu = 0,
    AccountSettings = 1,
    RecentTabs = 2,
    ReauthInfoBar = 3,
    EnterpriseProxy = 4,
}

impl ReauthAccessPoint {
    /// The largest value, as in the C++ `kMaxValue`.
    pub const MAX_VALUE: ReauthAccessPoint = ReauthAccessPoint::EnterpriseProxy;
}

/// `AccountRelation`: how the accounts in the cookie jar relate to the primary
/// account. Values are the implicit C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AccountRelation {
    EmptyCookieJar = 0,
    NoSignedInSingleSignedOutMatch = 1,
    NoSignedInOneOfSignedOutMatch = 2,
    NoSignedInWithSignedOutNoMatch = 3,
    SingleSignedInMatchNoSignedOut = 4,
    SingleSingedInMatchWithSignedOut = 5,
    OneOfSignedInMatchAnySignedOut = 6,
    WithSignedInOneOfSignedOutMatch = 7,
    WithSignedInNoMatch = 8,
    HistogramCount = 9,
}

/// `ReportingType`: whether a report is periodic or on change. Only selects the
/// histogram name suffix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReportingType {
    Periodic,
    OnChange,
}

/// `AccessPointFromInt`: the access point with this value, or `None` for a
/// value that is not one of the listed access points.
pub fn access_point_from_int(value: i32) -> Option<AccessPoint> {
    const KNOWN: &[AccessPoint] = &[
        AccessPoint::StartPage,
        AccessPoint::Menu,
        AccessPoint::Settings,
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
        AccessPoint::ForcedSignin,
        AccessPoint::WebSignin,
        AccessPoint::SafetyCheck,
        AccessPoint::SigninInterceptFirstRunExperience,
        AccessPoint::SendTabToSelfPromo,
        AccessPoint::NtpFeedTopPromo,
        AccessPoint::SettingsSyncOffRow,
        AccessPoint::PostDeviceRestoreSigninPromo,
        AccessPoint::PostDeviceRestoreBackgroundSignin,
        AccessPoint::NtpSignedOutIcon,
        AccessPoint::NtpFeedCardMenuPromo,
        AccessPoint::NtpFeedBottomPromo,
        AccessPoint::DesktopSigninManager,
        AccessPoint::ForYouFre,
        AccessPoint::CreatorFeedFollow,
        AccessPoint::ReadingList,
        AccessPoint::ReauthInfoBar,
        AccessPoint::AccountConsistencyService,
        AccessPoint::SetUpList,
        AccessPoint::SaveToPhotosIos,
        AccessPoint::ChromeSigninInterceptBubble,
        AccessPoint::RestorePrimaryAccountOnProfileLoad,
        AccessPoint::SaveToDriveIos,
        AccessPoint::TipsNotification,
        AccessPoint::NotificationsOptInScreenContentToggle,
        AccessPoint::SigninChoiceRemembered,
        AccessPoint::ProfileMenuSignoutConfirmationPrompt,
        AccessPoint::SettingsSignoutConfirmationPrompt,
        AccessPoint::OidcRedirectionInterception,
        AccessPoint::WebauthnModalDialog,
        AccessPoint::ProfileMenuPrimaryButton,
        AccessPoint::AccountMenuSwitchAccount,
        AccessPoint::ProductSpecifications,
        AccessPoint::AccountMenuSwitchAccountFailed,
        AccessPoint::AddressBubble,
        AccessPoint::CctAccountMismatchNotification,
        AccessPoint::DriveFilePickerIos,
        AccessPoint::CollaborationShareTabGroup,
        AccessPoint::GlicLaunchButton,
        AccessPoint::Indigo,
        AccessPoint::HistoryPage,
        AccessPoint::CollaborationJoinTabGroup,
        AccessPoint::HistorySyncOptinExpansionPillOnStartup,
        AccessPoint::Widget,
        AccessPoint::CollaborationLeaveOrDeleteTabGroup,
        AccessPoint::HistorySyncEducationalTip,
        AccessPoint::ManagedProfileAutoSigninIos,
        AccessPoint::NonModalSigninPasswordPromo,
        AccessPoint::NonModalSigninBookmarkPromo,
        AccessPoint::UserManagerWithPrefilledEmail,
        AccessPoint::EnterpriseManagementDisclaimerAtStartup,
        AccessPoint::EnterpriseManagementDisclaimerAfterBrowserFocus,
        AccessPoint::EnterpriseManagementDisclaimerAfterSignin,
        AccessPoint::NtpFeaturePromo,
        AccessPoint::EnterpriseDialogAfterSigninInterception,
        AccessPoint::SettingsYourSavedInfo,
        AccessPoint::CredentialExchangeImport,
        AccessPoint::SetSyncConsentFromSyncInternals,
        AccessPoint::IosChromeWebView,
        AccessPoint::AshUserSessionManager,
        AccessPoint::AshChromeSessionManager,
        AccessPoint::AvatarPillExpandPromo,
        AccessPoint::SearchAIModeBubble,
        AccessPoint::IosAppBar,
        AccessPoint::IosGeminiButtonToolbar,
        AccessPoint::IosPageActionMenu,
        AccessPoint::SettingsAutofillAndPasswords,
        AccessPoint::DeepLinkDefault,
        AccessPoint::AgeMismatchSignout,
        AccessPoint::OverflowMenu,
        AccessPoint::LevelUp,
        AccessPoint::SignoutUndoSnackbar,
        AccessPoint::ComposeboxDriveContextMenuOptionBubble,
        AccessPoint::Skills,
        AccessPoint::AccountMenuSignedOutState,
        AccessPoint::AppSwitcherAISummarization,
        AccessPoint::GeminiExternalAppStoreEvent,
        AccessPoint::PasswordManagerCard,
        AccessPoint::EnterpriseProxy,
        AccessPoint::OtherDeviceTabsMenu,
        AccessPoint::AccountSwitchingPromo,
        AccessPoint::ProfileMenuSwitchAccount,
        AccessPoint::GeminiMagicStackTip,
        AccessPoint::TtcEntryPoint,
        AccessPoint::AppSwitcherAISummarizationV2,
    ];
    KNOWN
        .iter()
        .copied()
        .find(|access_point| *access_point as i32 == value)
}

/// `GetSigninFunnelAccessPointName`: the histogram suffix of the signin funnel
/// for `access_point`, or an empty string if the funnel does not support it.
fn get_signin_funnel_access_point_name(access_point: AccessPoint) -> &'static str {
    match access_point {
        AccessPoint::StartPage => "StartPage",
        AccessPoint::FullscreenSigninPromo => "FullscreenSigninPromo",
        AccessPoint::ForcedSignin => "ForcedSignin",
        AccessPoint::DeepLinkDefault => "DeepLinkDefault",
        AccessPoint::CollaborationJoinTabGroup => "CollaborationJoinTabGroup",
        AccessPoint::BookmarkManager => "BookmarkManager",
        AccessPoint::NtpFeedTopPromo => "NtpFeedTopPromo",
        AccessPoint::RecentTabs => "RecentTabs",
        AccessPoint::SettingsAutofillAndPasswords => "SettingsAutofillAndPasswords",
        AccessPoint::Settings => "Settings",
        AccessPoint::Extensions => "Extensions",
        AccessPoint::WebSignin => "WebSignin",
        AccessPoint::SafetyCheck => "SafetyCheck",
        AccessPoint::SendTabToSelfPromo => "SendTabToSelfPromo",
        AccessPoint::NtpSignedOutIcon => "NtpSignedOutIcon",
        AccessPoint::NtpFeedCardMenuPromo => "NtpFeedCardMenuPromo",
        AccessPoint::NtpFeedBottomPromo => "NtpFeedBottomPromo",
        AccessPoint::SetUpList => "SetUpList",
        AccessPoint::CctAccountMismatchNotification => "CctAccountMismatchNotification",
        AccessPoint::CollaborationShareTabGroup => "CollaborationShareTabGroup",
        AccessPoint::GlicLaunchButton => "GlicLaunchButton",
        AccessPoint::CollaborationLeaveOrDeleteTabGroup => "CollaborationLeaveOrDeleteTabGroup",
        AccessPoint::HistorySyncEducationalTip => "HistorySyncEducationalTip",
        AccessPoint::AccountMenuSignedOutState => "AccountMenuSignedOutState",
        AccessPoint::HistoryPage => "HistoryPage",
        AccessPoint::TipsNotification => "TipsNotification",
        AccessPoint::EnterpriseProxy => "EnterpriseProxy",
        AccessPoint::TtcEntryPoint => "TtcEntryPoint",
        _ => "",
    }
}

/// `GetPromoActionHistogramSuffix`.
fn get_promo_action_histogram_suffix(promo_action: PromoAction) -> &'static str {
    match promo_action {
        PromoAction::WithDefault => ".WithDefault",
        PromoAction::NewAccountNoExistingAccount => ".NewAccountNoExistingAccount",
        // NOTIMPLEMENTED(): these have no histogram yet.
        PromoAction::NotDefault | PromoAction::NewAccountExistingAccount => "NOT IMPLEMENTED",
        PromoAction::NoSigninPromo => not_reached("No signin promo should not record metrics."),
    }
}

/// `WebSigninLoadingDurationResultToHistogramSuffix`.
fn web_signin_loading_duration_result_to_histogram_suffix(
    result: WebSigninLoadingDurationResult,
) -> &'static str {
    match result {
        WebSigninLoadingDurationResult::Success => "Success",
        WebSigninLoadingDurationResult::AuthError => "AuthError",
        WebSigninLoadingDurationResult::OtherError => "OtherError",
        WebSigninLoadingDurationResult::Aborted => "Aborted",
    }
}

/// `ReauthFlowEventToHistogramSuffix`.
fn reauth_flow_event_to_histogram_suffix(event: ReauthFlowEvent) -> &'static str {
    match event {
        ReauthFlowEvent::Started => ".Started",
        ReauthFlowEvent::Completed => ".Completed",
        ReauthFlowEvent::Error => ".Error",
        ReauthFlowEvent::Cancelled => ".Cancelled",
        ReauthFlowEvent::Interrupted => ".Interrupted",
    }
}

/// `LogSigninAccessPointStarted`.
pub fn log_signin_access_point_started(access_point: AccessPoint, promo_action: PromoAction) {
    record("Signin.SigninStartedAccessPoint", access_point as i64);
    let name = match promo_action {
        PromoAction::NoSigninPromo => return,
        PromoAction::WithDefault => "Signin.SigninStartedAccessPoint.WithDefault",
        PromoAction::NotDefault => "Signin.SigninStartedAccessPoint.NotDefault",
        PromoAction::NewAccountNoExistingAccount => {
            "Signin.SigninStartedAccessPoint.NewAccountNoExistingAccount"
        }
        PromoAction::NewAccountExistingAccount => {
            "Signin.SigninStartedAccessPoint.NewAccountExistingAccount"
        }
    };
    record(name, access_point as i64);
}

/// `LogSigninAccessPointCompleted`.
pub fn log_signin_access_point_completed(access_point: AccessPoint, promo_action: PromoAction) {
    record("Signin.SigninCompletedAccessPoint", access_point as i64);
    let name = match promo_action {
        PromoAction::NoSigninPromo => return,
        PromoAction::WithDefault => "Signin.SigninCompletedAccessPoint.WithDefault",
        PromoAction::NotDefault => "Signin.SigninCompletedAccessPoint.NotDefault",
        PromoAction::NewAccountNoExistingAccount => {
            "Signin.SigninCompletedAccessPoint.NewAccountNoExistingAccount"
        }
        PromoAction::NewAccountExistingAccount => {
            "Signin.SigninCompletedAccessPoint.NewAccountExistingAccount"
        }
    };
    record(name, access_point as i64);
}

/// `LogSignInOffered`.
pub fn log_sign_in_offered(access_point: AccessPoint, promo_action: PromoAction) {
    const SIGNIN_OFFERED_BASE_HISTOGRAM: &str = "Signin.SignIn.Offered";
    // The generic histogram is always recorded.
    record(SIGNIN_OFFERED_BASE_HISTOGRAM, access_point as i64);
    // Non-promo contexts do not record the histogram with a promo suffix.
    if promo_action == PromoAction::NoSigninPromo {
        return;
    }
    let name = format!(
        "{SIGNIN_OFFERED_BASE_HISTOGRAM}{}",
        get_promo_action_histogram_suffix(promo_action)
    );
    record(&name, access_point as i64);
}

/// `LogSignInStarted`. Also records the histogram for the profile of
/// `profile_metrics_service`.
pub fn log_sign_in_started(
    access_point: AccessPoint,
    profile_metrics_service: &ProfileMetricsService,
) {
    profile_metrics_service.uma_histogram_enumeration("Signin.SignIn.Started", access_point as i64);
}

/// `LogSigninPendingOffered`.
pub fn log_signin_pending_offered(access_point: AccessPoint) {
    record("Signin.SigninPending.Offered", access_point as i64);
}

/// `LogSigninWithAccountType`.
pub fn log_signin_with_account_type(account_type: SigninAccountType) {
    record("Signin.AccountType.SigninConsent", account_type as i64);
}

/// `LogSyncOptInStarted`.
pub fn log_sync_opt_in_started(access_point: AccessPoint) {
    record("Signin.SyncOptIn.Started", access_point as i64);
}

/// `LogSyncOptInOffered`.
pub fn log_sync_opt_in_offered(access_point: AccessPoint) {
    record("Signin.SyncOptIn.Offered", access_point as i64);
}

/// `LogHistorySyncOptInOffered`.
pub fn log_history_sync_opt_in_offered(access_point: AccessPoint) {
    record("Signin.HistorySyncOptIn.Offered", access_point as i64);
}

/// `RecordAccountsPerProfile`.
pub fn record_accounts_per_profile(total_number_accounts: i32) {
    record(
        "Profile.NumberOfAccountsPerProfile",
        i64::from(total_number_accounts),
    );
}

/// `LogSigninAccountReconciliationDuration`. Records the duration in
/// milliseconds.
pub fn log_signin_account_reconciliation_duration(duration: TimeDelta, successful: bool) {
    let name = if successful {
        "Signin.Reconciler.Duration.UpTo3mins.Success"
    } else {
        "Signin.Reconciler.Duration.UpTo3mins.Failure"
    };
    record(name, duration.in_millis());
}

/// `LogSignout`.
pub fn log_signout(source_metric: ProfileSignout) {
    record("Signin.SignoutProfile", source_metric as i64);
}

/// `LogExternalCcResultFetches`.
pub fn log_external_cc_result_fetches(
    fetches_completed: bool,
    time_to_check_connections: &TimeDelta,
) {
    record(
        "Signin.Reconciler.AllExternalCcResultCompleted",
        i64::from(fetches_completed),
    );
    let name = if fetches_completed {
        "Signin.Reconciler.ExternalCcResultTime.Completed"
    } else {
        "Signin.Reconciler.ExternalCcResultTime.NotCompleted"
    };
    record(name, time_to_check_connections.in_millis());
}

/// `LogAuthError`.
pub fn log_auth_error(auth_error: &GoogleServiceAuthError) {
    record("Signin.AuthError", auth_error.state() as i64);
    if auth_error.state() == State::InvalidGaiaCredentials {
        if let Some(reason) = auth_error.get_invalid_gaia_credentials_reason() {
            record("Signin.InvalidGaiaCredentialsReason", reason as i64);
        }
    }
}

/// `LogAccountReconcilorStateOnGaiaResponse`.
pub fn log_account_reconcilor_state_on_gaia_response(state: AccountReconcilorState) {
    record("Signin.AccountReconcilorState.OnGaiaResponse", state as i64);
}

/// `LogCookieJarStableAge`. Records whole seconds, limited to the range of
/// `int`.
pub fn log_cookie_jar_stable_age(stable_age: TimeDelta, reporting_type: ReportingType) {
    let name = format!(
        "Signin.CookieJar.StableAge{}",
        reporting_type_suffix(reporting_type)
    );
    record(&name, saturated_cast_int(stable_age.in_secs()));
}

/// `LogCookieJarCounts`.
pub fn log_cookie_jar_counts(
    signed_in: i32,
    signed_out: i32,
    total: i32,
    reporting_type: ReportingType,
) {
    let suffix = reporting_type_suffix(reporting_type);
    record(
        &format!("Signin.CookieJar.SignedInCount{suffix}"),
        i64::from(signed_in),
    );
    record(
        &format!("Signin.CookieJar.SignedOutCount{suffix}"),
        i64::from(signed_out),
    );
    record(
        &format!("Signin.CookieJar.TotalCount{suffix}"),
        i64::from(total),
    );
}

/// `LogAccountRelation`.
pub fn log_account_relation(relation: AccountRelation, reporting_type: ReportingType) {
    let name = format!(
        "Signin.CookieJar.ChromeAccountRelation2{}",
        reporting_type_suffix(reporting_type)
    );
    record(&name, relation as i64);
}

/// `LogSignedInCookiesCountsPerPrimaryAccountType`.
pub fn log_signed_in_cookies_counts_per_primary_account_type(
    signed_in_accounts_count: i32,
    primary_syncing: bool,
    primary_managed: bool,
) {
    let name = match (primary_syncing, primary_managed) {
        (true, true) => "Signin.CookieJar.SignedInCountWithPrimary.SyncEnterprise",
        (true, false) => "Signin.CookieJar.SignedInCountWithPrimary.SyncConsumer",
        (false, true) => "Signin.CookieJar.SignedInCountWithPrimary.NoSyncEnterprise",
        (false, false) => "Signin.CookieJar.SignedInCountWithPrimary.NoSyncConsumer",
    };
    record(name, i64::from(signed_in_accounts_count));
}

/// `RecordRefreshTokenUpdatedFromSource`.
pub fn record_refresh_token_updated_from_source(
    refresh_token_is_valid: bool,
    source: SourceForRefreshTokenOperation,
) {
    let name = if refresh_token_is_valid {
        "Signin.RefreshTokenUpdated.ToValidToken.Source"
    } else {
        "Signin.RefreshTokenUpdated.ToInvalidToken.Source"
    };
    record(name, source as i64);
}

/// `RecordRefreshTokenRevokedFromSource`.
pub fn record_refresh_token_revoked_from_source(source: SourceForRefreshTokenOperation) {
    record("Signin.RefreshTokenRevoked.Source", source as i64);
}

/// `RecordReauthFlowEventInSigninFlow`.
pub fn record_reauth_flow_event_in_signin_flow(access_point: AccessPoint, event: ReauthFlowEvent) {
    let name = format!(
        "Signin.Reauth.InSigninFlow{}",
        reauth_flow_event_to_histogram_suffix(event)
    );
    record(&name, access_point as i64);
}

/// `RecordReauthFlowEventInExplicitFlow`.
pub fn record_reauth_flow_event_in_explicit_flow(
    access_point: ReauthAccessPoint,
    event: ReauthFlowEvent,
) {
    let name = format!(
        "Signin.Reauth.InExplicitFlow{}",
        reauth_flow_event_to_histogram_suffix(event)
    );
    record(&name, access_point as i64);
}

/// `RecordOpenTabCountOnSignin`.
pub fn record_open_tab_count_on_signin(tabs_count: usize) {
    record(
        "Signin.OpenTabsCount.OnSignin",
        i64::try_from(tabs_count).unwrap_or(i64::MAX),
    );
}

/// `RecordHistoryOptInStateOnSignin`.
pub fn record_history_opt_in_state_on_signin(access_point: AccessPoint, opted_in: bool) {
    record("Signin.HistoryOptInState.OnSignin", i64::from(opted_in));
    if opted_in {
        record(
            "Signin.HistoryAlreadyOptedInAccessPoint.OnSignin",
            access_point as i64,
        );
    }
}

/// `RecordSigninUserActionForAccessPoint`.
///
/// # Panics
///
/// Panics for the access points that the C++ does not allow here (`NOTREACHED()`).
pub fn record_signin_user_action_for_access_point(access_point: AccessPoint) {
    match access_point {
        AccessPoint::StartPage => record_action("Signin_Signin_FromStartPage"),
        AccessPoint::Menu => record_action("Signin_Signin_FromMenu"),
        AccessPoint::Settings => record_action("Signin_Signin_FromSettings"),
        AccessPoint::SettingsYourSavedInfo => record_action("Signin_Signin_FromYourSavedInfo"),
        AccessPoint::ExtensionInstallBubble => {
            record_action("Signin_Signin_FromExtensionInstallBubble")
        }
        AccessPoint::Extensions => record_action("Signin_Signin_FromExtensions"),
        AccessPoint::SearchAIModeBubble => record_action("Signin_Signin_FromSearchAIModeBubble"),
        AccessPoint::BookmarkBubble => record_action("Signin_Signin_FromBookmarkBubble"),
        AccessPoint::BookmarkManager => record_action("Signin_Signin_FromBookmarkManager"),
        AccessPoint::UserManager => record_action("Signin_Signin_FromUserManager"),
        AccessPoint::FullscreenSigninPromo => record_action("Signin_Signin_FromSigninPromo"),
        AccessPoint::RecentTabs => record_action("Signin_Signin_FromRecentTabs"),
        AccessPoint::HistoryPage => record_action("Signin_Signin_FromHistoryPage"),
        AccessPoint::PasswordBubble => record_action("Signin_Signin_FromPasswordBubble"),
        AccessPoint::AutofillDropdown => record_action("Signin_Signin_FromAutofillDropdown"),
        AccessPoint::ResigninInfobar => record_action("Signin_Signin_FromReSigninInfobar"),
        AccessPoint::MachineLogon => record_action("Signin_Signin_FromMachineLogon"),
        AccessPoint::SigninInterceptFirstRunExperience => {
            record_action("Signin_Signin_FromSigninInterceptFirstRunExperience")
        }
        AccessPoint::NtpFeedTopPromo => record_action("Signin_Signin_FromNTPFeedTopPromo"),
        AccessPoint::ForcedSignin
        | AccessPoint::WebSignin
        | AccessPoint::SaveToDriveIos
        | AccessPoint::SaveToPhotosIos
        | AccessPoint::SettingsSyncOffRow
        | AccessPoint::PostDeviceRestoreBackgroundSignin
        | AccessPoint::RestorePrimaryAccountOnProfileLoad
        | AccessPoint::DesktopSigninManager
        | AccessPoint::SigninChoiceRemembered
        | AccessPoint::ProfileMenuSignoutConfirmationPrompt
        | AccessPoint::SettingsSignoutConfirmationPrompt
        | AccessPoint::WebauthnModalDialog
        | AccessPoint::CctAccountMismatchNotification
        | AccessPoint::DriveFilePickerIos
        | AccessPoint::Widget
        | AccessPoint::HistorySyncEducationalTip
        | AccessPoint::ManagedProfileAutoSigninIos
        | AccessPoint::SetSyncConsentFromSyncInternals
        | AccessPoint::IosChromeWebView
        | AccessPoint::AshChromeSessionManager
        | AccessPoint::AshUserSessionManager
        | AccessPoint::DeepLinkDefault
        | AccessPoint::AgeMismatchSignout
        | AccessPoint::AccountMenuSignedOutState
        | AccessPoint::AppSwitcherAISummarization
        | AccessPoint::GeminiExternalAppStoreEvent
        | AccessPoint::EnterpriseProxy => {
            not_reached("access point is not supposed to log this user action")
        }
        AccessPoint::CollaborationShareTabGroup => {
            record_action("Signin_Signin_FromCollaborationShareTabGroup")
        }
        AccessPoint::CollaborationJoinTabGroup => {
            record_action("Signin_Signin_FromCollaborationJoinTabGroup")
        }
        AccessPoint::CollaborationLeaveOrDeleteTabGroup => {
            record_action("Signin_Signin_FromCollaborationLeaveOrDeleteTabGroup")
        }
        AccessPoint::SafetyCheck => {}
        AccessPoint::SendTabToSelfPromo => record_action("Signin_Signin_FromSendTabToSelfPromo"),
        AccessPoint::PostDeviceRestoreSigninPromo => {
            record_action("Signin_Signin_FromPostDeviceRestoreSigninPromo")
        }
        AccessPoint::NtpSignedOutIcon => record_action("Signin_Signin_FromNTPSignedOutIcon"),
        AccessPoint::NtpFeedCardMenuPromo => {
            record_action("Signin_Signin_FromNTPFeedCardMenuSigninPromo")
        }
        AccessPoint::NtpFeedBottomPromo => {
            record_action("Signin_Signin_FromNTPFeedBottomSigninPromo")
        }
        AccessPoint::ForYouFre => record_action("Signin_Signin_FromForYouFre"),
        AccessPoint::CreatorFeedFollow => record_action("Signin_Signin_FromCreatorFeedFollow"),
        AccessPoint::ReadingList => record_action("Signin_Signin_FromReadingList"),
        AccessPoint::ReauthInfoBar => record_action("Signin_Signin_FromReauthInfoBar"),
        AccessPoint::AccountConsistencyService => {
            record_action("Signin_Signin_FromAccountConsistencyService")
        }
        AccessPoint::SetUpList => record_action("Signin_Signin_FromSetUpList"),
        AccessPoint::ChromeSigninInterceptBubble => {
            record_action("Signin_Signin_FromChromeSigninInterceptBubble")
        }
        AccessPoint::TipsNotification => record_action("Signin_Signin_FromTipsNotification"),
        AccessPoint::NotificationsOptInScreenContentToggle => {
            record_action("Signin_Signin_FromNotificationsOptInScreenContentToggle")
        }
        AccessPoint::OidcRedirectionInterception => {
            record_action("Signin_Signin_FromOidcRedirectionInterception")
        }
        AccessPoint::ProfileMenuPrimaryButton => {
            record_action("Signin_Signin_FromProfileMenuPrimaryButton")
        }
        AccessPoint::AccountMenuSwitchAccount => record_action("Signin_Signin_FromAccountMenu"),
        AccessPoint::ProductSpecifications => {
            record_action("Signin_Signin_FromProductSpecifications")
        }
        AccessPoint::AccountMenuSwitchAccountFailed => {
            record_action("Signin_Signin_FromAccountMenuFailedSwitch")
        }
        AccessPoint::AddressBubble => record_action("Signin_Signin_FromAddressBubble"),
        AccessPoint::GlicLaunchButton => record_action("Signin_Signin_FromGlicLaunchButton"),
        AccessPoint::Indigo => record_action("Signin_Signin_FromIndigo"),
        AccessPoint::HistorySyncOptinExpansionPillOnStartup => {
            record_action("Signin_Signin_FromHistorySyncOptinExpansionPillOnStartup")
        }
        AccessPoint::NonModalSigninPasswordPromo => {
            record_action("Signin_Signin_FromNonModalSigninPasswordPromo")
        }
        AccessPoint::NonModalSigninBookmarkPromo => {
            record_action("Signin_Signin_FromNonModalSigninBookmarkPromo")
        }
        AccessPoint::UserManagerWithPrefilledEmail => {
            record_action("Signin_Signin_FromUserManagerWithPrefilledEmail")
        }
        AccessPoint::EnterpriseManagementDisclaimerAtStartup => {
            record_action("Signin_Signin_FromEnterpriseManagementDisclaimerAtStartup")
        }
        AccessPoint::EnterpriseManagementDisclaimerAfterBrowserFocus => {
            record_action("Signin_Signin_FromEnterpriseManagementDisclaimerAfterBrowserFocus")
        }
        AccessPoint::EnterpriseManagementDisclaimerAfterSignin => {
            record_action("Signin_Signin_FromEnterpriseManagementDisclaimerAfterSignin")
        }
        AccessPoint::NtpFeaturePromo => record_action("Signin_Signin_FromNtpFeaturePromo"),
        AccessPoint::EnterpriseDialogAfterSigninInterception => {
            record_action("Signin_Signin_FromEnterpriseDialogAfterSigninInterception")
        }
        AccessPoint::CredentialExchangeImport => {
            record_action("Signin_Signin_FromCredentialExchangeImport")
        }
        AccessPoint::AvatarPillExpandPromo => {
            record_action("Signin_Signin_FromAvatarPillExpandPromo")
        }
        AccessPoint::IosAppBar => record_action("Signin_Signin_FromIOSAppBar"),
        AccessPoint::IosGeminiButtonToolbar => {
            record_action("Signin_Signin_FromIOSGeminiButtonToolbar")
        }
        AccessPoint::IosPageActionMenu => record_action("Signin_Signin_FromPageActionMenu"),
        AccessPoint::SettingsAutofillAndPasswords => {
            record_action("Signin_Signin_FromSettingsAutofillAndPasswords")
        }
        AccessPoint::OverflowMenu => record_action("Signin_Signin_FromOverflowMenu"),
        AccessPoint::LevelUp => record_action("Signin_Signin_FromLevelUp"),
        AccessPoint::SignoutUndoSnackbar => record_action("Signin_Signin_FromSignoutUndoSnackbar"),
        AccessPoint::ComposeboxDriveContextMenuOptionBubble => {
            record_action("Signin_Signin_FromComposeboxDriveContextMenuOptionBubble")
        }
        AccessPoint::Skills => record_action("Signin_Signin_FromSkills"),
        AccessPoint::PasswordManagerCard => record_action("Signin_Signin_FromPasswordManagerCard"),
        AccessPoint::OtherDeviceTabsMenu => record_action("Signin_Signin_FromOtherDeviceTabsMenu"),
        AccessPoint::AccountSwitchingPromo => {
            record_action("Signin_Signin_FromAccountSwitchingPromo")
        }
        AccessPoint::ProfileMenuSwitchAccount => {
            record_action("Signin_Signin_FromProfileMenuSwitchAccount")
        }
        AccessPoint::GeminiMagicStackTip => record_action("Signin_Signin_FromGeminiMagicStackTip"),
        AccessPoint::TtcEntryPoint => record_action("Signin_Signin_FromTtcEntryPoint"),
        AccessPoint::AppSwitcherAISummarizationV2 => {
            record_action("Signin_Signin_FromAppSwitcherAISummarizationV2")
        }
    }
}

/// `RecordSigninImpressionUserActionForAccessPoint`.
///
/// # Panics
///
/// Panics for the access points that the C++ does not allow here (`NOTREACHED()`).
pub fn record_signin_impression_user_action_for_access_point(access_point: AccessPoint) {
    match access_point {
        AccessPoint::StartPage => record_action("Signin_Impression_FromStartPage"),
        AccessPoint::Menu => record_action("Signin_Impression_FromMenu"),
        AccessPoint::Settings => record_action("Signin_Impression_FromSettings"),
        AccessPoint::SettingsYourSavedInfo => record_action("Signin_Impression_FromYourSavedInfo"),
        AccessPoint::ExtensionInstallBubble => {
            record_action("Signin_Impression_FromExtensionInstallBubble")
        }
        AccessPoint::SearchAIModeBubble => {
            record_action("Signin_Impression_FromSearchAIModeBubble")
        }
        AccessPoint::BookmarkBubble => record_action("Signin_Impression_FromBookmarkBubble"),
        AccessPoint::BookmarkManager => record_action("Signin_Impression_FromBookmarkManager"),
        AccessPoint::FullscreenSigninPromo => record_action("Signin_Impression_FromSigninPromo"),
        AccessPoint::RecentTabs => record_action("Signin_Impression_FromRecentTabs"),
        AccessPoint::PasswordBubble => record_action("Signin_Impression_FromPasswordBubble"),
        AccessPoint::AutofillDropdown => record_action("Signin_Impression_FromAutofillDropdown"),
        AccessPoint::ResigninInfobar => record_action("Signin_Impression_FromReSigninInfobar"),
        AccessPoint::UserManager => record_action("Signin_Impression_FromUserManager"),
        AccessPoint::SendTabToSelfPromo => {
            record_action("Signin_Impression_FromSendTabToSelfPromo")
        }
        AccessPoint::NtpFeedTopPromo => record_action("Signin_Impression_FromNTPFeedTopPromo"),
        AccessPoint::PostDeviceRestoreSigninPromo => {
            record_action("Signin_Impression_FromPostDeviceRestoreSigninPromo")
        }
        AccessPoint::NtpFeedCardMenuPromo => {
            record_action("Signin_Impression_FromNTPFeedCardMenuSigninPromo")
        }
        AccessPoint::NtpFeedBottomPromo => {
            record_action("Signin_Impression_FromNTPFeedBottomSigninPromo")
        }
        AccessPoint::CreatorFeedFollow => record_action("Signin_Impression_FromCreatorFeedFollow"),
        AccessPoint::ReadingList => record_action("Signin_Impression_FromReadingList"),
        AccessPoint::SetUpList => record_action("Signin_Impression_FromSetUpList"),
        AccessPoint::ChromeSigninInterceptBubble => {
            record_action("Signin_Impression_FromChromeSigninInterceptBubble")
        }
        AccessPoint::TipsNotification => record_action("Signin_Impression_FromTipsNotification"),
        AccessPoint::NotificationsOptInScreenContentToggle => {
            record_action("Signin_Impression_FromNotificationsOptInScreenContentToggle")
        }
        AccessPoint::ProductSpecifications => {
            record_action("Signin_Impression_FromProductSpecifications")
        }
        AccessPoint::AddressBubble => record_action("Signin_Impression_FromAddressBubble"),
        AccessPoint::UserManagerWithPrefilledEmail => {
            record_action("Signin_Impression_FromUserManagerWithPrefilledEmail")
        }
        AccessPoint::EnterpriseDialogAfterSigninInterception => {
            record_action("Signin_Impression_FromEnterpriseDialogAfterSigninInterception")
        }
        AccessPoint::CredentialExchangeImport => {
            record_action("Signin_Impression_FromCredentialExchangeImport")
        }
        AccessPoint::IosAppBar => record_action("Signin_Impression_FromIOSAppBar"),
        AccessPoint::IosGeminiButtonToolbar => {
            record_action("Signin_Impression_FromIOSGeminiButtonToolbar")
        }
        AccessPoint::SettingsAutofillAndPasswords => {
            record_action("Signin_Impression_FromSettingsAutofillAndPasswords")
        }
        AccessPoint::OverflowMenu => record_action("Signin_Impression_FromOverflowMenu"),
        AccessPoint::ComposeboxDriveContextMenuOptionBubble => {
            record_action("Signin_Impression_FromComposeboxDriveContextMenuOptionBubble")
        }
        AccessPoint::PasswordManagerCard => {
            record_action("Signin_Impression_FromPasswordManagerCard")
        }
        AccessPoint::Extensions
        | AccessPoint::MachineLogon
        | AccessPoint::ForcedSignin
        | AccessPoint::WebSignin
        | AccessPoint::SigninChoiceRemembered
        | AccessPoint::SafetyCheck
        | AccessPoint::SigninInterceptFirstRunExperience
        | AccessPoint::SettingsSyncOffRow
        | AccessPoint::PostDeviceRestoreBackgroundSignin
        | AccessPoint::NtpSignedOutIcon
        | AccessPoint::DesktopSigninManager
        | AccessPoint::ForYouFre
        | AccessPoint::SaveToDriveIos
        | AccessPoint::SaveToPhotosIos
        | AccessPoint::ReauthInfoBar
        | AccessPoint::AccountConsistencyService
        | AccessPoint::RestorePrimaryAccountOnProfileLoad
        | AccessPoint::ProfileMenuSignoutConfirmationPrompt
        | AccessPoint::SettingsSignoutConfirmationPrompt
        | AccessPoint::OidcRedirectionInterception
        | AccessPoint::WebauthnModalDialog
        | AccessPoint::ProfileMenuPrimaryButton
        | AccessPoint::AccountMenuSwitchAccount
        | AccessPoint::AccountMenuSwitchAccountFailed
        | AccessPoint::CctAccountMismatchNotification
        | AccessPoint::DriveFilePickerIos
        | AccessPoint::CollaborationShareTabGroup
        | AccessPoint::GlicLaunchButton
        | AccessPoint::Indigo
        | AccessPoint::HistoryPage
        | AccessPoint::CollaborationJoinTabGroup
        | AccessPoint::HistorySyncOptinExpansionPillOnStartup
        | AccessPoint::Widget
        | AccessPoint::CollaborationLeaveOrDeleteTabGroup
        | AccessPoint::HistorySyncEducationalTip
        | AccessPoint::ManagedProfileAutoSigninIos
        | AccessPoint::NonModalSigninPasswordPromo
        | AccessPoint::NonModalSigninBookmarkPromo
        | AccessPoint::EnterpriseManagementDisclaimerAtStartup
        | AccessPoint::EnterpriseManagementDisclaimerAfterBrowserFocus
        | AccessPoint::EnterpriseManagementDisclaimerAfterSignin
        | AccessPoint::NtpFeaturePromo
        | AccessPoint::SetSyncConsentFromSyncInternals
        | AccessPoint::IosChromeWebView
        | AccessPoint::AshUserSessionManager
        | AccessPoint::AshChromeSessionManager
        | AccessPoint::AvatarPillExpandPromo
        | AccessPoint::IosPageActionMenu
        | AccessPoint::DeepLinkDefault
        | AccessPoint::AgeMismatchSignout
        | AccessPoint::LevelUp
        | AccessPoint::SignoutUndoSnackbar
        | AccessPoint::Skills
        | AccessPoint::AccountMenuSignedOutState
        | AccessPoint::AppSwitcherAISummarization
        | AccessPoint::GeminiExternalAppStoreEvent
        | AccessPoint::EnterpriseProxy
        | AccessPoint::OtherDeviceTabsMenu
        | AccessPoint::AccountSwitchingPromo
        | AccessPoint::ProfileMenuSwitchAccount
        | AccessPoint::GeminiMagicStackTip
        | AccessPoint::TtcEntryPoint
        | AccessPoint::AppSwitcherAISummarizationV2 => {
            not_reached("access point is not supposed to log this user action")
        }
    }
}

/// `RecordConsistencyPromoUserAction`.
pub fn record_consistency_promo_user_action(
    action: AccountConsistencyPromoAction,
    access_point: AccessPoint,
) {
    record("Signin.AccountConsistencyPromoAction", action as i64);
    let histogram: &str = match action {
        AccountConsistencyPromoAction::SuppressedNoAccounts => {
            "Signin.AccountConsistencyPromoAction.SuppressedNoAccounts"
        }
        AccountConsistencyPromoAction::DismissedBack => {
            "Signin.AccountConsistencyPromoAction.DismissedBack"
        }
        AccountConsistencyPromoAction::DismissedButton => {
            "Signin.AccountConsistencyPromoAction.DismissedButton"
        }
        AccountConsistencyPromoAction::DismissedScrim => {
            "Signin.AccountConsistencyPromoAction.DismissedScrim"
        }
        AccountConsistencyPromoAction::DismissedSwipeDown => {
            "Signin.AccountConsistencyPromoAction.DismissedSwipeDown"
        }
        AccountConsistencyPromoAction::DismissedOther => {
            "Signin.AccountConsistencyPromoAction.DismissedOther"
        }
        AccountConsistencyPromoAction::AddAccountStarted => {
            "Signin.AccountConsistencyPromoAction.AddAccountStarted"
        }
        AccountConsistencyPromoAction::SignedInWithDefaultAccount => {
            "Signin.AccountConsistencyPromoAction.SignedInWithDefaultAccount"
        }
        AccountConsistencyPromoAction::SignedInWithNonDefaultAccount => {
            "Signin.AccountConsistencyPromoAction.SignedInWithNonDefaultAccount"
        }
        AccountConsistencyPromoAction::SignedInWithNoDeviceAccount => {
            "Signin.AccountConsistencyPromoAction.SignedInWithNoDeviceAccount"
        }
        AccountConsistencyPromoAction::Shown => "Signin.AccountConsistencyPromoAction.Shown",
        AccountConsistencyPromoAction::ShownWithNoDeviceAccount => {
            "Signin.AccountConsistencyPromoAction.ShownWithNoDeviceAccount"
        }
        AccountConsistencyPromoAction::SuppressedSigninNotAllowed => {
            "Signin.AccountConsistencyPromoAction.SuppressedSigninNotAllowed"
        }
        AccountConsistencyPromoAction::SignedInWithAddedAccount => {
            "Signin.AccountConsistencyPromoAction.SignedInWithAddedAccount"
        }
        AccountConsistencyPromoAction::AuthErrorShown => {
            "Signin.AccountConsistencyPromoAction.AuthErrorShown"
        }
        AccountConsistencyPromoAction::GenericErrorShown => {
            "Signin.AccountConsistencyPromoAction.GenericErrorShown"
        }
        AccountConsistencyPromoAction::AddAccountCompleted => {
            "Signin.AccountConsistencyPromoAction.AddAccountCompleted"
        }
        AccountConsistencyPromoAction::AddAccountCompletedWithNoDeviceAccount => {
            "Signin.AccountConsistencyPromoAction.AddAccountCompletedWithNoDeviceAccount"
        }
        AccountConsistencyPromoAction::SuppressedConsecutiveDismissals => {
            "Signin.AccountConsistencyPromoAction.SuppressedConsecutiveDismissals"
        }
        AccountConsistencyPromoAction::TimeoutErrorShown => {
            "Signin.AccountConsistencyPromoAction.TimeoutErrorShown"
        }
        AccountConsistencyPromoAction::SuppressedAlreadySignedIn => {
            "Signin.AccountConsistencyPromoAction.SuppressedAlreadySignedIn"
        }
        AccountConsistencyPromoAction::IosAuthFlowCancelledOrFailed => {
            "Signin.AccountConsistencyPromoAction.SignInFailed"
        }
        AccountConsistencyPromoAction::AddAccountStartedWithNoDeviceAccount => {
            "Signin.AccountConsistencyPromoAction.AddAccountStartedWithNoDeviceAccount"
        }
        AccountConsistencyPromoAction::ConfirmManagementShown => {
            "Signin.AccountConsistencyPromoAction.ConfirmManagementShown"
        }
        AccountConsistencyPromoAction::ConfirmManagementAccepted => {
            "Signin.AccountConsistencyPromoAction.ConfirmManagementAccepted"
        }
        AccountConsistencyPromoAction::SigninStartedWithManagedAccount => {
            "Signin.AccountConsistencyPromoAction.SigninStartedWithManagedAccount"
        }
        AccountConsistencyPromoAction::SigninStartedWithNonManagedAccount => {
            "Signin.AccountConsistencyPromoAction.SigninStartedWithNonManagedAccount"
        }
    };
    record(histogram, access_point as i64);
}

/// `RecordWebSigninLoadingDialogStatus`.
pub fn record_web_signin_loading_dialog_status(status: WebSigninLoadingDialogStatus) {
    record(
        "Signin.ProcessMirrorHeaders.LoadingDialog.Status",
        status as i64,
    );
}

/// `RecordWebSigninWaitOutcome`.
pub fn record_web_signin_wait_outcome(outcome: WebSigninWaitOutcome) {
    record("Signin.ProcessMirrorHeaders.WaitOutcome", outcome as i64);
}

/// `RecordWebSigninLoadingDuration`. Records the duration in milliseconds.
pub fn record_web_signin_loading_duration(
    result: WebSigninLoadingDurationResult,
    duration: TimeDelta,
) {
    let name = format!(
        "Signin.ProcessMirrorHeaders.LoadingDuration.{}",
        web_signin_loading_duration_result_to_histogram_suffix(result)
    );
    record(&name, duration.in_millis());
}

/// `LogSigninFunnelEvent`.
///
/// # Panics
///
/// Panics if `access_point` has no signin funnel histogram. The C++ `CHECK`
/// also stops here.
pub fn log_signin_funnel_event(access_point: AccessPoint, event: SigninFunnelEvent) {
    let access_point_name = get_signin_funnel_access_point_name(access_point);
    assert!(
        !access_point_name.is_empty(),
        "Unsupported access point: {}",
        access_point as i32
    );
    record(
        &format!("Signin.SigninFunnel.{access_point_name}"),
        event as i64,
    );
}

#[cfg(test)]
mod signin_metrics_unittest;
