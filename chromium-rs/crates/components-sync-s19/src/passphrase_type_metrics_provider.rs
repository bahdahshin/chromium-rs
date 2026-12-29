// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/passphrase_type_metrics_provider.h` and
//! `.cc`.
//!
//! The provider records the passphrase type of the sync services of all
//! profiles, as one value: the common type, or "inconsistent" if the profiles
//! differ.

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use components_metrics_s1::metrics_provider::MetricsProvider;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s6::service::sync_service::SyncService;

thread_local! {
    static UMA_HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that the provider recorded on this thread.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.clone())
}

/// `PassphraseTypeForMetrics`. The values are those of the histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(i32)]
pub enum PassphraseTypeForMetrics {
    Unknown = 0,
    InconsistentStateAcrossProfiles = 1,
    ImplicitPassphrase = 2,
    KeystorePassphrase = 3,
    FrozenImplicitPassphrase = 4,
    CustomPassphrase = 5,
    TrustedVaultPassphrase = 6,
}

impl PassphraseTypeForMetrics {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TrustedVaultPassphrase;
}

/// `GetAllSyncServicesCallback`: the sync services of all profiles.
pub type GetAllSyncServicesCallback = Rc<dyn Fn() -> Vec<Rc<dyn SyncService>>>;

/// `PassphraseTypeMetricsProvider`.
pub struct PassphraseTypeMetricsProvider {
    get_all_sync_services_callback: GetAllSyncServicesCallback,
    /// The `emitted_` of the `MetricsProvider` base class.
    emitted: bool,
}

impl PassphraseTypeMetricsProvider {
    /// `PassphraseTypeMetricsProvider(get_all_sync_services_callback)`.
    pub fn new(get_all_sync_services_callback: GetAllSyncServicesCallback) -> Self {
        Self {
            get_all_sync_services_callback,
            emitted: false,
        }
    }
}

/// `GetPassphraseTypeForSingleProfile`.
fn get_passphrase_type_for_single_profile(
    sync_service: &dyn SyncService,
) -> PassphraseTypeForMetrics {
    let passphrase_type = sync_service.get_user_settings().get_passphrase_type();
    match passphrase_type {
        None => PassphraseTypeForMetrics::Unknown,
        Some(PassphraseType::ImplicitPassphrase) => PassphraseTypeForMetrics::ImplicitPassphrase,
        Some(PassphraseType::KeystorePassphrase) => PassphraseTypeForMetrics::KeystorePassphrase,
        Some(PassphraseType::FrozenImplicitPassphrase) => {
            PassphraseTypeForMetrics::FrozenImplicitPassphrase
        }
        Some(PassphraseType::CustomPassphrase) => PassphraseTypeForMetrics::CustomPassphrase,
        Some(PassphraseType::TrustedVaultPassphrase) => {
            PassphraseTypeForMetrics::TrustedVaultPassphrase
        }
    }
}

/// `GetPassphraseTypeForAllProfiles`: the one type of all profiles, or
/// `InconsistentStateAcrossProfiles` if they differ, or `Unknown` if there are
/// no profiles.
fn get_passphrase_type_for_all_profiles(
    sync_services: &[Rc<dyn SyncService>],
) -> PassphraseTypeForMetrics {
    let passphrase_types: BTreeSet<PassphraseTypeForMetrics> = sync_services
        .iter()
        .map(|sync_service| get_passphrase_type_for_single_profile(sync_service.as_ref()))
        .collect();
    if passphrase_types.len() > 1 {
        return PassphraseTypeForMetrics::InconsistentStateAcrossProfiles;
    }
    passphrase_types
        .into_iter()
        .next()
        .unwrap_or(PassphraseTypeForMetrics::Unknown)
}

impl MetricsProvider for PassphraseTypeMetricsProvider {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    /// `ProvideHistograms`: records `Sync.PassphraseType5`, unless there are no
    /// sync services.
    fn provide_histograms(&mut self) -> bool {
        let sync_services = (self.get_all_sync_services_callback)();
        if sync_services.is_empty() {
            return false;
        }
        let value = get_passphrase_type_for_all_profiles(&sync_services);
        UMA_HISTOGRAMS.with(|histograms| histograms.record("Sync.PassphraseType5", value as i64));
        true
    }
}

#[cfg(test)]
mod tests {
    //! Ports of `passphrase_type_metrics_provider_unittest.cc`. The sync services
    //! and their user settings are fakes. The fakes keep the state that the
    //! provider reads. The other methods of the two traits panic if they are
    //! called: the provider calls only the user settings, and their passphrase
    //! type.

    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::rc::Rc;

    use super::{uma_histograms, PassphraseTypeForMetrics, PassphraseTypeMetricsProvider};
    use chromium_base::time::Time;
    use chromium_base::value::List;
    use components_feature_engagement_s1::keyed_service::KeyedService;
    use components_metrics_s1::metrics_provider::MetricsProvider;
    use components_signin_s5::account_info::CoreAccountInfo;
    use components_sync_base_2::{DataType, DataTypeSet};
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
    use components_sync_s6::service::sync_service::{
        BookmarksLimitExceededHelpClickedSource, DataTypeDownloadStatus, DisableReasonSet,
        Location, SyncService, SyncSetupInProgressHandle, TransportState, TriggerRefreshSource,
        UserActionableError,
    };
    use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
    use url_s2::gurl::GURL;

    /// `kMetric`.
    const METRIC: &str = "Sync.PassphraseType5";

    macro_rules! unused {
        ($what:literal) => {
            panic!(concat!(
                "the passphrase type metrics provider does not call ",
                $what
            ))
        };
    }

    /// `MockSyncUserSettings` with the passphrase type that the test set.
    struct FakeUserSettings {
        passphrase_type: Option<PassphraseType>,
    }

    impl SyncUserSettings for FakeUserSettings {
        fn get_passphrase_type(&self) -> Option<PassphraseType> {
            self.passphrase_type
        }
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
        fn set_selected_os_types(
            &mut self,
            _sync_all_os_types: bool,
            _types: UserSelectableOsTypeSet,
        ) {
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
            unused!("is_using_explicit_passphrase")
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

    /// `MockSyncService`.
    struct FakeSyncService {
        user_settings: FakeUserSettings,
        transport_state: TransportState,
    }

    impl KeyedService for FakeSyncService {}

    impl SyncService for FakeSyncService {
        fn get_user_settings(&self) -> &dyn SyncUserSettings {
            &self.user_settings
        }

        fn get_transport_state(&self) -> TransportState {
            self.transport_state
        }
        fn get_user_settings_mut(&mut self) -> &mut dyn SyncUserSettings {
            unused!("get_user_settings_mut")
        }
        fn get_disable_reasons(&self) -> DisableReasonSet {
            unused!("get_disable_reasons")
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
            _callback: Box<dyn FnOnce(std::collections::HashMap<DataType, usize>)>,
        ) {
            unused!("get_types_with_unsynced_data")
        }
        fn get_local_data_descriptions(
            &mut self,
            _types: DataTypeSet,
            _callback: Box<
                dyn FnOnce(
                    BTreeMap<
                        DataType,
                        components_sync_s6::service::local_data_description::LocalDataDescription,
                    >,
                ),
            >,
        ) {
            unused!("get_local_data_descriptions")
        }
        fn trigger_local_data_migration(&mut self, _types: DataTypeSet) {
            unused!("trigger_local_data_migration")
        }
        fn trigger_local_data_migration_for_items(
            &mut self,
            _items: BTreeMap<
                DataType,
                Vec<components_sync_s6::service::local_data_description::DataId>,
            >,
        ) {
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
            _items: Vec<components_sync_s6::service::local_data_description::DataId>,
        ) {
            unused!("select_type_and_migrate_local_data_items_when_active")
        }
        fn get_download_status_for(&self, _data_type: DataType) -> DataTypeDownloadStatus {
            unused!("get_download_status_for")
        }
        fn get_current_device_cache_guids_for_all_gaia_ids(
            &self,
        ) -> std::collections::BTreeSet<String> {
            unused!("get_current_device_cache_guids_for_all_gaia_ids")
        }
        fn on_data_type_requests_sync_startup(&mut self, _data_type: DataType) {
            unused!("on_data_type_requests_sync_startup")
        }
        fn trigger_refresh(&mut self, _source: TriggerRefreshSource, _types: &DataTypeSet) {
            unused!("trigger_refresh")
        }
        fn data_type_precondition_changed(&mut self, _data_type: DataType) {
            unused!("data_type_precondition_changed")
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
            unused!("add_observer")
        }
        fn remove_observer(
            &mut self,
            _observer: &Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
        ) {
            unused!("remove_observer")
        }
        fn has_observer(
            &self,
            _observer: &Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
        ) -> bool {
            unused!("has_observer")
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
        fn add_protocol_event_observer(
            &mut self,
            _observer: Rc<std::cell::RefCell<dyn ProtocolEventObserver>>,
        ) {
            unused!("add_protocol_event_observer")
        }
        fn remove_protocol_event_observer(
            &mut self,
            _observer: &Rc<std::cell::RefCell<dyn ProtocolEventObserver>>,
        ) {
            unused!("remove_protocol_event_observer")
        }
        fn get_all_nodes_for_debugging(&mut self, _callback: Box<dyn FnOnce(List)>) {
            unused!("get_all_nodes_for_debugging")
        }
    }

    /// The fixture: the sync services that the provider gets from its callback.
    #[derive(Default)]
    struct Fixture {
        sync_services: Rc<RefCell<Vec<Rc<dyn SyncService>>>>,
    }

    impl Fixture {
        /// `CreateProvider()`. The callback returns the services as they are
        /// now.
        fn create_provider(&self) -> PassphraseTypeMetricsProvider {
            let sync_services = self.sync_services.clone();
            PassphraseTypeMetricsProvider::new(Rc::new(move || sync_services.borrow().clone()))
        }

        /// `AddSyncService(passphrase_type)`: a service whose transport is
        /// active.
        fn add_sync_service(&self, passphrase_type: Option<PassphraseType>) {
            self.add_sync_service_with_transport(passphrase_type, true);
        }

        /// `AddSyncService(passphrase_type, sync_transport_active)`.
        fn add_sync_service_with_transport(
            &self,
            passphrase_type: Option<PassphraseType>,
            sync_transport_active: bool,
        ) {
            let transport_state = if sync_transport_active {
                TransportState::Active
            } else {
                TransportState::Disabled
            };
            let service: Rc<dyn SyncService> = Rc::new(FakeSyncService {
                user_settings: FakeUserSettings { passphrase_type },
                transport_state,
            });
            self.sync_services.borrow_mut().push(service);
        }
    }

    /// `ExpectTotalCount(kMetric, 0)`.
    fn expect_no_sample() {
        assert_eq!(uma_histograms().total(METRIC), 0);
    }

    /// `ExpectUniqueSample(kMetric, value, 1)`.
    fn expect_unique_sample(value: PassphraseTypeForMetrics) {
        assert_eq!(uma_histograms().samples(METRIC), vec![value as i64]);
    }

    #[test]
    fn no_sync_service() {
        // The profiles are not initialized yet, so there is no sync service.
        let fixture = Fixture::default();
        fixture.create_provider().on_did_create_metrics_log();
        expect_no_sample();
    }

    #[test]
    fn transport_initializing() {
        // The sync engine is not initialized yet, but it will be.
        let fixture = Fixture::default();
        fixture.add_sync_service_with_transport(Some(PassphraseType::KeystorePassphrase), false);
        fixture.create_provider().on_did_create_metrics_log();
        expect_unique_sample(PassphraseTypeForMetrics::KeystorePassphrase);
    }

    #[test]
    fn signed_out() {
        // No user is signed in, so the passphrase type is unknown.
        let fixture = Fixture::default();
        fixture.add_sync_service(None);
        fixture.create_provider().on_did_create_metrics_log();
        expect_unique_sample(PassphraseTypeForMetrics::Unknown);
    }

    #[test]
    fn should_record_multiple_syncing_profiles() {
        let fixture = Fixture::default();
        fixture.add_sync_service(Some(PassphraseType::ImplicitPassphrase));
        fixture.add_sync_service(Some(PassphraseType::KeystorePassphrase));
        fixture.create_provider().on_did_create_metrics_log();
        expect_unique_sample(PassphraseTypeForMetrics::InconsistentStateAcrossProfiles);
    }

    #[test]
    fn should_record_keystore_passphrase_with_multiple_profiles() {
        let fixture = Fixture::default();
        fixture.add_sync_service(Some(PassphraseType::KeystorePassphrase));
        fixture.add_sync_service(Some(PassphraseType::KeystorePassphrase));
        fixture.create_provider().on_did_create_metrics_log();
        expect_unique_sample(PassphraseTypeForMetrics::KeystorePassphrase);
    }

    #[test]
    fn should_record_implicit_passphrase() {
        let fixture = Fixture::default();
        fixture.add_sync_service(Some(PassphraseType::ImplicitPassphrase));
        fixture.create_provider().on_did_create_metrics_log();
        expect_unique_sample(PassphraseTypeForMetrics::ImplicitPassphrase);
    }

    #[test]
    fn should_record_keystore_passphrase() {
        let fixture = Fixture::default();
        fixture.add_sync_service(Some(PassphraseType::KeystorePassphrase));
        fixture.create_provider().on_did_create_metrics_log();
        expect_unique_sample(PassphraseTypeForMetrics::KeystorePassphrase);
    }

    #[test]
    fn should_record_frozen_implicit_passphrase() {
        let fixture = Fixture::default();
        fixture.add_sync_service(Some(PassphraseType::FrozenImplicitPassphrase));
        fixture.create_provider().on_did_create_metrics_log();
        expect_unique_sample(PassphraseTypeForMetrics::FrozenImplicitPassphrase);
    }

    #[test]
    fn should_record_custom_passphrase() {
        let fixture = Fixture::default();
        fixture.add_sync_service(Some(PassphraseType::CustomPassphrase));
        fixture.create_provider().on_did_create_metrics_log();
        expect_unique_sample(PassphraseTypeForMetrics::CustomPassphrase);
    }

    #[test]
    fn should_record_trusted_vault_passphrase() {
        let fixture = Fixture::default();
        fixture.add_sync_service(Some(PassphraseType::TrustedVaultPassphrase));
        fixture.create_provider().on_did_create_metrics_log();
        expect_unique_sample(PassphraseTypeForMetrics::TrustedVaultPassphrase);
    }
}
