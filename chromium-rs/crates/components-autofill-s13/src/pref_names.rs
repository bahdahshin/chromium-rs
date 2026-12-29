// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/saved_tab_groups/public/pref_names.h` and `.cc`, for the
//! platforms other than Android. The Android-only preference names and their
//! registrations are not ported.

use components_prefs_s2::pref_registry_syncable::{PrefRegistrySyncable, SYNCABLE_PREF};
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::gaia_id_hash::GaiaIdHash;
use components_sync_s3::base::account_pref_utils::keep_account_keyed_pref_values_only_for_users;

/// `tab_groups::prefs::kSyncableTabGroups`.
pub const K_SYNCABLE_TAB_GROUPS: &str = "tabgroup.sync_enabled";
/// `tab_groups::prefs::kAutoPinNewTabGroups`.
pub const K_AUTO_PIN_NEW_TAB_GROUPS: &str = "auto_pin_new_tab_groups";
/// `tab_groups::prefs::kSavedTabGroupSpecificsToDataMigration`.
pub const K_SAVED_TAB_GROUP_SPECIFICS_TO_DATA_MIGRATION: &str =
    "saved_tab_groups.specifics_to_data_migration";
/// `tab_groups::prefs::kDeletedTabGroupIds`.
pub const K_DELETED_TAB_GROUP_IDS: &str = "saved_tab_groups.deleted_group_ids";
/// `tab_groups::prefs::kLocallyClosedRemoteTabGroupIds`.
pub const K_LOCALLY_CLOSED_REMOTE_TAB_GROUP_IDS: &str = "saved_tab_groups.closed_remote_group_ids";
/// `tab_groups::prefs::kDidSyncTabGroupsInLastSession`.
pub const K_DID_SYNC_TAB_GROUPS_IN_LAST_SESSION: &str =
    "saved_tab_groups.did_sync_tab_groups_in_last_session";
/// `tab_groups::prefs::kDidEnableSharedTabGroupsInLastSession`.
pub const K_DID_ENABLE_SHARED_TAB_GROUPS_IN_LAST_SESSION: &str =
    "saved_tab_groups.did_enable_shared_tab_groups_in_last_session";
/// `tab_groups::prefs::kEligibleForVersionOutOfDateInstantMessage`.
pub const K_ELIGIBLE_FOR_VERSION_OUT_OF_DATE_INSTANT_MESSAGE: &str =
    "data_sharing.eligible_for_version_out_of_date_instant_message";
/// `tab_groups::prefs::kEligibleForVersionOutOfDatePersistentMessage`.
pub const K_ELIGIBLE_FOR_VERSION_OUT_OF_DATE_PERSISTENT_MESSAGE: &str =
    "data_sharing.eligible_for_version_out_of_date_persistent_message";
/// `tab_groups::prefs::kEligibleForVersionUpdatedMessage`.
pub const K_ELIGIBLE_FOR_VERSION_UPDATED_MESSAGE: &str =
    "data_sharing.eligible_for_version_updated_message";
/// `tab_groups::prefs::kHasShownAnyVersionOutOfDateMessage`.
pub const K_HAS_SHOWN_ANY_VERSION_OUT_OF_DATE_MESSAGE: &str =
    "data_sharing.has_shown_any_version_out_of_date_message";
/// `tab_groups::prefs::kSavedTabGroupPinnedPositionToProjectsPositionMigration`.
pub const K_SAVED_TAB_GROUP_PINNED_POSITION_TO_PROJECTS_POSITION_MIGRATION: &str =
    "saved_tab_groups.pinned_position_to_projects_position_migration";

/// `tab_groups::prefs::RegisterProfilePrefs()`. The C++ overloads without
/// flags register with no flags (`0` here), except `kAutoPinNewTabGroups`,
/// which passes `SYNCABLE_PREF`.
pub fn register_profile_prefs(registry: &PrefRegistrySyncable) {
    // Disables cross-device syncing for older clients. For newer clients,
    // this value is never read.
    registry.register_boolean_pref(K_SYNCABLE_TAB_GROUPS, false, 0);
    registry.register_boolean_pref(K_AUTO_PIN_NEW_TAB_GROUPS, true, SYNCABLE_PREF);
    registry.register_boolean_pref(K_SAVED_TAB_GROUP_SPECIFICS_TO_DATA_MIGRATION, false, 0);
    registry.register_dictionary_pref(K_DELETED_TAB_GROUP_IDS, 0);
    registry.register_dictionary_pref(K_LOCALLY_CLOSED_REMOTE_TAB_GROUP_IDS, 0);
    registry.register_boolean_pref(K_DID_SYNC_TAB_GROUPS_IN_LAST_SESSION, false, 0);
    registry.register_boolean_pref(K_DID_ENABLE_SHARED_TAB_GROUPS_IN_LAST_SESSION, false, 0);
    registry.register_boolean_pref(K_ELIGIBLE_FOR_VERSION_OUT_OF_DATE_INSTANT_MESSAGE, false, 0);
    registry.register_boolean_pref(
        K_ELIGIBLE_FOR_VERSION_OUT_OF_DATE_PERSISTENT_MESSAGE,
        false,
        0,
    );
    registry.register_boolean_pref(K_ELIGIBLE_FOR_VERSION_UPDATED_MESSAGE, false, 0);
    registry.register_boolean_pref(K_HAS_SHOWN_ANY_VERSION_OUT_OF_DATE_MESSAGE, false, 0);
    registry.register_boolean_pref(
        K_SAVED_TAB_GROUP_PINNED_POSITION_TO_PROJECTS_POSITION_MIGRATION,
        false,
        0,
    );
}

/// `tab_groups::prefs::KeepAccountSettingsPrefsOnlyForUsers()`.
pub fn keep_account_settings_prefs_only_for_users(
    pref_service: &PrefService,
    available_gaia_ids: &[GaiaIdHash],
) {
    keep_account_keyed_pref_values_only_for_users(
        pref_service,
        K_LOCALLY_CLOSED_REMOTE_TAB_GROUP_IDS,
        available_gaia_ids,
    );
}
