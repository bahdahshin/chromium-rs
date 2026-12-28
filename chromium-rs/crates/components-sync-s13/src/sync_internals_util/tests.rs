// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `sync_internals_util`, from `sync_internals_util_unittest.cc`.
//!
//! The C++ tests use `TestSyncService` (`components/sync/test`), which is in no
//! slice. [`FakeSyncService`] stands in for it. The methods that these tests do
//! not reach panic, and the ones that they reach return the state of the fake.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_base::value::{List, Value};
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::data_type::DataTypeSet;
use components_sync_base_2::DataType;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::base::user_selectable_type::{
    UserSelectableOsType, UserSelectableOsTypeSet, UserSelectableType, UserSelectableTypeSet,
};
use components_sync_s1::engine::events::protocol_event_observer::ProtocolEventObserver;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_sync_s2::service::sync_user_settings::{
    SyncUserSettings, UserSelectableTypePrefState,
};
use components_sync_s3::service::sync_token_status::SyncTokenStatus;
use components_sync_s5::type_status_map_for_debugging::TypeStatusMapForDebugging;
use components_sync_s6::service::local_data_description::{DataId, LocalDataDescription};
use components_sync_s6::service::sync_service::{
    BookmarksLimitExceededHelpClickedSource, DataTypeDownloadStatus, DisableReason,
    DisableReasonSet, Location, SyncService, SyncSetupInProgressHandle, TransportState,
    TriggerRefreshSource, UserActionableError,
};
use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use url_s2::gurl::GURL;

use super::{construct_about_information, IncludeSensitiveData, SyncUiText, VersionInfo};

/// The platform of the tests: the values that the C++ build of Linux gives.
#[derive(Debug, Default)]
struct LinuxVersion;

impl VersionInfo for LinuxVersion {
    fn product_name(&self) -> String {
        "Chromium".to_string()
    }

    fn os_type(&self) -> String {
        "Linux".to_string()
    }

    fn version_number(&self) -> String {
        "1.0.0.0".to_string()
    }

    fn last_change(&self) -> String {
        "abc".to_string()
    }

    fn is_official_build(&self) -> bool {
        true
    }
}

/// The durations of the tests, in the numeric form of ICU.
#[derive(Debug, Default)]
struct NumericText;

impl SyncUiText for NumericText {
    fn format_time_delta_numeric(&self, delta: chromium_base::time::TimeDelta) -> Option<String> {
        Some(format!("{}s", delta.in_secs()))
    }
}

/// `SyncUserSettings` of the fake. Only the state that the about information
/// reads is kept.
#[derive(Debug, Default)]
struct FakeUserSettings {
    setup_complete: bool,
    explicit_passphrase: bool,
    passphrase_required: bool,
    explicit_passphrase_time: Time,
}

impl SyncUserSettings for FakeUserSettings {
    fn is_initial_sync_feature_setup_complete(&self) -> bool {
        self.setup_complete
    }

    fn set_initial_sync_feature_setup_complete(&mut self) {
        panic!("not used by the sync-internals tests")
    }

    fn get_selected_types(&self) -> UserSelectableTypeSet {
        panic!("not used by the sync-internals tests")
    }

    fn is_type_managed_by_policy(&self, _type_: UserSelectableType) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn is_type_managed_by_custodian(&self, _type_: UserSelectableType) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn get_type_pref_state_for_account(
        &self,
        _type_: UserSelectableType,
    ) -> UserSelectableTypePrefState {
        panic!("not used by the sync-internals tests")
    }

    fn is_sync_everything_enabled(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn set_selected_types(&mut self, _sync_everything: bool, _types: UserSelectableTypeSet) {
        panic!("not used by the sync-internals tests")
    }

    fn set_selected_type(&mut self, _type_: UserSelectableType, _is_type_on: bool) {
        panic!("not used by the sync-internals tests")
    }

    fn reset_selected_type(&mut self, _type_: UserSelectableType) {
        panic!("not used by the sync-internals tests")
    }

    fn keep_account_settings_prefs_only_for_users(&mut self, _available_gaia_ids: &[GaiaId]) {
        panic!("not used by the sync-internals tests")
    }

    fn get_registered_selectable_types(&self) -> UserSelectableTypeSet {
        panic!("not used by the sync-internals tests")
    }

    fn is_sync_feature_disabled_via_dashboard(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn clear_sync_feature_disabled_via_dashboard(&mut self) {
        panic!("not used by the sync-internals tests")
    }

    fn is_sync_all_os_types_enabled(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn get_selected_os_types(&self) -> UserSelectableOsTypeSet {
        panic!("not used by the sync-internals tests")
    }

    fn is_os_type_managed_by_policy(&self, _type_: UserSelectableOsType) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn set_selected_os_types(&mut self, _sync_all_os_types: bool, _types: UserSelectableOsTypeSet) {
        panic!("not used by the sync-internals tests")
    }

    fn get_registered_selectable_os_types(&self) -> UserSelectableOsTypeSet {
        panic!("not used by the sync-internals tests")
    }

    fn is_custom_passphrase_allowed(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn is_trusted_vault_passphrase_allowed(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn is_using_explicit_passphrase(&self) -> bool {
        self.explicit_passphrase
    }

    fn get_passphrase_type(&self) -> Option<PassphraseType> {
        panic!("not used by the sync-internals tests")
    }

    fn is_passphrase_prompt_muted_for_current_product_version(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn mark_passphrase_prompt_muted_for_current_product_version(&mut self) {
        panic!("not used by the sync-internals tests")
    }

    fn is_trusted_vault_enrollment_possible(&mut self, _callback: Box<dyn FnOnce(bool)>) {
        panic!("not used by the sync-internals tests")
    }

    fn enroll_in_trusted_vault(&mut self, _callback: Box<dyn FnOnce(bool)>) {
        panic!("not used by the sync-internals tests")
    }

    fn is_encrypt_everything_enabled(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn get_all_encrypted_data_types(&self) -> DataTypeSet {
        panic!("not used by the sync-internals tests")
    }

    fn is_passphrase_required(&self) -> bool {
        self.passphrase_required
    }

    fn is_passphrase_required_for_preferred_data_types(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn is_trusted_vault_key_required(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn is_keystore_key_required_for_testing(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn is_trusted_vault_key_required_for_preferred_data_types(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn is_trusted_vault_recoverability_degraded(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn get_explicit_passphrase_time(&self) -> Time {
        self.explicit_passphrase_time
    }

    fn set_encryption_passphrase(&mut self, _passphrase: &str) {
        panic!("not used by the sync-internals tests")
    }

    fn set_decryption_passphrase(&mut self, _passphrase: &str) -> bool {
        panic!("not used by the sync-internals tests")
    }
}

/// The sync service of the tests. Its state is what the tests set.
#[derive(Default)]
struct FakeSyncService {
    disable_reasons: DisableReasonSet,
    /// The status that `QueryDetailedSyncStatusForDebugging` returns, if the
    /// engine is available.
    detailed_status: Option<SyncStatus>,
    settings: FakeUserSettings,
}

impl FakeSyncService {
    /// `SetHasUnrecoverableError`.
    fn set_has_unrecoverable_error(&mut self, has_error: bool) {
        if has_error {
            self.disable_reasons.put(DisableReason::UnrecoverableError);
        } else {
            self.disable_reasons
                .remove(DisableReason::UnrecoverableError);
        }
    }

    /// `SetDetailedSyncStatus`: the status is available only when the engine is.
    fn set_detailed_sync_status(&mut self, engine_available: bool, status: SyncStatus) {
        self.detailed_status = engine_available.then_some(status);
    }
}

impl KeyedService for FakeSyncService {}

impl SyncService for FakeSyncService {
    fn get_user_settings(&self) -> &dyn SyncUserSettings {
        &self.settings
    }

    fn get_user_settings_mut(&mut self) -> &mut dyn SyncUserSettings {
        &mut self.settings
    }

    fn get_disable_reasons(&self) -> DisableReasonSet {
        self.disable_reasons
    }

    fn get_transport_state(&self) -> TransportState {
        TransportState::Disabled
    }

    fn get_user_actionable_error(&self) -> UserActionableError {
        UserActionableError::None
    }

    fn is_local_sync_enabled(&self) -> bool {
        false
    }

    fn get_account_info(&self) -> CoreAccountInfo {
        CoreAccountInfo::default()
    }

    fn has_sync_consent(&self) -> bool {
        false
    }

    fn get_auth_error(&self) -> GoogleServiceAuthError {
        GoogleServiceAuthError::default()
    }

    fn get_auth_error_time(&self) -> Time {
        Time::default()
    }

    fn has_cached_persistent_auth_error_for_metrics(&self) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn get_setup_in_progress_handle(&mut self) -> Box<SyncSetupInProgressHandle> {
        panic!("not used by the sync-internals tests")
    }

    fn is_setup_in_progress(&self) -> bool {
        false
    }

    fn get_preferred_data_types(&self) -> DataTypeSet {
        panic!("not used by the sync-internals tests")
    }

    fn get_data_types_for_transport_only_mode(&self) -> DataTypeSet {
        panic!("not used by the sync-internals tests")
    }

    fn get_active_data_types(&self) -> DataTypeSet {
        panic!("not used by the sync-internals tests")
    }

    fn get_types_with_pending_download_for_initial_sync(&self) -> DataTypeSet {
        panic!("not used by the sync-internals tests")
    }

    fn get_types_with_unsynced_data(
        &self,
        _requested_types: DataTypeSet,
        _callback: Box<dyn FnOnce(std::collections::HashMap<DataType, usize>)>,
    ) {
        panic!("not used by the sync-internals tests")
    }

    fn get_local_data_descriptions(
        &mut self,
        _types: DataTypeSet,
        _callback: Box<dyn FnOnce(BTreeMap<DataType, LocalDataDescription>)>,
    ) {
        panic!("not used by the sync-internals tests")
    }

    fn trigger_local_data_migration(&mut self, _types: DataTypeSet) {
        panic!("not used by the sync-internals tests")
    }

    fn trigger_local_data_migration_for_items(&mut self, _items: BTreeMap<DataType, Vec<DataId>>) {
        panic!("not used by the sync-internals tests")
    }

    fn acknowledge_bookmarks_limit_exceeded_error(
        &mut self,
        _source: BookmarksLimitExceededHelpClickedSource,
    ) {
        panic!("not used by the sync-internals tests")
    }

    fn select_type_and_migrate_local_data_items_when_active(
        &mut self,
        _data_type: DataType,
        _items: Vec<DataId>,
    ) {
        panic!("not used by the sync-internals tests")
    }

    fn get_download_status_for(&self, _data_type: DataType) -> DataTypeDownloadStatus {
        panic!("not used by the sync-internals tests")
    }

    fn get_current_device_cache_guids_for_all_gaia_ids(
        &self,
    ) -> std::collections::BTreeSet<String> {
        panic!("not used by the sync-internals tests")
    }

    fn on_data_type_requests_sync_startup(&mut self, _data_type: DataType) {
        panic!("not used by the sync-internals tests")
    }

    fn trigger_refresh(&mut self, _source: TriggerRefreshSource, _types: &DataTypeSet) {
        panic!("not used by the sync-internals tests")
    }

    fn data_type_precondition_changed(&mut self, _data_type: DataType) {
        panic!("not used by the sync-internals tests")
    }

    fn set_passkeys_locked(&mut self, _passkeys_locked: bool) {
        panic!("not used by the sync-internals tests")
    }

    fn send_explicit_passphrase_to_platform_client(&mut self) {
        panic!("not used by the sync-internals tests")
    }

    fn add_observer(
        &mut self,
        _observer: Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    ) {
        panic!("not used by the sync-internals tests")
    }

    fn remove_observer(
        &mut self,
        _observer: &Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    ) {
        panic!("not used by the sync-internals tests")
    }

    fn has_observer(
        &self,
        _observer: &Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    ) -> bool {
        panic!("not used by the sync-internals tests")
    }

    fn get_sync_token_status_for_debugging(&self) -> SyncTokenStatus {
        SyncTokenStatus::default()
    }

    fn query_detailed_sync_status_for_debugging(&self, result: &mut SyncStatus) -> bool {
        match &self.detailed_status {
            Some(status) => {
                *result = status.clone();
                true
            }
            None => false,
        }
    }

    fn get_last_synced_time_for_debugging(&self) -> Time {
        Time::default()
    }

    fn get_last_cycle_snapshot_for_debugging(&self) -> SyncCycleSnapshot {
        SyncCycleSnapshot::default()
    }

    fn get_type_status_map_for_debugging(&self) -> TypeStatusMapForDebugging {
        TypeStatusMapForDebugging::new()
    }

    fn get_entity_counts_for_debugging(&self, _callback: &mut dyn FnMut(&TypeEntitiesCount)) {
        panic!("not used by the sync-internals tests")
    }

    fn get_sync_service_url_for_debugging(&self) -> &GURL {
        static URL: std::sync::OnceLock<GURL> = std::sync::OnceLock::new();
        URL.get_or_init(GURL::default)
    }

    fn get_local_sync_backend_folder_for_debugging(&self) -> PathBuf {
        PathBuf::new()
    }

    fn get_unrecoverable_error_message_for_debugging(&self) -> String {
        String::new()
    }

    fn get_unrecoverable_error_location_for_debugging(&self) -> Location {
        Location {
            file_name: "",
            function_name: "",
            line_number: 0,
        }
    }

    fn add_protocol_event_observer(&mut self, _observer: Rc<RefCell<dyn ProtocolEventObserver>>) {
        panic!("not used by the sync-internals tests")
    }

    fn remove_protocol_event_observer(
        &mut self,
        _observer: &Rc<RefCell<dyn ProtocolEventObserver>>,
    ) {
        panic!("not used by the sync-internals tests")
    }

    fn get_all_nodes_for_debugging(&mut self, _callback: Box<dyn FnOnce(List)>) {
        panic!("not used by the sync-internals tests")
    }
}

/// The about information of `service`, with sensitive data.
fn about_info(service: &FakeSyncService) -> Value {
    construct_about_information(
        IncludeSensitiveData(true),
        Some(service),
        "",
        &LinuxVersion,
        &NumericText,
        Time::default(),
    )
}

/// The `stat_value` of the stat named `stat_name` in the `details` sections of
/// `strings`. Panics if the stat is found more than once, as the C++ test does.
fn find_stat_with_name(strings: &Value, stat_name: &str) -> Option<Value> {
    let Value::Dict(dict) = strings else {
        panic!("the about information is a dictionary");
    };
    let Some(Value::List(details)) = dict.get("details") else {
        panic!("the details are a list");
    };
    let mut result = None;
    for details_entry in details {
        let Value::Dict(entry) = details_entry else {
            panic!("each section is a dictionary");
        };
        let Some(Value::List(data)) = entry.get("data") else {
            panic!("each section has a data list");
        };
        for data_entry in data {
            let Value::Dict(stat) = data_entry else {
                panic!("each stat is a dictionary");
            };
            if stat.get("stat_name") == Some(&Value::String(stat_name.to_string())) {
                assert!(result.is_none(), "stat found more than once");
                result = stat.get("stat_value").cloned();
            }
        }
    }
    result
}

#[test]
fn construct_about_information_with_unrecoverable_error() {
    let mut service = FakeSyncService::default();
    service.set_has_unrecoverable_error(true);
    let strings = about_info(&service);
    let Value::Dict(dict) = &strings else {
        panic!("the about information is a dictionary");
    };
    assert!(dict.contains_key("unrecoverable_error_detected"));
    assert_eq!(
        dict.get("unrecoverable_error_detected"),
        Some(&Value::Bool(true))
    );
}

#[test]
fn construct_about_information_with_trusted_unspecified_vault_auto_upgrade_experiment() {
    let service = FakeSyncService::default();
    let strings = about_info(&service);
    let group = find_stat_with_name(&strings, "Trusted Vault Auto Upgrade Group");
    assert_eq!(group, Some(Value::String("Uninitialized".to_string())));
}

#[test]
fn construct_about_information_with_trusted_specified_vault_auto_upgrade_experiment() {
    let mut service = FakeSyncService::default();
    let mut status = SyncStatus::default();
    let debug_info: &mut NigoriSpecifics_TrustedVaultDebugInfo =
        &mut status.trusted_vault_debug_info;
    let group = debug_info
        .auto_upgrade_experiment_group
        .get_or_insert_with(Default::default);
    group.cohort = Some(5);
    group.r#type = Some(
        chromium_proto::components::sync::protocol::nigori_specifics::TrustedVaultAutoUpgradeExperimentGroup_Type::VALIDATION,
    );
    group.type_index = Some(9);
    service.set_detailed_sync_status(true, status);
    let strings = about_info(&service);
    let group = find_stat_with_name(&strings, "Trusted Vault Auto Upgrade Group");
    assert_eq!(
        group,
        Some(Value::String("Cohort5_Validation9".to_string()))
    );
}
