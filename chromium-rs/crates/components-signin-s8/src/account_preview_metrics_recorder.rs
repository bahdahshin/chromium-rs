// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/core/browser/account_preview_metrics_recorder.{h,cc}`.
//!
//! The C++ class reads `signin::IdentityManager`, `PrefService`,
//! `metrics::ProfileMetricsService` and the global clock. Here the identity
//! manager is the trait [`RecorderIdentityManager`], which the real
//! `IdentityManager` implements, and the clock is a
//! [`chromium_base::time::Clock`]. The feature list is passed in, because the
//! C++ reads `base::FeatureList` globally. The `UmaHistogram*` calls of the
//! per-account allocator go to the `histograms` the caller passes in.
//!
//! The C++ `CHECK`s are `assert`s here, and each function that has one says so
//! in a `# Panics` note.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_metrics_s2::account_preview_data::AccountPreviewData;
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s4::signin::core::browser::account_preview_heuristic::{
    AccountPreviewHeuristicContext, AccountPreviewSelectionReason, AccountPreviewSelectionResult,
    AccountSwitchingSelectionOutcome, AccountSwitchingSelectionResult,
};
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::signin_pref_names::{
    ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF,
    ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF,
    ACCOUNT_PREVIEW_SWITCHING_HEURISTIC_LAST_RECORDED_PREF,
};
use components_signin_s1::tribool::Tribool;
use components_signin_s2::signin_metrics::AccessPoint;
use components_signin_s3::signin_switches::{
    ACCOUNT_PREVIEW_DATA_REDUCED_TYPES, ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS,
};
use components_signin_s5::account_info::CoreAccountInfo;
use components_signin_s6::identity_manager::{IdentityManager, IdentityManagerServices};
use components_sync_base_2::data_type::{data_type_to_histogram_suffix, DataType};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::account_metrics_id_allocator::get_or_allocate_account_metrics_id;
use crate::signin_prefs::SigninPrefs;

/// The accounts of the identity manager that the recorder reads: the account
/// ID, and the managed and child tribools of `AccountInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedAccount {
    pub account_id: CoreAccountId,
    /// `AccountInfo::IsManaged()`.
    pub is_managed: Tribool,
    /// `AccountInfo::IsChildAccount()`.
    pub is_child_account: Tribool,
}

/// The part of `signin::IdentityManager` that the recorder reads.
pub trait RecorderIdentityManager {
    /// `FindExtendedAccountInfoByGaiaId`. `None` when the account is empty,
    /// which is the C++ `AccountInfo::IsEmpty()`.
    fn find_extended_account_info_by_gaia_id(&self, gaia_id: &GaiaId) -> Option<RecordedAccount>;

    /// `GetPrimaryAccountInfo(ConsentLevel::kSignin)`.
    fn primary_account_info(&self) -> CoreAccountInfo;

    /// `HasAccountWithRefreshTokenInPersistentErrorState`.
    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool;
}

impl<S: IdentityManagerServices> RecorderIdentityManager for IdentityManager<S> {
    fn find_extended_account_info_by_gaia_id(&self, gaia_id: &GaiaId) -> Option<RecordedAccount> {
        let info = IdentityManager::find_extended_account_info_by_gaia_id(self, gaia_id);
        if info.is_empty() {
            return None;
        }
        Some(RecordedAccount {
            account_id: info.get_account_id().clone(),
            is_managed: info.is_managed(),
            is_child_account: info.is_child_account(),
        })
    }

    fn primary_account_info(&self) -> CoreAccountInfo {
        IdentityManager::get_primary_account_info(self, ConsentLevel::Signin)
    }

    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        IdentityManager::has_account_with_refresh_token_in_persistent_error_state(self, account_id)
    }
}

/// `AccountPreviewMetricsRecorder::BlessedAccountStatus`: how the new primary
/// account compares to the blessed account. Used as a histogram suffix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlessedAccountStatus {
    BlessedAccount,
    OtherAccountWithBlessedAvailable,
    NoBlessedAccount,
    SingleAccount,
}

/// `AccountPreviewMetricsRecorder::BlessedAccountDailyState`. The values are
/// persisted to logs, and are never renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlessedAccountDailyState {
    SingleAccount = 0,
    NoBlessedAccount = 1,
    BlessedAccount = 2,
    OtherAccountWithBlessedAvailable = 3,
    /// Recorded for SignedIn profiles only, when the switching heuristic would
    /// offer an account switching promo.
    OtherAccountWithSwitchingEligible = 4,
    /// Preview data is missing for a regular account of a multi-account
    /// profile.
    IncompleteData = 5,
    /// Recorded for SignedIn profiles only, when the primary account of a
    /// multi-account profile is in a persistent auth error.
    PrimaryAccountInAuthError = 6,
}

/// `BlessedAccountDailyState::kMaxValue`.
const BLESSED_ACCOUNT_DAILY_STATE_MAX_VALUE: i64 =
    BlessedAccountDailyState::PrimaryAccountInAuthError as i64;

/// `AccountPreviewSelectionReason::kMaxValue`.
const SELECTION_REASON_MAX_VALUE: i64 =
    AccountPreviewSelectionReason::NoSelectionSignedInOnOtherProfile as i64;

/// `AccountSwitchingSelectionOutcome::kMaxValue`.
const SWITCHING_OUTCOME_MAX_VALUE: i64 =
    AccountSwitchingSelectionOutcome::WouldNotShowSecondarySignedInOnOtherProfile as i64;

/// `if (*allocated_account_index >= 5)`: the accounts after the first five are
/// not recorded.
const ACCOUNT_INDEX_LIMIT: i32 = 5;

/// `kAccountPreviewDailyStateMinInterval`, which is slightly under a day, so that
/// a periodic (24h) refresh that completes a bit faster than the previous one
/// still records.
const DAILY_STATE_MIN_INTERVAL_HOURS: i64 = 23;

/// The buckets of `CountScale` in the C++ anonymous namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CountScale {
    K100,
    K1000,
    K10000,
    K100000,
}

/// `GetScaleForDataType`.
fn get_scale_for_data_type(data_type: DataType, features: &FeatureList) -> Option<CountScale> {
    match data_type {
        DataType::Autofill | DataType::Bookmarks => return Some(CountScale::K100000),
        DataType::Extensions => return Some(CountScale::K100),
        DataType::Passwords => return Some(CountScale::K10000),
        DataType::ReadingList => return Some(CountScale::K1000),
        DataType::AutofillWalletMetadata => return Some(CountScale::K100),
        _ => {}
    }

    if !features.is_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS)
        || !ACCOUNT_PREVIEW_DATA_REDUCED_TYPES.get(features)
    {
        match data_type {
            DataType::Apps => return Some(CountScale::K100),
            DataType::AutofillWalletCredential => return Some(CountScale::K100),
            DataType::Preferences => return Some(CountScale::K1000),
            DataType::Sessions => return Some(CountScale::K10000),
            DataType::Themes => return Some(CountScale::K100),
            DataType::DeviceInfo => return Some(CountScale::K1000),
            _ => {}
        }
    }

    None
}

/// `GetBlessedAccountStatusSuffix`.
fn get_blessed_account_status_suffix(status: BlessedAccountStatus) -> &'static str {
    match status {
        BlessedAccountStatus::BlessedAccount => "BlessedAccount",
        BlessedAccountStatus::OtherAccountWithBlessedAvailable => {
            "OtherAccountWithBlessedAvailable"
        }
        BlessedAccountStatus::NoBlessedAccount => "NoBlessedAccount",
        BlessedAccountStatus::SingleAccount => "SingleAccount",
    }
}

/// `ClassifyDailyBlessedAccountState`.
///
/// # Panics
///
/// Panics if `contexts` is empty, as the C++ `CHECK` does.
fn classify_daily_blessed_account_state(
    contexts: &[AccountPreviewHeuristicContext<'_>],
    primary_account: &CoreAccountInfo,
    selection_result: &AccountPreviewSelectionResult,
    switching_result: &AccountSwitchingSelectionResult,
    is_primary_in_auth_error: bool,
) -> BlessedAccountDailyState {
    use BlessedAccountDailyState as State;
    let Some(first) = contexts.first() else {
        panic!("CHECK(!contexts.empty()) failed");
    };
    if contexts.len() == 1 {
        return State::SingleAccount;
    }
    if is_primary_in_auth_error {
        return State::PrimaryAccountInAuthError;
    }
    if contexts
        .iter()
        .any(|context| context.is_regular_account() && context.preview_data.is_none())
    {
        return State::IncompleteData;
    }

    let is_signed_in = !primary_account.is_empty();
    if is_signed_in && switching_result.selected_account.is_some() {
        return State::OtherAccountWithSwitchingEligible;
    }

    let Some(selected) = selection_result.selected_account.as_ref() else {
        return State::NoBlessedAccount;
    };
    if selection_result.selection_reason == AccountPreviewSelectionReason::NonRegularDefault {
        return State::NoBlessedAccount;
    }

    let current_gaia_id = if is_signed_in {
        &primary_account.gaia
    } else {
        &first.gaia_id
    };
    if current_gaia_id == selected {
        State::BlessedAccount
    } else {
        State::OtherAccountWithBlessedAvailable
    }
}

/// `base::Time` of the last recording is recent: the C++ rate limit check.
fn recorded_within(last_recorded: Time, now: Time, min_interval: TimeDelta) -> bool {
    !last_recorded.is_null() && now >= last_recorded && (now - last_recorded) < min_interval
}

/// The `CHECK` of the C++ code: an absent value is a programming error.
///
/// # Panics
///
/// Panics if `value` is `None`.
fn check_present<T>(value: Option<T>, condition: &str) -> T {
    match value {
        Some(value) => value,
        None => panic!("CHECK failed: {condition}"),
    }
}

/// `signin::AccountPreviewMetricsRecorder`: records the metrics of the account
/// preview heuristics.
pub struct AccountPreviewMetricsRecorder<'a, I: RecorderIdentityManager> {
    pref_service: &'a PrefService,
    signin_prefs: SigninPrefs<'a>,
    identity_manager: &'a I,
    profile_metrics_service: &'a ProfileMetricsService,
    features: &'a FeatureList,
    histograms: &'a Histograms,
    clock: &'a dyn Clock,
}

impl<'a, I: RecorderIdentityManager> AccountPreviewMetricsRecorder<'a, I> {
    /// `AccountPreviewMetricsRecorder(pref_service, identity_manager,
    /// profile_metrics_service)`. The C++ constructor takes no feature list, no
    /// histograms and no clock: those are globals there.
    pub fn new(
        pref_service: &'a PrefService,
        identity_manager: &'a I,
        profile_metrics_service: &'a ProfileMetricsService,
        features: &'a FeatureList,
        histograms: &'a Histograms,
        clock: &'a dyn Clock,
    ) -> Self {
        Self {
            pref_service,
            signin_prefs: SigninPrefs::new(pref_service),
            identity_manager,
            profile_metrics_service,
            features,
            histograms,
            clock,
        }
    }

    /// `RecordMetrics`: records the preview data of one account.
    pub fn record_metrics(&self, gaia_id: &GaiaId, data: &AccountPreviewData) {
        let Some(account_info) = self
            .identity_manager
            .find_extended_account_info_by_gaia_id(gaia_id)
        else {
            return;
        };

        let Some(account_index) =
            get_or_allocate_account_metrics_id(&self.signin_prefs, gaia_id, self.histograms)
        else {
            return;
        };
        if account_index >= ACCOUNT_INDEX_LIMIT {
            return;
        }
        let account_suffix = format!(".Account{account_index}");

        let is_primary =
            self.identity_manager.primary_account_info().account_id == account_info.account_id;
        // The HasOtherDevices metric of crbug.com/510760810 is not recorded: the
        // network response parsing that it needs is not in the C++ yet either.

        let prefix = "Signin.SmartAccountSelection.OnSyncPreviewFetched";
        if account_info.is_managed != Tribool::Unknown {
            self.profile_metrics_service.uma_histogram_boolean(
                &format!("{prefix}.IsManaged{account_suffix}"),
                account_info.is_managed == Tribool::True,
            );
        }
        if account_info.is_child_account != Tribool::Unknown {
            self.profile_metrics_service.uma_histogram_boolean(
                &format!("{prefix}.IsSupervised{account_suffix}"),
                account_info.is_child_account == Tribool::True,
            );
        }
        self.profile_metrics_service
            .uma_histogram_boolean(&format!("{prefix}.IsPrimary{account_suffix}"), is_primary);

        for (data_type, count) in &data.counts {
            let Some(scale) = get_scale_for_data_type(*data_type, self.features) else {
                continue;
            };
            let base_name = format!(
                "{prefix}.{}{account_suffix}",
                data_type_to_histogram_suffix(*data_type)
            );
            let sample = i32::try_from(*count).unwrap_or(i32::MAX);
            match scale {
                CountScale::K100 => self
                    .profile_metrics_service
                    .uma_histogram_counts100(&base_name, sample),
                CountScale::K1000 => self
                    .profile_metrics_service
                    .uma_histogram_counts1000(&base_name, sample),
                CountScale::K10000 => self
                    .profile_metrics_service
                    .uma_histogram_counts10000(&base_name, sample),
                CountScale::K100000 => self
                    .profile_metrics_service
                    .uma_histogram_counts100000(&base_name, sample),
            }
        }
    }

    /// `RecordSelectionHeuristicResult`: records the scores of the selection,
    /// at most once a day.
    ///
    /// # Panics
    ///
    /// Panics where the C++ code has a `CHECK`: an external app primary or a
    /// sync data score selection without a selected account, and a preferred
    /// account without a score.
    pub fn record_selection_heuristic_result(
        &self,
        accounts: &[AccountPreviewHeuristicContext<'_>],
        selection_result: &AccountPreviewSelectionResult,
    ) {
        let last_recorded = self
            .pref_service
            .get_time(ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF);
        let now = self.clock.now();
        if recorded_within(last_recorded, now, TimeDelta::from_days(1)) {
            return;
        }

        self.profile_metrics_service
            .uma_histogram_enumeration_with_max(
                "Signin.SelectionHeuristic.Reason",
                selection_result.selection_reason as i64,
                SELECTION_REASON_MAX_VALUE,
            );

        let primary_account = self.identity_manager.primary_account_info();

        if selection_result.selection_reason == AccountPreviewSelectionReason::ExternalAppPrimary {
            let selected = check_present(
                selection_result.selected_account.as_ref(),
                "selection_result.selected_account.has_value()",
            );
            // Scores are not computed in this case, so count the regular accounts
            // with preview data, which are the accounts that would have been scored.
            let regular_account_count = accounts
                .iter()
                .filter(|account| account.is_regular_account() && account.preview_data.is_some())
                .count();
            self.record_is_primary_different_from_preferred(
                &primary_account,
                selected,
                ".ExternalAppPrimary",
                if regular_account_count > 1 {
                    ".MultipleAccounts"
                } else {
                    ".SingleAccount"
                },
            );
        }

        if selection_result.selection_reason != AccountPreviewSelectionReason::SyncDataScore {
            self.pref_service.set_time(
                ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF,
                now,
            );
            return;
        }
        let preferred_gaia_id = check_present(
            selection_result.selected_account.as_ref(),
            "selection_result.selected_account.has_value()",
        );

        let count_suffix = if selection_result.account_scores.len() > 1 {
            ".MultipleAccounts"
        } else {
            ".SingleAccount"
        };

        let preferred_score = *check_present(
            selection_result.account_scores.get(preferred_gaia_id),
            "pref_score_it != account_scores.end()",
        );
        self.profile_metrics_service.uma_histogram_counts100(
            &format!("Signin.SelectionHeuristicScore.PreferredAccount{count_suffix}"),
            preferred_score,
        );

        self.record_is_primary_different_from_preferred(
            &primary_account,
            preferred_gaia_id,
            "",
            count_suffix,
        );

        let has_primary_account = !primary_account.is_empty();
        if has_primary_account {
            if let Some(primary_score) = selection_result.account_scores.get(&primary_account.gaia)
            {
                self.profile_metrics_service.uma_histogram_counts100(
                    &format!("Signin.SelectionHeuristicScore.PrimaryAccount{count_suffix}"),
                    *primary_score,
                );
            }
        }

        let mut max_other_score: Option<i32> = None;
        for account in accounts {
            if account.gaia_id == *preferred_gaia_id {
                continue;
            }
            if has_primary_account && account.gaia_id == primary_account.gaia {
                continue;
            }
            if !account.is_regular_account() || account.preview_data.is_none() {
                continue;
            }
            let score = *check_present(
                selection_result.account_scores.get(&account.gaia_id),
                "score_it != account_scores.end()",
            );
            max_other_score = Some(match max_other_score {
                Some(max) => max.max(score),
                None => score,
            });
        }

        if let Some(max_other_score) = max_other_score {
            self.profile_metrics_service.uma_histogram_counts100(
                "Signin.SelectionHeuristicScore.OtherAccount",
                max_other_score,
            );
        }

        self.pref_service.set_time(
            ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF,
            now,
        );
    }

    /// `RecordIsPrimaryDifferentFromPreferred`: records nothing when there is no
    /// primary account.
    fn record_is_primary_different_from_preferred(
        &self,
        primary_account: &CoreAccountInfo,
        preferred_gaia_id: &GaiaId,
        reason_suffix: &str,
        count_suffix: &str,
    ) {
        if primary_account.is_empty() {
            return;
        }
        self.profile_metrics_service.uma_histogram_boolean(
            &format!(
                "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred{reason_suffix}{count_suffix}"
            ),
            primary_account.gaia != *preferred_gaia_id,
        );
    }

    /// `RecordSwitchingHeuristicResult`: records the outcome of the switching
    /// heuristic, at most once a day.
    pub fn record_switching_heuristic_result(
        &self,
        switching_result: &AccountSwitchingSelectionResult,
    ) {
        let last_recorded = self
            .pref_service
            .get_time(ACCOUNT_PREVIEW_SWITCHING_HEURISTIC_LAST_RECORDED_PREF);
        let now = self.clock.now();
        if recorded_within(last_recorded, now, TimeDelta::from_days(1)) {
            return;
        }

        self.profile_metrics_service
            .uma_histogram_enumeration_with_max(
                "Signin.SwitchingHeuristic.WouldShowPromo2",
                switching_result.outcome as i64,
                SWITCHING_OUTCOME_MAX_VALUE,
            );

        self.pref_service
            .set_time(ACCOUNT_PREVIEW_SWITCHING_HEURISTIC_LAST_RECORDED_PREF, now);
    }

    /// `RecordBlessedAccountStatus`: records `access_point` in
    /// `Signin.BlessedAccount.SigninStatus.{Status}`.
    pub fn record_blessed_account_status(
        &self,
        status: BlessedAccountStatus,
        access_point: AccessPoint,
    ) {
        self.profile_metrics_service
            .uma_histogram_enumeration_with_max(
                &format!(
                    "Signin.BlessedAccount.SigninStatus.{}",
                    get_blessed_account_status_suffix(status)
                ),
                access_point as i64,
                AccessPoint::MAX_VALUE as i64,
            );
    }

    /// `RecordDailyBlessedAccountState`: records
    /// `Signin.BlessedAccount.DailyState.{SignedIn,SignedOut}` at most once a day
    /// when `contexts` is non-empty.
    ///
    /// # Panics
    ///
    /// Panics where the C++ code has a `CHECK`: the contexts are not empty.
    pub fn record_daily_blessed_account_state(
        &self,
        contexts: &[AccountPreviewHeuristicContext<'_>],
        selection_result: &AccountPreviewSelectionResult,
        switching_result: &AccountSwitchingSelectionResult,
    ) {
        if contexts.is_empty() {
            return;
        }

        let last_recorded = self
            .pref_service
            .get_time(ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF);
        let now = self.clock.now();
        if recorded_within(
            last_recorded,
            now,
            TimeDelta::from_hours(DAILY_STATE_MIN_INTERVAL_HOURS),
        ) {
            return;
        }

        let primary_account = self.identity_manager.primary_account_info();
        let is_primary_in_auth_error = !primary_account.is_empty()
            && self
                .identity_manager
                .has_account_with_refresh_token_in_persistent_error_state(
                    &primary_account.account_id,
                );
        let signin_state = if primary_account.is_empty() {
            "SignedOut"
        } else {
            "SignedIn"
        };
        let state = classify_daily_blessed_account_state(
            contexts,
            &primary_account,
            selection_result,
            switching_result,
            is_primary_in_auth_error,
        );
        self.profile_metrics_service
            .uma_histogram_enumeration_with_max(
                &format!("Signin.BlessedAccount.DailyState.{signin_state}"),
                state as i64,
                BLESSED_ACCOUNT_DAILY_STATE_MAX_VALUE,
            );

        self.pref_service
            .set_time(ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF, now);
    }
}

#[cfg(test)]
mod tests;
