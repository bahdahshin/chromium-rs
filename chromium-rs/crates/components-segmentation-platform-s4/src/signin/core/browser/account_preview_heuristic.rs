// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/core/browser/account_preview_heuristic.{h,cc}`.
//!
//! The C++ reads the threshold feature params from the global feature list.
//! Here every function that reads them takes the `FeatureList` as `features`.
//! The C++ static caches of the thresholds are read on each call.
//!
//! The `email` field of the context is only kept in C++ debug builds, so it is
//! not in this port.
//!
//! The C++ `BUILDFLAG(ENABLE_DICE_SUPPORT)` code is on: Linux builds it.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_DeviceFormFactor;
use components_metrics_s2::account_preview_data::{AccountPreviewData, DevicePreview};
use components_metrics_s2::account_preview_data_service::{
    AccountPreviewPreference, PreferredDataTypeInfo, PreferredDeviceInfo, SyncDataQuartile,
};
use components_signin_s3::signin_switches;
use components_sync_base_2::data_type::DataType;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `kSwitchingPrimaryScoreUpperLimit`: the primary account score at or above
/// which account switching is never offered.
const SWITCHING_PRIMARY_SCORE_UPPER_LIMIT: i32 = 6;

/// `kSwitchingLowPrimaryScoreThreshold`: the upper bound of the low primary
/// account score bracket (0 to 2), where the secondary score must exceed the
/// primary score.
const SWITCHING_LOW_PRIMARY_SCORE_THRESHOLD: i32 = 2;

/// `kPreferredDataTypePriorityOrder`: the sync data types in default priority
/// order, used for tie breaking and fallback ordering.
const PREFERRED_DATA_TYPE_PRIORITY_ORDER: [DataType; 6] = [
    DataType::Passwords,
    DataType::Bookmarks,
    DataType::Autofill,
    DataType::AutofillWalletMetadata,
    DataType::ReadingList,
    DataType::Extensions,
];

/// `GetPreferredDataTypePriorityOrder()`: the supported sync data types in
/// default priority order.
pub fn get_preferred_data_type_priority_order() -> &'static [DataType] {
    &PREFERRED_DATA_TYPE_PRIORITY_ORDER
}

/// `SyncDataTypeThresholds`: the thresholds of one data type, for the quartile
/// classification of its count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SyncDataTypeThresholds {
    q1: usize,
    median: usize,
    q3: usize,
}

impl SyncDataTypeThresholds {
    /// `GetQuartileForCount`.
    fn get_quartile_for_count(&self, count: usize) -> SyncDataQuartile {
        if count == 0 {
            return SyncDataQuartile::Zero;
        }
        if count >= self.q3 {
            return SyncDataQuartile::AboveQ3;
        }
        if count >= self.median {
            return SyncDataQuartile::MedianToQ3;
        }
        if count >= self.q1 {
            return SyncDataQuartile::Q1ToMedian;
        }
        SyncDataQuartile::BelowQ1
    }
}

/// `GetDataTypeThresholdEntry` for every data type of the priority order, in
/// that order: the thresholds are read from the feature params.
fn data_type_thresholds(features: &FeatureList) -> Vec<(DataType, SyncDataTypeThresholds)> {
    let entry = |data_type: DataType,
                 q1: usize,
                 median: usize,
                 q3: usize|
     -> (DataType, SyncDataTypeThresholds) {
        (data_type, SyncDataTypeThresholds { q1, median, q3 })
    };
    vec![
        entry(
            DataType::Passwords,
            signin_switches::PASSWORDS_Q1_THRESHOLD.get(features),
            signin_switches::PASSWORDS_MEDIAN_THRESHOLD.get(features),
            signin_switches::PASSWORDS_Q3_THRESHOLD.get(features),
        ),
        entry(
            DataType::Bookmarks,
            signin_switches::BOOKMARKS_Q1_THRESHOLD.get(features),
            signin_switches::BOOKMARKS_MEDIAN_THRESHOLD.get(features),
            signin_switches::BOOKMARKS_Q3_THRESHOLD.get(features),
        ),
        entry(
            DataType::Autofill,
            signin_switches::AUTOFILL_Q1_THRESHOLD.get(features),
            signin_switches::AUTOFILL_MEDIAN_THRESHOLD.get(features),
            signin_switches::AUTOFILL_Q3_THRESHOLD.get(features),
        ),
        entry(
            DataType::AutofillWalletMetadata,
            signin_switches::AUTOFILL_WALLET_METADATA_Q1_THRESHOLD.get(features),
            signin_switches::AUTOFILL_WALLET_METADATA_MEDIAN_THRESHOLD.get(features),
            signin_switches::AUTOFILL_WALLET_METADATA_Q3_THRESHOLD.get(features),
        ),
        entry(
            DataType::ReadingList,
            signin_switches::READING_LIST_Q1_THRESHOLD.get(features),
            signin_switches::READING_LIST_MEDIAN_THRESHOLD.get(features),
            signin_switches::READING_LIST_Q3_THRESHOLD.get(features),
        ),
        entry(
            DataType::Extensions,
            signin_switches::EXTENSIONS_Q1_THRESHOLD.get(features),
            signin_switches::EXTENSIONS_MEDIAN_THRESHOLD.get(features),
            signin_switches::EXTENSIONS_Q3_THRESHOLD.get(features),
        ),
    ]
}

/// `GetScoreDataTypeThresholds()`: the first four data types of the priority
/// order, which the sync data score uses.
fn score_data_type_thresholds(features: &FeatureList) -> Vec<(DataType, SyncDataTypeThresholds)> {
    data_type_thresholds(features).into_iter().take(4).collect()
}

/// `GetQuartileScore`: an exponential mapping (powers of 2) of the quartile.
fn get_quartile_score(quartile: SyncDataQuartile) -> i32 {
    match quartile {
        SyncDataQuartile::Zero => 0,
        SyncDataQuartile::BelowQ1 => 1,
        SyncDataQuartile::Q1ToMedian => 2,
        SyncDataQuartile::MedianToQ3 => 4,
        SyncDataQuartile::AboveQ3 => 8,
    }
}

/// `SyncDataScore`: the total score of an account, with the counts of each
/// quartile to break ties. The fields are in the C++ order, which is the order
/// of the comparison.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct SyncDataScore {
    total_score: i32,
    q4_count: usize,
    q3_count: usize,
    q2_count: usize,
    q1_count: usize,
}

/// `CalculateSyncDataScore`: the sum of the quartile scores of the data types.
fn calculate_sync_data_score(data: &AccountPreviewData, features: &FeatureList) -> SyncDataScore {
    let mut score = SyncDataScore::default();
    for (data_type, thresholds) in score_data_type_thresholds(features) {
        if let Some(&count) = data.counts.get(&data_type) {
            let quartile = thresholds.get_quartile_for_count(count);
            score.total_score += get_quartile_score(quartile);
            match quartile {
                SyncDataQuartile::Zero => {}
                SyncDataQuartile::BelowQ1 => score.q1_count += 1,
                SyncDataQuartile::Q1ToMedian => score.q2_count += 1,
                SyncDataQuartile::MedianToQ3 => score.q3_count += 1,
                SyncDataQuartile::AboveQ3 => score.q4_count += 1,
            }
        }
    }
    score
}

/// `ExtractPreferredDataTypes`: the data types with a count, most relevant
/// first, by count relative to the median.
fn extract_preferred_data_types(
    data: &AccountPreviewData,
    features: &FeatureList,
) -> Vec<PreferredDataTypeInfo> {
    struct DataTypeCandidate {
        data_type: DataType,
        quartile: SyncDataQuartile,
        median_ratio: f64,
    }

    // Extract the data types with counts, and their median ratios.
    let mut candidates: Vec<DataTypeCandidate> = Vec::new();
    for (data_type, thresholds) in data_type_thresholds(features) {
        if let Some(&count) = data.counts.get(&data_type) {
            if count > 0 {
                // The C++ CHECK: a zero median is a configuration error.
                assert!(
                    thresholds.median > 0,
                    "the median threshold must be above zero"
                );
                let ratio = count as f64 / thresholds.median as f64;
                candidates.push(DataTypeCandidate {
                    data_type,
                    quartile: thresholds.get_quartile_for_count(count),
                    median_ratio: ratio,
                });
            }
        }
    }

    // The most relevant data types first. Ties keep the order of the priority
    // list, as `std::stable_sort` does.
    candidates.sort_by(|a, b| {
        if a.median_ratio > b.median_ratio {
            Ordering::Less
        } else if b.median_ratio > a.median_ratio {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });

    candidates
        .into_iter()
        .map(|candidate| PreferredDataTypeInfo {
            data_type: candidate.data_type,
            quartile: candidate.quartile,
        })
        .collect()
}

/// `ExtractPreferredOtherDevice`: the form factor and data types of the most
/// recently updated device that has a form factor.
fn extract_preferred_other_device(data: &AccountPreviewData) -> PreferredDeviceInfo {
    let mut most_recent_device: Option<&DevicePreview> = None;
    for device in &data.devices {
        if device.form_factor == SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_UNSPECIFIED {
            continue;
        }
        let is_newer = match most_recent_device {
            None => true,
            Some(most_recent) => device.last_updated > most_recent.last_updated,
        };
        if is_newer {
            most_recent_device = Some(device);
        }
    }
    match most_recent_device {
        None => PreferredDeviceInfo::default(),
        Some(device) => PreferredDeviceInfo {
            form_factor: device.form_factor,
            enabled_data_types: device.interested_data_types,
        },
    }
}

/// `HasEqualOrMoreSyncData`.
fn has_equal_or_more_sync_data(
    candidate: &AccountPreviewData,
    base: &AccountPreviewData,
    features: &FeatureList,
) -> bool {
    calculate_sync_data_score(candidate, features) >= calculate_sync_data_score(base, features)
}

/// `HasStrictlyMoreSyncData`.
fn has_strictly_more_sync_data(
    candidate: &AccountPreviewData,
    base: &AccountPreviewData,
    features: &FeatureList,
) -> bool {
    calculate_sync_data_score(candidate, features) > calculate_sync_data_score(base, features)
}

/// `IsCandidatePreferredOverCurrentBest`. The C++ CHECKs that both accounts
/// are regular accounts. Its callers only pass accounts with preview data, and
/// the C++ dereferences `preview_data` without a check. Here a missing preview
/// is a panic.
///
/// # Panics
///
/// Panics if either account is not regular or has no preview data.
fn is_candidate_preferred_over_current_best(
    candidate: &AccountPreviewHeuristicContext<'_>,
    current_best: &AccountPreviewHeuristicContext<'_>,
    features: &FeatureList,
) -> bool {
    assert!(candidate.is_regular_account());
    assert!(current_best.is_regular_account());
    let (Some(candidate_data), Some(best_data)) =
        (candidate.preview_data, current_best.preview_data)
    else {
        panic!("the candidates must have preview data");
    };

    let candidate_cross_device = candidate.has_other_devices();
    let best_cross_device = current_best.has_other_devices();
    match (candidate_cross_device, best_cross_device) {
        // Cross-device candidate, single-device best.
        (true, false) => has_equal_or_more_sync_data(candidate_data, best_data, features),
        // Cross-device candidate, cross-device best.
        (true, true) => has_strictly_more_sync_data(candidate_data, best_data, features),
        // Single-device candidate, single-device best.
        (false, false) => has_strictly_more_sync_data(candidate_data, best_data, features),
        // Single-device candidate, cross-device best.
        (false, true) => false,
    }
}

/// `SigninCandidateSelection`.
struct SigninCandidateSelection<'c, 'a> {
    candidate: Option<&'c AccountPreviewHeuristicContext<'a>>,
    selection_reason: AccountPreviewSelectionReason,
    account_scores: BTreeMap<GaiaId, i32>,
}

/// `SelectPreferredCandidateForSignin`.
fn select_preferred_candidate_for_signin<'c, 'a>(
    accounts: &'c [AccountPreviewHeuristicContext<'a>],
    features: &FeatureList,
) -> SigninCandidateSelection<'c, 'a> {
    let no_selection = |reason| SigninCandidateSelection {
        candidate: None,
        selection_reason: reason,
        account_scores: BTreeMap::new(),
    };

    let Some(default_account) = accounts.first() else {
        return no_selection(AccountPreviewSelectionReason::NoSelection);
    };
    if default_account.preview_data.is_none() {
        return no_selection(AccountPreviewSelectionReason::NoSelection);
    }

    // Priority 1: the default account is not a regular account.
    if !default_account.is_regular_account() {
        return SigninCandidateSelection {
            candidate: Some(default_account),
            selection_reason: AccountPreviewSelectionReason::NonRegularDefault,
            account_scores: BTreeMap::new(),
        };
    }

    // Priority 2: an external app primary (AGA) account.
    for account in accounts {
        if account.preview_data.is_some()
            && account.is_external_app_primary
            && account.is_regular_account()
        {
            return SigninCandidateSelection {
                candidate: Some(account),
                selection_reason: AccountPreviewSelectionReason::ExternalAppPrimary,
                account_scores: BTreeMap::new(),
            };
        }
    }

    // Priority 3: compare the sync data of all regular accounts.
    let mut account_scores = BTreeMap::new();
    let mut best_candidate = default_account;
    for account in accounts {
        let Some(data) = account.preview_data else {
            continue;
        };
        if !account.is_regular_account() {
            continue;
        }
        account_scores.insert(
            account.gaia_id.clone(),
            calculate_sync_data_score(data, features).total_score,
        );
        if is_candidate_preferred_over_current_best(account, best_candidate, features) {
            best_candidate = account;
        }
    }
    SigninCandidateSelection {
        candidate: Some(best_candidate),
        selection_reason: AccountPreviewSelectionReason::SyncDataScore,
        account_scores,
    }
}

/// `RegularSecondarySearchResult`.
struct RegularSecondarySearchResult<'c, 'a> {
    has_regular_secondary: bool,
    has_regular_secondary_with_preview_data: bool,
    best_secondary: Option<&'c AccountPreviewHeuristicContext<'a>>,
    best_secondary_score: SyncDataScore,
}

/// `FindBestCrossDeviceRegularSecondary`: the best regular secondary account
/// that is signed in to another device. A tie keeps the earlier account.
fn find_best_cross_device_regular_secondary<'c, 'a>(
    secondaries: &'c [AccountPreviewHeuristicContext<'a>],
    features: &FeatureList,
) -> RegularSecondarySearchResult<'c, 'a> {
    let mut result = RegularSecondarySearchResult {
        has_regular_secondary: false,
        has_regular_secondary_with_preview_data: false,
        best_secondary: None,
        best_secondary_score: SyncDataScore::default(),
    };
    for account in secondaries {
        if !account.is_regular_account() {
            continue;
        }
        result.has_regular_secondary = true;
        let Some(data) = account.preview_data else {
            continue;
        };
        result.has_regular_secondary_with_preview_data = true;
        if !account.has_other_devices() {
            continue;
        }
        let score = calculate_sync_data_score(data, features);
        let is_better = match result.best_secondary {
            None => true,
            Some(_) => score > result.best_secondary_score,
        };
        if is_better {
            result.best_secondary = Some(account);
            result.best_secondary_score = score;
        }
    }
    result
}

/// `SwitchingCandidateSelection`.
struct SwitchingCandidateSelection<'c, 'a> {
    candidate: Option<&'c AccountPreviewHeuristicContext<'a>>,
    outcome: AccountSwitchingSelectionOutcome,
}

/// `SelectPreferredCandidateForSwitching`: the first condition that fails
/// gives the outcome.
fn select_preferred_candidate_for_switching<'c, 'a>(
    accounts: &'c [AccountPreviewHeuristicContext<'a>],
    features: &FeatureList,
) -> SwitchingCandidateSelection<'c, 'a> {
    use AccountSwitchingSelectionOutcome as Outcome;
    let outcome_only = |outcome| SwitchingCandidateSelection {
        candidate: None,
        outcome,
    };

    let Some(primary_account) = accounts.first() else {
        return outcome_only(Outcome::WouldNotShowNoPrimaryAccount);
    };
    if !primary_account.is_primary {
        return outcome_only(Outcome::WouldNotShowNoPrimaryAccount);
    }
    if accounts.len() < 2 {
        return outcome_only(Outcome::WouldNotShowNotEnoughAccounts);
    }
    if !primary_account.is_regular_account() {
        return outcome_only(Outcome::WouldNotShowNonRegularPrimaryAccount);
    }
    if primary_account.is_external_app_primary {
        return outcome_only(Outcome::WouldNotShowExternalAppPrimaryAccount);
    }
    let Some(primary_data) = primary_account.preview_data else {
        return outcome_only(Outcome::WouldNotShowPrimaryMissingPreviewData);
    };
    if primary_account.has_other_devices() {
        return outcome_only(Outcome::WouldNotShowPrimaryHasOtherDevices);
    }

    let secondary_search = find_best_cross_device_regular_secondary(&accounts[1..], features);
    if !secondary_search.has_regular_secondary {
        return outcome_only(Outcome::WouldNotShowNoRegularSecondaryAccount);
    }
    if !secondary_search.has_regular_secondary_with_preview_data {
        return outcome_only(Outcome::WouldNotShowSecondaryMissingPreviewData);
    }
    let Some(best_secondary) = secondary_search.best_secondary else {
        return outcome_only(Outcome::WouldNotShowNoSecondaryWithOtherDevices);
    };

    let primary_score = calculate_sync_data_score(primary_data, features).total_score;
    let secondary_score = secondary_search.best_secondary_score.total_score;
    if primary_score >= SWITCHING_PRIMARY_SCORE_UPPER_LIMIT {
        return outcome_only(Outcome::WouldNotShowPrimaryExceedsUpperLimit);
    }
    // For a primary score Y in {0, 2}, the secondary score X must exceed Y. For
    // Y in {3, 5}, X must exceed 2 * Y.
    if primary_score <= SWITCHING_LOW_PRIMARY_SCORE_THRESHOLD {
        if secondary_score > primary_score {
            return SwitchingCandidateSelection {
                candidate: Some(best_secondary),
                outcome: Outcome::WouldShowLowPrimaryScore,
            };
        }
    } else {
        assert!(primary_score < SWITCHING_PRIMARY_SCORE_UPPER_LIMIT);
        if secondary_score > 2 * primary_score {
            return SwitchingCandidateSelection {
                candidate: Some(best_secondary),
                outcome: Outcome::WouldShowDoubledPrimaryScore,
            };
        }
    }
    outcome_only(Outcome::WouldNotShowSecondaryDoesNotMeetThreshold)
}

/// `ComputeAccountPreviewPreference`: the preferred data types and device of
/// the account.
pub fn compute_account_preview_preference(
    gaia_id: &GaiaId,
    data: &AccountPreviewData,
    features: &FeatureList,
) -> Option<AccountPreviewPreference> {
    Some(AccountPreviewPreference {
        gaia_id: gaia_id.clone(),
        preferred_data_types: extract_preferred_data_types(data, features),
        other_device_info: extract_preferred_other_device(data),
    })
}

/// `AccountPreviewHeuristicContext`: the input of the heuristic for one
/// account.
#[derive(Clone, Debug, Default)]
pub struct AccountPreviewHeuristicContext<'a> {
    pub gaia_id: GaiaId,
    /// The preview data of the account. `None` in C++ is a null pointer.
    pub preview_data: Option<&'a AccountPreviewData>,
    pub is_primary: bool,
    pub is_managed: bool,
    pub is_child: bool,
    pub is_external_app_primary: bool,
    pub is_signed_in_on_other_profile: bool,
}

impl AccountPreviewHeuristicContext<'_> {
    /// True for a regular consumer account: not managed and not a child.
    pub fn is_regular_account(&self) -> bool {
        !self.is_managed && !self.is_child
    }

    /// True when the account is signed in to other devices.
    pub fn has_other_devices(&self) -> bool {
        match self.preview_data {
            Some(data) => !data.devices.is_empty(),
            None => false,
        }
    }
}

/// `AccountPreviewSelectionReason`: why an account was selected for the
/// sign-in promo. The values are persisted to logs, and are never renumbered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountPreviewSelectionReason {
    /// No account was selected.
    #[default]
    NoSelection = 0,
    /// Priority 1: the default account is not a regular account.
    NonRegularDefault = 1,
    /// Priority 2: an external app primary (AGA) regular account.
    ExternalAppPrimary = 2,
    /// Priority 3: the regular accounts were compared by sync data score.
    SyncDataScore = 3,
    /// The preferred candidate is already signed in on another profile.
    NoSelectionSignedInOnOtherProfile = 4,
}

/// `AccountPreviewSelectionResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountPreviewSelectionResult {
    /// The preference of the selected account, or `None` if none was selected.
    pub preference: Option<AccountPreviewPreference>,
    /// The selected account, or `None`.
    pub selected_account: Option<GaiaId>,
    /// Why this account was selected.
    pub selection_reason: AccountPreviewSelectionReason,
    /// The sync data scores of the evaluated accounts, when
    /// `selection_reason` is `SyncDataScore`. Empty otherwise.
    pub account_scores: BTreeMap<GaiaId, i32>,
}

/// `ComputePreferredAccountForSignin`: the preferred account to offer to
/// signed-out users. `accounts[0]` is the default account.
pub fn compute_preferred_account_for_signin(
    accounts: &[AccountPreviewHeuristicContext<'_>],
    features: &FeatureList,
) -> AccountPreviewSelectionResult {
    let selection = select_preferred_candidate_for_signin(accounts, features);
    let Some(candidate) = selection.candidate else {
        return AccountPreviewSelectionResult {
            selection_reason: selection.selection_reason,
            ..Default::default()
        };
    };
    if candidate.is_signed_in_on_other_profile {
        return AccountPreviewSelectionResult {
            selection_reason: AccountPreviewSelectionReason::NoSelectionSignedInOnOtherProfile,
            ..Default::default()
        };
    }
    let Some(data) = candidate.preview_data else {
        return AccountPreviewSelectionResult {
            selection_reason: selection.selection_reason,
            ..Default::default()
        };
    };
    AccountPreviewSelectionResult {
        preference: compute_account_preview_preference(&candidate.gaia_id, data, features),
        selected_account: Some(candidate.gaia_id.clone()),
        selection_reason: selection.selection_reason,
        account_scores: selection.account_scores,
    }
}

/// `AccountSwitchingSelectionOutcome`: the outcome of the switching heuristic.
/// The values are persisted to logs, and are never renumbered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountSwitchingSelectionOutcome {
    /// The promo would be shown: the primary base score is low (0 to 2), and
    /// the best secondary exceeds `primary_score`.
    WouldShowLowPrimaryScore = 0,
    /// The promo would be shown: the primary base score is medium (3 to 5),
    /// and the best secondary exceeds `2 * primary_score`.
    WouldShowDoubledPrimaryScore = 1,
    /// The primary base score is below 6, but the best secondary does not
    /// meet the threshold.
    WouldNotShowSecondaryDoesNotMeetThreshold = 2,
    /// The primary base score is 6 or more.
    WouldNotShowPrimaryExceedsUpperLimit = 3,
    /// The primary account is not a regular account.
    WouldNotShowNonRegularPrimaryAccount = 4,
    /// No regular secondary account is available to switch to.
    WouldNotShowNoRegularSecondaryAccount = 5,
    /// The primary account is an external app primary (AGA) account.
    WouldNotShowExternalAppPrimaryAccount = 6,
    /// Fewer than 2 accounts.
    #[default]
    WouldNotShowNotEnoughAccounts = 7,
    /// No primary account exists.
    WouldNotShowNoPrimaryAccount = 8,
    /// No regular secondary account is signed in to another device.
    WouldNotShowNoSecondaryWithOtherDevices = 9,
    /// The primary account has no preview data, for example after a failed
    /// fetch.
    WouldNotShowPrimaryMissingPreviewData = 10,
    /// No regular secondary account has preview data.
    WouldNotShowSecondaryMissingPreviewData = 11,
    /// The primary account is signed in to another device.
    WouldNotShowPrimaryHasOtherDevices = 12,
    /// The best secondary account is already signed in on another profile.
    WouldNotShowSecondarySignedInOnOtherProfile = 13,
}

/// `AccountSwitchingSelectionResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountSwitchingSelectionResult {
    /// The preference of the selected switching account, if one was selected.
    pub preference: Option<AccountPreviewPreference>,
    /// The selected switching account, or `None`.
    pub selected_account: Option<GaiaId>,
    /// The outcome of the switching selection.
    pub outcome: AccountSwitchingSelectionOutcome,
}

/// `ComputeAccountSwitchingSelection`: the secondary account with more
/// interesting data to offer when a signed-in user can switch accounts.
/// `accounts` is ordered by display priority, with the primary account first.
pub fn compute_account_switching_selection(
    accounts: &[AccountPreviewHeuristicContext<'_>],
    features: &FeatureList,
) -> AccountSwitchingSelectionResult {
    let selection = select_preferred_candidate_for_switching(accounts, features);
    let Some(candidate) = selection.candidate else {
        return AccountSwitchingSelectionResult {
            outcome: selection.outcome,
            ..Default::default()
        };
    };
    if candidate.is_signed_in_on_other_profile {
        return AccountSwitchingSelectionResult {
            outcome: AccountSwitchingSelectionOutcome::WouldNotShowSecondarySignedInOnOtherProfile,
            ..Default::default()
        };
    }
    let Some(data) = candidate.preview_data else {
        return AccountSwitchingSelectionResult {
            outcome: selection.outcome,
            ..Default::default()
        };
    };
    AccountSwitchingSelectionResult {
        preference: compute_account_preview_preference(&candidate.gaia_id, data, features),
        selected_account: Some(candidate.gaia_id.clone()),
        outcome: selection.outcome,
    }
}

/// `ComputeBestCrossDeviceAccount`: the best cross-device secondary account
/// for the switching analysis. The primary account's score is not compared.
pub fn compute_best_cross_device_account(
    accounts: &[AccountPreviewHeuristicContext<'_>],
    features: &FeatureList,
) -> Option<GaiaId> {
    if accounts.len() < 2 || !accounts[0].is_primary {
        return None;
    }
    let primary_account = &accounts[0];
    if primary_account.preview_data.is_none() || primary_account.has_other_devices() {
        return None;
    }
    let best_secondary =
        find_best_cross_device_regular_secondary(&accounts[1..], features).best_secondary?;
    if best_secondary.is_signed_in_on_other_profile {
        return None;
    }
    Some(best_secondary.gaia_id.clone())
}

#[cfg(test)]
mod tests;
