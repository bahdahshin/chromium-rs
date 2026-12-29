// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/core/browser/account_preview_data_service.{h,cc}`.
//!
//! `AccountPreviewDataService` is an interface, so it is a trait. The Android
//! and iOS methods are not ported. This port follows the desktop build, where
//! `ENABLE_DICE_SUPPORT` is set.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_DeviceFormFactor;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_sync_base_2::data_type::{DataType, DataTypeSet};
use google_apis_gaia_s1::gaia_id::GaiaId;

use components_signin_s1::signin_pref_names::{
    ACCOUNT_PREVIEW_BEST_CROSS_DEVICE_ACCOUNT, ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF,
    ACCOUNT_PREVIEW_DATA_LAST429_TIME_PREF, ACCOUNT_PREVIEW_DATA_LAST_FETCH_ACCOUNTS,
    ACCOUNT_PREVIEW_DATA_LAST_UPDATE_PREF, ACCOUNT_PREVIEW_NON_PERIODIC_FETCH_COUNT_PREF,
    ACCOUNT_PREVIEW_PREFERENCE, ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF,
    ACCOUNT_PREVIEW_SWITCHING_HEURISTIC_LAST_RECORDED_PREF, ACCOUNT_PREVIEW_SWITCHING_PREFERENCE,
};

use crate::account_preview_data::AccountPreviewData;

/// `signin::SyncDataQuartile`: the quartile of the sync data count, compared
/// with the thresholds. The values are saved in prefs and logs, so they are
/// never renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SyncDataQuartile {
    /// The count is zero.
    Zero = 0,
    /// 0 < count < Q1.
    BelowQ1 = 1,
    /// Q1 <= count < Median.
    Q1ToMedian = 2,
    /// Median <= count < Q3.
    MedianToQ3 = 3,
    /// count >= Q3.
    AboveQ3 = 4,
}

/// `signin::SyncDataQuartile::kMaxValue`.
pub const SYNC_DATA_QUARTILE_MAX_VALUE: SyncDataQuartile = SyncDataQuartile::AboveQ3;

/// `signin::SyncDataQuartileFromValue`: `None` for a value out of range.
pub fn sync_data_quartile_from_value(value: i32) -> Option<SyncDataQuartile> {
    match value {
        0 => Some(SyncDataQuartile::Zero),
        1 => Some(SyncDataQuartile::BelowQ1),
        2 => Some(SyncDataQuartile::Q1ToMedian),
        3 => Some(SyncDataQuartile::MedianToQ3),
        4 => Some(SyncDataQuartile::AboveQ3),
        _ => None,
    }
}

/// `signin::SyncDataQuartileToValue`.
pub fn sync_data_quartile_to_value(quartile: SyncDataQuartile) -> i32 {
    quartile as i32
}

/// `signin::PreferredDataTypeInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreferredDataTypeInfo {
    pub data_type: DataType,
    pub quartile: SyncDataQuartile,
}

impl Default for PreferredDataTypeInfo {
    fn default() -> Self {
        Self {
            data_type: DataType::Unspecified,
            quartile: SyncDataQuartile::Zero,
        }
    }
}

impl PreferredDataTypeInfo {
    /// Whether the count is at or above the median.
    pub fn is_above_or_at_median(&self) -> bool {
        self.quartile >= SyncDataQuartile::MedianToQ3
    }
}

/// `signin::PreferredDeviceInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreferredDeviceInfo {
    pub form_factor: SyncEnums_DeviceFormFactor,
    pub enabled_data_types: DataTypeSet,
}

impl Default for PreferredDeviceInfo {
    fn default() -> Self {
        Self {
            form_factor: SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_UNSPECIFIED,
            enabled_data_types: DataTypeSet::new(),
        }
    }
}

/// `AccountPreviewDataService::AccountPreviewPreference`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountPreviewPreference {
    pub gaia_id: GaiaId,
    pub preferred_data_types: Vec<PreferredDataTypeInfo>,
    /// The most recently used other device where `gaia_id` is signed in.
    pub other_device_info: PreferredDeviceInfo,
}

/// `signin::AccountPreviewDataService`: preview data and usage metrics for the
/// signed-in accounts of a profile. Each callback runs once.
pub trait AccountPreviewDataService: KeyedService {
    /// Returns the account with refresh tokens that has the most interesting
    /// preview data, when signed-out users are offered sign-in. The first
    /// account is returned while the data is not fetched. `None` if no account
    /// has a refresh token.
    fn get_preferred_account_for_signin(&self) -> Option<AccountPreviewPreference>;

    /// Returns the secondary account with refresh tokens that has much more
    /// sync data than the primary one, when signed-in users are offered an
    /// account switch. `None` if no account qualifies, if there is no primary
    /// account, or if the data is not fetched yet.
    fn get_preferred_account_for_switching(&self) -> Option<AccountPreviewPreference>;

    /// Asynchronously returns the preferred account for switching. It never
    /// starts a fetch. A stored preference is returned in a posted task. If a
    /// batch fetch is running, the callback waits up to `timeout` for it, and
    /// then gets `None`.
    fn get_preferred_account_for_switching_when_ready(
        &self,
        callback: Box<dyn FnOnce(Option<AccountPreviewPreference>)>,
        timeout: TimeDelta,
    );

    /// Asynchronously returns the `GaiaId` of the best cross-device secondary
    /// account for switching analysis, with the relaxed rules of
    /// `ComputeBestCrossDeviceAccount()`. Never use it to gate switching UI.
    /// Waits as [`Self::get_preferred_account_for_switching_when_ready`] does.
    fn get_best_cross_device_account_when_ready(
        &self,
        callback: Box<dyn FnOnce(Option<GaiaId>)>,
        timeout: TimeDelta,
    );

    /// Retrieves the preview preference of one account. If it is cached or
    /// stored, or if sign-in is disallowed, the feature is off, the account is
    /// invalid, the tokens are unloaded, or the fetch is rate-limited, the
    /// callback runs at once. Otherwise it waits for a fetch, which it starts
    /// if none is running, and runs later.
    fn get_preview_preference_for_account(
        &self,
        gaia_id: &GaiaId,
        callback: Box<dyn FnOnce(Option<AccountPreviewPreference>)>,
    );

    /// Retrieves the preview data of one account, with the exact count per
    /// data type and the device previews. Its timing is the same as
    /// [`Self::get_preview_preference_for_account`].
    fn get_preview_data_for_account(
        &self,
        gaia_id: &GaiaId,
        callback: Box<dyn FnOnce(Option<AccountPreviewData>)>,
    );
}

/// `AccountPreviewDataService::RegisterProfilePrefs`: registers the prefs that
/// the service uses. The C++ static member is a free function here, so that
/// [`AccountPreviewDataService`] stays usable as a trait object.
///
/// The Android-only preference is not registered.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_list_pref(
        ACCOUNT_PREVIEW_DATA_LAST_FETCH_ACCOUNTS,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_time_pref(
        ACCOUNT_PREVIEW_DATA_LAST_UPDATE_PREF,
        Time::default(),
        NO_REGISTRATION_FLAGS,
    );
    // Privacy review for storing `AccountPreviewPreference` / `GaiaId` in
    // profile prefs: crbug.com/519171084, crbug.com/597528599 (cleared on
    // sign-out, account removal, and periodic refresh).
    registry.register_dictionary_pref(ACCOUNT_PREVIEW_PREFERENCE, NO_REGISTRATION_FLAGS);
    registry.register_dictionary_pref(ACCOUNT_PREVIEW_SWITCHING_PREFERENCE, NO_REGISTRATION_FLAGS);
    registry.register_string_pref(
        ACCOUNT_PREVIEW_BEST_CROSS_DEVICE_ACCOUNT,
        "",
        NO_REGISTRATION_FLAGS,
    );
    registry.register_integer_pref(
        ACCOUNT_PREVIEW_NON_PERIODIC_FETCH_COUNT_PREF,
        0,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_time_pref(
        ACCOUNT_PREVIEW_DATA_LAST429_TIME_PREF,
        Time::default(),
        NO_REGISTRATION_FLAGS,
    );
    registry.register_time_pref(
        ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF,
        Time::default(),
        NO_REGISTRATION_FLAGS,
    );
    registry.register_time_pref(
        ACCOUNT_PREVIEW_SWITCHING_HEURISTIC_LAST_RECORDED_PREF,
        Time::default(),
        NO_REGISTRATION_FLAGS,
    );
    registry.register_time_pref(
        ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF,
        Time::default(),
        NO_REGISTRATION_FLAGS,
    );
}
