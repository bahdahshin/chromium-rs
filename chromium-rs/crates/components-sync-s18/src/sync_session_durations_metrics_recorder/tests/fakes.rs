// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of `sync_session_durations_metrics_recorder`.
//!
//! `TestSyncService` (`components/sync/test/test_sync_service.cc`) and
//! `signin::IdentityTestEnvironment` are not ported by any crate, and the
//! signin fakes are private to their own crate's tests. These fakes stand in
//! for them: they keep the state that the recorder reads, and they change it as
//! the C++ helpers do. Methods that the recorder never calls panic if they are
//! called, so a test that reaches one fails at once.
//!
//! The identity fake implements [`IdentityManagerForSessionDurations`], the
//! seven calls that the recorder makes. The events of the C++ identity manager
//! and sync service observers are queued by [`Env`], and [`Env::deliver`] hands
//! them to the recorder in the order of the C++ observer calls.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_base::value::List;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::consent_level::ConsentLevel;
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
    BookmarksLimitExceededHelpClickedSource, DataTypeDownloadStatus, DisableReason,
    DisableReasonSet, Location, SyncService, SyncSetupInProgressHandle, TransportState,
    TriggerRefreshSource, UserActionableError,
};
use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::ListedAccount;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, InvalidGaiaCredentialsReason,
};
use url_s2::gurl::GURL;

use super::super::{IdentityManagerForSessionDurations, SyncSessionDurationsMetricsRecorder};

/// The email and the Gaia ID of the account that the tests sign in with.
pub const ACCOUNT_EMAIL: &str = "foo@gmail.com";
pub const ACCOUNT_GAIA_ID: &str = "foo_gaia_id";

/// A call that the recorder never makes. The test that reaches it fails.
macro_rules! unused {
    ($what:literal) => {
        panic!(concat!(
            "the sync session durations recorder does not call ",
            $what
        ))
    };
}

// ---------------------------------------------------------------------------
// Accounts.

/// The account info of an email, with the Gaia ID of the test accounts.
pub fn account_info(email: &str, gaia_id: &str) -> CoreAccountInfo {
    let gaia = GaiaId::new(gaia_id.to_string());
    CoreAccountInfo {
        account_id: CoreAccountId::from_gaia_id(&gaia),
        gaia,
        email: email.to_string(),
        is_under_advanced_protection: false,
    }
}

/// The primary test account.
pub fn foo_account() -> CoreAccountInfo {
    account_info(ACCOUNT_EMAIL, ACCOUNT_GAIA_ID)
}

// ---------------------------------------------------------------------------
// The user settings of the sync service.

/// `TestSyncUserSettings`: only the setup flag is kept. The recorder reads it
/// through `is_sync_feature_enabled`.
#[derive(Default)]
pub struct FakeUserSettings {
    initial_sync_feature_setup_complete: Cell<bool>,
}

impl FakeUserSettings {
    /// `SetInitialSyncFeatureSetupComplete()`.
    pub fn mark_setup_complete(&self) {
        self.initial_sync_feature_setup_complete.set(true);
    }

    /// `ClearInitialSyncFeatureSetupComplete()`.
    pub fn mark_setup_incomplete(&self) {
        self.initial_sync_feature_setup_complete.set(false);
    }
}

impl SyncUserSettings for FakeUserSettings {
    fn is_initial_sync_feature_setup_complete(&self) -> bool {
        self.initial_sync_feature_setup_complete.get()
    }
    fn set_initial_sync_feature_setup_complete(&mut self) {
        self.initial_sync_feature_setup_complete.set(true);
    }
    /// No type is selected. The history recorder of `components-sync-s17` reads
    /// this set, and the session tests do not check its histograms.
    fn get_selected_types(&self) -> UserSelectableTypeSet {
        UserSelectableTypeSet::default()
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
        unused!("is_using_explicit_passphrase")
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

// ---------------------------------------------------------------------------
// The sync service.

/// The default cycle snapshot of `TestSyncService`: initialized, so that a
/// sync cycle has completed.
pub fn default_cycle_snapshot() -> SyncCycleSnapshot {
    SyncCycleSnapshot::with_values(
        String::new(),
        Vec::new(),
        Default::default(),
        Default::default(),
        false,
        7,
        false,
        Time::UNIX_EPOCH,
        Time::UNIX_EPOCH,
        Default::default(),
        TimeDelta::from_minutes(30),
        false,
    )
}

struct SyncState {
    disable_reasons: DisableReasonSet,
    max_transport_state: TransportState,
    account_info: CoreAccountInfo,
    has_sync_consent: bool,
    has_persistent_auth_error: bool,
    last_cycle_snapshot: SyncCycleSnapshot,
}

/// `TestSyncService`: the sync service with the helpers that the tests use.
pub struct FakeSyncService {
    state: RefCell<SyncState>,
    user_settings: FakeUserSettings,
    observers: RefCell<Vec<Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>>>,
}

impl FakeSyncService {
    /// The constructor. Like the C++, it starts signed in with the default
    /// account, and with a completed sync cycle.
    pub fn new() -> Self {
        let service = FakeSyncService {
            state: RefCell::new(SyncState {
                disable_reasons: DisableReasonSet::default(),
                max_transport_state: TransportState::Active,
                account_info: CoreAccountInfo::default(),
                has_sync_consent: false,
                has_persistent_auth_error: false,
                last_cycle_snapshot: default_cycle_snapshot(),
            }),
            user_settings: FakeUserSettings::default(),
            observers: RefCell::new(Vec::new()),
        };
        service.set_signed_in(ConsentLevel::Signin);
        service
    }

    /// `SetSignedIn(consent_level)`, with the default account.
    pub fn set_signed_in(&self, consent_level: ConsentLevel) {
        self.set_signed_in_with_account(consent_level, foo_account());
    }

    /// `SetSignedIn(consent_level, account_info)`.
    pub fn set_signed_in_with_account(
        &self,
        consent_level: ConsentLevel,
        account: CoreAccountInfo,
    ) {
        {
            let mut state = self.state.borrow_mut();
            state.disable_reasons.remove(DisableReason::NotSignedIn);
            state.account_info = account;
            state.has_sync_consent = consent_level == ConsentLevel::Sync;
        }
        if consent_level == ConsentLevel::Sync {
            self.user_settings.mark_setup_complete();
        } else {
            self.user_settings.mark_setup_incomplete();
        }
    }

    /// `SetSignedOut()`.
    pub fn set_signed_out(&self) {
        {
            let mut state = self.state.borrow_mut();
            state.has_sync_consent = false;
            state.account_info = CoreAccountInfo::default();
            state.has_persistent_auth_error = false;
            state.disable_reasons.put(DisableReason::NotSignedIn);
        }
        self.user_settings.mark_setup_incomplete();
        assert_eq!(self.get_transport_state(), TransportState::Disabled);
    }

    /// `SetAllowedByEnterprisePolicy(allowed)`.
    pub fn set_allowed_by_enterprise_policy(&self, allowed: bool) {
        let mut state = self.state.borrow_mut();
        if allowed {
            state
                .disable_reasons
                .remove(DisableReason::EnterprisePolicy);
        } else {
            state.disable_reasons.put(DisableReason::EnterprisePolicy);
        }
    }

    /// `SetPersistentAuthError()`.
    pub fn set_persistent_auth_error(&self) {
        let mut state = self.state.borrow_mut();
        assert!(
            !state.account_info.is_empty(),
            "Attempting to set persistent auth error when there is no signed-in account"
        );
        state.has_persistent_auth_error = true;
    }

    /// `ClearAuthError()`.
    pub fn clear_auth_error(&self) {
        self.state.borrow_mut().has_persistent_auth_error = false;
    }

    /// `SetLastCycleSnapshot(snapshot)`.
    pub fn set_last_cycle_snapshot(&self, snapshot: SyncCycleSnapshot) {
        self.state.borrow_mut().last_cycle_snapshot = snapshot;
    }

    /// `SetEmptyLastCycleSnapshot()`.
    pub fn set_empty_last_cycle_snapshot(&self) {
        self.set_last_cycle_snapshot(SyncCycleSnapshot::new());
    }

    /// `SetNonEmptyLastCycleSnapshot()`.
    pub fn set_non_empty_last_cycle_snapshot(&self) {
        self.set_last_cycle_snapshot(default_cycle_snapshot());
    }
}

impl KeyedService for FakeSyncService {}

impl SyncService for FakeSyncService {
    fn get_user_settings(&self) -> &dyn SyncUserSettings {
        &self.user_settings
    }

    fn get_user_settings_mut(&mut self) -> &mut dyn SyncUserSettings {
        &mut self.user_settings
    }

    fn get_disable_reasons(&self) -> DisableReasonSet {
        self.state.borrow().disable_reasons
    }

    /// `GetTransportState()`: disabled if there is a disable reason, paused if
    /// there is a persistent auth error, and otherwise the max transport state.
    fn get_transport_state(&self) -> TransportState {
        let state = self.state.borrow();
        if !state.disable_reasons.is_empty() {
            return TransportState::Disabled;
        }
        if state.has_persistent_auth_error {
            assert!(
                !state.account_info.is_empty(),
                "Detected persistent auth error when there is no signed-in account"
            );
            return TransportState::Paused;
        }
        state.max_transport_state
    }

    fn get_user_actionable_error(&self) -> UserActionableError {
        unused!("get_user_actionable_error")
    }

    fn is_local_sync_enabled(&self) -> bool {
        false
    }

    fn get_account_info(&self) -> CoreAccountInfo {
        self.state.borrow().account_info.clone()
    }

    fn has_sync_consent(&self) -> bool {
        self.state.borrow().has_sync_consent
    }

    fn get_auth_error(&self) -> GoogleServiceAuthError {
        if self.state.borrow().has_persistent_auth_error {
            GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
                InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
            )
        } else {
            GoogleServiceAuthError::auth_error_none()
        }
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
        observer: Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    ) {
        self.observers.borrow_mut().push(observer);
    }

    fn remove_observer(
        &mut self,
        observer: &Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    ) {
        self.observers
            .borrow_mut()
            .retain(|registered| !Rc::ptr_eq(registered, observer));
    }

    fn has_observer(
        &self,
        observer: &Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    ) -> bool {
        self.observers
            .borrow()
            .iter()
            .any(|registered| Rc::ptr_eq(registered, observer))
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
        self.state.borrow().last_cycle_snapshot.clone()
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

// ---------------------------------------------------------------------------
// The identity manager.

/// A refresh token of an account, as the token service holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Token {
    /// The account is in a persistent error state.
    persistent_error: bool,
}

struct IdentityState {
    /// The primary account for `ConsentLevel::Signin`, if any.
    primary: Option<CoreAccountInfo>,
    /// Whether the primary account is also the primary account for
    /// `ConsentLevel::Sync`.
    primary_has_sync_consent: bool,
    refresh_tokens_loaded: bool,
    /// The refresh tokens in memory.
    tokens: BTreeMap<CoreAccountId, Token>,
    /// The refresh tokens on disk. They are loaded when the tokens are reloaded.
    tokens_on_disk: BTreeMap<CoreAccountId, Token>,
    /// The accounts in the Gaia cookie jar now.
    cookie_jar: AccountsInCookieJarInfo,
    /// The last cookie jar that was fresh.
    cached_cookie_jar: AccountsInCookieJarInfo,
    /// The listed cookie accounts, to make a new jar with another freshness.
    cookie_accounts: Vec<ListedAccount>,
}

/// `signin::IdentityTestEnvironment` and its identity manager, with the state
/// that the recorder reads.
pub struct FakeIdentity {
    state: RefCell<IdentityState>,
}

impl FakeIdentity {
    /// The initial state: signed out, no tokens, and fresh empty cookies.
    pub fn new() -> Self {
        FakeIdentity {
            state: RefCell::new(IdentityState {
                primary: None,
                primary_has_sync_consent: false,
                refresh_tokens_loaded: true,
                tokens: BTreeMap::new(),
                tokens_on_disk: BTreeMap::new(),
                cookie_jar: AccountsInCookieJarInfo::new(true, &[]),
                cached_cookie_jar: AccountsInCookieJarInfo::new(true, &[]),
                cookie_accounts: Vec::new(),
            }),
        }
    }

    /// Makes `account` the primary account. `sync` also makes it the primary
    /// account for sync.
    pub fn set_primary(&self, account: CoreAccountInfo, sync: bool) {
        let mut state = self.state.borrow_mut();
        state.primary = Some(account);
        state.primary_has_sync_consent = sync;
    }

    /// Stores a refresh token for `account`, in memory and on disk.
    pub fn add_token(&self, account: &CoreAccountInfo) {
        let token = Token {
            persistent_error: false,
        };
        let mut state = self.state.borrow_mut();
        state.tokens.insert(account.account_id.clone(), token);
        state
            .tokens_on_disk
            .insert(account.account_id.clone(), token);
    }

    /// Marks the refresh token of `account` as in a persistent error state.
    pub fn set_token_error(&self, account: &CoreAccountId) {
        let mut state = self.state.borrow_mut();
        if let Some(token) = state.tokens.get_mut(account) {
            token.persistent_error = true;
        }
    }

    /// Sets the accounts of the Gaia cookie jar, and makes the jar fresh.
    pub fn set_cookie_accounts(&self, accounts: &[(String, GaiaId)]) {
        let listed: Vec<ListedAccount> = accounts
            .iter()
            .map(|(email, gaia_id)| listed_account(email, gaia_id))
            .collect();
        let mut state = self.state.borrow_mut();
        state.cookie_accounts = listed.clone();
        state.cookie_jar = AccountsInCookieJarInfo::new(true, &listed);
        state.cached_cookie_jar = state.cookie_jar.clone();
    }

    /// Makes the cookie jar fresh or stale. The cached jar keeps the last fresh
    /// accounts.
    pub fn set_cookie_freshness(&self, fresh: bool) {
        let mut state = self.state.borrow_mut();
        let listed = state.cookie_accounts.clone();
        state.cookie_jar = AccountsInCookieJarInfo::new(fresh, &listed);
    }

    /// Forgets the tokens in memory. The tokens are loaded from disk later.
    pub fn reset_to_accounts_not_yet_loaded(&self) {
        let mut state = self.state.borrow_mut();
        state.tokens.clear();
        state.refresh_tokens_loaded = false;
    }

    /// Loads the tokens from disk.
    pub fn reload_accounts_from_disk(&self) {
        let mut state = self.state.borrow_mut();
        state.tokens = state.tokens_on_disk.clone();
    }

    /// Marks the tokens as loaded. Returns false if they were loaded already.
    pub fn set_refresh_tokens_loaded(&self) -> bool {
        let mut state = self.state.borrow_mut();
        let newly_loaded = !state.refresh_tokens_loaded;
        state.refresh_tokens_loaded = true;
        newly_loaded
    }

    /// The primary account for `consent`, or the default account if none.
    pub fn primary_account_id(&self, consent: ConsentLevel) -> CoreAccountId {
        let state = self.state.borrow();
        match &state.primary {
            Some(account) if consent == ConsentLevel::Signin || state.primary_has_sync_consent => {
                account.account_id.clone()
            }
            _ => CoreAccountId::default(),
        }
    }

    /// Whether the account is in memory with a refresh token.
    pub fn has_token(&self, account: &CoreAccountId) -> bool {
        self.state.borrow().tokens.contains_key(account)
    }

    /// Whether the refresh tokens are loaded.
    pub fn tokens_loaded(&self) -> bool {
        self.state.borrow().refresh_tokens_loaded
    }
}

impl IdentityManagerForSessionDurations for FakeIdentity {
    fn has_primary_account(&self, consent: ConsentLevel) -> bool {
        let state = self.state.borrow();
        state.primary.is_some()
            && (consent == ConsentLevel::Signin || state.primary_has_sync_consent)
    }

    fn are_refresh_tokens_loaded(&self) -> bool {
        self.state.borrow().refresh_tokens_loaded
    }

    fn get_primary_account_id(&self, consent: ConsentLevel) -> CoreAccountId {
        self.primary_account_id(consent)
    }

    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        self.state.borrow().tokens.contains_key(account_id)
    }

    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        self.state
            .borrow()
            .tokens
            .get(account_id)
            .is_some_and(|token| token.persistent_error)
    }

    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        self.state.borrow().cookie_jar.clone()
    }

    fn get_cached_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        self.state.borrow().cached_cookie_jar.clone()
    }
}

/// A signed-in account of the cookie jar, with a valid session.
fn listed_account(email: &str, gaia_id: &GaiaId) -> ListedAccount {
    ListedAccount {
        id: CoreAccountId::from_gaia_id(gaia_id),
        email: email.to_string(),
        gaia_id: gaia_id.clone(),
        valid: true,
        ..ListedAccount::default()
    }
}

// ---------------------------------------------------------------------------
// The environment of one test.

/// The recorder of a test, if it exists yet. The C++ observers are registered
/// by the recorder's constructor, so without a recorder no event is delivered.
pub type MaybeRecorder<'a, 'b> = Option<&'a SyncSessionDurationsMetricsRecorder<'b>>;

/// Delivers one event, as the C++ observer call would, at the time of the change.
fn notify<'b>(
    recorder: MaybeRecorder<'_, 'b>,
    deliver: impl FnOnce(&SyncSessionDurationsMetricsRecorder<'b>),
) {
    if let Some(recorder) = recorder {
        deliver(recorder);
    }
}

/// The fixture of the recorder tests: the clock, the histograms, the sync
/// service and the identity manager.
pub struct Env {
    pub clock: TestClock,
    pub histograms: Histograms,
    pub profile_metrics_service: ProfileMetricsService,
    pub sync_service: FakeSyncService,
    pub identity: FakeIdentity,
    pub features: FeatureList,
}

impl Env {
    /// A fixture with the feature `SyncSessionDurationsWaitForRefreshTokens` set
    /// to `wait_for_refresh_tokens`. The sync service is signed out, as the C++
    /// fixture makes it.
    pub fn new(wait_for_refresh_tokens: bool) -> Self {
        let histograms = Histograms::default();
        let mut features = FeatureList::default();
        features.set_enabled(
            &components_sync_s1::base::features::SYNC_SESSION_DURATIONS_WAIT_FOR_REFRESH_TOKENS,
            wait_for_refresh_tokens,
        );
        let env = Env {
            clock: TestClock::default(),
            profile_metrics_service: ProfileMetricsService::new(Some(1), histograms.clone()),
            histograms,
            sync_service: FakeSyncService::new(),
            identity: FakeIdentity::new(),
            features,
        };
        env.sync_service.set_signed_out();
        env
    }

    /// A recorder on this fixture, as the C++ constructor makes it.
    pub fn recorder(&self) -> SyncSessionDurationsMetricsRecorder<'_> {
        SyncSessionDurationsMetricsRecorder::new(
            Some(&self.sync_service),
            &self.identity,
            &self.profile_metrics_service,
            Rc::new(self.clock.clone()) as Rc<dyn Clock>,
            self.histograms.clone(),
            self.features.clone(),
        )
    }

    /// Advances the clock, as `FastForwardBy` does.
    pub fn fast_forward_by(&self, delta: TimeDelta) {
        self.clock.advance(delta);
    }

    /// `MakePrimaryAccountAvailable(email, consent)`: the account becomes the
    /// primary account, and then it gets its refresh token. Each step reports
    /// its event.
    pub fn make_primary_account_available(
        &self,
        recorder: MaybeRecorder<'_, '_>,
        consent: ConsentLevel,
    ) -> CoreAccountInfo {
        let account = foo_account();
        self.identity
            .set_primary(account.clone(), consent == ConsentLevel::Sync);
        notify(recorder, |r| r.on_primary_account_changed());
        self.identity.add_token(&account);
        notify(recorder, |r| {
            r.on_refresh_token_updated_for_account(&account)
        });
        account
    }

    /// `SetPrimaryAccount(email, consent)`: the account becomes the primary
    /// account, without a refresh token.
    pub fn set_primary_account(
        &self,
        recorder: MaybeRecorder<'_, '_>,
        consent: ConsentLevel,
    ) -> CoreAccountInfo {
        let account = foo_account();
        self.identity
            .set_primary(account.clone(), consent == ConsentLevel::Sync);
        notify(recorder, |r| r.on_primary_account_changed());
        account
    }

    /// `MakeAccountAvailable(email)`: a secondary account with a refresh token.
    pub fn make_account_available(&self, recorder: MaybeRecorder<'_, '_>) -> CoreAccountInfo {
        let account = foo_account();
        self.identity.add_token(&account);
        notify(recorder, |r| {
            r.on_refresh_token_updated_for_account(&account)
        });
        account
    }

    /// `SignIn(consent)` of the tests: the primary account, and then sync is
    /// set up and its state is reported.
    pub fn sign_in(&self, recorder: MaybeRecorder<'_, '_>, consent: ConsentLevel) {
        let account = self.make_primary_account_available(recorder, consent);
        self.sync_service
            .set_signed_in_with_account(consent, account);
        notify(recorder, |r| r.on_state_changed());
    }

    /// `SetCookieAccounts(accounts)`.
    pub fn set_cookie_accounts(
        &self,
        recorder: MaybeRecorder<'_, '_>,
        accounts: &[(String, GaiaId)],
    ) {
        self.identity.set_cookie_accounts(accounts);
        let jar = self.identity.get_accounts_in_cookie_jar();
        notify(recorder, |r| {
            r.on_accounts_in_cookie_updated(&jar, &GoogleServiceAuthError::auth_error_none())
        });
    }

    /// `SetFreshnessOfAccountsInGaiaCookie(fresh)`. It reports no event.
    pub fn set_freshness_of_accounts_in_gaia_cookie(&self, fresh: bool) {
        self.identity.set_cookie_freshness(fresh);
    }

    /// `SetInvalidCredentialsAuthError()` of the tests: the sync service pauses,
    /// and the refresh token of the primary account is in error.
    pub fn set_invalid_credentials_auth_error(&self, recorder: MaybeRecorder<'_, '_>) {
        self.sync_service.set_persistent_auth_error();
        assert_eq!(
            self.sync_service.get_transport_state(),
            TransportState::Paused
        );
        let account = foo_account();
        self.identity.set_token_error(&account.account_id);
        let error = invalid_credentials_error();
        notify(recorder, |r| {
            r.on_error_state_of_refresh_token_updated_for_account(&account, &error)
        });
    }

    /// `ClearAuthError()` of the tests: the refresh token gets a valid value,
    /// and then the sync service has no auth error.
    pub fn clear_auth_error(&self, recorder: MaybeRecorder<'_, '_>) {
        self.set_refresh_token_for_primary_account(recorder);
        self.sync_service.clear_auth_error();
        assert_eq!(
            self.sync_service.get_transport_state(),
            TransportState::Active
        );
    }

    /// `SetRefreshTokenForPrimaryAccount()`.
    pub fn set_refresh_token_for_primary_account(&self, recorder: MaybeRecorder<'_, '_>) {
        let account = foo_account();
        self.identity.add_token(&account);
        notify(recorder, |r| {
            r.on_refresh_token_updated_for_account(&account)
        });
    }

    /// `UpdatePersistentErrorOfRefreshTokenForAccount(account, error)`.
    pub fn update_persistent_error_for_account(
        &self,
        recorder: MaybeRecorder<'_, '_>,
        account: &CoreAccountInfo,
    ) {
        self.identity.set_token_error(&account.account_id);
        let error = invalid_credentials_error();
        notify(recorder, |r| {
            r.on_error_state_of_refresh_token_updated_for_account(account, &error)
        });
    }

    /// `ResetToAccountsNotYetLoadedFromDiskState()`. It reports no event.
    pub fn reset_to_accounts_not_yet_loaded_from_disk_state(&self) {
        self.identity.reset_to_accounts_not_yet_loaded();
    }

    /// `ReloadAccountsFromDisk()`. It reports no event.
    pub fn reload_accounts_from_disk(&self) {
        self.identity.reload_accounts_from_disk();
    }

    /// `WaitForRefreshTokensLoaded()`: the event is reported once, when the
    /// tokens are loaded.
    pub fn wait_for_refresh_tokens_loaded(&self, recorder: MaybeRecorder<'_, '_>) {
        if self.identity.set_refresh_tokens_loaded() {
            notify(recorder, |r| r.on_refresh_tokens_loaded());
        }
    }

    /// `AccountsMutator::AddOrUpdateAccount`, then a reload from disk and a wait
    /// for the load, as `LoadPrimaryRefreshTokenFromDisk` does.
    pub fn load_primary_refresh_token_from_disk(
        &self,
        recorder: MaybeRecorder<'_, '_>,
        account: &CoreAccountInfo,
    ) {
        self.identity.add_token(account);
        notify(recorder, |r| {
            r.on_refresh_token_updated_for_account(account)
        });
        self.reload_accounts_from_disk();
        self.wait_for_refresh_tokens_loaded(recorder);
    }
}

/// `GoogleServiceAuthError::FromInvalidGaiaCredentialsReason(UNKNOWN)`.
fn invalid_credentials_error() -> GoogleServiceAuthError {
    GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
        InvalidGaiaCredentialsReason::Unknown,
    )
}
