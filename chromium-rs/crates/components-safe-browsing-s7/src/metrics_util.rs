// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/password_protection/metrics_util.{h,cc}`.
//!
//! The C++ calls `base::UmaHistogram*` directly. Here each function records its
//! samples to the [`histograms`](crate::histograms) of the current thread. Booleans
//! are recorded as 0 or 1, enums as their numeric value, and times in
//! milliseconds.

use crate::histograms::histograms;
use chromium_base::time::TimeTicks;
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    LoginReputationClientRequest_PasswordReuseEvent_ReusedPasswordAccountType,
    LoginReputationClientRequest_PasswordReuseEvent_ReusedPasswordAccountType_AccountType,
    LoginReputationClientRequest_TriggerType, LoginReputationClientResponse_VerdictType,
};
use components_safe_browsing_s2::utils::record_http_response_or_error_code;
use net_http_s1::http_status_code::HttpStatusCode;

/// `ReusedPasswordAccountType`.
pub type ReusedPasswordAccountType =
    LoginReputationClientRequest_PasswordReuseEvent_ReusedPasswordAccountType;

/// The account type inside a [`ReusedPasswordAccountType`].
pub type AccountType =
    LoginReputationClientRequest_PasswordReuseEvent_ReusedPasswordAccountType_AccountType;

/// `VerdictType`.
pub type VerdictType = LoginReputationClientResponse_VerdictType;

/// `LoginReputationClientRequest::TriggerType`.
pub type TriggerType = LoginReputationClientRequest_TriggerType;

// UMA metrics.

pub const ANY_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.AnyPasswordEntry";
pub const ANY_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.AnyPasswordEntry";
pub const ENTERPRISE_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.NonGaiaEnterprisePasswordEntry";
pub const ENTERPRISE_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.NonGaiaEnterprisePasswordEntry";
pub const ENTERPRISE_PASSWORD_PAGE_INFO_HISTOGRAM: &str =
    "PasswordProtection.PageInfoAction.NonGaiaEnterprisePasswordEntry";
pub const ENTERPRISE_PASSWORD_INTERSTITIAL_HISTOGRAM: &str =
    "PasswordProtection.InterstitialAction.NonGaiaEnterprisePasswordEntry";
pub const ENTERPRISE_PASSWORD_WARNING_DIALOG_HISTOGRAM: &str =
    "PasswordProtection.ModalWarningDialogAction.NonGaiaEnterprisePasswordEntry";
pub const GMAIL_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.GmailSyncPasswordEntry";
pub const GMAIL_NON_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.GmailNonSyncPasswordEntry";
pub const GSUITE_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.GSuiteSyncPasswordEntry";
pub const GSUITE_NON_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.GSuiteNonSyncPasswordEntry";
const SAVED_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.SavedPasswordEntry";
const UNKNOWN_PRIMARY_ACCOUNT_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.UnknownPrimaryPasswordEntry";
const UNKNOWN_NON_PRIMARY_ACCOUNT_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.UnknownNonPrimaryPasswordEntry";
pub const GSUITE_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.GSuiteSyncPasswordEntry";
pub const GSUITE_NON_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.GSuiteNonSyncPasswordEntry";
pub const GMAIL_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.GmailSyncPasswordEntry";
pub const GMAIL_NON_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.GmailNonSyncPasswordEntry";
const SAVED_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.SavedPasswordEntry";
pub const GMAIL_NON_SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM: &str =
    "PasswordProtection.InterstitialAction.GmailNonSyncPasswordEntry";
pub const GMAIL_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM: &str =
    "PasswordProtection.PageInfoAction.GmailSyncPasswordEntry";
pub const GMAIL_NON_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM: &str =
    "PasswordProtection.PageInfoAction.GmailNonSyncPasswordEntry";
pub const SAVED_PASSWORD_PAGE_INFO_HISTOGRAM: &str =
    "PasswordProtection.PageInfoAction.SavedPasswordEntry";
pub const GMAIL_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM: &str =
    "PasswordProtection.ModalWarningDialogAction.GmailSyncPasswordEntry";
pub const GMAIL_NON_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM: &str =
    "PasswordProtection.ModalWarningDialogAction.GmailNonSyncPasswordEntry";
pub const NON_SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM: &str =
    "PasswordProtection.InterstitialAction.NonSyncPasswordEntry";
pub const NON_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM: &str =
    "PasswordProtection.PageInfoAction.NonSyncPasswordEntry";
pub const GSUITE_SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM: &str =
    "PasswordProtection.InterstitialAction.GSuiteSyncPasswordEntry";
pub const GSUITE_NON_SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM: &str =
    "PasswordProtection.InterstitialAction.GSuiteNonSyncPasswordEntry";
pub const GSUITE_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM: &str =
    "PasswordProtection.PageInfoAction.GSuiteSyncPasswordEntry";
pub const GSUITE_NON_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM: &str =
    "PasswordProtection.PageInfoAction.GSuiteNonSyncPasswordEntry";
pub const GSUITE_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM: &str =
    "PasswordProtection.ModalWarningDialogAction.GSuiteSyncPasswordEntry";
pub const GSUITE_NON_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM: &str =
    "PasswordProtection.ModalWarningDialogAction.GSuiteNonSyncPasswordEntry";
const SAVED_PASSWORD_WARNING_DIALOG_HISTOGRAM: &str =
    "PasswordProtection.ModalWarningDialogAction.SavedPasswordEntry";
const NON_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM: &str =
    "PasswordProtection.ModalWarningDialogAction.NonSyncPasswordEntry";
pub const PASSWORD_ON_FOCUS_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.PasswordFieldOnFocus";
pub const PASSWORD_ON_FOCUS_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.PasswordFieldOnFocus";
pub const ONE_TIME_PASSWORD_FIELD_DETECTED_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.OneTimePasswordFieldDetected";
pub const ONE_TIME_PASSWORD_FIELD_DETECTED_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.OneTimePasswordFieldDetected";
pub const NON_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.NonSyncPasswordEntry";
pub const SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM: &str =
    "PasswordProtection.RequestOutcome.SyncPasswordEntry";
pub const SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.SyncPasswordEntry";
pub const NON_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM: &str =
    "PasswordProtection.Verdict.NonSyncPasswordEntry";
pub const SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM: &str =
    "PasswordProtection.InterstitialAction.SyncPasswordEntry";
pub const SYNC_PASSWORD_PAGE_INFO_HISTOGRAM: &str =
    "PasswordProtection.PageInfoAction.SyncPasswordEntry";
pub const SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM: &str =
    "PasswordProtection.ModalWarningDialogAction.SyncPasswordEntry";
pub const ENTERPRISE_PASSWORD_ALERT_HISTOGRAM: &str =
    "PasswordProtection.PasswordAlertModeOutcome.NonGaiaEnterprisePasswordEntry";
pub const GSUITE_SYNC_PASSWORD_ALERT_HISTOGRAM: &str =
    "PasswordProtection.PasswordAlertModeOutcome.GSuiteSyncPasswordEntry";
pub const GSUITE_NON_SYNC_PASSWORD_ALERT_HISTOGRAM: &str =
    "PasswordProtection.PasswordAlertModeOutcome.GSuiteNonSyncPasswordEntry";
pub const PASSWORD_ON_FOCUS_REQUEST_WITH_TOKEN_HISTOGRAM: &str =
    "PasswordProtection.RequestWithToken.PasswordFieldOnFocus";
pub const ANY_PASSWORD_ENTRY_REQUEST_WITH_TOKEN_HISTOGRAM: &str =
    "PasswordProtection.RequestWithToken.AnyPasswordEntry";
pub const REUSED_PASSWORD_ACCOUNT_TYPE_HISTOGRAM: &str =
    "PasswordProtection.ReusedPasswordAccountType";

/// The outcome of the request. These values are used for UMA.
/// DO NOT CHANGE THE ORDERING OF THESE VALUES.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RequestOutcome {
    /// Request outcome unknown.
    Unknown = 0,
    /// Request successfully sent.
    Succeeded = 1,
    /// Request canceled.
    Canceled = 2,
    /// Request timeout.
    TimedOut = 3,
    /// No request sent because URL matches allowlist.
    MatchedAllowlist = 4,
    /// No request sent because response already cached.
    ResponseAlreadyCached = 5,
    DeprecatedNoExtendedReporting = 6,
    /// No request sent because user is in incognito mode.
    DisabledDueToIncognito = 7,
    /// No request sent because request is malformed.
    RequestMalformed = 8,
    /// Net error.
    FetchFailed = 9,
    /// Response received but malformed.
    ResponseMalformed = 10,
    /// No request sent since password protection service is no longer available.
    ServiceDestroyed = 11,
    /// No request sent because pinging feature is disable.
    DisabledDueToFeatureDisabled = 12,
    /// No request sent because the user is not extended reporting or enhanced
    /// protection user.
    DisabledDueToUserPopulation = 13,
    /// No request sent because the reputation of the URL is not computable.
    UrlNotValidForReputationComputing = 14,
    /// No request sent because URL matches enterprise allowlist.
    MatchedEnterpriseAllowlist = 15,
    /// No request sent because URL matches enterprise change password URL.
    MatchedEnterpriseChangePasswordUrl = 16,
    /// No request sent because URL matches enterprise login URL.
    MatchedEnterpriseLoginUrl = 17,
    /// No request sent if the admin configures password protection to
    /// warn on ALL password reuses (rather than just phishing sites).
    PasswordAlertMode = 18,
    /// No request sent if the admin turns off password protection.
    TurnedOffByAdmin = 19,
    /// No request sent because Safe Browsing is disabled.
    SafeBrowsingDisabled = 20,
    /// No request sent because user is not signed-in.
    UserNotSignedIn = 21,
    /// The country is excluded from sending pings.
    ExcludedCountry = 22,
}

impl RequestOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ExcludedCountry;
}

/// Enum values indicates if a password protection warning is shown or
/// represents user's action on warnings. These values are used for UMA.
/// DO NOT CHANGE THE ORDERING OF THESE VALUES.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum WarningAction {
    /// Warning shows up.
    Shown = 0,
    /// User clicks on "Change Password" button.
    ChangePassword = 1,
    /// User clicks on "Ignore" button.
    IgnoreWarning = 2,
    /// Dialog closed in reaction to change of user state.
    Close = 3,
    /// User explicitly mark the site as legitimate.
    MarkAsLegitimate = 4,
}

impl WarningAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MarkAsLegitimate;
}

/// Type of password protection warning UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum WarningUiType {
    NotUsed = 0,
    /// Page in bubble.
    PageInfo = 1,
    /// Modal warning dialog.
    ModalDialog = 2,
    /// chrome://reset-password interstitial.
    Interstitial = 3,
}

/// Enum values indicate the account type and syncing state for the reused
/// password. These values are used for UMA.
/// DO NOT CHANGE THE ORDERING OF THESE VALUES.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AccountTypeWithSyncState {
    Unknown = 0,
    /// Gaia-Enterprise account.
    GSuite = 1,
    /// Gaia-Consumer account.
    Gmail = 2,
    /// Non-Gaia-Enterprise account.
    NonGaiaEnterprise = 3,
    /// Arbitrary account the Password Manager knows about.
    SavedPassword = 4,
    /// Gaia-Enterprise account with syncing enabled.
    GSuiteSyncing = 5,
    /// Gaia-Consumer account with syncing enabled.
    GmailSyncing = 6,
}

impl AccountTypeWithSyncState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::GmailSyncing;
}

/// Logs whether an access_token was sent or not, for the appropriate
/// `trigger_type` metric.
pub fn log_password_protection_request_token_histogram(
    trigger_type: TriggerType,
    has_access_token: bool,
) {
    let name = if trigger_type == TriggerType::UNFAMILIAR_LOGIN_PAGE {
        PASSWORD_ON_FOCUS_REQUEST_WITH_TOKEN_HISTOGRAM
    } else {
        ANY_PASSWORD_ENTRY_REQUEST_WITH_TOKEN_HISTOGRAM
    };
    histograms().record(name, i64::from(has_access_token));
}

/// Logs the `outcome` to several UMA metrics, depending on the value
/// of `password_account_type`.
pub fn log_password_entry_request_outcome(
    outcome: RequestOutcome,
    password_account_type: &ReusedPasswordAccountType,
) {
    let histograms = histograms();
    let sample = outcome as i64;
    histograms.record(ANY_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM, sample);

    let account_type = password_account_type.account_type();
    let is_gsuite_user = account_type == AccountType::GSUITE;
    let is_gmail_user = account_type == AccountType::GMAIL;
    let is_primary_account_password = password_account_type.is_account_syncing();
    if is_primary_account_password {
        histograms.record(
            if is_gsuite_user {
                GSUITE_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM
            } else {
                GMAIL_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM
            },
            sample,
        );
        histograms.record(SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM, sample);
    } else if account_type == AccountType::NON_GAIA_ENTERPRISE {
        histograms.record(ENTERPRISE_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM, sample);
    } else if account_type == AccountType::SAVED_PASSWORD {
        histograms.record(SAVED_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM, sample);
    } else if is_gsuite_user || is_gmail_user {
        histograms.record(
            if is_gsuite_user {
                GSUITE_NON_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM
            } else {
                GMAIL_NON_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM
            },
            sample,
        );
        histograms.record(NON_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM, sample);
    }
}

/// Logs the `outcome` to several UMA metrics for password on focus pings.
pub fn log_password_on_focus_request_outcome(outcome: RequestOutcome) {
    histograms().record(PASSWORD_ON_FOCUS_REQUEST_OUTCOME_HISTOGRAM, outcome as i64);
}

/// Logs the `outcome` to UMA for when a one time password field is detected.
pub fn log_one_time_password_field_detected_request_outcome(outcome: RequestOutcome) {
    histograms().record(
        ONE_TIME_PASSWORD_FIELD_DETECTED_REQUEST_OUTCOME_HISTOGRAM,
        outcome as i64,
    );
}

/// Logs the `outcome` to several UMA metrics for password alert mode.
///
/// # Panics
///
/// In debug builds, panics when the account is a Gmail account (`DCHECK_NE`).
pub fn log_password_alert_mode_outcome(
    outcome: RequestOutcome,
    password_account_type: &ReusedPasswordAccountType,
) {
    debug_assert_ne!(password_account_type.account_type(), AccountType::GMAIL);
    let histograms = histograms();
    let sample = outcome as i64;
    if password_account_type.account_type() == AccountType::NON_GAIA_ENTERPRISE {
        histograms.record(ENTERPRISE_PASSWORD_ALERT_HISTOGRAM, sample);
    } else if password_account_type.is_account_syncing() {
        histograms.record(GSUITE_SYNC_PASSWORD_ALERT_HISTOGRAM, sample);
    } else {
        histograms.record(GSUITE_NON_SYNC_PASSWORD_ALERT_HISTOGRAM, sample);
    }
}

/// Logs `reason` for why there's no ping sent out.
///
/// # Panics
///
/// In debug builds, panics when `trigger_type` is not one of the three trigger
/// types that can have no ping (`DCHECK`).
pub fn log_no_pinging_reason(
    trigger_type: TriggerType,
    reason: RequestOutcome,
    password_account_type: &ReusedPasswordAccountType,
) {
    debug_assert!(
        trigger_type == TriggerType::UNFAMILIAR_LOGIN_PAGE
            || trigger_type == TriggerType::PASSWORD_REUSE_EVENT
            || trigger_type == TriggerType::ONE_TIME_PASSWORD_FIELD_DETECTED
    );
    if trigger_type == TriggerType::UNFAMILIAR_LOGIN_PAGE {
        histograms().record(PASSWORD_ON_FOCUS_REQUEST_OUTCOME_HISTOGRAM, reason as i64);
    } else if trigger_type == TriggerType::ONE_TIME_PASSWORD_FIELD_DETECTED {
        histograms().record(
            ONE_TIME_PASSWORD_FIELD_DETECTED_REQUEST_OUTCOME_HISTOGRAM,
            reason as i64,
        );
    } else {
        log_password_entry_request_outcome(reason, password_account_type);
    }
}

/// Logs password protection verdict based on `trigger_type`
/// and `password_account_type`.
///
/// # Panics
///
/// Panics when `trigger_type` is none of the three trigger types that request
/// a verdict (`NOTREACHED`).
pub fn log_password_protection_verdict(
    trigger_type: TriggerType,
    password_account_type: &ReusedPasswordAccountType,
    verdict_type: VerdictType,
) {
    let histograms = histograms();
    let sample = i64::from(verdict_type.0);
    let account_type = password_account_type.account_type();
    let is_gsuite_user = account_type == AccountType::GSUITE;
    let is_gmail_user = account_type == AccountType::GMAIL;
    let is_account_syncing = password_account_type.is_account_syncing();

    match trigger_type {
        TriggerType::UNFAMILIAR_LOGIN_PAGE => {
            histograms.record(PASSWORD_ON_FOCUS_VERDICT_HISTOGRAM, sample);
        }
        TriggerType::PASSWORD_REUSE_EVENT => {
            histograms.record(ANY_PASSWORD_ENTRY_VERDICT_HISTOGRAM, sample);
            if is_account_syncing {
                if account_type == AccountType::UNKNOWN {
                    histograms.record(
                        UNKNOWN_PRIMARY_ACCOUNT_PASSWORD_ENTRY_VERDICT_HISTOGRAM,
                        sample,
                    );
                }
                histograms.record(SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM, sample);
            } else if is_gsuite_user || is_gmail_user {
                histograms.record(NON_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM, sample);
            }
            if is_gsuite_user {
                if is_account_syncing {
                    histograms.record(GSUITE_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM, sample);
                } else {
                    histograms.record(GSUITE_NON_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM, sample);
                }
            } else if is_gmail_user {
                if is_account_syncing {
                    histograms.record(GMAIL_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM, sample);
                } else {
                    histograms.record(GMAIL_NON_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM, sample);
                }
            } else if account_type == AccountType::NON_GAIA_ENTERPRISE {
                histograms.record(ENTERPRISE_PASSWORD_ENTRY_VERDICT_HISTOGRAM, sample);
            } else if account_type == AccountType::SAVED_PASSWORD {
                histograms.record(SAVED_PASSWORD_ENTRY_VERDICT_HISTOGRAM, sample);
            } else {
                histograms.record(
                    UNKNOWN_NON_PRIMARY_ACCOUNT_PASSWORD_ENTRY_VERDICT_HISTOGRAM,
                    sample,
                );
            }
        }
        TriggerType::ONE_TIME_PASSWORD_FIELD_DETECTED => {
            histograms.record(ONE_TIME_PASSWORD_FIELD_DETECTED_VERDICT_HISTOGRAM, sample);
        }
        _ => unreachable!("NOTREACHED: no verdict is logged for this trigger type"),
    }
}

/// Logs the network response and duration of a password protection ping.
///
/// The C++ reads `base::TimeTicks::Now()` itself. Here the current time is
/// passed as `now`.
pub fn log_password_protection_network_response_and_duration(
    response_code: i32,
    net_error: i32,
    request_start_time: TimeTicks,
    now: TimeTicks,
) {
    let histograms = histograms();
    record_http_response_or_error_code(
        &histograms,
        "PasswordProtection.PasswordProtectionResponseOrErrorCode",
        net_error,
        response_code,
    );
    if response_code == HttpStatusCode::HTTP_OK.0 {
        histograms.record(
            "PasswordProtection.RequestNetworkDuration",
            (now - request_start_time).in_millis(),
        );
    }
}

/// Logs when a sample ping of allowlist URLs is sent to Safe Browsing.
pub fn log_password_protection_sample_report_sent() {
    histograms().record("PasswordProtection.SampleReportSent", 1);
}

/// Records user action on warnings to corresponding UMA histograms.
///
/// # Panics
///
/// Panics when `ui_type` is [`WarningUiType::NotUsed`] (`NOTREACHED`).
pub fn log_warning_action(
    ui_type: WarningUiType,
    action: WarningAction,
    password_account_type: &ReusedPasswordAccountType,
) {
    // `password_type` can be unknown if user directly navigates to
    // chrome://reset-password page. In this case, do not record user action.
    let account_type = password_account_type.account_type();
    if account_type == AccountType::UNKNOWN && ui_type == WarningUiType::Interstitial {
        return;
    }

    let histograms = histograms();
    let sample = action as i64;
    let is_gsuite_user = account_type == AccountType::GSUITE;
    let is_primary_account_password = password_account_type.is_account_syncing();
    match ui_type {
        WarningUiType::PageInfo => {
            if is_primary_account_password {
                histograms.record(SYNC_PASSWORD_PAGE_INFO_HISTOGRAM, sample);
                if is_gsuite_user {
                    histograms.record(GSUITE_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM, sample);
                } else {
                    histograms.record(GMAIL_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM, sample);
                }
            } else if account_type == AccountType::NON_GAIA_ENTERPRISE {
                histograms.record(ENTERPRISE_PASSWORD_PAGE_INFO_HISTOGRAM, sample);
            } else if account_type == AccountType::SAVED_PASSWORD {
                histograms.record(SAVED_PASSWORD_PAGE_INFO_HISTOGRAM, sample);
            } else {
                histograms.record(NON_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM, sample);
                if is_gsuite_user {
                    histograms.record(GSUITE_NON_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM, sample);
                } else {
                    histograms.record(GMAIL_NON_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM, sample);
                }
            }
        }
        WarningUiType::ModalDialog => {
            if is_primary_account_password {
                histograms.record(SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM, sample);
                if is_gsuite_user {
                    histograms.record(GSUITE_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM, sample);
                } else {
                    histograms.record(GMAIL_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM, sample);
                }
            } else if account_type == AccountType::NON_GAIA_ENTERPRISE {
                histograms.record(ENTERPRISE_PASSWORD_WARNING_DIALOG_HISTOGRAM, sample);
            } else if account_type == AccountType::SAVED_PASSWORD {
                histograms.record(SAVED_PASSWORD_WARNING_DIALOG_HISTOGRAM, sample);
            } else {
                histograms.record(NON_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM, sample);
                if is_gsuite_user {
                    histograms.record(GSUITE_NON_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM, sample);
                } else {
                    histograms.record(GMAIL_NON_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM, sample);
                }
            }
        }
        WarningUiType::Interstitial => {
            if is_primary_account_password {
                histograms.record(SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM, sample);
                if is_gsuite_user {
                    histograms.record(GSUITE_SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM, sample);
                }
            } else if account_type == AccountType::NON_GAIA_ENTERPRISE {
                histograms.record(ENTERPRISE_PASSWORD_INTERSTITIAL_HISTOGRAM, sample);
            } else {
                histograms.record(NON_SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM, sample);
                if is_gsuite_user {
                    histograms.record(GSUITE_NON_SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM, sample);
                } else {
                    histograms.record(GMAIL_NON_SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM, sample);
                }
            }
        }
        WarningUiType::NotUsed => unreachable!("NOTREACHED: the warning UI type is not used"),
    }
}

/// Logs the interval between when the modal warning is constructed and when it
/// is destructed.
///
/// The C++ reads `base::TimeTicks::Now()` itself. Here the current time is
/// passed as `now`.
pub fn log_modal_warning_dialog_lifetime(modal_construction_start_time: TimeTicks, now: TimeTicks) {
    histograms().record(
        "PasswordProtection.ModalWarningDialogLifetime",
        (now - modal_construction_start_time).in_millis(),
    );
}

/// Logs the account type and syncing state for the reused password.
///
/// # Panics
///
/// Panics when the account type is not one of the five known types (`NOTREACHED`).
pub fn log_reused_password_account_type(password_account_type: &ReusedPasswordAccountType) {
    let syncing = password_account_type.is_account_syncing();
    let state = match password_account_type.account_type() {
        AccountType::UNKNOWN => AccountTypeWithSyncState::Unknown,
        AccountType::GSUITE => {
            if syncing {
                AccountTypeWithSyncState::GSuiteSyncing
            } else {
                AccountTypeWithSyncState::GSuite
            }
        }
        AccountType::GMAIL => {
            if syncing {
                AccountTypeWithSyncState::GmailSyncing
            } else {
                AccountTypeWithSyncState::Gmail
            }
        }
        AccountType::NON_GAIA_ENTERPRISE => AccountTypeWithSyncState::NonGaiaEnterprise,
        AccountType::SAVED_PASSWORD => AccountTypeWithSyncState::SavedPassword,
        _ => unreachable!("NOTREACHED: unknown account type"),
    };
    histograms().record(REUSED_PASSWORD_ACCOUNT_TYPE_HISTOGRAM, state as i64);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    fn account(account_type: AccountType, syncing: bool) -> ReusedPasswordAccountType {
        ReusedPasswordAccountType {
            is_account_syncing: Some(syncing),
            account_type: Some(account_type),
            ..Default::default()
        }
    }

    fn verdict(value: i32) -> VerdictType {
        chromium_proto::components::safe_browsing::core::common::proto::csd::LoginReputationClientResponse_VerdictType(value)
    }

    #[test]
    fn token_histogram_depends_on_trigger() {
        let histograms = histograms();
        log_password_protection_request_token_histogram(TriggerType::UNFAMILIAR_LOGIN_PAGE, true);
        log_password_protection_request_token_histogram(TriggerType::PASSWORD_REUSE_EVENT, false);
        assert_eq!(
            histograms.samples(PASSWORD_ON_FOCUS_REQUEST_WITH_TOKEN_HISTOGRAM),
            vec![1]
        );
        assert_eq!(
            histograms.samples(ANY_PASSWORD_ENTRY_REQUEST_WITH_TOKEN_HISTOGRAM),
            vec![0]
        );
    }

    #[test]
    fn entry_outcome_for_syncing_gsuite_account() {
        let histograms = histograms();
        log_password_entry_request_outcome(
            RequestOutcome::Succeeded,
            &account(AccountType::GSUITE, true),
        );
        assert_eq!(
            histograms.samples(ANY_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM),
            vec![1]
        );
        assert_eq!(
            histograms.samples(GSUITE_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM),
            vec![1]
        );
        assert_eq!(
            histograms.samples(SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM),
            vec![1]
        );
        assert_eq!(
            histograms.total(GMAIL_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM),
            0
        );
    }

    #[test]
    fn entry_outcome_for_unknown_account_only_records_any_entry() {
        let histograms = histograms();
        log_password_entry_request_outcome(
            RequestOutcome::TimedOut,
            &account(AccountType::UNKNOWN, false),
        );
        assert_eq!(
            histograms.samples(ANY_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM),
            vec![3]
        );
        assert_eq!(
            histograms.total(NON_SYNC_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM),
            0
        );
        assert_eq!(
            histograms.total(SAVED_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM),
            0
        );
    }

    #[test]
    fn no_pinging_reason_for_password_reuse_uses_entry_outcome() {
        let histograms = histograms();
        log_no_pinging_reason(
            TriggerType::PASSWORD_REUSE_EVENT,
            RequestOutcome::TurnedOffByAdmin,
            &account(AccountType::SAVED_PASSWORD, false),
        );
        assert_eq!(
            histograms.samples(SAVED_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM),
            vec![19]
        );
        assert_eq!(
            histograms.samples(ANY_PASSWORD_ENTRY_REQUEST_OUTCOME_HISTOGRAM),
            vec![19]
        );
    }

    #[test]
    fn verdict_for_non_gaia_enterprise_account() {
        let histograms = histograms();
        log_password_protection_verdict(
            TriggerType::PASSWORD_REUSE_EVENT,
            &account(AccountType::NON_GAIA_ENTERPRISE, false),
            verdict(3),
        );
        assert_eq!(
            histograms.samples(ANY_PASSWORD_ENTRY_VERDICT_HISTOGRAM),
            vec![3]
        );
        assert_eq!(
            histograms.samples(ENTERPRISE_PASSWORD_ENTRY_VERDICT_HISTOGRAM),
            vec![3]
        );
        assert_eq!(
            histograms.total(NON_SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM),
            0
        );
    }

    #[test]
    fn verdict_for_unknown_primary_account_records_unknown_and_sync() {
        let histograms = histograms();
        log_password_protection_verdict(
            TriggerType::PASSWORD_REUSE_EVENT,
            &account(AccountType::UNKNOWN, true),
            verdict(1),
        );
        assert_eq!(
            histograms.samples(UNKNOWN_PRIMARY_ACCOUNT_PASSWORD_ENTRY_VERDICT_HISTOGRAM),
            vec![1]
        );
        assert_eq!(
            histograms.samples(SYNC_PASSWORD_ENTRY_VERDICT_HISTOGRAM),
            vec![1]
        );
        assert_eq!(
            histograms.samples(UNKNOWN_NON_PRIMARY_ACCOUNT_PASSWORD_ENTRY_VERDICT_HISTOGRAM),
            vec![1]
        );
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn verdict_for_other_trigger_panics() {
        log_password_protection_verdict(
            TriggerType::TRIGGER_TYPE_UNSPECIFIED,
            &account(AccountType::GMAIL, false),
            verdict(1),
        );
    }

    #[test]
    fn network_duration_only_for_http_ok() {
        let histograms = histograms();
        let start = TimeTicks::from_origin(TimeDelta::from_millis(1_000));
        let now = TimeTicks::from_origin(TimeDelta::from_millis(1_150));
        log_password_protection_network_response_and_duration(200, 0, start, now);
        assert_eq!(
            histograms.samples("PasswordProtection.RequestNetworkDuration"),
            vec![150]
        );
        assert_eq!(
            histograms.samples("PasswordProtection.PasswordProtectionResponseOrErrorCode"),
            vec![200]
        );

        log_password_protection_network_response_and_duration(500, 0, start, now);
        assert_eq!(
            histograms.total("PasswordProtection.RequestNetworkDuration"),
            1
        );
        assert_eq!(
            histograms.samples("PasswordProtection.PasswordProtectionResponseOrErrorCode"),
            vec![200, 500]
        );
    }

    #[test]
    fn network_error_is_recorded_when_there_is_no_response() {
        let histograms = histograms();
        let start = TimeTicks::default();
        log_password_protection_network_response_and_duration(0, -7, start, start);
        assert_eq!(
            histograms.samples("PasswordProtection.PasswordProtectionResponseOrErrorCode"),
            vec![-7]
        );
        assert_eq!(
            histograms.total("PasswordProtection.RequestNetworkDuration"),
            0
        );
    }

    #[test]
    fn sample_report_and_lifetime() {
        let histograms = histograms();
        log_password_protection_sample_report_sent();
        assert_eq!(
            histograms.samples("PasswordProtection.SampleReportSent"),
            vec![1]
        );

        let start = TimeTicks::from_origin(TimeDelta::from_millis(10));
        let now = TimeTicks::from_origin(TimeDelta::from_millis(2_010));
        log_modal_warning_dialog_lifetime(start, now);
        assert_eq!(
            histograms.samples("PasswordProtection.ModalWarningDialogLifetime"),
            vec![2_000]
        );
    }

    #[test]
    fn interstitial_for_unknown_account_is_not_recorded() {
        let histograms = histograms();
        log_warning_action(
            WarningUiType::Interstitial,
            WarningAction::Shown,
            &account(AccountType::UNKNOWN, false),
        );
        assert_eq!(
            histograms.total(NON_SYNC_PASSWORD_INTERSTITIAL_HISTOGRAM),
            0
        );
    }

    #[test]
    fn page_info_for_gmail_sync_account() {
        let histograms = histograms();
        log_warning_action(
            WarningUiType::PageInfo,
            WarningAction::ChangePassword,
            &account(AccountType::GMAIL, true),
        );
        assert_eq!(
            histograms.samples(SYNC_PASSWORD_PAGE_INFO_HISTOGRAM),
            vec![1]
        );
        assert_eq!(
            histograms.samples(GMAIL_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM),
            vec![1]
        );
        assert_eq!(
            histograms.total(GSUITE_SYNC_PASSWORD_PAGE_INFO_HISTOGRAM),
            0
        );
    }

    #[test]
    fn modal_dialog_for_saved_password() {
        let histograms = histograms();
        log_warning_action(
            WarningUiType::ModalDialog,
            WarningAction::IgnoreWarning,
            &account(AccountType::SAVED_PASSWORD, false),
        );
        assert_eq!(
            histograms.samples(SAVED_PASSWORD_WARNING_DIALOG_HISTOGRAM),
            vec![2]
        );
        assert_eq!(
            histograms.total(NON_SYNC_PASSWORD_WARNING_DIALOG_HISTOGRAM),
            0
        );
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn warning_action_for_not_used_panics() {
        log_warning_action(
            WarningUiType::NotUsed,
            WarningAction::Shown,
            &account(AccountType::GMAIL, false),
        );
    }

    #[test]
    fn reused_account_type_with_sync_state() {
        let histograms = histograms();
        log_reused_password_account_type(&account(AccountType::GMAIL, true));
        log_reused_password_account_type(&account(AccountType::GSUITE, false));
        log_reused_password_account_type(&account(AccountType::UNKNOWN, true));
        assert_eq!(
            histograms.samples(REUSED_PASSWORD_ACCOUNT_TYPE_HISTOGRAM),
            vec![6, 1, 0]
        );
    }

    #[test]
    fn max_values_match_the_last_entries() {
        assert_eq!(RequestOutcome::MAX_VALUE as i64, 22);
        assert_eq!(WarningAction::MAX_VALUE as i64, 4);
        assert_eq!(AccountTypeWithSyncState::MAX_VALUE as i64, 6);
    }
}
