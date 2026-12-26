// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_manager_metrics_util.{h,cc}`.
//!
//! The `base::UmaHistogram*` functions, `base::RecordAction` and the UKM
//! builders are global in C++. Here they are recorded per thread, in the
//! thread-local stores of this module, which the functions [`histograms`],
//! [`user_actions`] and [`ukm_entries`] read back. This is how the unit tests
//! check the metrics, as `base::HistogramTester` and `ukm::TestAutoSetUkmRecorder`
//! do in C++.
//!
//! Enum histograms record the numeric value of the enumerator. The `max` value
//! that C++ passes to `UmaHistogramEnumeration` is not kept, because the
//! stand-in does not check buckets.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use chromium_base::metrics::Histograms;
use chromium_base::token::{Random, SystemRandom};
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::SubmissionIndicatorEvent;
use components_autofill_s6::components::password_manager::core::common::browser_assisted_login_type::BrowserAssistedLoginType;
use components_autofill_s6::components::password_manager::core::common::credential_manager_types::{
    CredentialManagerError, CredentialMediationRequirement,
};
use components_autofill_s9::password_generation_util::PasswordGenerationType;
use components_feature_engagement_s1::device_reauth_metrics_util::ReauthResult;
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::common::password_manager_pref_names::{
    PASSWORD_REMOVAL_REASON_FOR_ACCOUNT, PASSWORD_REMOVAL_REASON_FOR_PROFILE,
};
use components_password_manager_s4::browser::password_store::password_store_interface::IsAccountStore;
use components_prefs_s2::pref_service::PrefService;
use services_metrics_s1::ukm_source_id::SourceId;

use crate::features_util::{PasswordAccountStorageUsageLevel, PasswordAccountStorageUserState};
use crate::suggestion::{Suggestion, SuggestionType};

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
    static USER_ACTIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static UKM_ENTRIES: RefCell<Vec<UkmEntry>> = const { RefCell::new(Vec::new()) };
}

/// The histogram samples that this thread has recorded. The clone shares the
/// same samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// The user actions that this thread has recorded, in order.
pub fn user_actions() -> Vec<String> {
    USER_ACTIONS.with(|actions| actions.borrow().clone())
}

/// The UKM entries that this thread has recorded, in order.
pub fn ukm_entries() -> Vec<UkmEntry> {
    UKM_ENTRIES.with(|entries| entries.borrow().clone())
}

/// `base::UmaHistogram*(name, sample)`.
fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}

/// `base::UmaHistogramBoolean`.
fn record_bool(name: &str, sample: bool) {
    record(name, i64::from(sample));
}

/// `base::RecordAction(base::UserMetricsAction(name))`.
fn record_action(name: &str) {
    USER_ACTIONS.with(|actions| actions.borrow_mut().push(name.to_owned()));
}

/// Adds an entry to the UKM recorder of this thread.
fn record_ukm(entry: UkmEntry) {
    UKM_ENTRIES.with(|entries| entries.borrow_mut().push(entry));
}

/// The UKM entries that the functions of this module record, with the values
/// that their `Set...` calls give. They stand in for the
/// `ukm::builders::PasswordManager_*` classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UkmEntry {
    /// `PasswordManager_LeakWarningDialog`.
    LeakWarningDialog {
        source_id: SourceId,
        dialog_type: i64,
        dismissal_reason: i64,
    },
    /// `PasswordManager_NewlySavedPassword`.
    NewlySavedPassword {
        source_id: SourceId,
        has_empty_username: bool,
    },
    /// `PasswordManager_SavedPassword`.
    SavedPassword {
        source_id: SourceId,
        is_password_generated: bool,
    },
    /// `PasswordManager_ChangeRecovery`.
    ChangeRecovery {
        source_id: SourceId,
        password_change_recovery_flow: i64,
    },
}

/// `metrics_util::UIDisplayDisposition`. Used in enums.xml, so the values must
/// be kept. The metric is "PasswordBubble.DisplayDisposition".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UIDisplayDisposition {
    AutomaticWithPasswordPending = 0,
    ManualWithPasswordPending = 1,
    ManualManagePasswords = 2,
    // Deprecated: MANUAL_BLOCKLISTED = 3,
    AutomaticGeneratedPasswordConfirmation = 4,
    // Deprecated: AUTOMATIC_CREDENTIAL_REQUEST = 5,
    AutomaticSignInToast = 6,
    ManualWithPasswordPendingUpdate = 7,
    AutomaticWithPasswordPendingUpdate = 8,
    ManualGeneratedPasswordConfirmation = 9,
    AutomaticCompromisedCredentialsReminder = 11,
    AutomaticMoveToAccountStore = 12,
    ManualBiometricAuthenticationForFilling = 13,
    AutomaticBiometricAuthenticationForFilling = 14,
    AutomaticBiometricAuthenticationConfirmation = 15,
    AutomaticSharedPasswordsNotification = 16,
    AutomaticAddUsernameBubble = 17,
    ManualAddUsernameBubble = 18,
    AutomaticRelaunchChromeBubble = 19,
    AutomaticPasskeySavedConfirmation = 21,
    AutomaticPasskeyDeletedConfirmation = 22,
    ManualPasskeyDeletedConfirmation = 23,
    AutomaticPasskeyUpdatedConfirmation = 24,
    ManualPasskeyUpdatedConfirmation = 25,
    AutomaticPasskeyNotAcceptedBubble = 26,
    ManualPasskeyNotAcceptedBubble = 27,
    AutomaticPasskeyUpgradeBubble = 28,
    ManualPasskeyUpgradeBubble = 29,
    PasswordChangeBubble = 30,
}

/// `NUM_DISPLAY_DISPOSITIONS`: one more than the last value.
pub const NUM_DISPLAY_DISPOSITIONS: i64 = 31;

/// `metrics_util::UIDismissalReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UIDismissalReason {
    NoDirectInteraction = 0,
    ClickedAccept = 1,
    ClickedCancel = 2,
    ClickedNever = 3,
    ClickedManage = 4,
    AutoSignInToastTimeout = 9,
    ClickedPasswordsDashboard = 12,
    ClickedManagePassword = 13,
    ClickedGotIt = 14,
    ClickedAboutPasswordChange = 15,
    ClickedNotNow = 16,
    ClickedResolveError = 17,
}

/// `NUM_UI_RESPONSES`: one more than the last value.
pub const NUM_UI_RESPONSES: i64 = 18;

/// `metrics_util::LeakDialogType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LeakDialogType {
    Checkup = 0,
    Change = 1,
}

/// `metrics_util::LeakDialogDismissalReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LeakDialogDismissalReason {
    NoDirectInteraction = 0,
    ClickedClose = 1,
    ClickedCheckPasswords = 2,
    ClickedOk = 3,
}

/// `metrics_util::PasswordSyncState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordSyncState {
    SyncingOk = 0,
    NotSyncingFailedRead = 1,
    NotSyncingDuplicateTags = 2,
    NotSyncingServerError = 3,
    NotSyncingFailedCleanup = 4,
    NotSyncingFailedDecryption = 5,
    NotSyncingFailedAdd = 6,
    NotSyncingFailedUpdate = 7,
    NotSyncingFailedMetadataPersistence = 8,
}

/// `metrics_util::ApplySyncChangesState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ApplySyncChangesState {
    ApplyOk = 0,
    ApplyAddFailed = 1,
    ApplyUpdateFailed = 2,
    ApplyDeleteFailed = 3,
    ApplyMetadataChangesFailed = 4,
}

/// `metrics_util::PasswordSubmissionEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordSubmissionEvent {
    PasswordSubmitted = 0,
    PasswordSubmissionFailed = 1,
    PasswordNotSubmitted = 2,
    PasswordOverridden = 3,
    PasswordUsed = 4,
    GeneratedPasswordForceSaved = 5,
}

/// `SUBMISSION_EVENT_ENUM_COUNT`.
pub const SUBMISSION_EVENT_ENUM_COUNT: i64 = 6;

/// `metrics_util::AutoSigninPromoUserAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AutoSigninPromoUserAction {
    AutoSignInNoAction = 0,
    AutoSignInTurnOff = 1,
    AutoSignInOkGotIt = 2,
}

/// `AUTO_SIGNIN_PROMO_ACTION_COUNT`.
pub const AUTO_SIGNIN_PROMO_ACTION_COUNT: i64 = 3;

/// `metrics_util::CredentialManagerGetResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CredentialManagerGetResult {
    Rejected = 0,
    NoneZeroClickOff = 1,
    NoneEmptyStore = 2,
    NoneManyCredentials = 3,
    NoneSignedOut = 4,
    NoneFirstRun = 5,
    None = 6,
    AccountChooser = 7,
    AutoSignIn = 8,
    NoneIncognito = 9,
}

/// `metrics_util::CredentialManagerFederatedCredentialGet`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CredentialManagerFederatedCredentialGet {
    Requested = 0,
    AccountChooserShown = 1,
    ReturnedViaAutoSignIn = 2,
    ReturnedViaAccountChooser = 3,
    ReauthFailed = 4,
}

/// `metrics_util::PasswordReusePasswordFieldDetected`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordReusePasswordFieldDetected {
    NoPasswordField = 0,
    HasPasswordField = 1,
}

/// `PASSWORD_REUSE_PASSWORD_FIELD_DETECTED_COUNT`.
pub const PASSWORD_REUSE_PASSWORD_FIELD_DETECTED_COUNT: i64 = 2;

/// `metrics_util::SubmittedFormFrame`. Not used by the functions of this file;
/// it is ported with its values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubmittedFormFrame {
    MainFrame = 0,
    IframeWithSameUrlAsMainFrame = 1,
    IframeWithDifferentUrlSameSignonRealmAsMainFrame = 2,
    IframeWithPslMatchedSignonRealm = 4,
    IframeWithDifferentAndNotPslMatchedSignonRealm = 5,
}

/// `metrics_util::AccessPasswordInSettingsEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccessPasswordInSettingsEvent {
    AccessPasswordViewed = 0,
    AccessPasswordCopied = 1,
    AccessPasswordEdited = 2,
}

/// `metrics_util::CredentialSourceType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CredentialSourceType {
    #[default]
    Unknown = 0,
    PasswordManager = 1,
    CredentialManagementApi = 2,
}

/// `metrics_util::DeleteCorruptedPasswordsResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeleteCorruptedPasswordsResult {
    SuccessNoDeletions = 0,
    SuccessPasswordsDeleted = 1,
    ItemFailure = 2,
    EncryptionUnavailable = 3,
}

/// `metrics_util::GaiaPasswordHashChange`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GaiaPasswordHashChange {
    SavedOnChromeSignin = 0,
    SavedInContentArea = 1,
    ClearedOnChromeSignout = 2,
    ChangedInContentArea = 3,
    NotSyncPasswordChange = 4,
    NonGaiaEnterprisePasswordChange = 5,
    SavedFromSharedPrefsOnInit = 6,
}

/// `metrics_util::IsSyncPasswordHashSaved`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IsSyncPasswordHashSaved {
    NotSaved = 0,
    SavedViaStringPref = 1,
    SavedViaListPref = 2,
}

/// `IS_SYNC_PASSWORD_HASH_SAVED_COUNT`.
pub const IS_SYNC_PASSWORD_HASH_SAVED_COUNT: i64 = 3;

/// `metrics_util::PasswordChangeRecoveryFlowState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordChangeRecoveryFlowState {
    TroubleSigningInClicked = 0,
    ProactiveRecoveryPopupShown = 1,
    PrimaryPasswordUpdated = 2,
}

/// `metrics_util::PasswordType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordType {
    SavedPassword = 0,
    PrimaryAccountPassword = 1,
    OtherGaiaPassword = 2,
    EnterprisePassword = 3,
    PasswordTypeUnknown = 4,
}

/// `PASSWORD_TYPE_COUNT`.
pub const PASSWORD_TYPE_COUNT: i64 = 5;

/// `metrics_util::PasswordDropdownState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordDropdownState {
    Standard = 0,
    StandardGenerate = 1,
}

/// `metrics_util::PasswordDropdownSelectedOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordDropdownSelectedOption {
    Password = 0,
    ShowAll = 1,
    Generate = 2,
    WebAuthn = 6,
    WebAuthnSignInWithAnotherDevice = 7,
    BackupPassword = 8,
    TroubleSigningIn = 9,
    WebAuthnPasskeyQrCode = 10,
    UnlockTrustedVault = 11,
}

/// `metrics_util::GenerationDialogChoice`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GenerationDialogChoice {
    Accepted = 0,
    Rejected = 1,
}

/// `metrics_util::SaveWithTrustedVaultErrorOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SaveWithTrustedVaultErrorOutcome {
    SavedSuccessfully = 0,
    MessageTimedOut = 1,
    UserDismissedPrompt = 2,
    DeviceLockCanceled = 3,
    NewStoreError = 4,
    NeverForThisSite = 5,
    KeyRetrievalFailedOrCanceled = 6,
    TabDestroyed = 7,
    ErrorResolutionAbandoned = 8,
}

/// `metrics_util::SignInState`. Not recorded as such: it only selects the
/// histograms of [`log_protected_password_hash_counts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SignInState {
    SignedOut = 0,
    SignedInSyncDisabled = 1,
    Syncing = 2,
}

/// `metrics_util::AddCredentialFromSettingsUserInteractions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AddCredentialFromSettingsUserInteractions {
    AddDialogOpened = 0,
    AddDialogClosed = 1,
    CredentialAdded = 2,
    DuplicatedCredentialEntered = 3,
    DuplicateCredentialViewed = 4,
}

/// `metrics_util::MoveToAccountStoreTrigger`. Not recorded by the functions of
/// this file; it is ported with its values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MoveToAccountStoreTrigger {
    SuccessfulLoginWithProfileStorePassword = 0,
    ExplicitlyTriggeredInSettings = 1,
    ExplicitlyTriggeredForMultiplePasswordsInSettings = 2,
    ExplicitlyTriggeredForSinglePasswordInDetailsInSettings = 4,
    ExplicitlyTriggeredInPasswordsManagementBubble = 5,
}

/// `metrics_util::PasswordNoteAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordNoteAction {
    NoteAddedInAddDialog = 0,
    NoteAddedInEditDialog = 1,
    NoteEditedInEditDialog = 2,
    NoteRemovedInEditDialog = 3,
    NoteNotChanged = 4,
}

/// `metrics_util::PasswordManagementBubbleInteractions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordManagementBubbleInteractions {
    ManagePasswordsButtonClicked = 0,
    GooglePasswordManagerLinkClicked = 1,
    CredentialRowWithoutNoteClicked = 2,
    UsernameCopyButtonClicked = 3,
    PasswordCopyButtonClicked = 4,
    PasswordShowButtonClicked = 5,
    UsernameEditButtonClicked = 6,
    UsernameAdded = 7,
    NoteEditButtonClicked = 8,
    NoteAdded = 9,
    NoteEdited = 10,
    NoteDeleted = 11,
    CredentialRowWithNoteClicked = 12,
    NotePartiallySelected = 13,
    NoteFullySelected = 14,
    NotePartiallyCopied = 15,
    NoteFullyCopied = 16,
    MovePasswordLinkClicked = 17,
    ManagePasswordButtonClicked = 18,
}

/// `metrics_util::PasswordManagerShortcutMetric`. Not recorded by the functions
/// of this file; it is ported with its values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordManagerShortcutMetric {
    AddShortcutClicked = 0,
    ShortcutInstalled = 1,
    ProfileSwitched = 2,
}

/// `metrics_util::SubmittedFormType`. Not recorded by the functions of this
/// file; it is ported with its values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubmittedFormType {
    Undefined = 0,
    Login = 1,
    Signup = 2,
    ChangePassword = 3,
    ResetPassword = 4,
    SingleUsername = 5,
}

/// `metrics_util::ProcessIncomingPasswordSharingInvitationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProcessIncomingPasswordSharingInvitationResult {
    InvitationAutoApproved = 0,
    NoPasswordStore = 1,
    CredentialsExistWithSamePassword = 2,
    CredentialsExistWithDifferentPassword = 3,
    SharedCredentialsExistWithSameSenderAndSamePassword = 4,
    SharedCredentialsExistWithSameSenderAndDifferentPassword = 5,
    SharedCredentialsExistWithDifferentSenderAndSamePassword = 6,
    SharedCredentialsExistWithDifferentSenderAndDifferentPassword = 7,
    InvalidInvitation = 8,
}

/// `metrics_util::PasswordChangeFlowStep`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordChangeFlowStep {
    OpenFormStep = 0,
    SubmitFormStep = 1,
    VerifySubmissionStep = 2,
    LoginCheckStep = 3,
}

/// `metrics_util::PasswordManagerCredentialRemovalReason`. Each reason is one
/// bit of the pref that [`add_password_removal_reason`] writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordManagerCredentialRemovalReason {
    Settings = 0,
    ClearBrowsingData = 1,
    Sync = 2,
    DeletingUndecryptablePasswords = 3,
    DeleteAllPasswordManagerData = 4,
}

/// `PasswordManagerCredentialRemovalReason::kMaxValue`.
pub const PASSWORD_MANAGER_CREDENTIAL_REMOVAL_REASON_MAX_VALUE: i32 = 4;

// The reasons are bits of an `int` pref.
const _: () = assert!(PASSWORD_MANAGER_CREDENTIAL_REMOVAL_REASON_MAX_VALUE < 31);

/// `metrics_util::PasswordDropdownDuplicateCredentialsType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordDropdownDuplicateCredentialsType {
    DuplicatePasswords = 0,
    DuplicatePasskeys = 1,
    DuplicatePasswordsAndPasskeys = 2,
}

/// `GetPasswordAccountStorageUserStateHistogramSuffix`: the suffix of the
/// histograms of a user state.
pub fn get_password_account_storage_user_state_histogram_suffix(
    user_state: PasswordAccountStorageUserState,
) -> &'static str {
    match user_state {
        PasswordAccountStorageUserState::SignedOutUser => "SignedOutUser",
        PasswordAccountStorageUserState::SignedInUser => "SignedInUser",
        PasswordAccountStorageUserState::SignedInAccountStoreUser => "SignedInAccountStoreUser",
        PasswordAccountStorageUserState::SyncUser => "SyncUser",
    }
}

/// `GetPasswordAccountStorageUsageLevelHistogramSuffix`: the suffix of the
/// histograms of a usage level.
pub fn get_password_account_storage_usage_level_histogram_suffix(
    usage_level: PasswordAccountStorageUsageLevel,
) -> &'static str {
    match usage_level {
        PasswordAccountStorageUsageLevel::NotUsingAccountStorage => "NotUsingAccountStorage",
        PasswordAccountStorageUsageLevel::UsingAccountStorage => "UsingAccountStorage",
        PasswordAccountStorageUsageLevel::Syncing => "Syncing",
    }
}

/// `metrics_util::LeakDialogMetricsRecorder`: records the leak warning dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct LeakDialogMetricsRecorder {
    source_id: SourceId,
    dialog_type: LeakDialogType,
    ukm_sampling_rate: f64,
}

/// The histogram of the dismissal reason. The suffix of the type is appended
/// to it.
const LEAK_DIALOG_HISTOGRAM: &str = "PasswordManager.LeakDetection.DialogDismissalReason";

impl LeakDialogMetricsRecorder {
    /// `LeakDialogMetricsRecorder(source_id, type)`.
    pub fn new(source_id: SourceId, dialog_type: LeakDialogType) -> Self {
        Self {
            source_id,
            dialog_type,
            ukm_sampling_rate: 0.1,
        }
    }

    /// `SetSamplingRateForTesting(rate)`.
    pub fn set_sampling_rate_for_testing(&mut self, rate: f64) {
        self.ukm_sampling_rate = rate;
    }

    /// `LogLeakDialogTypeAndDismissalReason(reason)`.
    ///
    /// The UMA histograms are always recorded. The UKM entry is recorded for a
    /// sample of the events, as in C++ (`base::RandDouble()`).
    pub fn log_leak_dialog_type_and_dismissal_reason(&self, reason: LeakDialogDismissalReason) {
        // Always record UMA.
        record(LEAK_DIALOG_HISTOGRAM, reason as i64);
        record(
            &format!("{LEAK_DIALOG_HISTOGRAM}.{}", self.uma_suffix()),
            reason as i64,
        );

        // For UKM, sample the recorded events.
        if SystemRandom.double() > self.ukm_sampling_rate {
            return;
        }
        // The entire event is made up of these two fields.
        record_ukm(UkmEntry::LeakWarningDialog {
            source_id: self.source_id,
            dialog_type: self.dialog_type as i64,
            dismissal_reason: reason as i64,
        });
    }

    /// `GetUMASuffix()`.
    fn uma_suffix(&self) -> &'static str {
        match self.dialog_type {
            LeakDialogType::Checkup => "Checkup",
            LeakDialogType::Change => "Change",
        }
    }
}

/// `LogGeneralUIDismissalReason`.
pub fn log_general_ui_dismissal_reason(reason: UIDismissalReason) {
    record("PasswordManager.UIDismissalReason", reason as i64);
}

/// `LogSaveUIDismissalReason`.
pub fn log_save_ui_dismissal_reason(
    reason: UIDismissalReason,
    user_state: Option<PasswordAccountStorageUserState>,
    log_adoption_metric: bool,
    saving_blocked_error: Option<ActionableError>,
) {
    record("PasswordManager.SaveUIDismissalReason", reason as i64);
    if let Some(user_state) = user_state {
        let suffix = get_password_account_storage_user_state_histogram_suffix(user_state);
        record(
            &format!("PasswordManager.SaveUIDismissalReason.{suffix}"),
            reason as i64,
        );
    }
    if log_adoption_metric {
        record(
            "PasswordManager.SaveUIDismissalReason.UsersWithNoCredentials",
            reason as i64,
        );
    }
    if let Some(error) = saving_blocked_error {
        match error {
            ActionableError::TrustedVaultKeyNeeded => record(
                "PasswordManager.SaveUIDismissalReason.TrustedVaultError",
                reason as i64,
            ),
            ActionableError::SignInNeeded => record(
                "PasswordManager.SaveUIDismissalReason.PendingSignInError",
                reason as i64,
            ),
            ActionableError::NeedsPassphrase => record(
                "PasswordManager.SaveUIDismissalReason.PassphraseRequiredError",
                reason as i64,
            ),
            ActionableError::NoError
            | ActionableError::Inactionable
            | ActionableError::InactionableTemporaryError
            | ActionableError::KeychainError => {}
        }
    }
}

/// `LogSaveWithTrustedVaultErrorOutcome`.
pub fn log_save_with_trusted_vault_error_outcome(outcome: SaveWithTrustedVaultErrorOutcome) {
    record(
        "PasswordManager.SaveWithTrustedVaultError.Outcome",
        outcome as i64,
    );
}

/// `LogSaveWithCustomPassphraseErrorOutcome`.
pub fn log_save_with_custom_passphrase_error_outcome(outcome: SaveWithTrustedVaultErrorOutcome) {
    record(
        "PasswordManager.SaveWithCustomPassphraseError.Outcome",
        outcome as i64,
    );
}

/// `LogUpdateUIDismissalReason`.
pub fn log_update_ui_dismissal_reason(reason: UIDismissalReason) {
    record("PasswordManager.UpdateUIDismissalReason", reason as i64);
}

/// `LogUIDisplayDisposition`.
pub fn log_ui_display_disposition(disposition: UIDisplayDisposition) {
    record("PasswordBubble.DisplayDisposition", disposition as i64);
}

/// `LogFilledPasswordFromAndroidApp`.
pub fn log_filled_password_from_android_app(from_android: bool) {
    record_bool(
        "PasswordManager.FilledCredentialWasFromAndroidApp2",
        from_android,
    );
}

/// `LogPasswordSyncState`.
pub fn log_password_sync_state(state: PasswordSyncState) {
    record("PasswordManager.PasswordSyncState3", state as i64);
}

/// `LogApplySyncChangesState`.
pub fn log_apply_sync_changes_state(state: ApplySyncChangesState) {
    record("PasswordManager.ApplySyncChangesState", state as i64);
}

/// `LogPasswordGenerationSubmissionEvent`.
pub fn log_password_generation_submission_event(event: PasswordSubmissionEvent) {
    record("PasswordGeneration.SubmissionEvent", event as i64);
}

/// `LogAutoSigninPromoUserAction`.
pub fn log_auto_signin_promo_user_action(action: AutoSigninPromoUserAction) {
    record("PasswordManager.AutoSigninFirstRunDialog", action as i64);
}

/// `LogCredentialManagerGetResult`. The histogram depends on the mediation.
pub fn log_credential_manager_get_result(
    result: CredentialManagerGetResult,
    mediation: CredentialMediationRequirement,
) {
    let name = match mediation {
        CredentialMediationRequirement::Silent => "PasswordManager.MediationSilent",
        CredentialMediationRequirement::Optional => "PasswordManager.MediationOptional",
        CredentialMediationRequirement::Required => "PasswordManager.MediationRequired",
        CredentialMediationRequirement::Conditional => "PasswordManager.MediationConditional",
    };
    record(name, result as i64);
}

/// `LogCredentialManagerFederatedCredentialGet`.
pub fn log_credential_manager_federated_credential_get(
    event: CredentialManagerFederatedCredentialGet,
) {
    record(
        "PasswordManager.CredentialManager.FederatedCredentialGet",
        event as i64,
    );
}

/// `LogPasswordReuse`.
pub fn log_password_reuse(
    saved_passwords: i32,
    number_matches: i32,
    password_field_detected: bool,
    reused_password_type: PasswordType,
) {
    record(
        "PasswordManager.PasswordReuse.TotalPasswords",
        i64::from(saved_passwords),
    );
    record(
        "PasswordManager.PasswordReuse.NumberOfMatches",
        i64::from(number_matches),
    );
    let detected = if password_field_detected {
        PasswordReusePasswordFieldDetected::HasPasswordField
    } else {
        PasswordReusePasswordFieldDetected::NoPasswordField
    };
    record(
        "PasswordManager.PasswordReuse.PasswordFieldDetected",
        detected as i64,
    );
    record(
        "PasswordManager.ReusedPasswordType",
        reused_password_type as i64,
    );
}

/// `LogPasswordDropdownShown`. Records the dropdown state, if the dropdown has
/// any suggestion.
pub fn log_password_dropdown_shown(suggestions: &[Suggestion]) {
    let mut dropdown_state = None;
    if !suggestions.is_empty() {
        dropdown_state = Some(PasswordDropdownState::Standard);
    }
    if suggestions
        .iter()
        .any(|suggestion| suggestion.suggestion_type == SuggestionType::GeneratePasswordEntry)
    {
        dropdown_state = Some(PasswordDropdownState::StandardGenerate);
    }
    if let Some(state) = dropdown_state {
        record("PasswordManager.PasswordDropdownShown", state as i64);
    }
}

/// `LogPasswordSuggestionSelected`.
pub fn log_password_suggestion_selected(
    selected_option: PasswordDropdownSelectedOption,
    off_the_record: bool,
) {
    log_password_dropdown_item_selected(selected_option);
    record_bool("PasswordManager.ItemSelected.OffTheRecord", off_the_record);
    match selected_option {
        PasswordDropdownSelectedOption::Password => {
            record_action("PasswordManager.PasswordDropdownSelected.Password");
        }
        PasswordDropdownSelectedOption::WebAuthn => {
            record_action("PasswordManager.PasswordDropdownSelected.Passkey");
        }
        PasswordDropdownSelectedOption::WebAuthnSignInWithAnotherDevice => {
            record_action("PasswordManager.PasswordDropdownSelected.UseAnotherDevice");
        }
        PasswordDropdownSelectedOption::WebAuthnPasskeyQrCode => {
            record_action("PasswordManager.PasswordDropdownSelected.PasskeyQrCode");
        }
        PasswordDropdownSelectedOption::ShowAll
        | PasswordDropdownSelectedOption::Generate
        | PasswordDropdownSelectedOption::BackupPassword
        | PasswordDropdownSelectedOption::TroubleSigningIn
        | PasswordDropdownSelectedOption::UnlockTrustedVault => {
            record_action("PasswordManager.PasswordDropdownSelected.Others");
        }
    }
}

/// `LogPasswordDropdownItemSelected`.
pub fn log_password_dropdown_item_selected(selected_option: PasswordDropdownSelectedOption) {
    record(
        "PasswordManager.PasswordDropdownItemSelected",
        selected_option as i64,
    );
}

/// `LogPasswordSuccessfulSubmissionIndicatorEvent`.
pub fn log_password_successful_submission_indicator_event(event: SubmissionIndicatorEvent) {
    record(
        "PasswordManager.SuccessfulSubmissionIndicatorEvent",
        event as i64,
    );
}

/// `LogPasswordAcceptedSaveUpdateSubmissionIndicatorEvent`.
pub fn log_password_accepted_save_update_submission_indicator_event(
    event: SubmissionIndicatorEvent,
) {
    record(
        "PasswordManager.AcceptedSaveUpdateSubmissionIndicatorEvent",
        event as i64,
    );
}

/// `LogPasswordSettingsReauthResult`.
pub fn log_password_settings_reauth_result(result: ReauthResult) {
    record(
        "PasswordManager.ReauthToAccessPasswordInSettings",
        result as i64,
    );
}

/// `LogDeleteUndecryptableLoginsReturnValue`.
pub fn log_delete_undecryptable_logins_return_value(result: DeleteCorruptedPasswordsResult) {
    record(
        "PasswordManager.DeleteUndecryptableLoginsReturnValue",
        result as i64,
    );
}

/// `LogNewlySavedPasswordMetrics`.
pub fn log_newly_saved_password_metrics(
    is_generated_password: bool,
    is_username_empty: bool,
    ukm_source_id: SourceId,
) {
    record_bool(
        "PasswordManager.NewlySavedPasswordHasEmptyUsername.Overall",
        is_username_empty,
    );
    let origin = if is_generated_password {
        "AutoGenerated"
    } else {
        "UserCreated"
    };
    record_bool(
        &format!("PasswordManager.NewlySavedPasswordHasEmptyUsername.{origin}"),
        is_username_empty,
    );
    record_ukm(UkmEntry::NewlySavedPassword {
        source_id: ukm_source_id,
        has_empty_username: is_username_empty,
    });
}

/// `LogIfSavedPasswordWasGenerated`. The histograms go to the profile metrics
/// service, which the caller passes in (the C++ code `CHECK`s that it is not
/// null, and a reference cannot be null).
pub fn log_if_saved_password_was_generated(
    is_generated_password: bool,
    account_storage_usage_level: PasswordAccountStorageUsageLevel,
    ukm_source_id: SourceId,
    profile_metrics_service: &ProfileMetricsService,
) {
    profile_metrics_service.uma_histogram_boolean(
        "PasswordManager.SavedPasswordIsGenerated",
        is_generated_password,
    );
    let suffix =
        get_password_account_storage_usage_level_histogram_suffix(account_storage_usage_level);
    profile_metrics_service.uma_histogram_boolean(
        &format!("PasswordManager.SavedPasswordIsGenerated.{suffix}"),
        is_generated_password,
    );
    record_ukm(UkmEntry::SavedPassword {
        source_id: ukm_source_id,
        is_password_generated: is_generated_password,
    });
}

/// `LogGenerationDialogChoice`. The histogram depends on the generation type.
pub fn log_generation_dialog_choice(
    choice: GenerationDialogChoice,
    generation_type: PasswordGenerationType,
) {
    let name = match generation_type {
        PasswordGenerationType::kAutomatic => "KeyboardAccessory.GenerationDialogChoice.Automatic",
        PasswordGenerationType::kManual => "KeyboardAccessory.GenerationDialogChoice.Manual",
        PasswordGenerationType::kTouchToFill => {
            "PasswordManager.TouchToFill.PasswordGeneration.UserChoice"
        }
    };
    record(name, choice as i64);
}

/// `LogGaiaPasswordHashChange`.
pub fn log_gaia_password_hash_change(event: GaiaPasswordHashChange, is_sync_password: bool) {
    if is_sync_password {
        record("PasswordManager.SyncPasswordHashChange", event as i64);
    } else {
        record("PasswordManager.NonSyncPasswordHashChange", event as i64);
    }
}

/// `LogIsSyncPasswordHashSaved`.
pub fn log_is_sync_password_hash_saved(state: IsSyncPasswordHashSaved) {
    record("PasswordManager.IsSyncPasswordHashSaved", state as i64);
}

/// `LogIsPasswordProtected`. To protect individual data points, 10% of the
/// samples are reported with the opposite value.
pub fn log_is_password_protected(is_password_protected: bool) {
    let mut log_value = is_password_protected;
    if SystemRandom.int_in(0, 9) == 0 {
        log_value = !is_password_protected;
    }
    record_bool("PasswordManager.IsPasswordProtected2", log_value);
}

/// `LogProtectedPasswordHashCounts`.
pub fn log_protected_password_hash_counts(gaia_hash_count: usize, sign_in_state: SignInState) {
    let count = int_from_usize(gaia_hash_count);
    record("PasswordManager.SavedGaiaPasswordHashCount2", count);
    // Log parallel metrics for sync and signed-in non-sync accounts in addition
    // to the above, to tell what fraction of signed-in non-sync users are
    // protected compared to syncing users.
    match sign_in_state {
        SignInState::SignedOut => {}
        SignInState::SignedInSyncDisabled => record(
            "PasswordManager.SavedGaiaPasswordHashCount2.SignedInNonSync",
            count,
        ),
        SignInState::Syncing => {
            record("PasswordManager.SavedGaiaPasswordHashCount2.Sync", count);
        }
    }
}

/// `LogProtectedPasswordReuse`. Its body is empty in C++.
pub fn log_protected_password_reuse(_reused_password_type: PasswordType) {}

/// `LogUserInteractionsWhenAddingCredentialFromSettings`.
pub fn log_user_interactions_when_adding_credential_from_settings(
    add_credential_from_settings_user_interaction: AddCredentialFromSettingsUserInteractions,
) {
    record(
        "PasswordManager.AddCredentialFromSettings.UserAction2",
        add_credential_from_settings_user_interaction as i64,
    );
}

/// `LogPasswordNoteActionInSettings`.
pub fn log_password_note_action_in_settings(action: PasswordNoteAction) {
    record(
        "PasswordManager.PasswordNoteActionInSettings2",
        action as i64,
    );
}

/// `LogUserInteractionsInPasswordManagementBubble`.
pub fn log_user_interactions_in_password_management_bubble(
    password_management_bubble_interaction: PasswordManagementBubbleInteractions,
) {
    record(
        "PasswordManager.PasswordManagementBubble.UserAction",
        password_management_bubble_interaction as i64,
    );
}

/// `LogProcessIncomingPasswordSharingInvitationResult`.
pub fn log_process_incoming_password_sharing_invitation_result(
    result: ProcessIncomingPasswordSharingInvitationResult,
) {
    record(
        "PasswordManager.ProcessIncomingPasswordSharingInvitationResult",
        result as i64,
    );
}

/// `TimeCallback`: wraps `callback` so that the time from this call to its
/// run is recorded in `histogram`, in milliseconds (`base::UmaHistogramTimes`).
pub fn time_callback<A, R, F>(histogram: &'static str, callback: F) -> impl FnOnce(A) -> R
where
    F: FnOnce(A) -> R,
{
    let start = std::time::Instant::now();
    move |args: A| {
        record(histogram, elapsed_millis(start));
        callback(args)
    }
}

/// `TimeCallbackMediumTimes`: as [`time_callback`], for times that are
/// recorded with `base::UmaHistogramMediumTimes` (in milliseconds as well).
pub fn time_callback_medium_times<A, R, F>(
    histogram: &'static str,
    callback: F,
) -> impl FnOnce(A) -> R
where
    F: FnOnce(A) -> R,
{
    time_callback(histogram, callback)
}

/// The milliseconds since `start`, saturated to `i64`.
fn elapsed_millis(start: std::time::Instant) -> i64 {
    i64::try_from(start.elapsed().as_millis()).unwrap_or(i64::MAX)
}

/// `static_cast<int>` of a `size_t`, as the C++ code converts the counts for the
/// `UmaHistogramCounts*` functions. The value is truncated to 32 bits, as C++ does.
fn int_from_usize(value: usize) -> i64 {
    i64::from(value as i32)
}

/// `AddPasswordRemovalReason`: sets the bit of `removal_reason` in the pref of
/// the store of `is_account_store`.
pub fn add_password_removal_reason(
    prefs: &PrefService,
    is_account_store: IsAccountStore,
    removal_reason: PasswordManagerCredentialRemovalReason,
) {
    let pref = if is_account_store.0 {
        PASSWORD_REMOVAL_REASON_FOR_ACCOUNT
    } else {
        PASSWORD_REMOVAL_REASON_FOR_PROFILE
    };
    let mut pwd_removal_reasons = prefs.get_integer(pref);
    pwd_removal_reasons |= 1 << (removal_reason as i32);
    prefs.set_integer(pref, pwd_removal_reasons);
}

/// The counts of the suggestions that `MaybeLogMetricsForPasswordAndWebauthnCounts`
/// reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PasswordAndPasskeyCounts {
    password_count: usize,
    passkey_count: usize,
    has_another_device: bool,
}

/// `GetPasswordPasskeyCountsAndUseAnotherDeviceShown`.
fn get_password_passkey_counts_and_use_another_device_shown(
    suggestions: &[Suggestion],
) -> PasswordAndPasskeyCounts {
    let mut counts = PasswordAndPasskeyCounts::default();
    for suggestion in suggestions {
        match suggestion.suggestion_type {
            SuggestionType::PasswordEntry | SuggestionType::AccountStoragePasswordEntry => {
                counts.password_count += 1;
            }
            SuggestionType::WebauthnCredential => counts.passkey_count += 1,
            SuggestionType::WebauthnSignInWithAnotherDevice => counts.has_another_device = true,
            _ => {}
        }
    }
    counts
}

/// `GetDuplicateCredentialsTypes`: the kinds of duplicates in the dropdown, in
/// the order of the enum.
fn get_duplicate_credentials_types(
    suggestions: &[Suggestion],
) -> BTreeSet<PasswordDropdownDuplicateCredentialsType> {
    #[derive(Default)]
    struct CredentialCountsPerUser {
        password_count: i32,
        passkey_count: i32,
    }
    let mut username_to_counts: BTreeMap<&[u16], CredentialCountsPerUser> = BTreeMap::new();
    for suggestion in suggestions {
        let kind = suggestion.suggestion_type;
        if kind == SuggestionType::PasswordEntry
            || kind == SuggestionType::AccountStoragePasswordEntry
        {
            username_to_counts
                .entry(suggestion.main_text.value.as_slice())
                .or_default()
                .password_count += 1;
        } else if kind == SuggestionType::WebauthnCredential {
            username_to_counts
                .entry(suggestion.main_text.value.as_slice())
                .or_default()
                .passkey_count += 1;
        }
    }

    let mut types = BTreeSet::new();
    for counts in username_to_counts.values() {
        if counts.password_count > 0 && counts.passkey_count > 0 {
            types.insert(PasswordDropdownDuplicateCredentialsType::DuplicatePasswordsAndPasskeys);
            continue;
        }
        if counts.passkey_count > 1 {
            types.insert(PasswordDropdownDuplicateCredentialsType::DuplicatePasskeys);
            continue;
        }
        if counts.password_count > 1 {
            types.insert(PasswordDropdownDuplicateCredentialsType::DuplicatePasswords);
        }
    }
    types
}

/// `MaybeLogMetricsForPasswordAndWebauthnCounts`.
pub fn maybe_log_metrics_for_password_and_webauthn_counts(
    suggestions: &[Suggestion],
    is_for_webauthn_request: bool,
) {
    let counts = get_password_passkey_counts_and_use_another_device_shown(suggestions);

    // If there are no passwords or passkeys, then this is a dropdown with other
    // elements. Examples include:
    // - a dropdown with only password generation
    // - a dropdown with opt-in option to account storage
    if counts.password_count + counts.passkey_count == 0 && !counts.has_another_device {
        return;
    }

    let prefix = "PasswordManager.PasswordDropdownShown.";
    record(
        &format!("{prefix}TotalCount"),
        int_from_usize(counts.password_count + counts.passkey_count),
    );

    if is_for_webauthn_request {
        let webauthn_request = "WebAuthnRequest.";
        record(
            &format!("{prefix}{webauthn_request}PasswordCount"),
            int_from_usize(counts.password_count),
        );
        record(
            &format!("{prefix}{webauthn_request}PasskeyCount"),
            int_from_usize(counts.passkey_count),
        );
        record(
            &format!("{prefix}{webauthn_request}TotalCount"),
            int_from_usize(counts.password_count + counts.passkey_count),
        );
        record_bool(
            &format!("{prefix}{webauthn_request}UseAnotherDeviceShown"),
            counts.has_another_device,
        );
        if counts.password_count > 0 && counts.passkey_count > 0 {
            record_action(
                "PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasswordsAndPasskeys",
            );
        } else if counts.password_count > 0 {
            record_action("PasswordManager.PasswordDropdownShown.WebAuthnRequest.OnlyPasswords");
        } else if counts.passkey_count > 0 {
            record_action("PasswordManager.PasswordDropdownShown.WebAuthnRequest.OnlyPasskeys");
        } else {
            record_action(
                "PasswordManager.PasswordDropdownShown.WebAuthnRequest.OnlyUseAnotherDevice",
            );
        }
    } else {
        let non_webauthn_request = "NonWebAuthnRequest.";
        record(
            &format!("{prefix}{non_webauthn_request}TotalCount"),
            int_from_usize(counts.password_count),
        );
        record_action("PasswordManager.PasswordDropdownShown.NonWebAuthnRequest");
        // Non-WebAuthn requests cannot have passkeys or use-another-device options.
    }

    log_duplicate_credentials_metrics(suggestions, is_for_webauthn_request);
}

/// `LogPasswordDropdownHidden`.
pub fn log_password_dropdown_hidden() {
    record_action("PasswordManager.PasswordDropdownHidden");
}

/// `LogFillSuggestionGroupedMatchAccepted`.
pub fn log_fill_suggestion_grouped_match_accepted(grouped_match_accepted: bool) {
    record_bool(
        "PasswordManager.FillSuggestionsGroupedMatchAccepted",
        grouped_match_accepted,
    );
}

/// `LogDuplicateCredentialsMetrics`.
pub fn log_duplicate_credentials_metrics(
    suggestions: &[Suggestion],
    is_for_webauthn_request: bool,
) {
    let types = get_duplicate_credentials_types(suggestions);
    let request_type_suffix = if is_for_webauthn_request {
        "WebAuthnRequest."
    } else {
        "NonWebAuthnRequest."
    };
    record_bool(
        &format!(
            "PasswordManager.PasswordDropdownShown.{request_type_suffix}HasAnyDuplicateCredentials"
        ),
        !types.is_empty(),
    );
    for duplicate_type in types {
        record(
            &format!(
                "PasswordManager.PasswordDropdownShown.{request_type_suffix}DuplicateCredentialsTypesWhenExists"
            ),
            duplicate_type as i64,
        );
    }
}

/// `LogCumulativeGetCredentialsMetrics`.
pub fn log_cumulative_get_credentials_metrics(error: CredentialManagerError) {
    record_bool(
        "PasswordManager.CredentialRequest.Get.Success",
        error == CredentialManagerError::Success,
    );
}

/// `LogPageContentCaptureFailure`.
pub fn log_page_content_capture_failure(step: PasswordChangeFlowStep) {
    record(
        "PasswordManager.PasswordChange.FailedCapturingPageContent",
        step as i64,
    );
}

/// `LogPrimaryPasswordUpdatedWithBackup`.
pub fn log_primary_password_updated_with_backup(ukm_source_id: SourceId) {
    record(
        "PasswordManager.PasswordChangeRecoveryFlow",
        PasswordChangeRecoveryFlowState::PrimaryPasswordUpdated as i64,
    );
    record_ukm(UkmEntry::ChangeRecovery {
        source_id: ukm_source_id,
        password_change_recovery_flow: PasswordChangeRecoveryFlowState::PrimaryPasswordUpdated
            as i64,
    });
}

/// `RecordBrowserAssistedLogin`.
pub fn record_browser_assisted_login(login_type: BrowserAssistedLoginType) {
    record(
        "PasswordManager.BrowserAssistedLogin.Type",
        login_type as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_SOURCE_ID: SourceId = 0x1234;

    fn suggestion(text: &str, suggestion_type: SuggestionType) -> Suggestion {
        Suggestion {
            suggestion_type,
            main_text: crate::suggestion::SuggestionText {
                value: text.encode_utf16().collect(),
            },
        }
    }

    fn password_entry(username: &str) -> Suggestion {
        suggestion(username, SuggestionType::PasswordEntry)
    }

    fn webauthn_entry(username: &str) -> Suggestion {
        suggestion(username, SuggestionType::WebauthnCredential)
    }

    fn use_another_device_entry() -> Suggestion {
        suggestion(
            "20horoz20@denizlispor.com",
            SuggestionType::WebauthnSignInWithAnotherDevice,
        )
    }

    fn generation_entry() -> Suggestion {
        suggestion("Generate", SuggestionType::GeneratePasswordEntry)
    }

    /// The number of entries of `name` with `sample`, as a `HistogramTester`
    /// `ExpectBucketCount` checks.
    fn count(name: &str, sample: i64) -> usize {
        histograms().count(name, sample)
    }

    /// The number of samples of `name`, as `ExpectTotalCount` checks.
    fn total(name: &str) -> usize {
        histograms().total(name)
    }

    #[test]
    fn test_leak_dialog_metrics_recorder_checkup_ignored() {
        let mut recorder = LeakDialogMetricsRecorder::new(TEST_SOURCE_ID, LeakDialogType::Checkup);
        recorder.set_sampling_rate_for_testing(1.0);
        recorder.log_leak_dialog_type_and_dismissal_reason(
            LeakDialogDismissalReason::NoDirectInteraction,
        );

        // UMA logging.
        assert_eq!(
            vec![0],
            histograms().samples("PasswordManager.LeakDetection.DialogDismissalReason")
        );
        assert_eq!(
            vec![0],
            histograms().samples("PasswordManager.LeakDetection.DialogDismissalReason.Checkup")
        );

        // UKM logging.
        assert_eq!(
            vec![UkmEntry::LeakWarningDialog {
                source_id: TEST_SOURCE_ID,
                dialog_type: LeakDialogType::Checkup as i64,
                dismissal_reason: LeakDialogDismissalReason::NoDirectInteraction as i64,
            }],
            ukm_entries()
        );
    }

    #[test]
    fn test_leak_dialog_metrics_recorder_sampling_rate_zero_skips_ukm() {
        let mut recorder = LeakDialogMetricsRecorder::new(TEST_SOURCE_ID, LeakDialogType::Change);
        recorder.set_sampling_rate_for_testing(0.0);
        recorder.log_leak_dialog_type_and_dismissal_reason(LeakDialogDismissalReason::ClickedOk);

        assert_eq!(
            1,
            count(
                "PasswordManager.LeakDetection.DialogDismissalReason.Change",
                3
            )
        );
        assert!(ukm_entries().is_empty());
    }

    #[test]
    fn test_log_newly_saved_password_metrics() {
        log_newly_saved_password_metrics(true, true, TEST_SOURCE_ID);

        assert_eq!(
            1,
            count(
                "PasswordManager.NewlySavedPasswordHasEmptyUsername.Overall",
                1
            )
        );
        assert_eq!(
            1,
            count(
                "PasswordManager.NewlySavedPasswordHasEmptyUsername.AutoGenerated",
                1
            )
        );
        assert_eq!(
            0,
            total("PasswordManager.NewlySavedPasswordHasEmptyUsername.UserCreated")
        );

        assert_eq!(
            vec![UkmEntry::NewlySavedPassword {
                source_id: TEST_SOURCE_ID,
                has_empty_username: true,
            }],
            ukm_entries()
        );
    }

    #[test]
    fn test_log_if_saved_password_was_generated() {
        let profile_histograms = Histograms::default();
        let profile_metrics_service =
            ProfileMetricsService::new(Some(1), profile_histograms.clone());

        log_if_saved_password_was_generated(
            true,
            PasswordAccountStorageUsageLevel::NotUsingAccountStorage,
            TEST_SOURCE_ID,
            &profile_metrics_service,
        );

        assert_eq!(
            1,
            profile_histograms.count("PasswordManager.SavedPasswordIsGenerated", 1)
        );
        assert_eq!(
            1,
            profile_histograms.count("PasswordManager.SavedPasswordIsGenerated.Profile1", 1)
        );
        assert_eq!(
            1,
            profile_histograms.count(
                "PasswordManager.SavedPasswordIsGenerated.NotUsingAccountStorage",
                1
            )
        );
        assert_eq!(
            1,
            profile_histograms.count(
                "PasswordManager.SavedPasswordIsGenerated.NotUsingAccountStorage.Profile1",
                1
            )
        );
        assert_eq!(
            0,
            profile_histograms
                .total("PasswordManager.SavedPasswordIsGenerated.UsingAccountStorage")
        );
        assert_eq!(
            0,
            profile_histograms.total("PasswordManager.SavedPasswordIsGenerated.Syncing")
        );

        assert_eq!(
            vec![UkmEntry::SavedPassword {
                source_id: TEST_SOURCE_ID,
                is_password_generated: true,
            }],
            ukm_entries()
        );
    }

    #[test]
    fn test_log_is_password_protected_metric() {
        log_is_password_protected(true);
        log_is_password_protected(false);

        // Not checking the bucket counts, since 10% of the samples are noise.
        assert_eq!(2, total("PasswordManager.IsPasswordProtected2"));
    }

    #[test]
    fn test_log_password_dropdown_shown_no_suggestions() {
        log_password_dropdown_shown(&[]);

        assert_eq!(0, total("PasswordManager.PasswordDropdownShown"));
    }

    #[test]
    fn test_log_password_dropdown_shown_suggestions_no_generate() {
        log_password_dropdown_shown(&[password_entry("samsunanligg@gmail.com")]);

        assert_eq!(
            vec![PasswordDropdownState::Standard as i64],
            histograms().samples("PasswordManager.PasswordDropdownShown")
        );
    }

    #[test]
    fn test_log_password_dropdown_shown_suggestions_with_generate() {
        log_password_dropdown_shown(&[
            password_entry("samsunanligg@gmail.com"),
            generation_entry(),
        ]);

        assert_eq!(
            vec![PasswordDropdownState::StandardGenerate as i64],
            histograms().samples("PasswordManager.PasswordDropdownShown")
        );
    }

    #[test]
    fn test_maybe_log_metrics_for_password_and_webauthn_counts_empty() {
        maybe_log_metrics_for_password_and_webauthn_counts(&[], true);

        assert_eq!(0, total("PasswordManager.PasswordDropdownShown.TotalCount"));
        assert_eq!(
            0,
            total("PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasswordCount")
        );
        assert_eq!(
            0,
            total("PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasskeyCount")
        );
        assert_eq!(
            0,
            total("PasswordManager.PasswordDropdownShown.WebAuthnRequest.UseAnotherDeviceShown")
        );
        assert_eq!(
            0,
            total("PasswordManager.PasswordDropdownShown.WebAuthnRequest.TotalCount")
        );
    }

    #[test]
    fn test_maybe_log_metrics_for_password_and_webauthn_counts_for_non_webauthn_request() {
        maybe_log_metrics_for_password_and_webauthn_counts(&[password_entry("user")], false);

        assert_eq!(
            vec![1],
            histograms().samples("PasswordManager.PasswordDropdownShown.TotalCount")
        );
        assert_eq!(
            0,
            total("PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasswordCount")
        );
        assert_eq!(
            0,
            total("PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasskeyCount")
        );
        assert_eq!(
            0,
            total("PasswordManager.PasswordDropdownShown.WebAuthnRequest.UseAnotherDeviceShown")
        );
        assert_eq!(
            0,
            total("PasswordManager.PasswordDropdownShown.WebAuthnRequest.TotalCount")
        );
        assert_eq!(
            vec![1],
            histograms()
                .samples("PasswordManager.PasswordDropdownShown.NonWebAuthnRequest.TotalCount")
        );
    }

    #[test]
    fn test_maybe_log_metrics_for_password_and_webauthn_counts_for_webauthn_request() {
        maybe_log_metrics_for_password_and_webauthn_counts(&[password_entry("user")], true);

        assert_eq!(
            vec![1],
            histograms().samples("PasswordManager.PasswordDropdownShown.TotalCount")
        );
        assert_eq!(
            vec![1],
            histograms()
                .samples("PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasswordCount")
        );
        assert_eq!(
            vec![0],
            histograms()
                .samples("PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasskeyCount")
        );
        assert_eq!(
            vec![0],
            histograms().samples(
                "PasswordManager.PasswordDropdownShown.WebAuthnRequest.UseAnotherDeviceShown"
            )
        );
        assert_eq!(
            vec![1],
            histograms()
                .samples("PasswordManager.PasswordDropdownShown.WebAuthnRequest.TotalCount")
        );
    }

    #[test]
    fn test_maybe_log_metrics_for_password_and_webauthn_counts_for_webauthn_request2() {
        maybe_log_metrics_for_password_and_webauthn_counts(
            &[
                password_entry("user"),
                webauthn_entry("user2"),
                generation_entry(),
            ],
            true,
        );

        assert_eq!(
            vec![2],
            histograms().samples("PasswordManager.PasswordDropdownShown.TotalCount")
        );
        assert_eq!(
            vec![1],
            histograms()
                .samples("PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasswordCount")
        );
        assert_eq!(
            vec![1],
            histograms()
                .samples("PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasskeyCount")
        );
        assert_eq!(
            vec![0],
            histograms().samples(
                "PasswordManager.PasswordDropdownShown.WebAuthnRequest.UseAnotherDeviceShown"
            )
        );
        assert_eq!(
            vec![2],
            histograms()
                .samples("PasswordManager.PasswordDropdownShown.WebAuthnRequest.TotalCount")
        );
    }

    #[test]
    fn test_maybe_log_metrics_for_password_and_webauthn_counts_for_webauthn_request_only_use_another_device(
    ) {
        maybe_log_metrics_for_password_and_webauthn_counts(&[use_another_device_entry()], true);

        assert_eq!(
            vec![0],
            histograms().samples("PasswordManager.PasswordDropdownShown.TotalCount")
        );
        assert_eq!(
            vec![0],
            histograms()
                .samples("PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasswordCount")
        );
        assert_eq!(
            vec![0],
            histograms()
                .samples("PasswordManager.PasswordDropdownShown.WebAuthnRequest.PasskeyCount")
        );
        assert_eq!(
            vec![1],
            histograms().samples(
                "PasswordManager.PasswordDropdownShown.WebAuthnRequest.UseAnotherDeviceShown"
            )
        );
        assert_eq!(
            vec![0],
            histograms()
                .samples("PasswordManager.PasswordDropdownShown.WebAuthnRequest.TotalCount")
        );
    }

    #[test]
    fn test_log_duplicate_credentials_metrics() {
        struct TestCase {
            suggestions: Vec<Suggestion>,
            is_for_webauthn_request: bool,
            expected_has_any_duplicates: bool,
            expected_duplicate_types: Vec<PasswordDropdownDuplicateCredentialsType>,
        }
        use PasswordDropdownDuplicateCredentialsType as D;
        let test_cases = vec![
            // No suggestions.
            TestCase {
                suggestions: vec![],
                is_for_webauthn_request: false,
                expected_has_any_duplicates: false,
                expected_duplicate_types: vec![],
            },
            TestCase {
                suggestions: vec![],
                is_for_webauthn_request: true,
                expected_has_any_duplicates: false,
                expected_duplicate_types: vec![],
            },
            // No duplicates.
            TestCase {
                suggestions: vec![password_entry("user1")],
                is_for_webauthn_request: false,
                expected_has_any_duplicates: false,
                expected_duplicate_types: vec![],
            },
            TestCase {
                suggestions: vec![webauthn_entry("user1")],
                is_for_webauthn_request: true,
                expected_has_any_duplicates: false,
                expected_duplicate_types: vec![],
            },
            // Duplicate passwords only.
            TestCase {
                suggestions: vec![password_entry("user1"), password_entry("user1")],
                is_for_webauthn_request: false,
                expected_has_any_duplicates: true,
                expected_duplicate_types: vec![D::DuplicatePasswords],
            },
            // Duplicate passkeys only.
            TestCase {
                suggestions: vec![webauthn_entry("user1"), webauthn_entry("user1")],
                is_for_webauthn_request: true,
                expected_has_any_duplicates: true,
                expected_duplicate_types: vec![D::DuplicatePasskeys],
            },
            // Password and passkey for the same user.
            TestCase {
                suggestions: vec![password_entry("user1"), webauthn_entry("user1")],
                is_for_webauthn_request: true,
                expected_has_any_duplicates: true,
                expected_duplicate_types: vec![D::DuplicatePasswordsAndPasskeys],
            },
            // Password and passkey for the same user, even with other duplicates for
            // that user.
            TestCase {
                suggestions: vec![
                    password_entry("user1"),
                    password_entry("user1"),
                    webauthn_entry("user1"),
                ],
                is_for_webauthn_request: true,
                expected_has_any_duplicates: true,
                expected_duplicate_types: vec![D::DuplicatePasswordsAndPasskeys],
            },
            // Multiple types of duplicates across different users.
            TestCase {
                suggestions: vec![
                    password_entry("user1"),
                    password_entry("user1"),
                    webauthn_entry("user2"),
                    webauthn_entry("user2"),
                ],
                is_for_webauthn_request: true,
                expected_has_any_duplicates: true,
                expected_duplicate_types: vec![D::DuplicatePasswords, D::DuplicatePasskeys],
            },
            // All three types across different users.
            TestCase {
                suggestions: vec![
                    password_entry("user1"),
                    password_entry("user1"),
                    webauthn_entry("user2"),
                    webauthn_entry("user2"),
                    password_entry("user3"),
                    webauthn_entry("user3"),
                ],
                is_for_webauthn_request: true,
                expected_has_any_duplicates: true,
                expected_duplicate_types: vec![
                    D::DuplicatePasswords,
                    D::DuplicatePasskeys,
                    D::DuplicatePasswordsAndPasskeys,
                ],
            },
            // Non-credential suggestions are ignored.
            TestCase {
                suggestions: vec![
                    password_entry("user1"),
                    password_entry("user1"),
                    generation_entry(),
                ],
                is_for_webauthn_request: false,
                expected_has_any_duplicates: true,
                expected_duplicate_types: vec![D::DuplicatePasswords],
            },
        ];

        for test_case in test_cases {
            histograms_reset();
            log_duplicate_credentials_metrics(
                &test_case.suggestions,
                test_case.is_for_webauthn_request,
            );
            let request_suffix = if test_case.is_for_webauthn_request {
                "WebAuthnRequest."
            } else {
                "NonWebAuthnRequest."
            };
            let has_any = format!(
                "PasswordManager.PasswordDropdownShown.{request_suffix}HasAnyDuplicateCredentials"
            );
            assert_eq!(
                vec![i64::from(test_case.expected_has_any_duplicates)],
                histograms().samples(&has_any)
            );
            let types = format!(
                "PasswordManager.PasswordDropdownShown.{request_suffix}DuplicateCredentialsTypesWhenExists"
            );
            if test_case.expected_has_any_duplicates {
                for duplicate_type in &test_case.expected_duplicate_types {
                    assert_eq!(1, count(&types, *duplicate_type as i64));
                }
                assert_eq!(test_case.expected_duplicate_types.len(), total(&types));
            } else {
                assert_eq!(0, total(&types));
            }
        }
    }

    /// Forgets the samples of this thread, so that a loop over test cases starts
    /// from nothing.
    fn histograms_reset() {
        HISTOGRAMS.with(|histograms| *histograms.borrow_mut() = Histograms::default());
    }

    #[test]
    fn test_log_cumulative_get_credentials_metrics() {
        struct TestCase {
            error: CredentialManagerError,
            success: bool,
        }
        let test_cases = [
            // Success, the expected behaviour.
            TestCase {
                error: CredentialManagerError::Success,
                success: true,
            },
            // Pending request, only applicable to first-party requests.
            TestCase {
                error: CredentialManagerError::PendingRequest,
                success: false,
            },
            // Password store unavailable, only applicable to first-party requests.
            TestCase {
                error: CredentialManagerError::PasswordStoreUnavailable,
                success: false,
            },
            // Unknown error.
            TestCase {
                error: CredentialManagerError::Unknown,
                success: false,
            },
        ];

        for test_case in test_cases {
            histograms_reset();
            log_cumulative_get_credentials_metrics(test_case.error);
            assert_eq!(
                vec![i64::from(test_case.success)],
                histograms().samples("PasswordManager.CredentialRequest.Get.Success")
            );
        }
    }

    #[test]
    fn test_log_save_ui_dismissal_reason_with_saving_blocked_error() {
        log_save_ui_dismissal_reason(
            UIDismissalReason::ClickedAccept,
            None,
            false,
            Some(ActionableError::TrustedVaultKeyNeeded),
        );
        log_save_ui_dismissal_reason(
            UIDismissalReason::ClickedAccept,
            None,
            false,
            Some(ActionableError::SignInNeeded),
        );
        log_save_ui_dismissal_reason(
            UIDismissalReason::ClickedAccept,
            None,
            false,
            Some(ActionableError::NeedsPassphrase),
        );

        let accept = UIDismissalReason::ClickedAccept as i64;
        assert_eq!(
            vec![accept],
            histograms().samples("PasswordManager.SaveUIDismissalReason.TrustedVaultError")
        );
        assert_eq!(
            vec![accept],
            histograms().samples("PasswordManager.SaveUIDismissalReason.PendingSignInError")
        );
        assert_eq!(
            vec![accept],
            histograms().samples("PasswordManager.SaveUIDismissalReason.PassphraseRequiredError")
        );
        assert_eq!(3, count("PasswordManager.SaveUIDismissalReason", accept));
    }

    #[test]
    fn test_log_save_with_trusted_vault_error_outcome() {
        use SaveWithTrustedVaultErrorOutcome as O;
        for outcome in [
            O::SavedSuccessfully,
            O::MessageTimedOut,
            O::UserDismissedPrompt,
            O::DeviceLockCanceled,
            O::NewStoreError,
            O::NeverForThisSite,
            O::KeyRetrievalFailedOrCanceled,
            O::TabDestroyed,
        ] {
            log_save_with_trusted_vault_error_outcome(outcome);
        }

        for outcome in [
            O::SavedSuccessfully,
            O::MessageTimedOut,
            O::UserDismissedPrompt,
            O::DeviceLockCanceled,
            O::NewStoreError,
            O::NeverForThisSite,
            O::KeyRetrievalFailedOrCanceled,
            O::TabDestroyed,
        ] {
            assert_eq!(
                1,
                count(
                    "PasswordManager.SaveWithTrustedVaultError.Outcome",
                    outcome as i64
                )
            );
        }
        assert_eq!(
            8,
            total("PasswordManager.SaveWithTrustedVaultError.Outcome")
        );
    }

    #[test]
    fn test_log_save_with_custom_passphrase_error_outcome() {
        use SaveWithTrustedVaultErrorOutcome as O;
        let outcomes = [
            O::SavedSuccessfully,
            O::MessageTimedOut,
            O::UserDismissedPrompt,
            O::DeviceLockCanceled,
            O::NewStoreError,
            O::NeverForThisSite,
            O::KeyRetrievalFailedOrCanceled,
            O::TabDestroyed,
            O::ErrorResolutionAbandoned,
        ];
        for outcome in outcomes {
            log_save_with_custom_passphrase_error_outcome(outcome);
        }

        for outcome in outcomes {
            assert_eq!(
                1,
                count(
                    "PasswordManager.SaveWithCustomPassphraseError.Outcome",
                    outcome as i64
                )
            );
        }
        assert_eq!(
            9,
            total("PasswordManager.SaveWithCustomPassphraseError.Outcome")
        );
        assert_eq!(
            0,
            total("PasswordManager.SaveWithTrustedVaultError.Outcome")
        );
    }

    /// `kUnlockTrustedVault` logs the dropdown, off-the-record and action metrics.
    #[test]
    fn test_log_password_suggestion_selected_unlock_trusted_vault() {
        log_password_suggestion_selected(PasswordDropdownSelectedOption::UnlockTrustedVault, false);

        assert_eq!(
            vec![PasswordDropdownSelectedOption::UnlockTrustedVault as i64],
            histograms().samples("PasswordManager.PasswordDropdownItemSelected")
        );
        assert_eq!(
            vec![0],
            histograms().samples("PasswordManager.ItemSelected.OffTheRecord")
        );
        assert_eq!(
            1,
            user_actions()
                .iter()
                .filter(
                    |action| action.as_str() == "PasswordManager.PasswordDropdownSelected.Others"
                )
                .count()
        );
    }
}
