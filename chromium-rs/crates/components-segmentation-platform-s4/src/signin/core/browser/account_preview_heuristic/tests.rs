// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `account_preview_heuristic_unittest.cc`. The C++ `switches::*.Get()`
//! values are read from the feature list that the tests build, with the same
//! feature enabled as the C++ `ScopedFeatureList`.

use chromium_base::feature::{FeatureList, FeatureParam};
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::sync_enums::{
    SyncEnums_DeviceFormFactor, SyncEnums_OsType,
};
use components_metrics_s2::account_preview_data::{AccountPreviewData, DevicePreview};
use components_metrics_s2::account_preview_data_service::{
    PreferredDataTypeInfo, PreferredDeviceInfo, SyncDataQuartile,
};
use components_signin_s3::signin_switches::{
    self, ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT, PASSWORDS_MEDIAN_THRESHOLD,
    PASSWORDS_Q1_THRESHOLD, PASSWORDS_Q3_THRESHOLD,
};
use components_sync_base_2::data_type::{DataType, DataTypeSet};
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::{
    compute_account_preview_preference, compute_account_switching_selection,
    compute_best_cross_device_account, compute_preferred_account_for_signin,
    AccountPreviewHeuristicContext, AccountPreviewSelectionReason,
    AccountSwitchingSelectionOutcome, AccountSwitchingSelectionResult,
};

/// The feature list of the tests: the preferred account feature is enabled, as
/// the C++ `ScopedFeatureList` does.
fn features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&ENABLE_ACCOUNT_PREVIEW_PREFERRED_ACCOUNT, true);
    features
}

/// The value of a threshold param, as C++ `switches::k*.Get()` gives it.
fn threshold(param: &FeatureParam<usize>) -> usize {
    param.get(&features())
}

fn gaia(id: &str) -> GaiaId {
    GaiaId::new(id.to_string())
}

fn now() -> Time {
    crate::system_clock::now()
}

/// `CreateDevicePreview`.
fn create_device_preview(
    guid: &str,
    last_updated: Time,
    form_factor: SyncEnums_DeviceFormFactor,
    interested_data_types: &[DataType],
) -> DevicePreview {
    DevicePreview {
        cache_guid: guid.to_string(),
        last_updated,
        os_type: SyncEnums_OsType::OS_TYPE_UNSPECIFIED,
        form_factor,
        interested_data_types: DataTypeSet::from_types(interested_data_types),
    }
}

/// `DataTypeCountsForTesting`. A zero count is not set.
#[derive(Default)]
struct Counts {
    passwords: usize,
    bookmarks: usize,
    autofill: usize,
    wallet: usize,
    reading_list: usize,
    extensions: usize,
}

/// `CreatePreviewData`.
fn create_preview_data(counts: Counts, devices: Vec<DevicePreview>) -> AccountPreviewData {
    let mut data = AccountPreviewData::default();
    let mut set = |data_type: DataType, count: usize| {
        if count > 0 {
            data.counts.insert(data_type, count);
        }
    };
    set(DataType::Passwords, counts.passwords);
    set(DataType::Bookmarks, counts.bookmarks);
    set(DataType::Autofill, counts.autofill);
    set(DataType::AutofillWalletMetadata, counts.wallet);
    set(DataType::ReadingList, counts.reading_list);
    set(DataType::Extensions, counts.extensions);
    data.devices = devices;
    data
}

/// A context for `preview_data`, with the flags of the C++ defaults.
fn context<'a>(
    id: &str,
    preview_data: &'a AccountPreviewData,
) -> AccountPreviewHeuristicContext<'a> {
    AccountPreviewHeuristicContext {
        gaia_id: gaia(id),
        preview_data: Some(preview_data),
        ..Default::default()
    }
}

fn desktop() -> SyncEnums_DeviceFormFactor {
    SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_DESKTOP
}

fn phone() -> SyncEnums_DeviceFormFactor {
    SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE
}

fn info(data_type: DataType, quartile: SyncDataQuartile) -> PreferredDataTypeInfo {
    PreferredDataTypeInfo {
        data_type,
        quartile,
    }
}

/// `ComputeAccountPreviewPreference` for `gaia_id`, which is always present.
fn preference_of(
    gaia_id: &str,
    data: &AccountPreviewData,
) -> components_metrics_s2::account_preview_data_service::AccountPreviewPreference {
    compute_account_preview_preference(&gaia(gaia_id), data, &features())
        .unwrap_or_else(|| panic!("the preference is always computed"))
}

/// The preferred account of `accounts`.
fn preferred(
    accounts: &[AccountPreviewHeuristicContext<'_>],
) -> Option<components_metrics_s2::account_preview_data_service::AccountPreviewPreference> {
    compute_preferred_account_for_signin(accounts, &features()).preference
}

#[test]
fn compute_account_preview_preference_preferred_data_types_ranking_and_quartile() {
    // Passwords: 2 * Median (ratio=2.0, quartile=kMedianToQ3)
    // Bookmarks: Median (ratio=1.0, quartile=kMedianToQ3)
    // Autofill: Q1 / 2 (ratio < 1.0, quartile=kBelowQ1)
    // Wallet: 0 -> Excluded
    let data = create_preview_data(
        Counts {
            passwords: 2 * threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_MEDIAN_THRESHOLD),
            autofill: threshold(&signin_switches::AUTOFILL_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let pref = preference_of("user1", &data);
    assert_eq!(pref.gaia_id, gaia("user1"));
    assert_eq!(
        pref.preferred_data_types,
        vec![
            info(DataType::Passwords, SyncDataQuartile::MedianToQ3),
            info(DataType::Bookmarks, SyncDataQuartile::MedianToQ3),
            info(DataType::Autofill, SyncDataQuartile::BelowQ1),
        ]
    );
    assert!(pref.preferred_data_types[0].is_above_or_at_median());
    assert!(pref.preferred_data_types[1].is_above_or_at_median());
    assert!(!pref.preferred_data_types[2].is_above_or_at_median());
}

#[test]
fn compute_account_preview_preference_preferred_data_types_none_above_median() {
    // Passwords: Q1 / 4, Autofill: Q1 - 1
    // Autofill has a higher ratio to its median than Passwords, but both are
    // below their respective Q1 thresholds.
    let data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 4,
            autofill: threshold(&signin_switches::AUTOFILL_Q1_THRESHOLD) - 1,
            ..Default::default()
        },
        vec![],
    );
    let pref = preference_of("user1", &data);
    assert_eq!(
        pref.preferred_data_types,
        vec![
            info(DataType::Autofill, SyncDataQuartile::BelowQ1),
            info(DataType::Passwords, SyncDataQuartile::BelowQ1),
        ]
    );
    assert!(!pref.preferred_data_types[0].is_above_or_at_median());
    assert!(!pref.preferred_data_types[1].is_above_or_at_median());
}

#[test]
fn compute_account_preview_preference_empty_data_types() {
    let data = create_preview_data(Counts::default(), vec![]);
    let pref = preference_of("user1", &data);
    assert!(pref.preferred_data_types.is_empty());
}

#[test]
fn compute_account_preview_preference_form_factor_extraction() {
    let no_devices = AccountPreviewData::default();
    let pref_no_devices = preference_of("user1", &no_devices);
    assert_eq!(
        pref_no_devices.other_device_info,
        PreferredDeviceInfo::default()
    );

    let now = now();
    let data_with_devices = create_preview_data(
        Counts::default(),
        vec![
            create_device_preview(
                "guid1",
                now - TimeDelta::from_days(2),
                desktop(),
                &[DataType::Bookmarks],
            ),
            create_device_preview(
                "guid2",
                now - TimeDelta::from_days(1),
                phone(),
                &[DataType::Passwords, DataType::Sessions],
            ),
        ],
    );
    let pref_with_devices = preference_of("user2", &data_with_devices);
    assert_eq!(
        pref_with_devices.other_device_info,
        PreferredDeviceInfo {
            form_factor: phone(),
            enabled_data_types: DataTypeSet::from_types(&[DataType::Passwords, DataType::Sessions]),
        }
    );
}

#[test]
fn compute_account_preview_preference_tie_breaking_preserves_data_type_order() {
    // All counts are set to their exact median (ratio = 1.0, quartile =
    // kMedianToQ3). Tie-breaking preserves the priority declaration order
    // (PASSWORDS -> BOOKMARKS -> AUTOFILL -> AUTOFILL_WALLET_METADATA).
    let data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_MEDIAN_THRESHOLD),
            autofill: threshold(&signin_switches::AUTOFILL_MEDIAN_THRESHOLD),
            wallet: threshold(&signin_switches::AUTOFILL_WALLET_METADATA_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let pref = preference_of("user1", &data);
    assert_eq!(
        pref.preferred_data_types,
        vec![
            info(DataType::Passwords, SyncDataQuartile::MedianToQ3),
            info(DataType::Bookmarks, SyncDataQuartile::MedianToQ3),
            info(DataType::Autofill, SyncDataQuartile::MedianToQ3),
            info(
                DataType::AutofillWalletMetadata,
                SyncDataQuartile::MedianToQ3
            ),
        ]
    );
}

// Multi-Account Heuristic Selection Tests (ComputePreferredAccountForSignin).

#[test]
fn empty_list_returns_none() {
    assert_eq!(preferred(&[]), None);
}

#[test]
fn single_valid_account_returns_preference() {
    let data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![create_device_preview("guid", now(), phone(), &[])],
    );
    let pref = preferred(&[context("user1", &data)]);
    let pref = match pref {
        Some(pref) => pref,
        None => panic!("a preference is expected"),
    };
    assert_eq!(pref.gaia_id, gaia("user1"));
    assert_eq!(
        pref.preferred_data_types,
        vec![info(DataType::Passwords, SyncDataQuartile::MedianToQ3)]
    );
    assert_eq!(
        pref.other_device_info,
        PreferredDeviceInfo {
            form_factor: phone(),
            enabled_data_types: DataTypeSet::default(),
        }
    );
}

#[test]
fn compute_account_preview_preference_includes_new_data_types() {
    let data = create_preview_data(
        Counts {
            reading_list: threshold(&signin_switches::READING_LIST_MEDIAN_THRESHOLD),
            extensions: threshold(&signin_switches::EXTENSIONS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let pref = preference_of("user1", &data);
    assert_eq!(
        pref.preferred_data_types,
        vec![
            info(DataType::ReadingList, SyncDataQuartile::MedianToQ3),
            info(DataType::Extensions, SyncDataQuartile::MedianToQ3),
        ]
    );
}

#[test]
fn compute_preferred_account_for_signin_score_ignored_data_types_not_used_for_scoring() {
    // Account A only has reading list and extensions data.
    let data_a = create_preview_data(
        Counts {
            reading_list: 100,
            extensions: 100,
            ..Default::default()
        },
        vec![],
    );
    // Account B has a password (Q1 threshold).
    let data_b = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    // Account B wins because new data types do not contribute to the sync
    // data score. Account A's score is 0.
    let result = compute_preferred_account_for_signin(
        &[context("user_a", &data_a), context("user_b", &data_b)],
        &features(),
    );
    assert_eq!(result.selected_account, Some(gaia("user_b")));
    assert_eq!(
        result.selection_reason,
        AccountPreviewSelectionReason::SyncDataScore
    );
    assert_eq!(result.account_scores.get(&gaia("user_a")), Some(&0));
    assert!(
        result
            .account_scores
            .get(&gaia("user_b"))
            .copied()
            .unwrap_or(0)
            > 0
    );
}

#[test]
fn account_preview_heuristic_context_is_regular_account() {
    let data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let mut context = context("user1", &data);
    assert!(context.is_regular_account());
    // Ineligible if managed.
    context.is_managed = true;
    assert!(!context.is_regular_account());
    context.is_managed = false;
    // Ineligible if child account.
    context.is_child = true;
    assert!(!context.is_regular_account());
    context.is_child = false;
}

#[test]
fn disqualifications() {
    let default_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let default_acc = context("default", &default_data);

    // A managed candidate is not preferred.
    let managed_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD) + 1,
            ..Default::default()
        },
        vec![],
    );
    let managed_candidate = AccountPreviewHeuristicContext {
        is_managed: true,
        ..context("managed", &managed_data)
    };
    let pref = preferred(&[default_acc.clone(), managed_candidate]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("default")));

    // A child candidate is not preferred.
    let child_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD) + 1,
            ..Default::default()
        },
        vec![],
    );
    let child_candidate = AccountPreviewHeuristicContext {
        is_child: true,
        ..context("child", &child_data)
    };
    let pref = preferred(&[default_acc.clone(), child_candidate]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("default")));

    // If the default account is managed (Priority 1), it is selected.
    let managed_default_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let managed_default = AccountPreviewHeuristicContext {
        is_managed: true,
        ..context("managed_default", &managed_default_data)
    };
    let consumer_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let consumer_candidate = context("consumer", &consumer_data);
    let pref = preferred(&[managed_default.clone(), consumer_candidate.clone()]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("managed_default")));

    // If the default account is a child (Priority 1), it is selected.
    let child_default = AccountPreviewHeuristicContext {
        is_child: true,
        ..context("child_default", &child_data)
    };
    let pref = preferred(&[child_default, consumer_candidate]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("child_default")));
}

#[test]
fn default_aga_primary() {
    let default_aga_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let default_aga = AccountPreviewHeuristicContext {
        is_external_app_primary: true,
        ..context("default_aga", &default_aga_data)
    };
    let candidate_cross_more_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![create_device_preview("guid", now(), desktop(), &[])],
    );
    let candidate_cross_more = context("candidate_cross_more", &candidate_cross_more_data);
    // The AGA default account is Priority 2, so it is selected over secondary
    // candidates.
    let pref = preferred(&[default_aga.clone(), candidate_cross_more]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("default_aga")));

    let candidate_single_more_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let candidate_single_more = context("candidate_single_more", &candidate_single_more_data);
    let pref = preferred(&[default_aga.clone(), candidate_single_more]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("default_aga")));

    let candidate_cross_equal_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![create_device_preview("guid", now(), desktop(), &[])],
    );
    let candidate_cross_equal = context("candidate_cross_equal", &candidate_cross_equal_data);
    let pref = preferred(&[default_aga, candidate_cross_equal]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("default_aga")));
}

#[test]
fn candidate_cross_device_default_single_device() {
    let default_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let default_single = context("default", &default_data);

    let candidate_cross_equal_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![create_device_preview("guid", now(), phone(), &[])],
    );
    let candidate_cross_equal = context("candidate_equal", &candidate_cross_equal_data);
    // Equal sync data: the candidate wins.
    let pref = preferred(&[default_single.clone(), candidate_cross_equal]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("candidate_equal")));

    let candidate_cross_less_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![create_device_preview("guid", now(), phone(), &[])],
    );
    let candidate_cross_less = context("candidate_less", &candidate_cross_less_data);
    // Less sync data: the default remains preferred.
    let pref = preferred(&[default_single, candidate_cross_less]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("default")));
}

#[test]
fn candidate_cross_device_default_cross_device() {
    let default_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![create_device_preview("guid1", now(), desktop(), &[])],
    );
    let default_cross = context("default", &default_data);

    let candidate_cross_equal_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![create_device_preview("guid2", now(), phone(), &[])],
    );
    let candidate_cross_equal = context("candidate_equal", &candidate_cross_equal_data);
    // Equal sync data: the default remains preferred, as a candidate needs
    // strictly more data.
    let pref = preferred(&[default_cross.clone(), candidate_cross_equal]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("default")));

    let candidate_cross_more_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![create_device_preview("guid3", now(), phone(), &[])],
    );
    let candidate_cross_more = context("candidate_more", &candidate_cross_more_data);
    // Strictly more sync data: the candidate wins.
    let pref = preferred(&[default_cross, candidate_cross_more]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("candidate_more")));
}

#[test]
fn candidate_single_device_default_single_device() {
    let default_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let default_single = context("default", &default_data);

    let candidate_single_equal_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let candidate_single_equal = context("candidate_equal", &candidate_single_equal_data);
    // Equal sync data: the default remains preferred.
    let pref = preferred(&[default_single.clone(), candidate_single_equal]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("default")));

    let candidate_single_more_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let candidate_single_more = context("candidate_more", &candidate_single_more_data);
    // Strictly more sync data: the candidate wins.
    let pref = preferred(&[default_single, candidate_single_more]);
    assert_eq!(pref.map(|pref| pref.gaia_id), Some(gaia("candidate_more")));
}

/// The id of the preferred account of `accounts`.
fn preferred_id(accounts: &[AccountPreviewHeuristicContext<'_>]) -> Option<GaiaId> {
    preferred(accounts).map(|pref| pref.gaia_id)
}

#[test]
fn candidate_aga_primary() {
    let candidate_aga_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let candidate_aga = AccountPreviewHeuristicContext {
        is_external_app_primary: true,
        ..context("candidate_aga", &candidate_aga_data)
    };
    let default_cross_more_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![create_device_preview("guid", now(), desktop(), &[])],
    );
    let default_cross_more = context("default_cross", &default_cross_more_data);
    // The AGA candidate (Priority 2) wins over a consumer default account.
    assert_eq!(
        preferred_id(&[default_cross_more.clone(), candidate_aga.clone()]),
        Some(gaia("candidate_aga"))
    );

    let default_single_more_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let default_single_more = context("default_single", &default_single_more_data);
    assert_eq!(
        preferred_id(&[default_single_more, candidate_aga.clone()]),
        Some(gaia("candidate_aga"))
    );

    let default_cross_equal_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![create_device_preview("guid", now(), desktop(), &[])],
    );
    let default_cross_equal = context("default_cross_equal", &default_cross_equal_data);
    assert_eq!(
        preferred_id(&[default_cross_equal, candidate_aga.clone()]),
        Some(gaia("candidate_aga"))
    );

    // A managed default (Priority 1) beats the AGA candidate (Priority 2).
    let managed_default_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let managed_default = AccountPreviewHeuristicContext {
        is_managed: true,
        ..context("managed_default", &managed_default_data)
    };
    assert_eq!(
        preferred_id(&[managed_default, candidate_aga.clone()]),
        Some(gaia("managed_default"))
    );

    // A managed AGA candidate is ignored, so the consumer default remains.
    let managed_aga = AccountPreviewHeuristicContext {
        is_managed: true,
        is_external_app_primary: true,
        ..context("managed_aga", &candidate_aga_data)
    };
    assert_eq!(
        preferred_id(&[default_cross_more.clone(), managed_aga]),
        Some(gaia("default_cross"))
    );

    // A child AGA candidate is ignored, so the consumer default remains.
    let child_aga = AccountPreviewHeuristicContext {
        is_child: true,
        is_external_app_primary: true,
        ..context("child_aga", &candidate_aga_data)
    };
    assert_eq!(
        preferred_id(&[default_cross_more, child_aga]),
        Some(gaia("default_cross"))
    );
}

#[test]
fn multi_account_candidate_selection_and_tie_breaking() {
    let data1 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let data2 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let data3 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![create_device_preview(
            "guid",
            now(),
            SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TABLET,
            &[],
        )],
    );
    let acc1 = context("acc1", &data1);
    let acc2 = context("acc2", &data2);
    let acc3 = context("acc3", &data3);

    // acc3 beats acc1 and acc2.
    let pref = preferred(&[acc1.clone(), acc2.clone(), acc3]);
    let pref = match pref {
        Some(pref) => pref,
        None => panic!("a preference is expected"),
    };
    assert_eq!(pref.gaia_id, gaia("acc3"));
    assert_eq!(
        pref.other_device_info,
        PreferredDeviceInfo {
            form_factor: SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TABLET,
            enabled_data_types: DataTypeSet::default(),
        }
    );

    // A tie between acc1 and acc2 keeps the earlier account (acc1).
    assert_eq!(preferred_id(&[acc1, acc2]), Some(gaia("acc1")));
}

#[test]
fn exponential_quartile_scores_1q4_vs_2q3_score_tie_higher_quartile_wins() {
    // Account 1: 1 Q4 (Passwords >= Q3 -> kAboveQ3 = Q4, score = 8).
    // Account 2: 2 Q3 (Bookmarks and Autofill >= Median -> kMedianToQ3 = Q3,
    // score = 4 each).
    // Both accounts have a total sync data score of 8. Account 1 wins the
    // tie-breaker because it has a higher Q4 count (1 vs 0).
    let data_1q4 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD) + 1,
            ..Default::default()
        },
        vec![],
    );
    let acc_1q4 = context("acc_1q4", &data_1q4);
    let data_2q3 = create_preview_data(
        Counts {
            bookmarks: threshold(&signin_switches::BOOKMARKS_MEDIAN_THRESHOLD),
            autofill: threshold(&signin_switches::AUTOFILL_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let acc_2q3 = context("acc_2q3", &data_2q3);
    assert_eq!(
        preferred_id(&[acc_1q4.clone(), acc_2q3.clone()]),
        Some(gaia("acc_1q4"))
    );
    assert_eq!(preferred_id(&[acc_2q3, acc_1q4]), Some(gaia("acc_1q4")));
}

#[test]
fn exponential_quartile_scores_1q4_vs_2q3_plus_1q1_higher_score_wins() {
    // Account 1: 1 Q4 (score = 8).
    // Account 2: 2 Q3 and 1 Q1 (score = 4 + 4 + 1 = 9), which is strictly
    // greater, so account 2 wins.
    let data_1q4 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD) + 1,
            ..Default::default()
        },
        vec![],
    );
    let acc_1q4 = context("acc_1q4", &data_1q4);
    let data_2q3_1q1 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            bookmarks: threshold(&signin_switches::BOOKMARKS_MEDIAN_THRESHOLD),
            autofill: threshold(&signin_switches::AUTOFILL_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let acc_2q3_1q1 = context("acc_2q3_1q1", &data_2q3_1q1);
    assert_eq!(
        preferred_id(&[acc_1q4.clone(), acc_2q3_1q1.clone()]),
        Some(gaia("acc_2q3_1q1"))
    );
    assert_eq!(
        preferred_id(&[acc_2q3_1q1, acc_1q4]),
        Some(gaia("acc_2q3_1q1"))
    );
}

#[test]
fn exponential_quartile_scores_1q4_vs_low_quartiles_higher_score_wins() {
    // Account 1: 1 Q4 (score = 8).
    // Account 2: 3 Q1 and 1 Q2 (score = 1 + 1 + 1 + 2 = 5).
    // Account 1 wins with 8 > 5.
    let data_1q4 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD) + 1,
            ..Default::default()
        },
        vec![],
    );
    let acc_1q4 = context("acc_1q4", &data_1q4);
    let data_low_quartiles = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q1_THRESHOLD) / 2,
            autofill: threshold(&signin_switches::AUTOFILL_Q1_THRESHOLD) / 2,
            wallet: threshold(&signin_switches::AUTOFILL_WALLET_METADATA_Q1_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let acc_low_quartiles = context("acc_low_quartiles", &data_low_quartiles);
    assert_eq!(
        preferred_id(&[acc_1q4.clone(), acc_low_quartiles.clone()]),
        Some(gaia("acc_1q4"))
    );
    assert!(preferred_id(&[acc_low_quartiles, acc_1q4]).is_some());
}

#[test]
fn compute_preferred_account_for_signin_result() {
    let data0 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let data1 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let acc0 = AccountPreviewHeuristicContext {
        is_managed: true,
        ..context("acc0", &data0)
    };
    let acc1 = context("acc1", &data1);

    // Empty accounts.
    let empty_result = compute_preferred_account_for_signin(&[], &features());
    assert_eq!(empty_result.selected_account, None);
    assert_eq!(
        empty_result.selection_reason,
        AccountPreviewSelectionReason::NoSelection
    );
    assert_eq!(empty_result.preference, None);
    assert!(empty_result.account_scores.is_empty());

    // Priority 1: the default account is not regular -> kNonRegularDefault.
    let p1_result =
        compute_preferred_account_for_signin(&[acc0.clone(), acc1.clone()], &features());
    assert_eq!(p1_result.selected_account, Some(gaia("acc0")));
    assert_eq!(
        p1_result.selection_reason,
        AccountPreviewSelectionReason::NonRegularDefault
    );
    assert_eq!(
        p1_result.preference.map(|pref| pref.gaia_id),
        Some(gaia("acc0"))
    );
    assert!(p1_result.account_scores.is_empty());

    let acc0 = AccountPreviewHeuristicContext {
        is_managed: false,
        ..acc0
    };
    // Priority 2: an AGA regular account exists -> kExternalAppPrimary.
    let acc1_aga = AccountPreviewHeuristicContext {
        is_external_app_primary: true,
        ..acc1.clone()
    };
    let p2_result =
        compute_preferred_account_for_signin(&[acc0.clone(), acc1_aga.clone()], &features());
    assert_eq!(p2_result.selected_account, Some(gaia("acc1")));
    assert_eq!(
        p2_result.selection_reason,
        AccountPreviewSelectionReason::ExternalAppPrimary
    );
    assert_eq!(
        p2_result.preference.map(|pref| pref.gaia_id),
        Some(gaia("acc1"))
    );
    assert!(p2_result.account_scores.is_empty());

    // Priority 3: regular accounts are compared by score -> kSyncDataScore.
    // Non-regular accounts (acc2) are ignored and omitted from account_scores.
    let data2 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let acc2 = AccountPreviewHeuristicContext {
        is_managed: true,
        ..context("acc2", &data2)
    };
    let p3_result = compute_preferred_account_for_signin(&[acc0, acc1, acc2], &features());
    assert_eq!(p3_result.selected_account, Some(gaia("acc1")));
    assert_eq!(
        p3_result.selection_reason,
        AccountPreviewSelectionReason::SyncDataScore
    );
    assert_eq!(
        p3_result.preference.map(|pref| pref.gaia_id),
        Some(gaia("acc1"))
    );
    assert_eq!(p3_result.account_scores.get(&gaia("acc0")), Some(&2));
    assert_eq!(p3_result.account_scores.get(&gaia("acc1")), Some(&8));
    assert!(!p3_result.account_scores.contains_key(&gaia("acc2")));
}

// Account Switching Selection Heuristic Tests (ComputeAccountSwitchingSelection).

#[test]
fn compute_account_switching_selection_preconditions() {
    let empty_result = compute_account_switching_selection(&[], &features());
    assert_eq!(
        empty_result.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowNoPrimaryAccount
    );
    assert_eq!(empty_result.selected_account, None);
    assert_eq!(empty_result.preference, None);

    let data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let signed_out_acc0 = AccountPreviewHeuristicContext {
        is_primary: false,
        ..context("acc0", &data)
    };
    let signed_out_acc1 = context("acc1", &data);
    let no_primary_result =
        compute_account_switching_selection(&[signed_out_acc0, signed_out_acc1], &features());
    assert_eq!(
        no_primary_result.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowNoPrimaryAccount
    );
    assert_eq!(no_primary_result.selected_account, None);

    let primary_acc = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("acc0", &data)
    };
    let single_result = compute_account_switching_selection(&[primary_acc], &features());
    assert_eq!(
        single_result.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowNotEnoughAccounts
    );
    assert_eq!(single_result.selected_account, None);
    assert_eq!(single_result.preference, None);
}

fn switching_outcome(
    accounts: &[AccountPreviewHeuristicContext<'_>],
) -> AccountSwitchingSelectionResult {
    compute_account_switching_selection(accounts, &features())
}

#[test]
fn compute_account_switching_selection_disqualifications() {
    let devices = vec![create_device_preview("dev1", now(), phone(), &[])];
    let low_data = create_preview_data(Counts::default(), vec![]);
    let high_data_no_devices = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let high_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            ..Default::default()
        },
        devices.clone(),
    );
    let primary_base = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("primary", &low_data)
    };
    let secondary = context("secondary", &high_data);
    let outcome = AccountSwitchingSelectionOutcome::WouldNotShowNonRegularPrimaryAccount;

    // Primary is managed -> kWouldNotShowNonRegularPrimaryAccount.
    let primary = AccountPreviewHeuristicContext {
        is_managed: true,
        ..primary_base.clone()
    };
    let res = switching_outcome(&[primary, secondary.clone()]);
    assert_eq!(res.outcome, outcome);
    assert_eq!(res.selected_account, None);

    // Primary is a child -> kWouldNotShowNonRegularPrimaryAccount.
    let primary = AccountPreviewHeuristicContext {
        is_child: true,
        ..primary_base.clone()
    };
    let res = switching_outcome(&[primary, secondary.clone()]);
    assert_eq!(res.outcome, outcome);
    assert_eq!(res.selected_account, None);

    // Primary is AGA -> kWouldNotShowExternalAppPrimaryAccount.
    let primary = AccountPreviewHeuristicContext {
        is_external_app_primary: true,
        ..primary_base.clone()
    };
    let res = switching_outcome(&[primary, secondary.clone()]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowExternalAppPrimaryAccount
    );
    assert_eq!(res.selected_account, None);

    // Primary has missing preview data -> kWouldNotShowPrimaryMissingPreviewData.
    let primary = AccountPreviewHeuristicContext {
        preview_data: None,
        ..primary_base.clone()
    };
    let res = switching_outcome(&[primary, secondary.clone()]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowPrimaryMissingPreviewData
    );
    assert_eq!(res.selected_account, None);

    // Primary is signed in to another device -> kWouldNotShowPrimaryHasOtherDevices.
    let low_data_with_devices = create_preview_data(Counts::default(), devices.clone());
    let primary = AccountPreviewHeuristicContext {
        preview_data: Some(&low_data_with_devices),
        ..primary_base.clone()
    };
    let res = switching_outcome(&[primary, secondary.clone()]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowPrimaryHasOtherDevices
    );
    assert_eq!(res.selected_account, None);

    // Regular secondary has missing preview data -> kWouldNotShowSecondaryMissingPreviewData.
    let secondary_missing = AccountPreviewHeuristicContext {
        preview_data: None,
        ..context("secondary", &high_data)
    };
    let res = switching_outcome(&[primary_base.clone(), secondary_missing]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowSecondaryMissingPreviewData
    );
    assert_eq!(res.selected_account, None);

    // Regular secondary has no other devices -> kWouldNotShowNoSecondaryWithOtherDevices.
    let secondary_no_devices = context("secondary_no_devices", &high_data_no_devices);
    let res = switching_outcome(&[primary_base.clone(), secondary_no_devices.clone()]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowNoSecondaryWithOtherDevices
    );
    assert_eq!(res.selected_account, None);

    // Only secondary is managed -> kWouldNotShowNoRegularSecondaryAccount.
    let secondary_managed = AccountPreviewHeuristicContext {
        is_managed: true,
        ..secondary.clone()
    };
    let res = switching_outcome(&[primary_base.clone(), secondary_managed.clone()]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowNoRegularSecondaryAccount
    );
    assert_eq!(res.selected_account, None);

    // Managed secondary, secondary with missing preview data, and single-device
    // secondary are ignored while the regular secondary with other devices is
    // selected.
    let secondary_missing_data = AccountPreviewHeuristicContext {
        preview_data: None,
        ..context("secondary_missing_data", &high_data)
    };
    let regular_secondary = context("regular_secondary", &high_data);
    let res = switching_outcome(&[
        primary_base.clone(),
        secondary_managed,
        secondary_missing_data,
        secondary_no_devices,
        regular_secondary,
    ]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldShowLowPrimaryScore
    );
    assert_eq!(res.selected_account, Some(gaia("regular_secondary")));
}

#[test]
fn compute_account_switching_selection_primary_low_score_0_to_2() {
    let devices = vec![create_device_preview("dev1", now(), phone(), &[])];
    // Primary Y in {0, 2}: needs secondary X >= Y + 1.
    let primary_score0 = create_preview_data(Counts::default(), vec![]);
    let primary_score2 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let score0 = create_preview_data(Counts::default(), devices.clone());
    let score1 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        devices.clone(),
    );
    let score2 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD),
            ..Default::default()
        },
        devices.clone(),
    );
    let score3 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        devices.clone(),
    );
    let primary0 = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("primary0", &primary_score0)
    };
    let sec0 = context("sec0", &score0);
    let sec1 = context("sec1", &score1);
    let sec2 = context("sec2", &score2);
    let sec3 = context("sec3", &score3);

    // Y = 0, X = 0: does not meet the threshold (X >= 1 required).
    let res = switching_outcome(&[primary0.clone(), sec0]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowSecondaryDoesNotMeetThreshold
    );
    assert_eq!(res.selected_account, None);

    // Y = 0, X = 1: meets the threshold (1 >= 0 + 1).
    let res = switching_outcome(&[primary0.clone(), sec1]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldShowLowPrimaryScore
    );
    assert_eq!(res.selected_account, Some(gaia("sec1")));
    assert_eq!(res.preference.map(|pref| pref.gaia_id), Some(gaia("sec1")));

    // Primary Y = 2: needs X >= 3.
    let primary2 = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("primary2", &primary_score2)
    };
    // Y = 2, X = 2: does not meet the threshold.
    let res = switching_outcome(&[primary2.clone(), sec2]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowSecondaryDoesNotMeetThreshold
    );
    assert_eq!(res.selected_account, None);

    // Y = 2, X = 3: meets the threshold (3 >= 2 + 1).
    let res = switching_outcome(&[primary2, sec3]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldShowLowPrimaryScore
    );
    assert_eq!(res.selected_account, Some(gaia("sec3")));
}

#[test]
fn compute_account_switching_selection_primary_doubled_score_3_to_5() {
    let devices = vec![create_device_preview("dev1", now(), phone(), &[])];
    // Primary Y = 3 (1 Q2 + 1 Q1): needs X > 6 (X >= 7).
    let score3 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let score6 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q1_THRESHOLD),
            ..Default::default()
        },
        devices.clone(),
    );
    let score7 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q1_THRESHOLD),
            autofill: threshold(&signin_switches::AUTOFILL_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        devices.clone(),
    );
    // Primary Y = 5 (1 Q3 + 1 Q1): needs X > 10 (X >= 11).
    let score5 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let score10 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q1_THRESHOLD),
            ..Default::default()
        },
        devices.clone(),
    );
    let score11 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q1_THRESHOLD),
            autofill: threshold(&signin_switches::AUTOFILL_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        devices,
    );
    let primary3 = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("primary3", &score3)
    };
    let sec6 = context("sec6", &score6);
    let sec7 = context("sec7", &score7);

    // Y = 3, X = 6: does not meet the threshold (6 <= 2 * 3).
    let res = switching_outcome(&[primary3.clone(), sec6]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowSecondaryDoesNotMeetThreshold
    );
    assert_eq!(res.selected_account, None);

    // Y = 3, X = 7: meets the threshold (7 > 2 * 3).
    let res = switching_outcome(&[primary3, sec7]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldShowDoubledPrimaryScore
    );
    assert_eq!(res.selected_account, Some(gaia("sec7")));

    // Y = 5, X = 10: does not meet the threshold (10 <= 2 * 5).
    let primary5 = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("primary5", &score5)
    };
    let sec10 = context("sec10", &score10);
    let sec11 = context("sec11", &score11);
    let res = switching_outcome(&[primary5.clone(), sec10]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowSecondaryDoesNotMeetThreshold
    );
    assert_eq!(res.selected_account, None);

    // Y = 5, X = 11: meets the threshold (11 > 2 * 5).
    let res = switching_outcome(&[primary5, sec11]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldShowDoubledPrimaryScore
    );
    assert_eq!(res.selected_account, Some(gaia("sec11")));
}

#[test]
fn compute_account_switching_selection_primary_exceeds_upper_limit_6_plus() {
    let devices = vec![create_device_preview("dev1", now(), phone(), &[])];
    // Primary X = 6 (1 Q3 + 1 Q2): never switches, even if the secondary has
    // the maximum possible score (32).
    let score6 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q1_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let score32 = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q3_THRESHOLD),
            autofill: threshold(&signin_switches::AUTOFILL_Q3_THRESHOLD),
            wallet: threshold(&signin_switches::AUTOFILL_WALLET_METADATA_Q3_THRESHOLD),
            ..Default::default()
        },
        devices,
    );
    let primary6 = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("primary6", &score6)
    };
    let sec32 = context("sec32", &score32);
    let res = switching_outcome(&[primary6, sec32]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowPrimaryExceedsUpperLimit
    );
    assert_eq!(res.selected_account, None);
    assert_eq!(res.preference, None);
}

#[test]
fn compute_account_switching_selection_secondary_tie_breaking() {
    let devices = vec![create_device_preview("dev1", now(), phone(), &[])];
    let primary_data = create_preview_data(Counts::default(), vec![]);
    // Secondary A: 2 Q3 (score 8), with a device.
    let sec_2q3_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        devices.clone(),
    );
    // Secondary B: 1 Q4 (score 8; the higher Q4 count wins the tie), with a device.
    let sec_1q4_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            ..Default::default()
        },
        devices,
    );
    let primary = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("primary", &primary_data)
    };
    let sec_2q3 = context("sec_2q3", &sec_2q3_data);
    let sec_1q4 = context("sec_1q4", &sec_1q4_data);
    let res = switching_outcome(&[primary, sec_2q3, sec_1q4]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldShowLowPrimaryScore
    );
    assert_eq!(res.selected_account, Some(gaia("sec_1q4")));
}

#[test]
fn compute_preferred_account_for_signin_signed_in_on_other_profile() {
    let devices = vec![create_device_preview("dev1", now(), phone(), &[])];
    let data_low = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD) / 2,
            ..Default::default()
        },
        vec![],
    );
    let data_high = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            ..Default::default()
        },
        devices,
    );

    // The winning regular account is signed in on another profile -> it is
    // disregarded, even though another regular account is not.
    let default_acc = AccountPreviewHeuristicContext {
        is_signed_in_on_other_profile: true,
        ..context("default_acc", &data_high)
    };
    let secondary_acc = context("secondary_acc", &data_low);
    let res =
        compute_preferred_account_for_signin(&[default_acc, secondary_acc.clone()], &features());
    assert_eq!(res.preference, None);
    assert_eq!(res.selected_account, None);
    assert_eq!(
        res.selection_reason,
        AccountPreviewSelectionReason::NoSelectionSignedInOnOtherProfile
    );
    assert!(res.account_scores.is_empty());

    // A non-winning account is signed in on another profile, while the winning
    // candidate is not -> the winning candidate is selected normally.
    let default_low_other_profile = AccountPreviewHeuristicContext {
        is_signed_in_on_other_profile: true,
        ..context("default_low_other_profile", &data_low)
    };
    let secondary_high_eligible = context("secondary_high_eligible", &data_high);
    let res = compute_preferred_account_for_signin(
        &[default_low_other_profile, secondary_high_eligible],
        &features(),
    );
    assert_eq!(
        res.preference.as_ref().map(|pref| pref.gaia_id.clone()),
        Some(gaia("secondary_high_eligible"))
    );
    assert_eq!(res.selected_account, Some(gaia("secondary_high_eligible")));
    assert_eq!(
        res.selection_reason,
        AccountPreviewSelectionReason::SyncDataScore
    );
    assert_eq!(res.account_scores.len(), 2);

    // The default account is managed (Priority 1) and signed in on another
    // profile -> it is disregarded, so there is no selection.
    let managed_default = AccountPreviewHeuristicContext {
        is_managed: true,
        is_signed_in_on_other_profile: true,
        ..context("managed_default", &data_high)
    };
    let res = compute_preferred_account_for_signin(
        &[managed_default, secondary_acc.clone()],
        &features(),
    );
    assert_eq!(res.preference, None);
    assert_eq!(res.selected_account, None);
    assert_eq!(
        res.selection_reason,
        AccountPreviewSelectionReason::NoSelectionSignedInOnOtherProfile
    );

    // The AGA candidate (Priority 2) is signed in on another profile -> it is
    // disregarded, so there is no selection.
    let aga_signed_in_other = AccountPreviewHeuristicContext {
        is_external_app_primary: true,
        is_signed_in_on_other_profile: true,
        ..context("aga_acc", &data_high)
    };
    let res =
        compute_preferred_account_for_signin(&[secondary_acc, aga_signed_in_other], &features());
    assert_eq!(res.preference, None);
    assert_eq!(res.selected_account, None);
    assert_eq!(
        res.selection_reason,
        AccountPreviewSelectionReason::NoSelectionSignedInOnOtherProfile
    );
}

#[test]
fn compute_account_switching_selection_signed_in_on_other_profile() {
    let devices = vec![create_device_preview("dev1", now(), phone(), &[])];
    let primary_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let high_sec_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            ..Default::default()
        },
        devices.clone(),
    );
    let medium_sec_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            ..Default::default()
        },
        devices.clone(),
    );
    let zero_sec_data = create_preview_data(Counts::default(), devices);
    let primary = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("primary", &primary_data)
    };
    let sec_high_other_profile = AccountPreviewHeuristicContext {
        is_signed_in_on_other_profile: true,
        ..context("sec_high_other_profile", &high_sec_data)
    };
    let sec_medium_eligible = context("sec_medium_eligible", &medium_sec_data);

    // The best secondary meets the threshold and is signed in on another
    // profile -> it is disregarded, without falling back to a lower one.
    let res = switching_outcome(&[
        primary.clone(),
        sec_high_other_profile,
        sec_medium_eligible.clone(),
    ]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowSecondarySignedInOnOtherProfile
    );
    assert_eq!(res.selected_account, None);
    assert_eq!(res.preference, None);

    // The best secondary does not meet the threshold and is signed in on
    // another profile -> the threshold outcome takes precedence.
    let sec_zero_other_profile = AccountPreviewHeuristicContext {
        is_signed_in_on_other_profile: true,
        ..context("sec_zero_other_profile", &zero_sec_data)
    };
    let res = switching_outcome(&[primary.clone(), sec_zero_other_profile.clone()]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldNotShowSecondaryDoesNotMeetThreshold
    );
    assert_eq!(res.selected_account, None);

    // A lower-scoring secondary is signed in on another profile, while the best
    // secondary is not -> the best secondary is selected normally.
    let res = switching_outcome(&[primary, sec_zero_other_profile, sec_medium_eligible]);
    assert_eq!(
        res.outcome,
        AccountSwitchingSelectionOutcome::WouldShowLowPrimaryScore
    );
    assert_eq!(res.selected_account, Some(gaia("sec_medium_eligible")));
    assert_eq!(
        res.preference.map(|pref| pref.gaia_id),
        Some(gaia("sec_medium_eligible"))
    );
}

#[test]
fn best_cross_device_account() {
    let devices = vec![create_device_preview("device1", now(), phone(), &[])];
    let low_primary_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let high_primary_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_MEDIAN_THRESHOLD),
            bookmarks: threshold(&signin_switches::BOOKMARKS_Q1_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let primary_with_devices = create_preview_data(Counts::default(), devices.clone());
    let low_secondary_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q1_THRESHOLD),
            ..Default::default()
        },
        devices.clone(),
    );
    let high_secondary_data = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            ..Default::default()
        },
        devices,
    );
    let low_primary = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("primary", &low_primary_data)
    };
    let high_primary = AccountPreviewHeuristicContext {
        is_primary: true,
        ..context("primary", &high_primary_data)
    };
    let low_secondary = context("low_secondary", &low_secondary_data);
    let high_secondary = context("high_secondary", &high_secondary_data);

    let best = |accounts: &[AccountPreviewHeuristicContext<'_>]| {
        compute_best_cross_device_account(accounts, &features())
    };

    // Preconditions: a primary account and at least two accounts are required.
    assert_eq!(best(&[]), None);
    assert_eq!(best(std::slice::from_ref(&low_primary)), None);
    assert_eq!(best(&[low_secondary.clone(), high_secondary.clone()]), None);

    // A primary score >= 6, and a secondary below the margin, still return the
    // best cross-device regular secondary.
    assert_eq!(
        best(&[high_primary.clone(), low_secondary.clone()]),
        Some(gaia("low_secondary"))
    );
    assert_eq!(
        best(&[low_primary.clone(), low_secondary.clone()]),
        Some(gaia("low_secondary"))
    );

    // A non-regular primary is allowed iff the primary has preview data and no
    // other devices.
    let managed_primary = AccountPreviewHeuristicContext {
        is_managed: true,
        ..low_primary.clone()
    };
    assert_eq!(
        best(&[
            managed_primary.clone(),
            low_secondary.clone(),
            high_secondary.clone()
        ]),
        Some(gaia("high_secondary"))
    );
    let managed_primary_missing = AccountPreviewHeuristicContext {
        preview_data: None,
        ..managed_primary.clone()
    };
    assert_eq!(
        best(&[managed_primary_missing, high_secondary.clone()]),
        None
    );
    let managed_primary_devices = AccountPreviewHeuristicContext {
        preview_data: Some(&primary_with_devices),
        ..managed_primary
    };
    assert_eq!(
        best(&[managed_primary_devices, high_secondary.clone()]),
        None
    );

    // Non-regular secondaries and secondaries without other devices are ignored.
    let managed_secondary = AccountPreviewHeuristicContext {
        is_managed: true,
        ..high_secondary.clone()
    };
    let high_data_no_devices = create_preview_data(
        Counts {
            passwords: threshold(&PASSWORDS_Q3_THRESHOLD),
            ..Default::default()
        },
        vec![],
    );
    let secondary_no_devices = context("secondary_no_devices", &high_data_no_devices);
    assert_eq!(
        best(&[
            high_primary.clone(),
            managed_secondary.clone(),
            secondary_no_devices.clone()
        ]),
        None
    );
    assert_eq!(
        best(&[
            high_primary.clone(),
            managed_secondary,
            secondary_no_devices,
            low_secondary.clone(),
        ]),
        Some(gaia("low_secondary"))
    );

    // A winning secondary that is signed in on another profile is disqualified,
    // without falling back to a lower-scoring secondary.
    let other_profile_secondary = AccountPreviewHeuristicContext {
        is_signed_in_on_other_profile: true,
        ..high_secondary
    };
    assert_eq!(
        best(&[high_primary, other_profile_secondary, low_secondary]),
        None
    );
}
