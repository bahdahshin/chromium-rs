// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`AccountPreviewMetricsRecorder`], ported from
//! `account_preview_metrics_recorder_unittest.cc`.
//!
//! The C++ tests drive a real identity manager through
//! `IdentityTestEnvironment`, which is not available outside
//! `components/signin/`. [`FakeIdentityManager`] holds the same state for the
//! three calls that the recorder makes.
//!
//! `base::HistogramTester` lists every histogram with a prefix. `Histograms`
//! cannot list its names, so the helpers here check the names that the
//! recorder can record under the prefix, and read the sample count of each.
//! The fixed names of each test are checked one by one, as in the C++.
//!
//! Each C++ `HistogramTester` starts empty. A test that needs that is given a
//! new [`Histograms`] and a new [`ProfileMetricsService`] for each call, as
//! [`new_profile`] does.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_DeviceFormFactor;
use components_metrics_s2::account_preview_data::{AccountPreviewData, DevicePreview};
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s4::signin::core::browser::account_preview_heuristic::{
    compute_account_switching_selection, compute_preferred_account_for_signin,
    AccountPreviewHeuristicContext, AccountPreviewSelectionReason, AccountPreviewSelectionResult,
    AccountSwitchingSelectionOutcome, AccountSwitchingSelectionResult,
};
use components_signin_s1::signin_pref_names::{
    ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF,
    ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF,
    ACCOUNT_PREVIEW_SWITCHING_HEURISTIC_LAST_RECORDED_PREF,
};
use components_signin_s1::tribool::Tribool;
use components_signin_s2::signin_metrics::AccessPoint;
use components_signin_s3::signin_switches::{
    ACCOUNT_PREVIEW_DATA_REDUCED_TYPES, AUTOFILL_Q1_THRESHOLD,
    AUTOFILL_WALLET_METADATA_Q1_THRESHOLD, BOOKMARKS_MEDIAN_THRESHOLD,
    ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS, ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT,
    PASSWORDS_MEDIAN_THRESHOLD, PASSWORDS_Q1_THRESHOLD, PASSWORDS_Q3_THRESHOLD,
};
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::data_type::DataType;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::{
    AccountPreviewMetricsRecorder, BlessedAccountDailyState, BlessedAccountStatus, RecordedAccount,
    RecorderIdentityManager,
};
use crate::account_metrics_id_allocator::get_or_allocate_account_metrics_id;
use crate::signin_prefs::SigninPrefs;
use crate::test_support::{make_service, register_signin_profile_prefs};

/// `kEnableAccountPreviewPreferredAccount` and
/// `kEnableAccountPreviewDataFetchOptimizations`, enabled as the C++ fixture
/// does with its `ScopedFeatureList`.
fn features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT, true);
    features.set_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS, true);
    features
}

/// The prefix of the `RecordMetrics` histograms.
const SMART_SELECTION_PREFIX: &str = "Signin.SmartAccountSelection.OnSyncPreviewFetched.";

/// The `Signin.SelectionHeuristicScore.` histograms of the selection, before
/// the `.Profile1` suffix. These are every name the recorder can record under
/// that prefix.
const SCORE_BASE_NAMES: [&str; 9] = [
    "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount",
    "Signin.SelectionHeuristicScore.PreferredAccount.MultipleAccounts",
    "Signin.SelectionHeuristicScore.PrimaryAccount.SingleAccount",
    "Signin.SelectionHeuristicScore.PrimaryAccount.MultipleAccounts",
    "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.SingleAccount",
    "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.MultipleAccounts",
    "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.ExternalAppPrimary.SingleAccount",
    "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.ExternalAppPrimary.MultipleAccounts",
    "Signin.SelectionHeuristicScore.OtherAccount",
];

/// A name and its `.Profile1` histogram.
fn with_profile_suffix(name: &str) -> [String; 2] {
    [name.to_string(), format!("{name}.Profile1")]
}

/// Every name under `Signin.SelectionHeuristicScore.` that the recorder can
/// record for profile 1.
fn score_names() -> Vec<String> {
    SCORE_BASE_NAMES
        .iter()
        .filter(|name| name.starts_with("Signin.SelectionHeuristicScore."))
        .flat_map(|name| with_profile_suffix(name))
        .collect()
}

/// The names under `prefix` that have samples, with their sample counts. Only
/// the candidate `names` are looked at.
fn recorded(histograms: &Histograms, names: &[String]) -> BTreeMap<String, usize> {
    names
        .iter()
        .filter_map(|name| {
            let total = histograms.total(name);
            (total > 0).then(|| (name.clone(), total))
        })
        .collect()
}

/// `ExpectUniqueSample(name, sample, 1)`.
fn expect_unique(histograms: &Histograms, name: &str, sample: i64) {
    assert_eq!(histograms.samples(name), vec![sample], "histogram {name}");
}

/// `ExpectTotalCount(name, count)`.
fn expect_total(histograms: &Histograms, name: &str, count: usize) {
    assert_eq!(histograms.total(name), count, "histogram {name}");
}

/// A new profile histogram set and its `ProfileMetricsService` for profile
/// `index`. The C++ `HistogramTester` starts empty, and this does too.
fn new_profile(index: Option<usize>) -> (Histograms, ProfileMetricsService) {
    let histograms = Histograms::default();
    let service = ProfileMetricsService::new(index, histograms.clone());
    (histograms, service)
}

/// `AccountPreviewMetricsRecorderTest`: the prefs, the fake identity manager
/// and the clock. `recorder` builds a recorder over them.
struct Harness {
    prefs: Rc<PrefService>,
    identity: FakeIdentityManager,
    clock: TestClock,
    features: FeatureList,
    /// The histograms of `GetOrAllocateAccountMetricsId`.
    allocator_histograms: Histograms,
}

impl Harness {
    fn new() -> Self {
        let (prefs, _store) = make_service(|registry| {
            register_signin_profile_prefs(registry);
            register_account_preview_recorder_prefs(registry);
        });
        Self {
            prefs,
            identity: FakeIdentityManager::default(),
            clock: TestClock::default(),
            features: features(),
            allocator_histograms: Histograms::default(),
        }
    }

    fn recorder<'a>(
        &'a self,
        profile_metrics_service: &'a ProfileMetricsService,
    ) -> AccountPreviewMetricsRecorder<'a, FakeIdentityManager> {
        AccountPreviewMetricsRecorder::new(
            &self.prefs,
            &self.identity,
            profile_metrics_service,
            &self.features,
            &self.allocator_histograms,
            &self.clock,
        )
    }

    /// `GetOrAllocateAccountMetricsId(signin_prefs, gaia_id)`.
    fn allocate(&self, gaia_id: &GaiaId) {
        let signin_prefs = SigninPrefs::new(&self.prefs);
        get_or_allocate_account_metrics_id(&signin_prefs, gaia_id, &self.allocator_histograms);
    }

    fn now(&self) -> Time {
        self.clock.now()
    }
}

/// The time prefs of `AccountPreviewDataService` and of the recorder, with
/// their default values. `register_time_pref` does the same on a
/// `PrefRegistrySimple`.
fn register_account_preview_recorder_prefs(registry: &PrefRegistry) {
    for name in [
        ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF,
        ACCOUNT_PREVIEW_SWITCHING_HEURISTIC_LAST_RECORDED_PREF,
        ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF,
    ] {
        registry.register_preference(
            name,
            chromium_base::value::Value::String("0".to_string()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Time,
        );
    }
}

/// `FakeIdentityManager`: the state of `IdentityTestEnvironment` that the
/// recorder reads.
#[derive(Default)]
struct FakeIdentityManager {
    accounts: RefCell<Vec<FakeAccount>>,
    primary: RefCell<CoreAccountInfo>,
    /// The accounts in a persistent refresh-token error.
    persistent_errors: RefCell<Vec<CoreAccountId>>,
}

#[derive(Clone)]
struct FakeAccount {
    info: CoreAccountInfo,
    is_managed: Tribool,
    is_child_account: Tribool,
}

impl FakeIdentityManager {
    /// `MakeAccountAvailable`. The managed and child states are unknown until
    /// `update_account` sets them.
    fn make_account_available(&self, email: &str) -> CoreAccountInfo {
        let info = CoreAccountInfo {
            account_id: CoreAccountId::from_email(email),
            gaia: GaiaId::new(format!("gaia-{email}")),
            email: email.to_string(),
            is_under_advanced_protection: false,
        };
        self.accounts.borrow_mut().push(FakeAccount {
            info: info.clone(),
            is_managed: Tribool::Unknown,
            is_child_account: Tribool::Unknown,
        });
        info
    }

    /// `MakePrimaryAccountAvailable` with `ConsentLevel::kSignin`.
    fn make_primary_account_available(&self, email: &str) -> CoreAccountInfo {
        let info = self.make_account_available(email);
        *self.primary.borrow_mut() = info.clone();
        info
    }

    /// `UpdateAccountInfoForAccount`, for the managed and child states that
    /// the tests set through the hosted domain and the child flag.
    fn update_account(&self, info: &CoreAccountInfo, is_managed: Tribool, is_child: Tribool) {
        for account in self.accounts.borrow_mut().iter_mut() {
            if account.info.account_id == info.account_id {
                account.is_managed = is_managed;
                account.is_child_account = is_child;
            }
        }
    }

    /// `SetInvalidRefreshTokenForPrimaryAccount`.
    fn set_invalid_refresh_token_for_primary_account(&self) {
        let primary = self.primary.borrow().account_id.clone();
        self.persistent_errors.borrow_mut().push(primary);
    }
}

impl RecorderIdentityManager for FakeIdentityManager {
    fn find_extended_account_info_by_gaia_id(&self, gaia_id: &GaiaId) -> Option<RecordedAccount> {
        self.accounts
            .borrow()
            .iter()
            .find(|account| account.info.gaia == *gaia_id)
            .map(|account| RecordedAccount {
                account_id: account.info.account_id.clone(),
                is_managed: account.is_managed,
                is_child_account: account.is_child_account,
            })
    }

    fn primary_account_info(&self) -> CoreAccountInfo {
        self.primary.borrow().clone()
    }

    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        self.persistent_errors.borrow().contains(account_id)
    }
}

fn gaia(id: &str) -> GaiaId {
    GaiaId::new(id.to_string())
}

/// `AccountPreviewHeuristicContext` with the given ID and preview data.
fn ctx<'a>(
    id: &str,
    preview_data: Option<&'a AccountPreviewData>,
) -> AccountPreviewHeuristicContext<'a> {
    AccountPreviewHeuristicContext {
        gaia_id: gaia(id),
        preview_data,
        ..Default::default()
    }
}

/// The `DevicePreview` of a phone, a cross-device account.
fn phone() -> DevicePreview {
    DevicePreview {
        form_factor: SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE,
        ..Default::default()
    }
}

/// `ComputePreferredAccountForSignin` with the fixture's features.
fn preferred(
    h: &Harness,
    accounts: &[AccountPreviewHeuristicContext<'_>],
) -> AccountPreviewSelectionResult {
    compute_preferred_account_for_signin(accounts, &h.features)
}

/// `ComputeAccountSwitchingSelection` with the fixture's features.
fn switching(
    h: &Harness,
    accounts: &[AccountPreviewHeuristicContext<'_>],
) -> AccountSwitchingSelectionResult {
    compute_account_switching_selection(accounts, &h.features)
}

#[test]
fn record_metrics() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));

    let info = h.identity.make_account_available("user@example.com");
    let gaia_id = info.gaia.clone();
    h.identity
        .update_account(&info, Tribool::False, Tribool::False);
    h.allocate(&gaia_id);

    let mut data = AccountPreviewData::default();
    data.counts.insert(DataType::Apps, 1);
    data.counts.insert(DataType::DeviceInfo, 12);
    data.counts.insert(DataType::Autofill, 2);
    data.counts.insert(DataType::AutofillWalletCredential, 3);
    data.counts.insert(DataType::Bookmarks, 4);
    data.counts.insert(DataType::Extensions, 5);
    data.counts.insert(DataType::Passwords, 6);
    data.counts.insert(DataType::Preferences, 7);
    data.counts.insert(DataType::ReadingList, 8);
    data.counts.insert(DataType::Sessions, 9);
    data.counts.insert(DataType::Themes, 10);
    data.counts.insert(DataType::AutofillWalletMetadata, 11);

    h.recorder(&profile).record_metrics(&gaia_id, &data);

    let p = SMART_SELECTION_PREFIX;
    let a = ".Account0";
    expect_unique(&histograms, &format!("{p}IsManaged{a}"), 0);
    expect_unique(&histograms, &format!("{p}IsSupervised{a}"), 0);
    expect_unique(&histograms, &format!("{p}IsPrimary{a}"), 0);

    // Requested data types are recorded.
    expect_unique(&histograms, &format!("{p}AUTOFILL{a}"), 2);
    expect_unique(&histograms, &format!("{p}AUTOFILL{a}.Profile1"), 2);
    expect_unique(&histograms, &format!("{p}BOOKMARK{a}"), 4);
    expect_unique(&histograms, &format!("{p}PASSWORD{a}"), 6);
    expect_unique(&histograms, &format!("{p}READING_LIST{a}"), 8);
    expect_unique(&histograms, &format!("{p}WALLET_METADATA{a}"), 11);
    // Extensions are recorded on builds with DICE support, which Linux has.
    expect_unique(&histograms, &format!("{p}EXTENSION{a}"), 5);

    // Non-requested data types are not recorded.
    for name in [
        "APP",
        "DEVICE_INFO",
        "AUTOFILL_WALLET_CREDENTIAL",
        "PREFERENCE",
        "SESSION",
        "THEME",
    ] {
        expect_total(&histograms, &format!("{p}{name}{a}"), 0);
    }
}

#[test]
fn record_metrics_legacy_data_types() {
    let mut h = Harness::new();
    // The nested feature list of the C++ test: the optimization is enabled
    // with the reduced types turned off.
    let mut legacy = FeatureList::default();
    legacy.set_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS, true);
    legacy.set_param(
        &ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS,
        ACCOUNT_PREVIEW_DATA_REDUCED_TYPES.name,
        "false",
    );
    h.features = legacy;
    let (histograms, profile) = new_profile(Some(1));

    let info = h.identity.make_account_available("user@example.com");
    let gaia_id = info.gaia.clone();
    h.identity
        .update_account(&info, Tribool::False, Tribool::False);
    h.allocate(&gaia_id);

    let mut data = AccountPreviewData::default();
    data.counts.insert(DataType::Apps, 1);
    data.counts.insert(DataType::DeviceInfo, 12);
    data.counts.insert(DataType::Autofill, 2);
    data.counts.insert(DataType::AutofillWalletCredential, 3);
    data.counts.insert(DataType::Bookmarks, 4);
    data.counts.insert(DataType::Extensions, 5);
    data.counts.insert(DataType::Passwords, 6);
    data.counts.insert(DataType::Preferences, 7);
    data.counts.insert(DataType::ReadingList, 8);
    data.counts.insert(DataType::Sessions, 9);
    data.counts.insert(DataType::Themes, 10);
    data.counts.insert(DataType::AutofillWalletMetadata, 11);

    h.recorder(&profile).record_metrics(&gaia_id, &data);

    let p = SMART_SELECTION_PREFIX;
    let a = ".Account0";
    expect_unique(&histograms, &format!("{p}IsManaged{a}"), 0);
    expect_unique(&histograms, &format!("{p}IsSupervised{a}"), 0);
    expect_unique(&histograms, &format!("{p}IsPrimary{a}"), 0);

    expect_unique(&histograms, &format!("{p}APP{a}"), 1);
    expect_unique(&histograms, &format!("{p}DEVICE_INFO{a}"), 12);
    expect_unique(&histograms, &format!("{p}APP{a}.Profile1"), 1);
    expect_unique(&histograms, &format!("{p}AUTOFILL{a}"), 2);
    expect_unique(&histograms, &format!("{p}AUTOFILL_WALLET_CREDENTIAL{a}"), 3);
    expect_unique(&histograms, &format!("{p}BOOKMARK{a}"), 4);
    expect_unique(&histograms, &format!("{p}EXTENSION{a}"), 5);
    expect_unique(&histograms, &format!("{p}PASSWORD{a}"), 6);
    expect_unique(&histograms, &format!("{p}PREFERENCE{a}"), 7);
    expect_unique(&histograms, &format!("{p}READING_LIST{a}"), 8);
    expect_unique(&histograms, &format!("{p}SESSION{a}"), 9);
    expect_unique(&histograms, &format!("{p}THEME{a}"), 10);
    expect_unique(&histograms, &format!("{p}WALLET_METADATA{a}"), 11);
}

#[test]
fn record_metrics_supervised() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));

    let info = h.identity.make_account_available("supervised@example.com");
    let gaia_id = info.gaia.clone();
    h.identity
        .update_account(&info, Tribool::False, Tribool::True);
    h.allocate(&gaia_id);

    h.recorder(&profile)
        .record_metrics(&gaia_id, &AccountPreviewData::default());

    expect_unique(
        &histograms,
        &format!("{SMART_SELECTION_PREFIX}IsSupervised.Account0"),
        1,
    );
}

#[test]
fn drop_accounts_above_five() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));

    for i in 0..5 {
        h.allocate(&gaia(&format!("gaia_id_{i}")));
    }

    let info = h.identity.make_account_available("user5@example.com");
    let gaia_id = info.gaia.clone();
    h.identity
        .update_account(&info, Tribool::False, Tribool::Unknown);

    h.recorder(&profile)
        .record_metrics(&gaia_id, &AccountPreviewData::default());

    // The recorder writes only these names for an account with no counts.
    let mut names = Vec::new();
    for index in 0..=5 {
        for flag in ["IsManaged", "IsSupervised", "IsPrimary"] {
            names.extend(with_profile_suffix(&format!(
                "{SMART_SELECTION_PREFIX}{flag}.Account{index}"
            )));
        }
    }
    assert!(recorded(&histograms, &names).is_empty());
}

#[test]
fn record_metrics_profile_overflow() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(25));

    let info = h.identity.make_account_available("user@example.com");
    let gaia_id = info.gaia.clone();
    h.identity
        .update_account(&info, Tribool::False, Tribool::False);
    h.allocate(&gaia_id);

    let mut data = AccountPreviewData::default();
    data.counts.insert(DataType::Bookmarks, 1);
    data.counts.insert(DataType::Passwords, 12);

    h.recorder(&profile).record_metrics(&gaia_id, &data);

    let p = SMART_SELECTION_PREFIX;
    let a = ".Account0";
    expect_unique(&histograms, &format!("{p}BOOKMARK{a}"), 1);
    expect_unique(&histograms, &format!("{p}PASSWORD{a}"), 12);
    expect_unique(&histograms, &format!("{p}BOOKMARK{a}.Profile20Plus"), 1);
}

#[test]
fn record_selection_heuristic_scores_signed_out_profile_single_account() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));

    let mut data = AccountPreviewData::default();
    data.counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));
    data.counts.insert(
        DataType::Bookmarks,
        BOOKMARKS_MEDIAN_THRESHOLD.get(&h.features),
    );
    // Passwords (Q3 -> score 8) + Bookmarks (Median -> score 4) = 12.

    let accounts = [ctx("user0", Some(&data))];
    let selection = preferred(&h, &accounts);
    h.recorder(&profile)
        .record_selection_heuristic_result(&accounts, &selection);

    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason",
        AccountPreviewSelectionReason::SyncDataScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason.Profile1",
        AccountPreviewSelectionReason::SyncDataScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount.Profile1",
        12,
    );
    assert_eq!(
        recorded(&histograms, &score_names()),
        BTreeMap::from([
            (
                "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount".to_string(),
                1
            ),
            (
                "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount.Profile1"
                    .to_string(),
                1
            ),
        ])
    );
    expect_total(
        &histograms,
        "Signin.SelectionHeuristicScore.OtherAccount",
        0,
    );
    expect_total(
        &histograms,
        "Signin.SelectionHeuristicScore.OtherAccount.Profile1",
        0,
    );

    assert_eq!(
        h.prefs
            .get_time(ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF),
        h.now()
    );
}

#[test]
fn record_selection_heuristic_scores_signed_in_profile_single_account() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));
    let primary = h.identity.make_primary_account_available("user0@gmail.com");

    let mut data = AccountPreviewData::default();
    data.counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));
    data.counts.insert(
        DataType::Bookmarks,
        BOOKMARKS_MEDIAN_THRESHOLD.get(&h.features),
    );
    // Score = 12

    let accounts = [ctx(primary.gaia.as_str(), Some(&data))];
    let selection = preferred(&h, &accounts);
    h.recorder(&profile)
        .record_selection_heuristic_result(&accounts, &selection);

    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason",
        AccountPreviewSelectionReason::SyncDataScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason.Profile1",
        AccountPreviewSelectionReason::SyncDataScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PrimaryAccount.SingleAccount",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PrimaryAccount.SingleAccount.Profile1",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount.Profile1",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.SingleAccount",
        0,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.SingleAccount.Profile1",
        0,
    );
    expect_total(
        &histograms,
        "Signin.SelectionHeuristicScore.OtherAccount",
        0,
    );
}

#[test]
fn record_selection_heuristic_scores_signed_in_profile_primary_equals_preferred() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));
    let primary = h.identity.make_primary_account_available("user0@gmail.com");

    // Score = 8 + 4 = 12
    let mut data0 = AccountPreviewData::default();
    data0
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));
    data0.counts.insert(
        DataType::Bookmarks,
        BOOKMARKS_MEDIAN_THRESHOLD.get(&h.features),
    );
    // Score = 4
    let mut data1 = AccountPreviewData::default();
    data1.counts.insert(
        DataType::Passwords,
        PASSWORDS_MEDIAN_THRESHOLD.get(&h.features),
    );
    // Score = 4 + 2 = 6
    let mut data2 = AccountPreviewData::default();
    data2.counts.insert(
        DataType::Passwords,
        PASSWORDS_MEDIAN_THRESHOLD.get(&h.features),
    );
    data2
        .counts
        .insert(DataType::Autofill, AUTOFILL_Q1_THRESHOLD.get(&h.features));

    let accounts = [
        ctx(primary.gaia.as_str(), Some(&data0)),
        ctx("user1", Some(&data1)),
        ctx("user2", Some(&data2)),
    ];
    let selection = preferred(&h, &accounts);
    h.recorder(&profile)
        .record_selection_heuristic_result(&accounts, &selection);

    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason",
        AccountPreviewSelectionReason::SyncDataScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason.Profile1",
        AccountPreviewSelectionReason::SyncDataScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PrimaryAccount.MultipleAccounts",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PrimaryAccount.MultipleAccounts.Profile1",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.MultipleAccounts",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.MultipleAccounts.Profile1",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.MultipleAccounts",
        0,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.MultipleAccounts.Profile1",
        0,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.OtherAccount",
        6,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.OtherAccount.Profile1",
        6,
    );
}

#[test]
fn record_selection_heuristic_scores_primary_different_from_preferred_no_other() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));
    let primary = h.identity.make_primary_account_available("user0@gmail.com");

    // Score = 2, single device
    let mut data0 = AccountPreviewData::default();
    data0
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q1_THRESHOLD.get(&h.features));
    // Score = 12, cross device
    let mut data1 = AccountPreviewData::default();
    data1
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));
    data1.counts.insert(
        DataType::Bookmarks,
        BOOKMARKS_MEDIAN_THRESHOLD.get(&h.features),
    );
    data1.devices.push(phone());

    let accounts = [
        ctx(primary.gaia.as_str(), Some(&data0)),
        ctx("user1", Some(&data1)),
    ];
    let selection = preferred(&h, &accounts);
    h.recorder(&profile)
        .record_selection_heuristic_result(&accounts, &selection);

    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason",
        AccountPreviewSelectionReason::SyncDataScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason.Profile1",
        AccountPreviewSelectionReason::SyncDataScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PrimaryAccount.MultipleAccounts",
        2,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.MultipleAccounts",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.MultipleAccounts",
        1,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.MultipleAccounts.Profile1",
        1,
    );
    expect_total(
        &histograms,
        "Signin.SelectionHeuristicScore.OtherAccount",
        0,
    );
}

#[test]
fn record_selection_heuristic_scores_primary_different_from_preferred_with_other() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));
    let primary = h.identity.make_primary_account_available("user0@gmail.com");

    // Score = 2, single device
    let mut data0 = AccountPreviewData::default();
    data0
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q1_THRESHOLD.get(&h.features));
    // Score = 12, cross device
    let mut data1 = AccountPreviewData::default();
    data1
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));
    data1.counts.insert(
        DataType::Bookmarks,
        BOOKMARKS_MEDIAN_THRESHOLD.get(&h.features),
    );
    data1.devices.push(phone());
    // Score = 4
    let mut data2 = AccountPreviewData::default();
    data2.counts.insert(
        DataType::Passwords,
        PASSWORDS_MEDIAN_THRESHOLD.get(&h.features),
    );
    // Score = 4 + 2 + 2 = 8
    let mut data3 = AccountPreviewData::default();
    data3.counts.insert(
        DataType::Passwords,
        PASSWORDS_MEDIAN_THRESHOLD.get(&h.features),
    );
    data3
        .counts
        .insert(DataType::Autofill, AUTOFILL_Q1_THRESHOLD.get(&h.features));
    data3.counts.insert(
        DataType::AutofillWalletMetadata,
        AUTOFILL_WALLET_METADATA_Q1_THRESHOLD.get(&h.features),
    );

    let accounts = [
        ctx(primary.gaia.as_str(), Some(&data0)),
        ctx("user1", Some(&data1)),
        ctx("user2", Some(&data2)),
        ctx("user3", Some(&data3)),
    ];
    let selection = preferred(&h, &accounts);
    h.recorder(&profile)
        .record_selection_heuristic_result(&accounts, &selection);

    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason",
        AccountPreviewSelectionReason::SyncDataScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason.Profile1",
        AccountPreviewSelectionReason::SyncDataScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PrimaryAccount.MultipleAccounts",
        2,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.MultipleAccounts",
        12,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.MultipleAccounts",
        1,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.MultipleAccounts.Profile1",
        1,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristicScore.OtherAccount",
        8,
    );
}

#[test]
fn record_selection_heuristic_scores_priority1_non_regular_default() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));

    let data0 = AccountPreviewData::default();
    let mut data1 = AccountPreviewData::default();
    data1
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));

    let mut managed = ctx("user0", Some(&data0));
    managed.is_managed = true;
    let accounts = [managed, ctx("user1", Some(&data1))];
    let selection = preferred(&h, &accounts);
    h.recorder(&profile)
        .record_selection_heuristic_result(&accounts, &selection);

    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason",
        AccountPreviewSelectionReason::NonRegularDefault as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason.Profile1",
        AccountPreviewSelectionReason::NonRegularDefault as i64,
    );
    assert!(recorded(&histograms, &score_names()).is_empty());
    assert_eq!(
        h.prefs
            .get_time(ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF),
        h.now()
    );
}

#[test]
fn record_selection_heuristic_scores_priority2_aga_account() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));

    let mut data0 = AccountPreviewData::default();
    data0.counts.insert(
        DataType::Passwords,
        PASSWORDS_MEDIAN_THRESHOLD.get(&h.features),
    );
    let mut data1 = AccountPreviewData::default();
    data1
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));

    let mut external = ctx("user1", Some(&data1));
    external.is_external_app_primary = true;
    let accounts = [ctx("user0", Some(&data0)), external];
    let selection = preferred(&h, &accounts);
    h.recorder(&profile)
        .record_selection_heuristic_result(&accounts, &selection);

    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason",
        AccountPreviewSelectionReason::ExternalAppPrimary as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason.Profile1",
        AccountPreviewSelectionReason::ExternalAppPrimary as i64,
    );
    assert!(recorded(&histograms, &score_names()).is_empty());
    assert_eq!(
        h.prefs
            .get_time(ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF),
        h.now()
    );
}

#[test]
fn record_selection_heuristic_scores_priority2_aga_account_different_from_primary() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));
    let primary = h.identity.make_primary_account_available("user0@gmail.com");

    let mut data = AccountPreviewData::default();
    data.counts.insert(
        DataType::Passwords,
        PASSWORDS_MEDIAN_THRESHOLD.get(&h.features),
    );

    let mut primary_ctx = ctx(primary.gaia.as_str(), Some(&data));
    primary_ctx.is_primary = true;
    let mut external = ctx("user1", Some(&data));
    external.is_external_app_primary = true;
    let accounts = [primary_ctx, external];
    let selection = preferred(&h, &accounts);
    h.recorder(&profile)
        .record_selection_heuristic_result(&accounts, &selection);

    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason",
        AccountPreviewSelectionReason::ExternalAppPrimary as i64,
    );
    let expected = "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.ExternalAppPrimary.MultipleAccounts";
    assert_eq!(
        recorded(&histograms, &score_names()),
        BTreeMap::from([
            (expected.to_string(), 1),
            (format!("{expected}.Profile1"), 1)
        ])
    );
    expect_unique(&histograms, expected, 1);
    expect_unique(&histograms, &format!("{expected}.Profile1"), 1);
    assert_eq!(
        h.prefs
            .get_time(ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF),
        h.now()
    );
}

#[test]
fn record_selection_heuristic_scores_priority2_aga_account_is_primary() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));
    let primary = h.identity.make_primary_account_available("user0@gmail.com");

    let mut data = AccountPreviewData::default();
    data.counts.insert(
        DataType::Passwords,
        PASSWORDS_MEDIAN_THRESHOLD.get(&h.features),
    );

    // Managed accounts are excluded from the regular account count suffix.
    let mut primary_ctx = ctx(primary.gaia.as_str(), Some(&data));
    primary_ctx.is_primary = true;
    primary_ctx.is_external_app_primary = true;
    let mut managed = ctx("user1", Some(&data));
    managed.is_managed = true;
    let accounts = [primary_ctx, managed];
    let selection = preferred(&h, &accounts);
    h.recorder(&profile)
        .record_selection_heuristic_result(&accounts, &selection);

    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason",
        AccountPreviewSelectionReason::ExternalAppPrimary as i64,
    );
    let expected = "Signin.SelectionHeuristicScore.IsPrimaryDifferentFromPreferred.ExternalAppPrimary.SingleAccount";
    assert_eq!(
        recorded(&histograms, &score_names()),
        BTreeMap::from([
            (expected.to_string(), 1),
            (format!("{expected}.Profile1"), 1)
        ])
    );
    expect_unique(&histograms, expected, 0);
    expect_unique(&histograms, &format!("{expected}.Profile1"), 0);
}

#[test]
fn record_selection_heuristic_scores_daily_rate_limit() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));

    let mut data = AccountPreviewData::default();
    data.counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));
    let accounts = [ctx("user0", Some(&data))];
    let selection = preferred(&h, &accounts);
    let recorder = h.recorder(&profile);

    // 1st recording succeeds.
    recorder.record_selection_heuristic_result(&accounts, &selection);
    expect_total(&histograms, "Signin.SelectionHeuristic.Reason", 1);
    expect_total(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount",
        1,
    );

    // 2nd call immediately after is rate-limited.
    recorder.record_selection_heuristic_result(&accounts, &selection);
    expect_total(&histograms, "Signin.SelectionHeuristic.Reason", 1);
    expect_total(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount",
        1,
    );

    // Fast forward 23 hours: still rate-limited.
    h.clock.advance(TimeDelta::from_hours(23));
    recorder.record_selection_heuristic_result(&accounts, &selection);
    expect_total(&histograms, "Signin.SelectionHeuristic.Reason", 1);
    expect_total(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount",
        1,
    );

    // Fast forward 2 more hours (total 25 hours): records again.
    h.clock.advance(TimeDelta::from_hours(2));
    recorder.record_selection_heuristic_result(&accounts, &selection);
    expect_total(&histograms, "Signin.SelectionHeuristic.Reason", 2);
    expect_total(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount",
        2,
    );
}

#[test]
fn record_switching_heuristic_result_and_daily_rate_limit() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));

    let primary_data = AccountPreviewData::default();
    let mut secondary_data = AccountPreviewData::default();
    secondary_data
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q1_THRESHOLD.get(&h.features));
    secondary_data.devices.push(DevicePreview::default());

    let mut primary_ctx = ctx("primary", Some(&primary_data));
    primary_ctx.is_primary = true;
    let accounts = [primary_ctx, ctx("secondary", Some(&secondary_data))];
    let result = switching(&h, &accounts);
    let recorder = h.recorder(&profile);

    // 1st recording succeeds.
    recorder.record_switching_heuristic_result(&result);
    expect_unique(
        &histograms,
        "Signin.SwitchingHeuristic.WouldShowPromo2",
        AccountSwitchingSelectionOutcome::WouldShowLowPrimaryScore as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SwitchingHeuristic.WouldShowPromo2.Profile1",
        AccountSwitchingSelectionOutcome::WouldShowLowPrimaryScore as i64,
    );
    assert_eq!(
        h.prefs
            .get_time(ACCOUNT_PREVIEW_SWITCHING_HEURISTIC_LAST_RECORDED_PREF),
        h.now()
    );

    // 2nd call immediately after is rate-limited.
    recorder.record_switching_heuristic_result(&result);
    expect_total(&histograms, "Signin.SwitchingHeuristic.WouldShowPromo2", 1);

    // Fast forward 23 hours: still rate-limited.
    h.clock.advance(TimeDelta::from_hours(23));
    recorder.record_switching_heuristic_result(&result);
    expect_total(&histograms, "Signin.SwitchingHeuristic.WouldShowPromo2", 1);

    // Fast forward 2 more hours (total 25 hours): records again.
    h.clock.advance(TimeDelta::from_hours(2));
    recorder.record_switching_heuristic_result(&result);
    expect_total(&histograms, "Signin.SwitchingHeuristic.WouldShowPromo2", 2);
}

#[test]
fn record_selection_heuristic_scores_no_selection_signed_in_on_other_profile() {
    let h = Harness::new();
    let (histograms, profile) = new_profile(Some(1));

    let mut data0 = AccountPreviewData::default();
    data0
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));

    let mut ctx0 = ctx("user0", Some(&data0));
    ctx0.is_signed_in_on_other_profile = true;
    let accounts = [ctx0];
    let selection = preferred(&h, &accounts);
    h.recorder(&profile)
        .record_selection_heuristic_result(&accounts, &selection);

    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason",
        AccountPreviewSelectionReason::NoSelectionSignedInOnOtherProfile as i64,
    );
    expect_unique(
        &histograms,
        "Signin.SelectionHeuristic.Reason.Profile1",
        AccountPreviewSelectionReason::NoSelectionSignedInOnOtherProfile as i64,
    );
    expect_total(
        &histograms,
        "Signin.SelectionHeuristicScore.PreferredAccount.SingleAccount",
        0,
    );
    assert_eq!(
        h.prefs
            .get_time(ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF),
        h.now()
    );
}

#[test]
fn record_blessed_account_status() {
    let cases = [
        (BlessedAccountStatus::BlessedAccount, "BlessedAccount"),
        (
            BlessedAccountStatus::OtherAccountWithBlessedAvailable,
            "OtherAccountWithBlessedAvailable",
        ),
        (BlessedAccountStatus::NoBlessedAccount, "NoBlessedAccount"),
        (BlessedAccountStatus::SingleAccount, "SingleAccount"),
    ];
    let access_point = AccessPoint::BookmarkBubble;

    for (status, suffix) in cases {
        let h = Harness::new();
        let (histograms, profile) = new_profile(Some(1));
        h.recorder(&profile)
            .record_blessed_account_status(status, access_point);

        let name = format!("Signin.BlessedAccount.SigninStatus.{suffix}");
        let mut candidates = Vec::new();
        for other in [
            "BlessedAccount",
            "OtherAccountWithBlessedAvailable",
            "NoBlessedAccount",
            "SingleAccount",
        ] {
            candidates.extend(with_profile_suffix(&format!(
                "Signin.BlessedAccount.SigninStatus.{other}"
            )));
        }
        assert_eq!(
            recorded(&histograms, &candidates),
            BTreeMap::from([(name.clone(), 1), (format!("{name}.Profile1"), 1)]),
            "{suffix}"
        );
        expect_unique(&histograms, &name, access_point as i64);
        expect_unique(
            &histograms,
            &format!("{name}.Profile1"),
            access_point as i64,
        );
    }
}

/// The names of `Signin.BlessedAccount.DailyState.{signin_state}`, with and
/// without the `.Profile1` suffix.
fn daily_state_names(signin_state: &str) -> Vec<String> {
    with_profile_suffix(&format!("Signin.BlessedAccount.DailyState.{signin_state}")).to_vec()
}

/// Records the daily state of `accounts` into a new histogram set, which it
/// returns. The rate-limit pref is cleared first, as the C++ test does.
fn record_daily(h: &Harness, accounts: &[AccountPreviewHeuristicContext<'_>]) -> Histograms {
    h.prefs
        .clear_pref(ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF);
    let (histograms, profile) = new_profile(Some(1));
    let selection = preferred(h, accounts);
    let switching_result = switching(h, accounts);
    h.recorder(&profile).record_daily_blessed_account_state(
        accounts,
        &selection,
        &switching_result,
    );
    histograms
}

#[test]
fn record_daily_blessed_account_state_signed_in() {
    let h = Harness::new();
    let primary = h
        .identity
        .make_primary_account_available("primary@gmail.com");
    let primary_gaia = primary.gaia.as_str().to_string();

    let mut low_data = AccountPreviewData::default();
    low_data
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q1_THRESHOLD.get(&h.features));
    let mut low_cross_device_data = low_data.clone();
    low_cross_device_data.devices.push(DevicePreview::default());
    let mut high_cross_device_data = AccountPreviewData::default();
    high_cross_device_data
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));
    high_cross_device_data
        .devices
        .push(DevicePreview::default());

    let record_and_expect = |accounts: &[AccountPreviewHeuristicContext<'_>],
                             expected: BlessedAccountDailyState| {
        let histograms = record_daily(&h, accounts);
        assert_eq!(
            recorded(&histograms, &daily_state_names("SignedIn")),
            BTreeMap::from([
                ("Signin.BlessedAccount.DailyState.SignedIn".to_string(), 1),
                (
                    "Signin.BlessedAccount.DailyState.SignedIn.Profile1".to_string(),
                    1
                ),
            ])
        );
        expect_unique(
            &histograms,
            "Signin.BlessedAccount.DailyState.SignedIn",
            expected as i64,
        );
        expect_unique(
            &histograms,
            "Signin.BlessedAccount.DailyState.SignedIn.Profile1",
            expected as i64,
        );
    };

    // Single account (even without preview data).
    let mut primary_ctx = ctx(&primary_gaia, Some(&low_data));
    primary_ctx.is_primary = true;
    record_and_expect(&[primary_ctx], BlessedAccountDailyState::SingleAccount);
    let mut primary_ctx = ctx(&primary_gaia, None);
    primary_ctx.is_primary = true;
    record_and_expect(&[primary_ctx], BlessedAccountDailyState::SingleAccount);

    // Primary is blessed (sync data score).
    let mut primary_ctx = ctx(&primary_gaia, Some(&high_cross_device_data));
    primary_ctx.is_primary = true;
    record_and_expect(
        &[primary_ctx, ctx("secondary", Some(&low_data))],
        BlessedAccountDailyState::BlessedAccount,
    );

    // Primary is blessed (AGA external app primary).
    let mut primary_ctx = ctx(&primary_gaia, Some(&low_data));
    primary_ctx.is_primary = true;
    primary_ctx.is_external_app_primary = true;
    record_and_expect(
        &[primary_ctx, ctx("secondary", Some(&high_cross_device_data))],
        BlessedAccountDailyState::BlessedAccount,
    );

    // Primary is not blessed, but not switching-eligible (primary already has
    // other devices).
    let mut primary_ctx = ctx(&primary_gaia, Some(&low_cross_device_data));
    primary_ctx.is_primary = true;
    record_and_expect(
        &[primary_ctx, ctx("secondary", Some(&high_cross_device_data))],
        BlessedAccountDailyState::OtherAccountWithBlessedAvailable,
    );

    // Primary is not blessed and switching heuristic would show promo.
    let mut primary_ctx = ctx(&primary_gaia, Some(&low_data));
    primary_ctx.is_primary = true;
    record_and_expect(
        &[primary_ctx, ctx("secondary", Some(&high_cross_device_data))],
        BlessedAccountDailyState::OtherAccountWithSwitchingEligible,
    );

    // No blessed account: managed primary.
    let mut primary_ctx = ctx(&primary_gaia, Some(&low_data));
    primary_ctx.is_primary = true;
    primary_ctx.is_managed = true;
    record_and_expect(
        &[primary_ctx, ctx("secondary", Some(&high_cross_device_data))],
        BlessedAccountDailyState::NoBlessedAccount,
    );

    // Incomplete data: regular secondary missing preview data.
    let mut primary_ctx = ctx(&primary_gaia, Some(&low_data));
    primary_ctx.is_primary = true;
    record_and_expect(
        &[primary_ctx, ctx("secondary", None)],
        BlessedAccountDailyState::IncompleteData,
    );

    // Incomplete data: regular secondary missing preview data even when the
    // primary is AGA external app primary.
    let mut primary_ctx = ctx(&primary_gaia, Some(&low_data));
    primary_ctx.is_primary = true;
    primary_ctx.is_external_app_primary = true;
    record_and_expect(
        &[primary_ctx, ctx("secondary", None)],
        BlessedAccountDailyState::IncompleteData,
    );

    // Non-regular secondary missing preview data does not block a blessed
    // account.
    let mut primary_ctx = ctx(&primary_gaia, Some(&high_cross_device_data));
    primary_ctx.is_primary = true;
    let mut managed_secondary = ctx("secondary", None);
    managed_secondary.is_managed = true;
    record_and_expect(
        &[primary_ctx, managed_secondary],
        BlessedAccountDailyState::BlessedAccount,
    );

    // No blessed account: preferred secondary already signed in on another
    // profile (e.g. after switching into a new profile).
    let mut primary_ctx = ctx(&primary_gaia, Some(&low_data));
    primary_ctx.is_primary = true;
    let mut other_profile = ctx("secondary", Some(&high_cross_device_data));
    other_profile.is_signed_in_on_other_profile = true;
    record_and_expect(
        &[primary_ctx, other_profile],
        BlessedAccountDailyState::NoBlessedAccount,
    );

    // Daily rate limit: records once, suppresses calls within 23 hours, and
    // records again after 24 hours.
    let mut primary_ctx = ctx(&primary_gaia, Some(&high_cross_device_data));
    primary_ctx.is_primary = true;
    let rate_limit_accounts = [primary_ctx, ctx("secondary", Some(&low_data))];
    let selection = preferred(&h, &rate_limit_accounts);
    let switching_result = switching(&h, &rate_limit_accounts);
    h.prefs
        .clear_pref(ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF);
    let (histograms, profile) = new_profile(Some(1));
    let recorder = h.recorder(&profile);
    let blessed = BlessedAccountDailyState::BlessedAccount as i64;
    let daily = "Signin.BlessedAccount.DailyState.SignedIn";
    recorder.record_daily_blessed_account_state(
        &rate_limit_accounts,
        &selection,
        &switching_result,
    );
    expect_unique(&histograms, daily, blessed);

    // Rate-limited: 22 hours after the first recording.
    h.clock.advance(TimeDelta::from_hours(22));
    recorder.record_daily_blessed_account_state(
        &rate_limit_accounts,
        &selection,
        &switching_result,
    );
    expect_unique(&histograms, daily, blessed);

    // 24 hours after the first recording: recorded again, so the same sample
    // is now there twice.
    h.clock.advance(TimeDelta::from_hours(2));
    recorder.record_daily_blessed_account_state(
        &rate_limit_accounts,
        &selection,
        &switching_result,
    );
    assert_eq!(histograms.samples(daily), vec![blessed, blessed]);

    // Primary account in persistent auth error.
    h.identity.set_invalid_refresh_token_for_primary_account();
    let mut primary_ctx = ctx(&primary_gaia, None);
    primary_ctx.is_primary = true;
    record_and_expect(
        &[primary_ctx, ctx("secondary", Some(&high_cross_device_data))],
        BlessedAccountDailyState::PrimaryAccountInAuthError,
    );
}

#[test]
fn record_daily_blessed_account_state_signed_out() {
    let h = Harness::new();

    let mut low_data = AccountPreviewData::default();
    low_data
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q1_THRESHOLD.get(&h.features));
    let mut high_data = AccountPreviewData::default();
    high_data
        .counts
        .insert(DataType::Passwords, PASSWORDS_Q3_THRESHOLD.get(&h.features));
    high_data.devices.push(DevicePreview::default());

    // Empty contexts do not record or update the rate-limit timestamp.
    {
        let (histograms, profile) = new_profile(Some(1));
        let selection = preferred(&h, &[]);
        let switching_result = switching(&h, &[]);
        h.recorder(&profile)
            .record_daily_blessed_account_state(&[], &selection, &switching_result);
        assert!(recorded(&histograms, &daily_state_names("SignedOut")).is_empty());
        assert!(h
            .prefs
            .get_time(ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF)
            .is_null());
    }

    let record_and_expect = |accounts: &[AccountPreviewHeuristicContext<'_>],
                             expected: BlessedAccountDailyState| {
        let histograms = record_daily(&h, accounts);
        assert_eq!(
            recorded(&histograms, &daily_state_names("SignedOut")),
            BTreeMap::from([
                ("Signin.BlessedAccount.DailyState.SignedOut".to_string(), 1),
                (
                    "Signin.BlessedAccount.DailyState.SignedOut.Profile1".to_string(),
                    1
                ),
            ])
        );
        expect_unique(
            &histograms,
            "Signin.BlessedAccount.DailyState.SignedOut",
            expected as i64,
        );
        expect_unique(
            &histograms,
            "Signin.BlessedAccount.DailyState.SignedOut.Profile1",
            expected as i64,
        );
    };

    // Single account.
    record_and_expect(
        &[ctx("user0", Some(&low_data))],
        BlessedAccountDailyState::SingleAccount,
    );

    // Default account is blessed.
    record_and_expect(
        &[
            ctx("user0", Some(&high_data)),
            ctx("user1", Some(&low_data)),
        ],
        BlessedAccountDailyState::BlessedAccount,
    );

    // Non-default account is blessed (sync data score).
    record_and_expect(
        &[
            ctx("user0", Some(&low_data)),
            ctx("user1", Some(&high_data)),
        ],
        BlessedAccountDailyState::OtherAccountWithBlessedAvailable,
    );

    // Non-default account is blessed (AGA external app primary).
    let mut external = ctx("user1", Some(&low_data));
    external.is_external_app_primary = true;
    record_and_expect(
        &[ctx("user0", Some(&high_data)), external],
        BlessedAccountDailyState::OtherAccountWithBlessedAvailable,
    );

    // No blessed account: managed default.
    let mut managed = ctx("user0", Some(&low_data));
    managed.is_managed = true;
    record_and_expect(
        &[managed, ctx("user1", Some(&high_data))],
        BlessedAccountDailyState::NoBlessedAccount,
    );

    // Incomplete data: regular candidate missing preview data.
    record_and_expect(
        &[ctx("user0", Some(&low_data)), ctx("user1", None)],
        BlessedAccountDailyState::IncompleteData,
    );

    // No blessed account: preferred account already signed in on another
    // profile.
    let mut other_profile = ctx("user1", Some(&high_data));
    other_profile.is_signed_in_on_other_profile = true;
    record_and_expect(
        &[ctx("user0", Some(&low_data)), other_profile],
        BlessedAccountDailyState::NoBlessedAccount,
    );
}
