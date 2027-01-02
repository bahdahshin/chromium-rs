// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `user_event_data_type_controller`. The C++ file has no unit tests.
//! These tests check the observer that the C++ constructor adds to the
//! `SyncService` and the destructor removes, the forwarding of
//! `OnStateChanged`, and the precondition of an explicit passphrase.
//!
//! The fakes implement the traits with the calls that the controller makes.
//! A method that the controller never calls panics if it is called.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_base::value::List;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_signin_s1::account_managed_status_finder_outcome::AccountManagedStatusFinderOutcome;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s1::base::user_selectable_type::{
    UserSelectableOsType, UserSelectableOsTypeSet, UserSelectableType, UserSelectableTypeSet,
};
use components_sync_s1::engine::events::protocol_event_observer::ProtocolEventObserver;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_sync_s2::service::sync_user_settings::{
    SyncUserSettings, UserSelectableTypePrefState,
};
use components_sync_s3::service::sync_token_status::SyncTokenStatus;
use components_sync_s5::type_status_map_for_debugging::TypeStatusMapForDebugging;
use components_sync_s6::service::local_data_description::{DataId, LocalDataDescription};
use components_sync_s6::service::sync_service::{
    BookmarksLimitExceededHelpClickedSource, DataTypeDownloadStatus, DisableReasonSet, Location,
    SyncService, SyncSetupInProgressHandle, TransportState, TriggerRefreshSource,
    UserActionableError,
};
use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;
use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;
use components_sync_s9::data_type_controller::{PreconditionContext, PreconditionState};
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use url_s2::gurl::GURL;

use super::UserEventDataTypeController;

/// A call that the controller never makes. The test that reaches it fails.
macro_rules! unused {
    ($what:literal) => {
        panic!(concat!("the user event controller does not call ", $what))
    };
}

/// `TestSyncUserSettings`: only the explicit passphrase flag is kept.
#[derive(Default)]
struct FakeUserSettings {
    explicit_passphrase: Cell<bool>,
}

impl SyncUserSettings for FakeUserSettings {
    fn is_initial_sync_feature_setup_complete(&self) -> bool {
        unused!("is_initial_sync_feature_setup_complete")
    }
    fn set_initial_sync_feature_setup_complete(&mut self) {
        unused!("set_initial_sync_feature_setup_complete")
    }
    fn get_selected_types(&self) -> UserSelectableTypeSet {
        unused!("get_selected_types")
    }
    fn is_type_managed_by_policy(&self, _type_: UserSelectableType) -> bool {
        unused!("is_type_managed_by_policy")
    }
    fn is_type_managed_by_custodian(&self, _type_: UserSelectableType) -> bool {
        unused!("is_type_managed_by_custodian")
    }
    fn get_type_pref_state_for_account(
        &self,
        _type_: UserSelectableType,
    ) -> UserSelectableTypePrefState {
        unused!("get_type_pref_state_for_account")
    }
    fn is_sync_everything_enabled(&self) -> bool {
        unused!("is_sync_everything_enabled")
    }
    fn set_selected_types(&mut self, _sync_everything: bool, _types: UserSelectableTypeSet) {
        unused!("set_selected_types")
    }
    fn set_selected_type(&mut self, _type_: UserSelectableType, _is_type_on: bool) {
        unused!("set_selected_type")
    }
    fn reset_selected_type(&mut self, _type_: UserSelectableType) {
        unused!("reset_selected_type")
    }
    fn keep_account_settings_prefs_only_for_users(&mut self, _available_gaia_ids: &[GaiaId]) {
        unused!("keep_account_settings_prefs_only_for_users")
    }
    fn get_registered_selectable_types(&self) -> UserSelectableTypeSet {
        unused!("get_registered_selectable_types")
    }
    fn is_sync_feature_disabled_via_dashboard(&self) -> bool {
        unused!("is_sync_feature_disabled_via_dashboard")
    }
    fn clear_sync_feature_disabled_via_dashboard(&mut self) {
        unused!("clear_sync_feature_disabled_via_dashboard")
    }
    fn is_sync_all_os_types_enabled(&self) -> bool {
        unused!("is_sync_all_os_types_enabled")
    }
    fn get_selected_os_types(&self) -> UserSelectableOsTypeSet {
        unused!("get_selected_os_types")
    }
    fn is_os_type_managed_by_policy(&self, _type_: UserSelectableOsType) -> bool {
        unused!("is_os_type_managed_by_policy")
    }
    fn set_selected_os_types(&mut self, _sync_all_os_types: bool, _types: UserSelectableOsTypeSet) {
        unused!("set_selected_os_types")
    }
    fn get_registered_selectable_os_types(&self) -> UserSelectableOsTypeSet {
        unused!("get_registered_selectable_os_types")
    }
    fn is_custom_passphrase_allowed(&self) -> bool {
        unused!("is_custom_passphrase_allowed")
    }
    fn is_trusted_vault_passphrase_allowed(&self) -> bool {
        unused!("is_trusted_vault_passphrase_allowed")
    }
    fn is_using_explicit_passphrase(&self) -> bool {
        self.explicit_passphrase.get()
    }
    fn get_passphrase_type(&self) -> Option<PassphraseType> {
        unused!("get_passphrase_type")
    }
    fn is_passphrase_prompt_muted_for_current_product_version(&self) -> bool {
        unused!("is_passphrase_prompt_muted_for_current_product_version")
    }
    fn mark_passphrase_prompt_muted_for_current_product_version(&mut self) {
        unused!("mark_passphrase_prompt_muted_for_current_product_version")
    }
    fn is_trusted_vault_enrollment_possible(&mut self, _callback: Box<dyn FnOnce(bool)>) {
        unused!("is_trusted_vault_enrollment_possible")
    }
    fn enroll_in_trusted_vault(&mut self, _callback: Box<dyn FnOnce(bool)>) {
        unused!("enroll_in_trusted_vault")
    }
    fn is_encrypt_everything_enabled(&self) -> bool {
        unused!("is_encrypt_everything_enabled")
    }
    fn get_all_encrypted_data_types(&self) -> DataTypeSet {
        unused!("get_all_encrypted_data_types")
    }
    fn is_passphrase_required(&self) -> bool {
        unused!("is_passphrase_required")
    }
    fn is_passphrase_required_for_preferred_data_types(&self) -> bool {
        unused!("is_passphrase_required_for_preferred_data_types")
    }
    fn is_trusted_vault_key_required(&self) -> bool {
        unused!("is_trusted_vault_key_required")
    }
    fn is_keystore_key_required_for_testing(&self) -> bool {
        unused!("is_keystore_key_required_for_testing")
    }
    fn is_trusted_vault_key_required_for_preferred_data_types(&self) -> bool {
        unused!("is_trusted_vault_key_required_for_preferred_data_types")
    }
    fn is_trusted_vault_recoverability_degraded(&self) -> bool {
        unused!("is_trusted_vault_recoverability_degraded")
    }
    fn get_explicit_passphrase_time(&self) -> Time {
        unused!("get_explicit_passphrase_time")
    }
    fn set_encryption_passphrase(&mut self, _passphrase: &str) {
        unused!("set_encryption_passphrase")
    }
    fn set_decryption_passphrase(&mut self, _passphrase: &str) -> bool {
        unused!("set_decryption_passphrase")
    }
}

/// `SyncService`: keeps the observers and the precondition changes.
#[derive(Default)]
struct FakeSync {
    user_settings: FakeUserSettings,
    observers: Vec<Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>>,
    precondition_changes: Vec<DataType>,
}

impl KeyedService for FakeSync {}

impl SyncService for FakeSync {
    fn get_user_settings(&self) -> &dyn SyncUserSettings {
        &self.user_settings
    }
    fn get_user_settings_mut(&mut self) -> &mut dyn SyncUserSettings {
        &mut self.user_settings
    }
    fn get_disable_reasons(&self) -> DisableReasonSet {
        unused!("get_disable_reasons")
    }
    fn get_transport_state(&self) -> TransportState {
        unused!("get_transport_state")
    }
    fn get_user_actionable_error(&self) -> UserActionableError {
        unused!("get_user_actionable_error")
    }
    fn is_local_sync_enabled(&self) -> bool {
        unused!("is_local_sync_enabled")
    }
    fn get_account_info(&self) -> CoreAccountInfo {
        unused!("get_account_info")
    }
    fn has_sync_consent(&self) -> bool {
        unused!("has_sync_consent")
    }
    fn get_auth_error(&self) -> GoogleServiceAuthError {
        unused!("get_auth_error")
    }
    fn get_auth_error_time(&self) -> Time {
        unused!("get_auth_error_time")
    }
    fn has_cached_persistent_auth_error_for_metrics(&self) -> bool {
        unused!("has_cached_persistent_auth_error_for_metrics")
    }
    fn get_setup_in_progress_handle(&mut self) -> Box<SyncSetupInProgressHandle> {
        unused!("get_setup_in_progress_handle")
    }
    fn is_setup_in_progress(&self) -> bool {
        unused!("is_setup_in_progress")
    }
    fn get_preferred_data_types(&self) -> DataTypeSet {
        unused!("get_preferred_data_types")
    }
    fn get_data_types_for_transport_only_mode(&self) -> DataTypeSet {
        unused!("get_data_types_for_transport_only_mode")
    }
    fn get_active_data_types(&self) -> DataTypeSet {
        unused!("get_active_data_types")
    }
    fn get_types_with_pending_download_for_initial_sync(&self) -> DataTypeSet {
        unused!("get_types_with_pending_download_for_initial_sync")
    }
    fn get_types_with_unsynced_data(
        &self,
        _requested_types: DataTypeSet,
        _callback: Box<dyn FnOnce(HashMap<DataType, usize>)>,
    ) {
        unused!("get_types_with_unsynced_data")
    }
    fn get_local_data_descriptions(
        &mut self,
        _types: DataTypeSet,
        _callback: Box<dyn FnOnce(BTreeMap<DataType, LocalDataDescription>)>,
    ) {
        unused!("get_local_data_descriptions")
    }
    fn trigger_local_data_migration(&mut self, _types: DataTypeSet) {
        unused!("trigger_local_data_migration")
    }
    fn trigger_local_data_migration_for_items(&mut self, _items: BTreeMap<DataType, Vec<DataId>>) {
        unused!("trigger_local_data_migration_for_items")
    }
    fn acknowledge_bookmarks_limit_exceeded_error(
        &mut self,
        _source: BookmarksLimitExceededHelpClickedSource,
    ) {
        unused!("acknowledge_bookmarks_limit_exceeded_error")
    }
    fn select_type_and_migrate_local_data_items_when_active(
        &mut self,
        _data_type: DataType,
        _items: Vec<DataId>,
    ) {
        unused!("select_type_and_migrate_local_data_items_when_active")
    }
    fn get_download_status_for(&self, _data_type: DataType) -> DataTypeDownloadStatus {
        unused!("get_download_status_for")
    }
    fn get_current_device_cache_guids_for_all_gaia_ids(&self) -> BTreeSet<String> {
        unused!("get_current_device_cache_guids_for_all_gaia_ids")
    }
    fn on_data_type_requests_sync_startup(&mut self, _data_type: DataType) {
        unused!("on_data_type_requests_sync_startup")
    }
    fn trigger_refresh(&mut self, _source: TriggerRefreshSource, _types: &DataTypeSet) {
        unused!("trigger_refresh")
    }
    fn data_type_precondition_changed(&mut self, _data_type: DataType) {
        self.precondition_changes.push(_data_type);
    }
    fn set_passkeys_locked(&mut self, _passkeys_locked: bool) {
        unused!("set_passkeys_locked")
    }
    fn send_explicit_passphrase_to_platform_client(&mut self) {
        unused!("send_explicit_passphrase_to_platform_client")
    }
    fn add_observer(
        &mut self,
        _observer: Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    ) {
        self.observers.push(_observer);
    }
    fn remove_observer(
        &mut self,
        _observer: &Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    ) {
        self.observers.retain(|o| !Rc::ptr_eq(o, _observer));
    }
    fn has_observer(
        &self,
        _observer: &Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    ) -> bool {
        self.observers.iter().any(|o| Rc::ptr_eq(o, _observer))
    }
    fn get_sync_token_status_for_debugging(&self) -> SyncTokenStatus {
        unused!("get_sync_token_status_for_debugging")
    }
    fn query_detailed_sync_status_for_debugging(&self, _result: &mut SyncStatus) -> bool {
        unused!("query_detailed_sync_status_for_debugging")
    }
    fn get_last_synced_time_for_debugging(&self) -> Time {
        unused!("get_last_synced_time_for_debugging")
    }
    fn get_last_cycle_snapshot_for_debugging(&self) -> SyncCycleSnapshot {
        unused!("get_last_cycle_snapshot_for_debugging")
    }
    fn get_type_status_map_for_debugging(&self) -> TypeStatusMapForDebugging {
        unused!("get_type_status_map_for_debugging")
    }
    fn get_entity_counts_for_debugging(&self, _callback: &mut dyn FnMut(&TypeEntitiesCount)) {
        unused!("get_entity_counts_for_debugging")
    }
    fn get_sync_service_url_for_debugging(&self) -> &GURL {
        unused!("get_sync_service_url_for_debugging")
    }
    fn get_local_sync_backend_folder_for_debugging(&self) -> PathBuf {
        unused!("get_local_sync_backend_folder_for_debugging")
    }
    fn get_unrecoverable_error_message_for_debugging(&self) -> String {
        unused!("get_unrecoverable_error_message_for_debugging")
    }
    fn get_unrecoverable_error_location_for_debugging(&self) -> Location {
        unused!("get_unrecoverable_error_location_for_debugging")
    }
    fn add_protocol_event_observer(&mut self, _observer: Rc<RefCell<dyn ProtocolEventObserver>>) {
        unused!("add_protocol_event_observer")
    }
    fn remove_protocol_event_observer(
        &mut self,
        _observer: &Rc<RefCell<dyn ProtocolEventObserver>>,
    ) {
        unused!("remove_protocol_event_observer")
    }
    fn get_all_nodes_for_debugging(&mut self, _callback: Box<dyn FnOnce(List)>) {
        unused!("get_all_nodes_for_debugging")
    }
}

/// The delegate of the controller. The constructor does not call it.
struct FakeDelegate;

impl DataTypeControllerDelegate for FakeDelegate {
    type ActivationResponse = DataTypeActivationResponse<()>;

    fn on_sync_starting(
        &mut self,
        _request: &DataTypeActivationRequest,
        _callback: Box<dyn FnOnce(Box<Self::ActivationResponse>)>,
    ) {
        unused!("on_sync_starting")
    }
    fn on_sync_stopping(&mut self, _metadata_fate: SyncStopMetadataFate) {
        unused!("on_sync_stopping")
    }
    fn get_unsynced_data_count(&mut self, _callback: Box<dyn FnOnce(usize)>) {
        unused!("get_unsynced_data_count")
    }
    fn get_all_nodes_for_debugging(&mut self, _callback: Box<dyn FnOnce(List)>) {
        unused!("get_all_nodes_for_debugging")
    }
    fn get_type_entities_count_for_debugging(
        &self,
        _callback: Box<dyn FnOnce(&TypeEntitiesCount)>,
    ) {
        unused!("get_type_entities_count_for_debugging")
    }
    fn record_memory_usage_and_counts_histograms(&mut self) {
        unused!("record_memory_usage_and_counts_histograms")
    }
    fn clear_metadata_if_stopped(&mut self) {
        unused!("clear_metadata_if_stopped")
    }
    fn report_bridge_error_for_test(&mut self) {
        unused!("report_bridge_error_for_test")
    }
}

fn new_sync() -> Rc<RefCell<FakeSync>> {
    Rc::new(RefCell::new(FakeSync::default()))
}

fn new_controller(sync: &Rc<RefCell<FakeSync>>) -> Rc<UserEventDataTypeController<()>> {
    let service: Rc<RefCell<dyn SyncService>> = sync.clone();
    let delegate: Rc<
        RefCell<
            dyn DataTypeControllerDelegate<ActivationResponse = DataTypeActivationResponse<()>>,
        >,
    > = Rc::new(RefCell::new(FakeDelegate));
    UserEventDataTypeController::new(service, delegate.clone(), delegate)
}

fn context() -> PreconditionContext {
    PreconditionContext {
        account_managed_status: AccountManagedStatusFinderOutcome::Pending,
    }
}

#[test]
fn constructor_registers_the_observer() {
    let sync = new_sync();
    let _controller = new_controller(&sync);
    assert_eq!(sync.borrow().observers.len(), 1);
}

#[test]
fn destructor_removes_the_observer() {
    let sync = new_sync();
    let controller = new_controller(&sync);
    drop(controller);
    assert!(sync.borrow().observers.is_empty());
}

#[test]
fn state_change_is_forwarded_as_precondition_change() {
    let sync = new_sync();
    let _controller = new_controller(&sync);
    let observer = sync.borrow().observers[0].clone();
    // The service calls its observers without a borrow of itself, so the
    // argument here is another service, which the observer does not use.
    let other = FakeSync::default();
    observer.on_state_changed(&other);
    assert_eq!(
        sync.borrow().precondition_changes,
        vec![DataType::UserEvents]
    );
    assert!(other.precondition_changes.is_empty());
}

#[test]
fn observer_does_nothing_after_the_controller_is_dropped() {
    let sync = new_sync();
    let controller = new_controller(&sync);
    let observer = sync.borrow().observers[0].clone();
    drop(controller);
    let other = FakeSync::default();
    observer.on_state_changed(&other);
    assert!(sync.borrow().precondition_changes.is_empty());
}

#[test]
fn explicit_passphrase_requires_stopping_and_clearing() {
    let sync = new_sync();
    let controller = new_controller(&sync);
    sync.borrow().user_settings.explicit_passphrase.set(true);
    assert_eq!(
        controller.get_precondition_state(&context()),
        PreconditionState::MustStopAndClearData
    );
}

#[test]
fn without_explicit_passphrase_preconditions_are_met() {
    let sync = new_sync();
    let controller = new_controller(&sync);
    assert_eq!(
        controller.get_precondition_state(&context()),
        PreconditionState::PreconditionsMet
    );
}
