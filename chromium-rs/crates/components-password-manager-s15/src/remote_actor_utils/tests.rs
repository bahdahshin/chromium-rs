// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remote_actor_utils_unittest.cc`.
//!
//! The Google and Gaia checks are the trait [`GoogleOrGaiaUrlChecks`]. The fake
//! here models the rules that these tests use: `google.com` and `youtube.com`
//! with their subdomains, the suffixes of `google_util`'s list, and the Gaia
//! origin `https://accounts.google.com`. The other country-code rules of
//! `google_util` are not modelled.

use super::*;
use components_password_manager_s3::remote_actor_credential_sharing_policy::ALL_REMOTE_ACTOR_TYPES;
use url_parse_s1::{gurl, Url};

/// `google_util::IsGoogleDomainUrl` and `IsYoutubeDomainUrl` for the domains
/// used in the tests, and the suffixes that `IsGoogleAssociatedDomainUrl` lists.
struct FakeGoogleChecks;

impl FakeGoogleChecks {
    fn host_is_or_under(host: &[u8], domain: &[u8]) -> bool {
        host == domain
            || (host.len() > domain.len()
                && host.ends_with(domain)
                && host[host.len() - domain.len() - 1] == b'.')
    }
}

impl GoogleOrGaiaUrlChecks for FakeGoogleChecks {
    fn has_gaia_scheme_host_port(&self, url: &GURL) -> bool {
        let deps = Url::default();
        Origin::create(&deps, url) == Origin::create(&deps, &gurl("https://accounts.google.com"))
    }

    fn is_google_associated_domain_url(&self, url: &GURL) -> bool {
        let host = url.host();
        if Self::host_is_or_under(host, b"google.com")
            || Self::host_is_or_under(host, b"youtube.com")
        {
            return true;
        }
        // The suffixes of `IsGoogleAssociatedDomainUrl` in `google_util.cc`.
        const SUFFIXES: [&[u8]; 13] = [
            b".android.com",
            b".doubleclick.com",
            b".doubleclick.net",
            b".ggpht.com",
            b".googleadservices.com",
            b".googleapis.com",
            b".googlesyndication.com",
            b".googleusercontent.com",
            b".googlevideo.com",
            b".gstatic.com",
            b".litepages.googlezip.net",
            b".youtubekids.com",
            b".ytimg.com",
        ];
        SUFFIXES.iter().any(|suffix| host.ends_with(suffix))
    }
}

fn origin_of(spec: &str) -> Origin {
    Origin::create(&Url::default(), &gurl(spec))
}

fn origin_or_none(input: &str) -> Option<Origin> {
    get_origin_from_domain_or_origin(&Url::default(), &FakeGoogleChecks, input)
}

fn is_google_or_gaia(spec: &str) -> bool {
    is_google_or_gaia_url(&Url::default(), &FakeGoogleChecks, &gurl(spec))
}

// Tests that a bare host is treated as an HTTPS origin.
#[test]
fn bare_host_assumes_https() {
    assert_eq!(
        origin_or_none("example.com"),
        Some(origin_of("https://example.com"))
    );
}

// Tests that the sender's HTTPS scheme and port are kept, and that the path and
// query are dropped.
#[test]
fn full_url_is_canonicalized_to_origin() {
    assert_eq!(
        origin_or_none("https://Example.COM:8443/a?b=1"),
        Some(origin_of("https://example.com:8443"))
    );
}

// Tests that invalid, non-HTTPS, IP, localhost, userinfo, trailing-dot,
// whitespace, NUL, and Google/Gaia inputs are rejected.
#[test]
fn invalid_or_disallowed_input_is_rejected() {
    let invalid_inputs: [&str; 48] = [
        "",
        "https://",
        "://",
        "https://[invalid]",
        "example.com:invalid_port",
        "http://example.com",
        "http://example.com:8080",
        "wss://example.com",
        "ftp://example.com",
        "file:///etc",
        "https://user:pw@example.com",
        "user:pw@example.com",
        "user@example.com",
        "127.0.0.1",
        "[::1]",
        "https://127.0.0.1",
        "https://192.168.1.1",
        "https://[::1]",
        "localhost",
        "https://localhost:8443",
        "https://sub.localhost",
        "example.com.",
        "https://example.com./",
        " example.com",
        "example.com ",
        "ex\tample.com",
        "https://example.com\n/login",
        "https://example.com\r",
        "http:/example.com",
        "https:/example.com",
        "https:\\example.com",
        "http:/\t/example.com",
        "//example.com",
        "\\example.com",
        "google.com",
        "https://google.com",
        "https://google.com.",
        "accounts.google.com",
        "https://accounts.google.com",
        "https://accounts.google.com.",
        "https://accounts.google.com:8443",
        "https://mail.google.com",
        "gmail.com",
        "https://mail.gmail.com",
        "googlemail.com",
        "https://youtube.com",
        "https://www.googleapis.com",
        "https://www.googleapis.com.",
    ];
    for input in invalid_inputs {
        assert_eq!(origin_or_none(input), None, "input: {input:?}");
    }
    assert_eq!(origin_or_none("example\0.com"), None);
}

#[test]
fn is_google_or_gaia_url_matches_blocked_and_allowed_urls() {
    for blocked in [
        "https://google.com/",
        "https://google.com./",
        "https://mail.google.com/",
        "https://accounts.google.com/",
        "https://accounts.google.com../",
        "https://gmail.com/",
        "https://mail.gmail.com/",
        "https://googlemail.com/",
        "https://storage.googleapis.com/",
    ] {
        assert!(is_google_or_gaia(blocked), "blocked: {blocked:?}");
    }

    for allowed in [
        "",
        "https://example.com/",
        "https://notgoogle.com/",
        "https://notgmail.com/",
    ] {
        assert!(!is_google_or_gaia(allowed), "allowed: {allowed:?}");
    }
}

#[test]
fn get_actor_type_histogram_token() {
    assert_eq!(
        get_remote_actor_type_histogram_token(RemoteActorType::Gemini),
        "Gemini"
    );
    assert_eq!(
        get_remote_actor_type_histogram_token(RemoteActorType::Search),
        "Search"
    );
    for actor_type in ALL_REMOTE_ACTOR_TYPES {
        assert!(!get_remote_actor_type_histogram_token(actor_type).is_empty());
    }
}

// Fakes for the identity, sync and store tests.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::time::Time;
use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    DataTypeControllerDelegate, OnceClosure, PasswordStoreBackend, PasswordStoreInterface,
    PasswordStoreInterfaceObserver, SyncService as StoreSyncService,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s8::sync_service::{
    DisableReason, SyncService, SyncUserSettingsView, TransportState, UserActionableError,
};
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s1::base::user_selectable_type::{UserSelectableType, UserSelectableTypeSet};

/// The call of a fake that these tests never make.
fn not_used(name: &str) -> ! {
    panic!("the fake of `{name}` is not expected to be called")
}

/// `signin::IdentityManager` with one primary account. The Gaia ID is empty
/// while signed out.
struct FakeIdentity {
    gaia: String,
    account_id: String,
    persistent_error: Cell<bool>,
}

impl RemoteActorIdentityManager for FakeIdentity {
    fn primary_account_gaia_and_id(&self) -> (String, String) {
        (self.gaia.clone(), self.account_id.clone())
    }

    fn has_account_with_refresh_token_in_persistent_error_state(&self, account_id: &str) -> bool {
        self.persistent_error.get() && account_id == self.account_id
    }
}

#[derive(Clone, Debug, Default)]
struct FakeSettings {
    selected_types: UserSelectableTypeSet,
    passphrase_required: bool,
    trusted_vault_key_required: bool,
}

impl SyncUserSettingsView for FakeSettings {
    fn get_selected_types(&self) -> UserSelectableTypeSet {
        self.selected_types.clone()
    }

    fn is_passphrase_required(&self) -> bool {
        self.passphrase_required
    }

    fn is_trusted_vault_key_required(&self) -> bool {
        self.trusted_vault_key_required
    }

    fn is_using_explicit_passphrase(&self) -> bool {
        false
    }
}

/// `syncer::SyncService` in the state that the tests set. The default is
/// signed in for the transport (`ConsentLevel::kSignin`), with passwords
/// selected, as `TestSyncService` has it.
struct FakeSync {
    local_sync_enabled: bool,
    sync_feature_enabled: bool,
    transport_state: TransportState,
    engine_initialized: bool,
    active_data_types: DataTypeSet,
    settings: FakeSettings,
    persistent_auth_error: bool,
    bookmarks_limit_exceeded: bool,
}

impl FakeSync {
    fn signed_in_for_transport() -> Self {
        let mut selected_types = UserSelectableTypeSet::new();
        selected_types.insert(UserSelectableType::Passwords);
        let mut active_data_types = DataTypeSet::new();
        active_data_types.put(DataType::Passwords);
        Self {
            local_sync_enabled: false,
            sync_feature_enabled: false,
            transport_state: TransportState::Active,
            engine_initialized: true,
            active_data_types,
            settings: FakeSettings {
                selected_types,
                ..FakeSettings::default()
            },
            persistent_auth_error: false,
            bookmarks_limit_exceeded: false,
        }
    }

    fn set_passwords_selected(&mut self, selected: bool) {
        if selected {
            self.settings
                .selected_types
                .insert(UserSelectableType::Passwords);
        } else {
            self.settings
                .selected_types
                .remove(&UserSelectableType::Passwords);
        }
    }
}

impl SyncService for FakeSync {
    type UserSettings = FakeSettings;

    fn is_local_sync_enabled(&self) -> bool {
        self.local_sync_enabled
    }

    fn is_sync_feature_enabled(&self) -> bool {
        self.sync_feature_enabled
    }

    fn get_transport_state(&self) -> TransportState {
        self.transport_state
    }

    fn has_disable_reason(&self, _reason: DisableReason) -> bool {
        false
    }

    fn get_disable_reasons(&self) -> Vec<DisableReason> {
        Vec::new()
    }

    fn get_user_settings(&self) -> &FakeSettings {
        &self.settings
    }

    fn get_active_data_types(&self) -> DataTypeSet {
        self.active_data_types
    }

    fn get_account_info(&self) -> CoreAccountInfo {
        CoreAccountInfo::default()
    }

    fn is_engine_initialized(&self) -> bool {
        self.engine_initialized
    }

    fn get_user_actionable_error(&self) -> UserActionableError {
        UserActionableError::Other
    }
}

impl RemoteActorSyncService for FakeSync {
    fn has_persistent_auth_error(&self) -> bool {
        self.persistent_auth_error
    }

    fn is_passphrase_required_for_preferred_data_types(&self) -> bool {
        self.settings.passphrase_required
    }

    fn is_trusted_vault_key_required_for_preferred_data_types(&self) -> bool {
        self.settings.trusted_vault_key_required
    }

    fn is_bookmarks_limit_exceeded_error(&self) -> bool {
        self.bookmarks_limit_exceeded
    }
}

/// A password store with the error that the tests set.
struct FakeStore {
    error: Cell<ActionableError>,
}

impl FakeStore {
    fn new() -> Self {
        Self {
            error: Cell::new(ActionableError::NoError),
        }
    }
}

impl KeyedService for FakeStore {}

impl PasswordStoreInterface for FakeStore {
    fn get_error(&self) -> ActionableError {
        self.error.get()
    }

    fn add_login(&self, _form: StoredCredential, _completion: OnceClosure) {
        not_used("add_login")
    }

    fn add_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("add_logins")
    }

    fn update_login(&self, _form: StoredCredential, _completion: OnceClosure) {
        not_used("update_login")
    }

    fn update_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("update_logins")
    }

    fn update_login_with_primary_key(
        &self,
        _new_form: StoredCredential,
        _old_primary_key: &StoredCredential,
        _completion: OnceClosure,
    ) {
        not_used("update_login_with_primary_key")
    }

    fn remove_login(&self, _form: &StoredCredential) {
        not_used("remove_login")
    }

    fn remove_logins_created_between(
        &self,
        _delete_begin: Time,
        _delete_end: Time,
        _completion: Option<Box<dyn FnOnce(bool)>>,
    ) {
        not_used("remove_logins_created_between")
    }

    fn disable_auto_sign_in_for_origins(
        &self,
        _origin_filter: &dyn Fn(&GURL) -> bool,
        _completion: Option<OnceClosure>,
    ) {
        not_used("disable_auto_sign_in_for_origins")
    }

    fn unblocklist(&self, _form_digest: &PasswordFormDigest, _completion: Option<OnceClosure>) {
        not_used("unblocklist")
    }

    fn get_logins(&self, _form: &PasswordFormDigest, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_logins")
    }

    fn get_autofillable_logins(&self, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_autofillable_logins")
    }

    fn get_all_logins(&self, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_all_logins")
    }

    fn get_all_logins_with_affiliation_and_branding_information(
        &self,
        _consumer: Weak<dyn PasswordStoreConsumer>,
    ) {
        not_used("get_all_logins_with_affiliation_and_branding_information")
    }

    fn add_observer(&self, _observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        not_used("add_observer")
    }

    fn remove_observer(&self, _observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        not_used("remove_observer")
    }

    fn get_smart_bubble_stats_store(
        &self,
    ) -> Rc<RefCell<dyn SmartBubbleStatsStore<dyn PasswordStoreConsumer>>> {
        not_used("get_smart_bubble_stats_store")
    }

    fn create_sync_controller_delegate(&self) -> Box<dyn DataTypeControllerDelegate> {
        not_used("create_sync_controller_delegate")
    }

    fn on_sync_service_initialized(&self, _sync_service: &dyn StoreSyncService) {
        not_used("on_sync_service_initialized")
    }

    fn add_sync_enabled_or_disabled_callback(&self, _callback: Box<dyn Fn()>) -> Subscription {
        not_used("add_sync_enabled_or_disabled_callback")
    }

    fn get_backend_for_testing(&self) -> Option<&dyn PasswordStoreBackend> {
        not_used("get_backend_for_testing")
    }
}

#[test]
fn check_and_verify_identity_and_sync_state() {
    let expect_state = |identity: Option<&FakeIdentity>,
                        sync: Option<&FakeSync>,
                        gaia_id: &str,
                        expected: RemoteActorIdentityAndVaultState| {
        assert_eq!(
            check_remote_actor_identity_and_vault_state(identity, sync, gaia_id),
            expected
        );
        assert_eq!(
            verify_remote_actor_user_identity_and_sync_state(identity, sync, gaia_id),
            expected == RemoteActorIdentityAndVaultState::Ready
        );
    };

    let identity = FakeIdentity {
        gaia: String::new(),
        account_id: String::new(),
        persistent_error: Cell::new(false),
    };
    let mut sync = FakeSync::signed_in_for_transport();

    // Null IdentityManager or signed out -> NotSignedIn.
    expect_state(
        None,
        Some(&sync),
        "gaia",
        RemoteActorIdentityAndVaultState::NotSignedIn,
    );
    expect_state(
        Some(&identity),
        Some(&sync),
        "gaia",
        RemoteActorIdentityAndVaultState::NotSignedIn,
    );

    let identity = FakeIdentity {
        gaia: "gaia".to_string(),
        account_id: "account".to_string(),
        persistent_error: Cell::new(false),
    };
    expect_state(
        Some(&identity),
        Some(&sync),
        "gaia",
        RemoteActorIdentityAndVaultState::Ready,
    );
    expect_state(
        Some(&identity),
        None,
        "gaia",
        RemoteActorIdentityAndVaultState::Ready,
    );
    expect_state(
        Some(&identity),
        Some(&sync),
        "other_gaia",
        RemoteActorIdentityAndVaultState::ProfileMismatch,
    );

    // Persistent refresh-token error must fail closed.
    identity.persistent_error.set(true);
    expect_state(
        Some(&identity),
        Some(&sync),
        "gaia",
        RemoteActorIdentityAndVaultState::NotSignedIn,
    );
    identity.persistent_error.set(false);
    expect_state(
        Some(&identity),
        Some(&sync),
        "gaia",
        RemoteActorIdentityAndVaultState::Ready,
    );

    sync.persistent_auth_error = true;
    expect_state(
        Some(&identity),
        Some(&sync),
        "gaia",
        RemoteActorIdentityAndVaultState::NotSignedIn,
    );
    sync.persistent_auth_error = false;

    sync.settings.trusted_vault_key_required = true;
    expect_state(
        Some(&identity),
        Some(&sync),
        "gaia",
        RemoteActorIdentityAndVaultState::VaultLocked,
    );
    sync.settings.trusted_vault_key_required = false;

    sync.settings.passphrase_required = true;
    expect_state(
        Some(&identity),
        Some(&sync),
        "gaia",
        RemoteActorIdentityAndVaultState::VaultLocked,
    );
}

#[test]
fn is_store_ready_for_saving() {
    let ready = |store: Option<&FakeStore>, sync: Option<&FakeSync>| {
        is_remote_actor_store_ready_for_saving(store, sync)
    };
    let mut sync = FakeSync::signed_in_for_transport();
    let store = FakeStore::new();

    assert!(!ready(None, Some(&sync)));

    store.error.set(ActionableError::NoError);
    assert!(ready(Some(&store), Some(&sync)));

    store.error.set(ActionableError::InactionableTemporaryError);
    assert!(ready(Some(&store), Some(&sync)));

    store.error.set(ActionableError::KeychainError);
    assert!(!ready(Some(&store), Some(&sync)));

    store.error.set(ActionableError::Inactionable);
    assert!(!ready(Some(&store), None));
    assert!(!ready(Some(&store), Some(&sync)));

    sync.bookmarks_limit_exceeded = true;
    assert!(ready(Some(&store), Some(&sync)));
}

#[test]
fn get_synced_store() {
    let mut sync = FakeSync::signed_in_for_transport();
    let profile_store = FakeStore::new();
    let account_store = FakeStore::new();

    // Default TestSyncService uses account storage (ConsentLevel::kSignin).
    let result =
        get_remote_actor_synced_store(Some(&sync), Some(&profile_store), Some(&account_store));
    let Ok(result) = result else {
        panic!("expected the account store");
    };
    assert!(std::ptr::eq(result.store, &account_store));
    assert_eq!(result.store_type, Store::ACCOUNT_STORE);

    // Null account store -> kStoreUnavailable.
    assert_eq!(
        get_remote_actor_synced_store(Some(&sync), Some(&profile_store), None::<&FakeStore>).err(),
        Some(RemoteActorSyncedStoreError::StoreUnavailable)
    );

    // Sync-the-feature -> profile store.
    sync.sync_feature_enabled = true;
    let result =
        get_remote_actor_synced_store(Some(&sync), Some(&profile_store), Some(&account_store));
    let Ok(result) = result else {
        panic!("expected the profile store");
    };
    assert!(std::ptr::eq(result.store, &profile_store));
    assert_eq!(result.store_type, Store::PROFILE_STORE);

    // Null profile store when sync is active -> kStoreUnavailable.
    assert_eq!(
        get_remote_actor_synced_store(Some(&sync), None::<&FakeStore>, Some(&account_store)).err(),
        Some(RemoteActorSyncedStoreError::StoreUnavailable)
    );

    // Local sync or null SyncService -> kNoSyncOrAccountStorage.
    sync.local_sync_enabled = true;
    assert_eq!(
        get_remote_actor_synced_store(Some(&sync), Some(&profile_store), Some(&account_store))
            .err(),
        Some(RemoteActorSyncedStoreError::NoSyncOrAccountStorage)
    );
    assert_eq!(
        get_remote_actor_synced_store(
            None::<&FakeSync>,
            Some(&profile_store),
            Some(&account_store)
        )
        .err(),
        Some(RemoteActorSyncedStoreError::NoSyncOrAccountStorage)
    );

    // Passwords deselected -> kNoSyncOrAccountStorage.
    sync.local_sync_enabled = false;
    sync.sync_feature_enabled = false;
    sync.set_passwords_selected(false);
    assert_eq!(
        get_remote_actor_synced_store(Some(&sync), Some(&profile_store), Some(&account_store))
            .err(),
        Some(RemoteActorSyncedStoreError::NoSyncOrAccountStorage)
    );
}
