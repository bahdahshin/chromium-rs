// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remote_actor_credential_saving_controller_unittest.cc`.
//!
//! The C++ fixture uses `TestPasswordStore`, `signin::IdentityTestEnvironment`,
//! `TestSyncService`, `TestingPrefServiceSimple` and `base::test::TaskEnvironment`.
//! Here the stores, identity, sync and sharing service are small fakes in this
//! file. The fake store posts its replies to the same `TaskQueue` as the
//! controller, which takes the place of `TaskEnvironment`.

use super::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::observers::Subscription;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TestClock};
use chromium_base::value::Value;
use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_store::password_store_backend_error::{
    PasswordStoreBackendError, PasswordStoreBackendErrorType,
};
use chromium_base::feature::{Feature, FeatureList};
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_password_manager_s3::remote_actor_features::{
    with_feature_list, REMOTE_ACTOR_CREDENTIAL_SHARING_SAVE_NEW_CREDENTIAL,
    REMOTE_ACTOR_CREDENTIAL_SHARING_UPLOAD_NEW_CREDENTIAL, REMOTE_ACTOR_MANUAL_AUTHENTICATION,
    REMOTE_ACTOR_MANUAL_AUTHENTICATION_SEARCH,
};
use components_password_manager_s4::browser::password_form::{
    InsecureType, InsecurityMetadata, IsMuted, FormPrimaryKey, PasswordNote, Scheme, Store, TriggerBackendNotification, Type,
    PASSWORD_CHANGE_BACKUP_NOTE_NAME,
};
use url_s3::scheme_host_port::SchemeHostPort;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::clone_stored_credential;
use components_password_manager_s4::browser::password_store::password_store_change::{
    ChangeType, PasswordStoreChange, PasswordStoreChangeList,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    DataTypeControllerDelegate, OnceClosure, PasswordStoreBackend, PasswordStoreInterface,
    PasswordStoreInterfaceObserver, SyncService as StoreSyncService,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s7::remote_actor_credential_sharing_service::{
    RemoteActorCredentialSharingService, SharePasswordCallback, ShareParameters,
};
use components_password_manager_s8::password_manager_util::get_signon_realm;
use components_password_manager_s8::sync_service::{
    DisableReason, SyncService, SyncUserSettingsView, TransportState, UserActionableError,
};
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use prefs_support::{register, MemoryPrefStore};
use components_password_manager_s15::remote_actor_utils::{
    GoogleOrGaiaUrlChecks, RemoteActorIdentityManager, RemoteActorSyncService,
};
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s1::base::user_selectable_type::{UserSelectableType, UserSelectableTypeSet};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

type Controller = RemoteActorCredentialSavingController<Url<'static>, FakeChecks, FakeSync>;

const TASK_ID: &str = "task_id_123";
const RESULT_HISTOGRAM: &str = "PasswordManager.RemoteActorCredentialSaving.Result";
const GEMINI_RESULT_HISTOGRAM: &str = "PasswordManager.RemoteActorCredentialSaving.Gemini.Result";
const SEARCH_RESULT_HISTOGRAM: &str = "PasswordManager.RemoteActorCredentialSaving.Search.Result";
const GAIA_ID: &str = "1234567890";
const ACCOUNT_ID: &str = "account-id-of-user";

type R = RemoteActorCredentialSavingResult;

/// The spec of a URL as a `String`. URL specs are ASCII.
fn spec_of(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// The in-memory pref store of `components/prefs`, which is `cfg(test)` only in
/// its own crate.
pub(crate) mod prefs_support {

    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::observers::ObserverList;
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_registry::{PrefRegistry, NO_REGISTRATION_FLAGS};
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;

    /// A user pref store that keeps its values in memory. It is always loaded.
    #[derive(Default)]
    pub struct MemoryPrefStore {
        values: RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl PrefStore for MemoryPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }

        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }

        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            // Only a value that was there is a change, as in the C++ stores.
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, key: &str, _flags: u32) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(
            &self,
            _error_delegate: Option<
                Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
            >,
        ) {
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// Registers `name` with `value` as its default.
    pub fn register(registry: &PrefRegistry, name: &str, value: Value) {
        registry.register_preference(
            name,
            value,
            NO_REGISTRATION_FLAGS,
            components_prefs_s1::pref_registry::RegisteredPrefType::Other,
        );
    }
}

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn pw(text: &str) -> PasswordString {
    PasswordString::new(u16s(text))
}

fn make_credential(url_spec: &str, username: &str, password: &str) -> StoredCredential {
    let url = url_parse_s1::gurl(url_spec);
    StoredCredential {
        signon_realm: get_signon_realm(&url),
        url,
        username_value: u16s(username),
        password_value: pw(password),
        ..Default::default()
    }
}

/// `remote_actor_credential_saving_controller_unittest.cc` `MakeParams`.
fn make_params(save_to_gpm: bool, save_to_passbox: bool) -> NewCredentialParameters {
    NewCredentialParameters {
        source: Source::AgentSave,
        gaia_id: GAIA_ID.to_string(),
        domain_or_origin: "example.com".to_string(),
        task_id: TASK_ID.to_string(),
        username: u16s("alice"),
        password: pw("secret_pw"),
        save_to_gpm,
        save_to_passbox,
    }
}

fn make_manual_auth_params(
    save_to_gpm: bool,
    save_to_passbox: bool,
    domain_or_origin: &str,
) -> NewCredentialParameters {
    NewCredentialParameters {
        source: Source::ManualAuthentication,
        domain_or_origin: domain_or_origin.to_string(),
        ..make_params(save_to_gpm, save_to_passbox)
    }
}

/// `GoogleOrGaiaUrlChecks` for the domains that these tests use: `google.com`
/// and its subdomains are Google URLs. There is no Gaia origin.
pub struct FakeChecks;

impl GoogleOrGaiaUrlChecks for FakeChecks {
    fn has_gaia_scheme_host_port(&self, _url: &GURL) -> bool {
        false
    }

    fn is_google_associated_domain_url(&self, url: &GURL) -> bool {
        let host = url.host();
        host == b"google.com" || host.ends_with(b".google.com")
    }
}

/// `signin::IdentityManager` with one primary account. The Gaia ID is empty
/// once the account is cleared.
pub struct FakeIdentity {
    gaia: RefCell<String>,
    persistent_error: Cell<bool>,
}

impl FakeIdentity {
    fn new() -> Self {
        Self {
            gaia: RefCell::new(GAIA_ID.to_string()),
            persistent_error: Cell::new(false),
        }
    }
}

impl RemoteActorIdentityManager for FakeIdentity {
    fn primary_account_gaia_and_id(&self) -> (String, String) {
        (self.gaia.borrow().clone(), ACCOUNT_ID.to_string())
    }

    fn has_account_with_refresh_token_in_persistent_error_state(&self, account_id: &str) -> bool {
        self.persistent_error.get() && account_id == ACCOUNT_ID
    }
}

/// The settings of [`FakeSync`]. They change while a test runs.
pub struct FakeSettings {
    selected_types: RefCell<UserSelectableTypeSet>,
    passphrase_required: Cell<bool>,
    trusted_vault_key_required: Cell<bool>,
}

impl SyncUserSettingsView for FakeSettings {
    fn get_selected_types(&self) -> UserSelectableTypeSet {
        self.selected_types.borrow().clone()
    }

    fn is_passphrase_required(&self) -> bool {
        self.passphrase_required.get()
    }

    fn is_trusted_vault_key_required(&self) -> bool {
        self.trusted_vault_key_required.get()
    }

    fn is_using_explicit_passphrase(&self) -> bool {
        false
    }
}

/// `syncer::TestSyncService`: signed in for the transport, with passwords
/// selected, until a test changes the state.
pub struct FakeSync {
    sync_feature_enabled: Cell<bool>,
    persistent_auth_error: Cell<bool>,
    bookmarks_limit_exceeded: Cell<bool>,
    settings: FakeSettings,
}

impl FakeSync {
    fn new() -> Self {
        let mut selected_types = UserSelectableTypeSet::new();
        selected_types.insert(UserSelectableType::Passwords);
        Self {
            sync_feature_enabled: Cell::new(false),
            persistent_auth_error: Cell::new(false),
            bookmarks_limit_exceeded: Cell::new(false),
            settings: FakeSettings {
                selected_types: RefCell::new(selected_types),
                passphrase_required: Cell::new(false),
                trusted_vault_key_required: Cell::new(false),
            },
        }
    }

    /// `SetSignedIn(ConsentLevel::kSync)` and `kSignin`.
    fn set_signed_in_with_sync(&self, sync: bool) {
        self.sync_feature_enabled.set(sync);
    }

    fn set_selected_passwords(&self, selected: bool) {
        let mut types = self.settings.selected_types.borrow_mut();
        if selected {
            types.insert(UserSelectableType::Passwords);
        } else {
            types.clear();
        }
    }
}

impl SyncService for FakeSync {
    type UserSettings = FakeSettings;

    fn is_local_sync_enabled(&self) -> bool {
        false
    }

    fn is_sync_feature_enabled(&self) -> bool {
        self.sync_feature_enabled.get()
    }

    fn get_transport_state(&self) -> TransportState {
        TransportState::Active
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
        let mut active = DataTypeSet::new();
        active.put(DataType::Passwords);
        active
    }

    fn get_account_info(&self) -> CoreAccountInfo {
        CoreAccountInfo::default()
    }

    fn is_engine_initialized(&self) -> bool {
        true
    }

    fn get_user_actionable_error(&self) -> UserActionableError {
        UserActionableError::Other
    }
}

impl RemoteActorSyncService for FakeSync {
    fn has_persistent_auth_error(&self) -> bool {
        self.persistent_auth_error.get()
    }

    fn is_passphrase_required_for_preferred_data_types(&self) -> bool {
        self.settings.passphrase_required.get()
    }

    fn is_trusted_vault_key_required_for_preferred_data_types(&self) -> bool {
        self.settings.trusted_vault_key_required.get()
    }

    fn is_bookmarks_limit_exceeded_error(&self) -> bool {
        self.bookmarks_limit_exceeded.get()
    }
}

/// `TestPasswordStore`: an in-memory store. Requests reply through the task
/// queue, and a write that fails leaves the store unchanged and does not notify
/// the observers.
pub struct FakeStore {
    weak_self: Weak<FakeStore>,
    task_queue: TaskQueue,
    is_account_store: bool,
    error: Cell<ActionableError>,
    error_on_request: Cell<Option<PasswordStoreBackendErrorType>>,
    logins: RefCell<Vec<StoredCredential>>,
    observers: RefCell<Vec<Rc<dyn PasswordStoreInterfaceObserver>>>,
    next_primary_key: Cell<i64>,
}

impl FakeStore {
    fn new(task_queue: TaskQueue, is_account_store: bool) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            task_queue,
            is_account_store,
            error: Cell::new(ActionableError::NoError),
            error_on_request: Cell::new(None),
            logins: RefCell::new(Vec::new()),
            observers: RefCell::new(Vec::new()),
            next_primary_key: Cell::new(1),
        })
    }

    fn as_dyn(&self) -> Rc<dyn PasswordStoreInterface> {
        self.weak_self
            .upgrade()
            .expect("the store is alive while it is used")
    }

    /// `ReturnErrorOnRequest`: the requests fail with `error` until it is reset.
    fn return_error_on_request(&self, error: Option<PasswordStoreBackendErrorType>) {
        self.error_on_request.set(error);
    }

    /// `SetError`: the error that `GetError()` reports.
    fn set_error(&self, error: ActionableError) {
        self.error.set(error);
    }

    fn add_entry(&self, mut credential: StoredCredential) {
        if !self.is_account_store {
            credential.in_store = Store::PROFILE_STORE;
        } else {
            credential.in_store = Store::ACCOUNT_STORE;
        }
        self.add_login_now(credential);
    }

    fn add_login_now(&self, mut credential: StoredCredential) {
        let key = self.next_primary_key.get();
        self.next_primary_key.set(key + 1);
        credential.primary_key = Some(FormPrimaryKey::new(key as i32));
        let change =
            PasswordStoreChange::new(ChangeType::Add, clone_stored_credential(&credential));
        self.logins.borrow_mut().push(credential);
        self.notify_logins_changed(vec![change]);
    }

    fn notify_logins_changed(&self, changes: PasswordStoreChangeList) {
        let observers = self.observers.borrow().clone();
        let me = self.as_dyn();
        for observer in observers {
            observer.on_logins_changed(&*me, &changes);
        }
    }

    /// `GetAllLoginsSync`: the logins by origin, as `TestPasswordStore::PasswordMap`.
    fn all_logins(&self) -> BTreeMap<String, Vec<StoredCredential>> {
        let mut map: BTreeMap<String, Vec<StoredCredential>> = BTreeMap::new();
        for login in self.logins.borrow().iter() {
            map.entry(spec_of(&login.url))
                .or_default()
                .push(clone_stored_credential(login));
        }
        map
    }

    fn post_completion(&self, completion: OnceClosure) {
        let _ = self.task_queue.post(completion);
    }
}

fn not_used(name: &str) -> ! {
    panic!("the fake of `{name}` is not expected to be called")
}

impl KeyedService for FakeStore {}

impl PasswordStoreInterface for FakeStore {
    fn get_error(&self) -> ActionableError {
        self.error.get()
    }

    fn add_login(&self, form: StoredCredential, completion: OnceClosure) {
        if self.error_on_request.get().is_none() {
            self.add_login_now(form);
        }
        self.post_completion(completion);
    }

    fn add_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("add_logins")
    }

    fn update_login(&self, _form: StoredCredential, _completion: OnceClosure) {
        not_used("update_login")
    }

    fn update_logins(&self, forms: Vec<StoredCredential>, completion: OnceClosure) {
        if self.error_on_request.get().is_none() {
            for form in forms {
                let mut logins = self.logins.borrow_mut();
                if let Some(existing) = logins.iter_mut().find(|login| {
                    login.primary_key.is_some() && login.primary_key == form.primary_key
                }) {
                    *existing = form;
                }
            }
        }
        self.post_completion(completion);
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

    fn get_logins(&self, form: &PasswordFormDigest, consumer: Weak<dyn PasswordStoreConsumer>) {
        let result = match self.error_on_request.get() {
            Some(error) => Err(PasswordStoreBackendError::new(error)),
            None => Ok(self
                .logins
                .borrow()
                .iter()
                .filter(|login| login.signon_realm == form.signon_realm)
                .map(clone_stored_credential)
                .collect()),
        };
        let me = self.as_dyn();
        let _ = self.task_queue.post(move || {
            if let Some(consumer) = consumer.upgrade() {
                consumer.on_get_password_store_results_or_error_from(&*me, result);
            }
        });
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

    fn add_observer(&self, observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        self.observers.borrow_mut().push(observer.clone());
    }

    fn remove_observer(&self, observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        self.observers
            .borrow_mut()
            .retain(|existing| !Rc::ptr_eq(existing, observer));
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

/// `MockRemoteActorCredentialSharingService`. The reply is set by the test:
/// `Some(true)` or `Some(false)` completes at once, as `RunOnceCallback` does,
/// and `None` holds the callback until the test runs it.
#[derive(Default)]
pub struct FakeSharing {
    reply: Option<bool>,
    calls: Vec<ShareCall>,
    held: Option<SharePasswordCallback>,
}

/// What a test checks of one `SharePassword()` call.
#[derive(Clone, Debug, PartialEq)]
pub struct ShareCall {
    pub obfuscated_gaia_id: String,
    pub web_origin: String,
    pub task_id: String,
    pub actor_oauth_client_id: String,
    pub task_namespace_id: Option<i32>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub time_to_live: TimeDelta,
}

impl RemoteActorCredentialSharingService for FakeSharing {
    fn share_password(&mut self, params: &ShareParameters, callback: SharePasswordCallback) {
        self.calls.push(ShareCall {
            obfuscated_gaia_id: params.obfuscated_gaia_id.clone(),
            web_origin: params.web_origin.clone(),
            task_id: params.task_id.clone(),
            actor_oauth_client_id: params.actor_oauth_client_id.clone(),
            task_namespace_id: params.task_namespace_id,
            username: params.password_data.username_value.clone(),
            password: params.password_data.password_value.clone(),
            time_to_live: params.time_to_live,
        });
        match self.reply {
            Some(success) => callback(success),
            None => self.held = Some(callback),
        }
    }
}

impl KeyedService for FakeSharing {}

/// The fixture of `RemoteActorCredentialSavingControllerTest`.
pub struct Fixture {
    task_queue: TaskQueue,
    clock: Rc<TestClock>,
    histograms: Histograms,
    identity: Rc<FakeIdentity>,
    sync: Rc<FakeSync>,
    profile_store: Rc<FakeStore>,
    account_store: Rc<FakeStore>,
    sharing: Rc<RefCell<FakeSharing>>,
    pref_service: Rc<PrefService>,
    managed_prefs: Rc<MemoryPrefStore>,
}

impl Fixture {
    fn new() -> Self {
        with_feature_list(|list| {
            list.set_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_SAVE_NEW_CREDENTIAL, true);
            list.set_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_UPLOAD_NEW_CREDENTIAL, true);
        });
        let task_queue = TaskQueue::default();
        let registry = Rc::new(PrefRegistry::new());
        register(&registry, CREDENTIALS_ENABLE_SERVICE, Value::Bool(true));
        let managed_prefs = Rc::new(MemoryPrefStore::default());
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.set_managed_prefs(Some(managed_prefs.clone()));
        let pref_service = factory.create(registry);
        Self {
            profile_store: FakeStore::new(task_queue.clone(), false),
            account_store: FakeStore::new(task_queue.clone(), true),
            task_queue,
            clock: Rc::new(TestClock::default()),
            histograms: Histograms::default(),
            identity: Rc::new(FakeIdentity::new()),
            sync: Rc::new(FakeSync::new()),
            sharing: Rc::new(RefCell::new(FakeSharing::default())),
            pref_service,
            managed_prefs,
        }
    }

    /// Runs the posted tasks until none is left, as `RunUntilIdle()`.
    fn run_until_idle(&self) {
        self.task_queue.run_until_idle();
    }

    /// Creates a controller with the given parts. A part that is `false` is
    /// absent, as a null pointer is in the C++.
    fn controller_with(&self, sharing: bool, prefs: bool, account_store: bool) -> Rc<Controller> {
        let sharing_service: Option<Rc<RefCell<dyn RemoteActorCredentialSharingService>>> =
            if sharing {
                Some(self.sharing.clone())
            } else {
                None
            };
        let pref_service = if prefs {
            Some(self.pref_service.clone())
        } else {
            None
        };
        let account: Option<Rc<dyn PasswordStoreInterface>> = if account_store {
            Some(self.account_store.as_dyn())
        } else {
            None
        };
        RemoteActorCredentialSavingController::new(Dependencies {
            url: Url::default(),
            google_checks: FakeChecks,
            identity_manager: Some(self.identity.clone()),
            sync_service: Some(self.sync.clone()),
            profile_store: Some(self.profile_store.as_dyn()),
            account_store: account,
            sharing_service,
            pref_service,
            clock: self.clock.clone(),
            histograms: self.histograms.clone(),
            task_queue: self.task_queue.clone(),
        })
    }

    fn controller(&self) -> Rc<Controller> {
        self.controller_with(true, true, true)
    }

    /// `RunSave`: starts a controller with `params`, runs the tasks, and
    /// returns the result.
    fn run_save(&self, params: NewCredentialParameters) -> R {
        let slot: Rc<Cell<Option<R>>> = Rc::new(Cell::new(None));
        let controller = self.controller();
        let sink = slot.clone();
        controller.start(params, Box::new(move |result| sink.set(Some(result))));
        self.run_until_idle();
        slot.get().expect("the controller finished")
    }

    fn all_account_logins(&self) -> BTreeMap<String, Vec<StoredCredential>> {
        self.account_store.all_logins()
    }

    fn all_profile_logins(&self) -> BTreeMap<String, Vec<StoredCredential>> {
        self.profile_store.all_logins()
    }

    fn add_account_login(&self, credential: StoredCredential) {
        self.account_store.add_entry(credential);
        self.run_until_idle();
    }

    fn set_managed_credentials_enabled(&self, value: bool) {
        self.managed_prefs
            .set_value(CREDENTIALS_ENABLE_SERVICE, Value::Bool(value), 0);
    }

    fn remove_managed_credentials_enabled(&self) {
        self.managed_prefs
            .remove_value(CREDENTIALS_ENABLE_SERVICE, 0);
    }

    fn set_user_credentials_enabled(&self, value: bool) {
        self.pref_service
            .set_boolean(CREDENTIALS_ENABLE_SERVICE, value);
    }

    fn set_sharing_reply(&self, reply: Option<bool>) {
        self.sharing.borrow_mut().reply = reply;
    }

    fn sharing_calls(&self) -> usize {
        self.sharing.borrow().calls.len()
    }

    /// Takes the held `SharePassword` callback, if the reply was held.
    fn take_held_share(&self) -> Option<SharePasswordCallback> {
        self.sharing.borrow_mut().held.take()
    }
}

/// `SizeIs` for the logins of one origin.
fn origin_count(map: &BTreeMap<String, Vec<StoredCredential>>, key: &str) -> usize {
    map.get(key).map_or(0, Vec::len)
}

/// All rows whose URL is on `origin`, across the path-qualified map keys.
fn origin_rows<'a>(
    map: &'a BTreeMap<String, Vec<StoredCredential>>,
    origin: &str,
) -> Vec<&'a StoredCredential> {
    map.iter()
        .filter(|(spec, _)| spec.starts_with(origin) && spec[origin.len()..].starts_with('/'))
        .flat_map(|(_, rows)| rows.iter())
        .collect()
}

/// The logins of one origin, as the C++ `stored["..."]` reads them.
fn origin_logins<'a>(
    map: &'a BTreeMap<String, Vec<StoredCredential>>,
    key: &str,
) -> &'a [StoredCredential] {
    map.get(key).map_or(&[], Vec::as_slice)
}

/// `EXPECT_CALL(..., Times(0))`: the sharing service is not called.
fn expect_no_share(f: &Fixture) {
    assert_eq!(f.sharing_calls(), 0, "SharePassword must not be called");
}

/// `ExpectUniqueSample`.
fn expect_unique_sample(h: &Histograms, name: &str, sample: R, count: usize) {
    assert_eq!(h.total(name), count, "total of {name}");
    assert_eq!(h.count(name, sample as i64), count, "count of {name}");
}

/// `ExpectTotalCount`.
fn expect_total_count(h: &Histograms, name: &str, count: usize) {
    assert_eq!(h.total(name), count, "total of {name}");
}

/// Runs `Start` and returns the slot that receives the result.
fn start_slot(
    f: &Fixture,
    controller: &Controller,
    params: NewCredentialParameters,
) -> Rc<Cell<Option<R>>> {
    let slot: Rc<Cell<Option<R>>> = Rc::new(Cell::new(None));
    let sink = slot.clone();
    controller.start(params, Box::new(move |result| sink.set(Some(result))));
    f.run_until_idle();
    slot
}

/// A callback that must not run.
fn must_not_run() -> ResultCallback {
    Box::new(|_| panic!("the result callback must not run"))
}

fn init_features(enabled: &[&Feature], disabled: &[&Feature]) {
    with_feature_list(|list| {
        *list = FeatureList::default();
        for feature in enabled {
            list.set_enabled(feature, true);
        }
        for feature in disabled {
            list.set_enabled(feature, false);
        }
    });
}

#[test]
fn save_to_gpm_only_writes_to_account_store() {
    let f = Fixture::new();
    assert_eq!(f.run_save(make_params(true, false)), R::Success);
    expect_no_share(&f);

    let stored = f.all_account_logins();
    assert_eq!(stored.len(), 1);
    assert_eq!(origin_count(&stored, "https://example.com/"), 1);
    let saved = &origin_logins(&stored, "https://example.com/")[0];
    assert_eq!(saved.url, url_parse_s1::gurl("https://example.com/"));
    assert_eq!(saved.username_value, u16s("alice"));
    assert_eq!(saved.password_value, pw("secret_pw"));
    assert_eq!(saved.r#type, Type::ManuallyAdded);
    assert_eq!(saved.in_store, Store::ACCOUNT_STORE);
    assert!(f.all_profile_logins().is_empty());
}

#[test]
fn save_to_gpm_only_sync_active_writes_to_profile_store() {
    let f = Fixture::new();
    f.sync.set_signed_in_with_sync(true);

    assert_eq!(f.run_save(make_params(true, false)), R::Success);

    let stored = f.all_profile_logins();
    assert_eq!(origin_count(&stored, "https://example.com/"), 1);
    assert_eq!(
        origin_logins(&stored, "https://example.com/")[0].in_store,
        Store::PROFILE_STORE
    );
    assert!(f.all_account_logins().is_empty());
}

#[test]
fn save_to_passbox_only_shares_without_writing_to_gpm() {
    let f = Fixture::new();
    f.set_sharing_reply(Some(true));

    let controller = f.controller_with(true, true, true);
    controller.set_actor_parameters(RemoteActorType::Search, "client_id", Some(41));
    let slot = start_slot(&f, &controller, make_params(false, true));

    assert_eq!(slot.get(), Some(R::Success));
    let calls = f.sharing.borrow().calls.clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].obfuscated_gaia_id, GAIA_ID);
    assert_eq!(calls[0].web_origin, "https://example.com");
    assert_eq!(calls[0].task_id, TASK_ID);
    assert_eq!(calls[0].actor_oauth_client_id, "client_id");
    assert_eq!(calls[0].task_namespace_id, Some(41));
    assert_eq!(calls[0].username.as_deref(), Some("alice"));
    assert_eq!(calls[0].password.as_deref(), Some("secret_pw"));
    assert!(f.all_account_logins().is_empty());
    assert!(f.all_profile_logins().is_empty());
}

#[test]
fn save_to_both_uploads_to_passbox_first_then_writes_to_gpm() {
    let f = Fixture::new();
    f.set_sharing_reply(None);

    let controller = f.controller();
    let slot = start_slot(&f, &controller, make_params(true, true));

    // While the Passbox upload is in flight, GPM has not been written yet.
    let share_callback = f.take_held_share().expect("the share callback is held");
    assert!(f.all_account_logins().is_empty());
    assert_eq!(slot.get(), None);

    share_callback(true);
    f.run_until_idle();
    assert_eq!(slot.get(), Some(R::Success));
    assert_eq!(
        origin_count(&f.all_account_logins(), "https://example.com/"),
        1
    );
}

#[test]
fn save_to_both_passbox_failure_aborts_gpm_write() {
    let f = Fixture::new();
    f.set_sharing_reply(Some(false));

    assert_eq!(f.run_save(make_params(true, true)), R::SharingFailed);
    assert_eq!(f.sharing_calls(), 1);
    assert!(f.all_account_logins().is_empty());
}

#[test]
fn identical_credential_already_exists_with_passbox_returns_already_exists_without_sharing_or_writing(
) {
    let f = Fixture::new();
    let original_date_created = Time::from_time_t(100);
    let mut existing = make_credential("https://example.com", "alice", "secret_pw");
    existing.date_created = original_date_created;
    f.add_account_login(existing);

    assert_eq!(
        f.run_save(make_params(true, true)),
        R::CredentialAlreadyExists
    );
    expect_no_share(&f);
    let stored = f.all_account_logins();
    assert_eq!(origin_count(&stored, "https://example.com/"), 1);
    assert_eq!(
        origin_logins(&stored, "https://example.com/")[0].date_created,
        original_date_created
    );
}

#[test]
fn identical_credential_already_exists_gpm_only_returns_already_exists_without_writing() {
    let f = Fixture::new();
    let original_date_created = Time::from_time_t(100);
    let mut existing = make_credential("https://example.com", "alice", "secret_pw");
    existing.date_created = original_date_created;
    f.add_account_login(existing);

    assert_eq!(
        f.run_save(make_params(true, false)),
        R::CredentialAlreadyExists
    );
    expect_no_share(&f);
    let stored = f.all_account_logins();
    assert_eq!(origin_count(&stored, "https://example.com/"), 1);
    assert_eq!(
        origin_logins(&stored, "https://example.com/")[0].date_created,
        original_date_created
    );
}

#[test]
fn different_username_or_subdomain_saves_successfully() {
    let f = Fixture::new();
    f.add_account_login(make_credential("https://example.com", "bob", "bob_pw"));
    f.add_account_login(make_credential(
        "https://sub.example.com",
        "alice",
        "sub_pw",
    ));

    assert_eq!(f.run_save(make_params(true, false)), R::Success);
    assert_eq!(
        origin_count(&f.all_account_logins(), "https://example.com/"),
        2
    );
}

#[test]
fn different_password_for_same_username_returns_already_exists() {
    let f = Fixture::new();
    f.add_account_login(make_credential("https://example.com", "alice", "old_pass"));

    assert_eq!(
        f.run_save(make_params(true, true)),
        R::CredentialAlreadyExists
    );
    expect_no_share(&f);
}

#[test]
fn non_html_unique_key_collision_returns_already_exists() {
    let f = Fixture::new();
    let mut basic = make_credential("https://example.com", "alice", "secret_pw");
    basic.scheme = Scheme::Basic;
    f.add_account_login(basic);

    assert_eq!(
        f.run_save(make_params(true, false)),
        R::CredentialAlreadyExists
    );
}

#[test]
fn blocked_by_user_returns_other_error() {
    let f = Fixture::new();
    let mut blocked = make_credential("https://example.com", "", "");
    blocked.blocked_by_user = true;
    f.add_account_login(blocked);

    assert_eq!(f.run_save(make_params(true, true)), R::OtherError);
    expect_no_share(&f);
}

#[test]
fn blocked_by_enterprise_policy_returns_blocked_by_policy() {
    let f = Fixture::new();
    f.set_managed_credentials_enabled(false);

    assert_eq!(f.run_save(make_params(true, true)), R::BlockedByPolicy);
    expect_no_share(&f);
    assert!(f.all_account_logins().is_empty());
}

#[test]
fn passbox_only_allowed_when_gpm_policy_disabled() {
    let f = Fixture::new();
    f.set_managed_credentials_enabled(false);
    f.set_sharing_reply(Some(true));

    assert_eq!(f.run_save(make_params(false, true)), R::Success);
    assert_eq!(f.sharing_calls(), 1);
}

#[test]
fn null_pref_service_blocks_gpm_save() {
    let f = Fixture::new();
    let slot = start_slot(
        &f,
        &f.controller_with(true, false, true),
        make_params(true, false),
    );
    assert_eq!(slot.get(), Some(R::BlockedByPolicy));
}

#[test]
fn invalid_inputs_are_rejected_with_other_error() {
    let f = Fixture::new();
    {
        let mut params = make_params(true, false);
        params.domain_or_origin = "google.com".to_string();
        assert_eq!(f.run_save(params), R::OtherError);
    }
    {
        let mut params = make_params(true, false);
        params.domain_or_origin = "http://example.com".to_string();
        assert_eq!(f.run_save(params), R::OtherError);
    }
    {
        let mut params = make_params(true, false);
        params.password = pw("");
        assert_eq!(f.run_save(params), R::OtherError);
    }
    assert_eq!(f.run_save(make_params(false, false)), R::OtherError);
    {
        let mut params = make_params(false, true);
        params.task_id.clear();
        assert_eq!(f.run_save(params), R::OtherError);
    }
}

#[test]
fn invalid_identity_or_sync_state_returns_error() {
    let f = Fixture::new();
    {
        let mut params = make_params(true, false);
        params.gaia_id = "wrong_gaia_id".to_string();
        assert_eq!(f.run_save(params), R::UserIdentityOrSyncStateInvalid);
    }
    f.sync.settings.passphrase_required.set(true);
    assert_eq!(
        f.run_save(make_params(true, false)),
        R::UserIdentityOrSyncStateInvalid
    );
}

#[test]
fn no_sync_or_account_storage_returns_error() {
    let f = Fixture::new();
    f.sync.set_selected_passwords(false);

    assert_eq!(
        f.run_save(make_params(true, false)),
        R::NoSyncOrAccountStorage
    );
}

#[test]
fn null_sharing_service_when_passbox_requested_returns_unavailable() {
    let f = Fixture::new();
    let slot = start_slot(
        &f,
        &f.controller_with(false, true, true),
        make_params(true, true),
    );
    assert_eq!(slot.get(), Some(R::SharingServiceUnavailable));
}

#[test]
fn store_error_before_and_during_lookup_returns_other_error() {
    let f = Fixture::new();
    f.account_store.set_error(ActionableError::KeychainError);
    assert_eq!(f.run_save(make_params(true, false)), R::OtherError);

    // Set `return_error_on_request` before clearing the error, so `Start()`
    // passes its pre-check and `GetLogins()` fails in the callback.
    f.account_store
        .return_error_on_request(Some(PasswordStoreBackendErrorType::Uncategorized));
    f.account_store.set_error(ActionableError::NoError);
    assert_eq!(f.run_save(make_params(true, false)), R::OtherError);
}

#[test]
fn shut_down_or_uninitialized_store_error_fails_closed() {
    let f = Fixture::new();
    f.account_store.set_error(ActionableError::Inactionable);
    assert_eq!(f.run_save(make_params(true, false)), R::OtherError);
    assert!(f.all_account_logins().is_empty());
}

#[test]
fn bookmarks_limit_exceeded_inactionable_error_does_not_block_save() {
    let f = Fixture::new();
    f.sync.bookmarks_limit_exceeded.set(true);
    f.account_store.set_error(ActionableError::Inactionable);

    assert_eq!(f.run_save(make_params(true, false)), R::Success);
    assert_eq!(
        origin_count(&f.all_account_logins(), "https://example.com/"),
        1
    );
}

#[test]
fn add_login_backend_failure_without_actionable_error_returns_other_error() {
    let f = Fixture::new();
    f.set_sharing_reply(None);
    let controller = f.controller();
    let slot = start_slot(&f, &controller, make_params(true, true));
    let share_callback = f.take_held_share().expect("the share callback is held");

    // The `AddLogin()` write fails while `GetError()` stays `kNoError`, and
    // `OnLoginsChanged()` never fires.
    f.account_store
        .return_error_on_request(Some(PasswordStoreBackendErrorType::Uncategorized));
    f.account_store.set_error(ActionableError::NoError);
    share_callback(true);
    f.run_until_idle();

    assert_eq!(slot.get(), Some(R::OtherError));
    f.account_store.return_error_on_request(None);
    assert!(f.all_account_logins().is_empty());
}

#[test]
fn null_account_store_returns_other_error() {
    let f = Fixture::new();
    let slot = start_slot(
        &f,
        &f.controller_with(true, true, false),
        make_params(true, false),
    );
    assert_eq!(slot.get(), Some(R::OtherError));
}

#[test]
fn different_unique_key_same_realm_and_username_returns_already_exists() {
    let f = Fixture::new();
    let mut existing = make_credential("https://example.com/login", "alice", "secret_pw");
    existing.username_element = u16s("email_input");
    f.add_account_login(existing);
    expect_no_share(&f);

    assert_eq!(
        f.run_save(make_params(true, true)),
        R::CredentialAlreadyExists
    );
}

#[test]
fn unmanaged_pref_disabled_still_allows_gpm_save() {
    let f = Fixture::new();
    f.set_user_credentials_enabled(false);

    assert_eq!(f.run_save(make_params(true, false)), R::Success);
    assert_eq!(
        origin_count(&f.all_account_logins(), "https://example.com/"),
        1
    );
}

/// Starts a controller without running the tasks, as the C++ tests do before
/// they change the state.
fn start_no_run(controller: &Controller, params: NewCredentialParameters) -> Rc<Cell<Option<R>>> {
    let slot: Rc<Cell<Option<R>>> = Rc::new(Cell::new(None));
    let sink = slot.clone();
    controller.start(params, Box::new(move |result| sink.set(Some(result))));
    slot
}

#[test]
fn precondition_degrades_during_get_logins_aborts_before_passbox_share() {
    let f = Fixture::new();
    {
        let controller = f.controller();
        let slot = start_no_run(&controller, make_params(true, true));
        // Disable the policy while `GetLogins()` is still queued.
        f.set_managed_credentials_enabled(false);
        f.run_until_idle();
        assert_eq!(slot.get(), Some(R::BlockedByPolicy));
        f.remove_managed_credentials_enabled();
    }
    {
        let controller = f.controller();
        let slot = start_no_run(&controller, make_params(true, true));
        // Disable password account storage while `GetLogins()` is still queued.
        f.sync.set_selected_passwords(false);
        f.run_until_idle();
        assert_eq!(slot.get(), Some(R::NoSyncOrAccountStorage));
    }
    expect_no_share(&f);
    assert!(f.all_account_logins().is_empty());
}

#[test]
fn mid_flight_policy_account_or_store_switch_during_passbox_aborts_gpm_write() {
    let f = Fixture::new();
    f.set_sharing_reply(None);
    let run_passbox_degradation = |mutate: &dyn Fn(&Fixture)| -> R {
        let controller = f.controller();
        let slot = start_slot(&f, &controller, make_params(true, true));
        let share_callback = f.take_held_share().expect("the share callback is held");
        mutate(&f);
        share_callback(true);
        f.run_until_idle();
        slot.get().expect("the controller finished")
    };

    // Enterprise policy flipped to disabled during the Passbox upload.
    assert_eq!(
        run_passbox_degradation(&|f| f.set_managed_credentials_enabled(false)),
        R::BlockedByPolicy
    );
    f.remove_managed_credentials_enabled();

    // Sync consent switches from `kSignin` to `kSync`, changing the target store.
    assert_eq!(
        run_passbox_degradation(&|f| f.sync.set_signed_in_with_sync(true)),
        R::OtherError
    );
    f.sync.set_signed_in_with_sync(false);

    // The primary account enters a persistent refresh-token error during the
    // Passbox upload.
    assert_eq!(
        run_passbox_degradation(&|f| f.identity.persistent_error.set(true)),
        R::UserIdentityOrSyncStateInvalid
    );
    f.identity.persistent_error.set(false);

    // The primary account is signed out during the Passbox upload.
    assert_eq!(
        run_passbox_degradation(&|f| f.identity.gaia.borrow_mut().clear()),
        R::UserIdentityOrSyncStateInvalid
    );

    assert!(f.all_account_logins().is_empty());
    assert!(f.all_profile_logins().is_empty());
}

#[test]
fn cancel_or_destroy_during_get_logins_and_callback_destruction_are_safe() {
    let f = Fixture::new();
    expect_no_share(&f);

    // Cancel while `GetLogins()` is pending.
    {
        let controller = f.controller();
        controller.start(make_params(true, true), must_not_run());
        assert!(controller.is_active());
        controller.cancel();
        assert!(!controller.is_active());
        f.run_until_idle();
    }

    // Destroy the controller while `GetLogins()` is pending.
    {
        let controller = f.controller();
        controller.start(make_params(true, true), must_not_run());
        drop(controller);
        f.run_until_idle();
    }

    // Destroy the controller inside its own completion callback.
    {
        let holder: Rc<RefCell<Option<Rc<Controller>>>> = Rc::new(RefCell::new(None));
        let slot: Rc<Cell<Option<R>>> = Rc::new(Cell::new(None));
        let controller = f.controller();
        let owner = holder.clone();
        let sink = slot.clone();
        controller.start(
            make_params(true, false),
            Box::new(move |outcome| {
                owner.borrow_mut().take();
                sink.set(Some(outcome));
            }),
        );
        *holder.borrow_mut() = Some(controller);
        f.run_until_idle();
        assert_eq!(slot.get(), Some(R::Success));
        assert!(holder.borrow().is_none());
    }
}

#[test]
fn save_to_passbox_only_succeeds_when_password_sync_disabled() {
    let f = Fixture::new();
    f.sync.set_selected_passwords(false);
    f.set_sharing_reply(Some(true));

    assert_eq!(f.run_save(make_params(false, true)), R::Success);
    assert_eq!(f.sharing_calls(), 1);
    assert!(f.all_account_logins().is_empty());
    assert!(f.all_profile_logins().is_empty());
}

#[test]
fn sync_state_degrades_during_passbox_upload_aborts_gpm_write() {
    let f = Fixture::new();
    f.set_sharing_reply(None);
    let controller = f.controller();
    let slot = start_slot(&f, &controller, make_params(true, true));
    let share_callback = f.take_held_share().expect("the share callback is held");

    // Sync loses account storage before the Passbox upload finishes.
    f.sync.set_selected_passwords(false);
    share_callback(true);
    f.run_until_idle();

    assert_eq!(slot.get(), Some(R::NoSyncOrAccountStorage));
    assert!(f.all_account_logins().is_empty());
}

#[test]
fn cancel_drops_callback_and_aborts_gpm_write() {
    let f = Fixture::new();
    f.set_sharing_reply(None);
    let controller = f.controller();
    controller.start(make_params(true, true), must_not_run());
    assert!(controller.is_active());
    f.run_until_idle();
    let share_callback = f.take_held_share().expect("the share callback is held");

    controller.cancel();
    assert!(!controller.is_active());

    // A late Passbox completion is ignored, and does not write to GPM.
    share_callback(true);
    f.run_until_idle();
    assert!(f.all_account_logins().is_empty());
}

#[test]
fn save_feature_disabled_fails_without_writing_or_sharing() {
    let f = Fixture::new();
    init_features(&[], &[&REMOTE_ACTOR_CREDENTIAL_SHARING_SAVE_NEW_CREDENTIAL]);

    assert_eq!(f.run_save(make_params(true, true)), R::OtherError);
    assert_eq!(f.run_save(make_params(true, false)), R::OtherError);
    expect_no_share(&f);
    assert!(f.all_account_logins().is_empty());
    assert!(f.all_profile_logins().is_empty());
}

#[test]
fn upload_feature_disabled_passbox_requested_fails_with_blocked_by_policy() {
    let f = Fixture::new();
    init_features(
        &[&REMOTE_ACTOR_CREDENTIAL_SHARING_SAVE_NEW_CREDENTIAL],
        &[&REMOTE_ACTOR_CREDENTIAL_SHARING_UPLOAD_NEW_CREDENTIAL],
    );

    // Fails up front, before any store lookup, even if the store has an error.
    f.account_store.set_error(ActionableError::KeychainError);
    assert_eq!(f.run_save(make_params(true, true)), R::BlockedByPolicy);
    assert_eq!(f.run_save(make_params(false, true)), R::BlockedByPolicy);
    expect_no_share(&f);
    assert!(f.all_account_logins().is_empty());
}

#[test]
fn upload_feature_disabled_gpm_only_unaffected() {
    let f = Fixture::new();
    init_features(
        &[&REMOTE_ACTOR_CREDENTIAL_SHARING_SAVE_NEW_CREDENTIAL],
        &[&REMOTE_ACTOR_CREDENTIAL_SHARING_UPLOAD_NEW_CREDENTIAL],
    );

    assert_eq!(f.run_save(make_params(true, false)), R::Success);
    expect_no_share(&f);
    assert_eq!(
        origin_count(&f.all_account_logins(), "https://example.com/"),
        1
    );
}

#[test]
fn records_aggregate_per_actor_and_save_mode_histograms() {
    let mut f = Fixture::new();

    // GpmOnly with Gemini is `kSuccess`.
    {
        let controller = f.controller();
        controller.set_actor_parameters(RemoteActorType::Gemini, "", None);
        let slot = start_slot(&f, &controller, make_params(true, false));
        assert_eq!(slot.get(), Some(R::Success));

        let h = &f.histograms;
        expect_unique_sample(h, RESULT_HISTOGRAM, R::Success, 1);
        expect_unique_sample(
            h,
            "PasswordManager.RemoteActorCredentialSaving.GpmOnly.Result",
            R::Success,
            1,
        );
        expect_unique_sample(h, GEMINI_RESULT_HISTOGRAM, R::Success, 1);
        expect_unique_sample(
            h,
            "PasswordManager.RemoteActorCredentialSaving.Gemini.GpmOnly.Result",
            R::Success,
            1,
        );
        expect_total_count(
            h,
            "PasswordManager.RemoteActorCredentialSaving.PassboxOnly.Result",
            0,
        );
        expect_total_count(
            h,
            "PasswordManager.RemoteActorCredentialSaving.GpmAndPassbox.Result",
            0,
        );
        expect_total_count(h, SEARCH_RESULT_HISTOGRAM, 0);
    }

    // PassboxOnly with Search is `kSuccess`.
    f.histograms = Histograms::default();
    f.set_sharing_reply(Some(true));
    {
        let controller = f.controller();
        controller.set_actor_parameters(RemoteActorType::Search, "client_id", Some(41));
        let slot = start_slot(&f, &controller, make_params(false, true));
        assert_eq!(slot.get(), Some(R::Success));

        let h = &f.histograms;
        expect_unique_sample(h, RESULT_HISTOGRAM, R::Success, 1);
        expect_unique_sample(
            h,
            "PasswordManager.RemoteActorCredentialSaving.PassboxOnly.Result",
            R::Success,
            1,
        );
        expect_unique_sample(h, SEARCH_RESULT_HISTOGRAM, R::Success, 1);
        expect_unique_sample(
            h,
            "PasswordManager.RemoteActorCredentialSaving.Search.PassboxOnly.Result",
            R::Success,
            1,
        );
        expect_total_count(h, GEMINI_RESULT_HISTOGRAM, 0);
    }

    // GpmAndPassbox with Search is `kCredentialAlreadyExists`, because the
    // credential was seeded.
    f.add_account_login(make_credential(
        "https://conflict.example.com",
        "bob",
        "existing_pw",
    ));
    f.histograms = Histograms::default();
    {
        let controller = f.controller();
        controller.set_actor_parameters(RemoteActorType::Search, "client_id", Some(41));
        let mut params = make_params(true, true);
        params.domain_or_origin = "conflict.example.com".to_string();
        params.username = u16s("bob");
        let slot = start_slot(&f, &controller, params);
        assert_eq!(slot.get(), Some(R::CredentialAlreadyExists));

        let h = &f.histograms;
        expect_unique_sample(h, RESULT_HISTOGRAM, R::CredentialAlreadyExists, 1);
        expect_unique_sample(
            h,
            "PasswordManager.RemoteActorCredentialSaving.GpmAndPassbox.Result",
            R::CredentialAlreadyExists,
            1,
        );
        expect_unique_sample(h, SEARCH_RESULT_HISTOGRAM, R::CredentialAlreadyExists, 1);
        expect_unique_sample(
            h,
            "PasswordManager.RemoteActorCredentialSaving.Search.GpmAndPassbox.Result",
            R::CredentialAlreadyExists,
            1,
        );
        expect_total_count(h, GEMINI_RESULT_HISTOGRAM, 0);
    }
}

#[test]
fn both_targets_false_records_aggregate_only_without_save_mode_histogram() {
    let mut f = Fixture::new();
    f.histograms = Histograms::default();
    let controller = f.controller();
    controller.set_actor_parameters(RemoteActorType::Gemini, "", None);
    let slot = start_slot(&f, &controller, make_params(false, false));
    assert_eq!(slot.get(), Some(R::OtherError));

    let h = &f.histograms;
    expect_unique_sample(h, RESULT_HISTOGRAM, R::OtherError, 1);
    expect_unique_sample(h, GEMINI_RESULT_HISTOGRAM, R::OtherError, 1);
    expect_total_count(
        h,
        "PasswordManager.RemoteActorCredentialSaving.GpmOnly.Result",
        0,
    );
    expect_total_count(
        h,
        "PasswordManager.RemoteActorCredentialSaving.PassboxOnly.Result",
        0,
    );
    expect_total_count(
        h,
        "PasswordManager.RemoteActorCredentialSaving.GpmAndPassbox.Result",
        0,
    );
    expect_total_count(
        h,
        "PasswordManager.RemoteActorCredentialSaving.Gemini.GpmOnly.Result",
        0,
    );
    expect_total_count(
        h,
        "PasswordManager.RemoteActorCredentialSaving.Gemini.PassboxOnly.Result",
        0,
    );
    expect_total_count(
        h,
        "PasswordManager.RemoteActorCredentialSaving.Gemini.GpmAndPassbox.Result",
        0,
    );
}

#[test]
fn save_feature_disabled_still_records_save_mode_histogram() {
    let mut f = Fixture::new();
    init_features(
        &[&REMOTE_ACTOR_CREDENTIAL_SHARING_UPLOAD_NEW_CREDENTIAL],
        &[&REMOTE_ACTOR_CREDENTIAL_SHARING_SAVE_NEW_CREDENTIAL],
    );
    f.histograms = Histograms::default();

    assert_eq!(f.run_save(make_params(true, true)), R::OtherError);

    expect_unique_sample(&f.histograms, RESULT_HISTOGRAM, R::OtherError, 1);
    expect_unique_sample(
        &f.histograms,
        "PasswordManager.RemoteActorCredentialSaving.GpmAndPassbox.Result",
        R::OtherError,
        1,
    );
}

#[test]
fn records_aggregate_and_mode_only_when_actor_parameters_unset() {
    let mut f = Fixture::new();
    f.histograms = Histograms::default();
    f.set_managed_credentials_enabled(false);

    assert_eq!(f.run_save(make_params(true, false)), R::BlockedByPolicy);

    let h = &f.histograms;
    expect_unique_sample(h, RESULT_HISTOGRAM, R::BlockedByPolicy, 1);
    expect_unique_sample(
        h,
        "PasswordManager.RemoteActorCredentialSaving.GpmOnly.Result",
        R::BlockedByPolicy,
        1,
    );
    expect_total_count(h, GEMINI_RESULT_HISTOGRAM, 0);
    expect_total_count(h, SEARCH_RESULT_HISTOGRAM, 0);
}

#[test]
fn cancel_records_cancelled_once_across_repeated_cancel_and_late_callback() {
    let mut f = Fixture::new();
    f.histograms = Histograms::default();
    f.set_sharing_reply(None);

    let controller = f.controller();
    controller.set_actor_parameters(RemoteActorType::Gemini, "", None);
    controller.start(make_params(true, true), must_not_run());
    f.run_until_idle();
    let share_callback = f.take_held_share().expect("the share callback is held");

    controller.cancel();
    controller.cancel();
    share_callback(true);
    drop(controller);
    f.run_until_idle();

    let h = &f.histograms;
    expect_unique_sample(h, RESULT_HISTOGRAM, R::Cancelled, 1);
    expect_unique_sample(
        h,
        "PasswordManager.RemoteActorCredentialSaving.GpmAndPassbox.Result",
        R::Cancelled,
        1,
    );
    expect_unique_sample(h, GEMINI_RESULT_HISTOGRAM, R::Cancelled, 1);
    expect_unique_sample(
        h,
        "PasswordManager.RemoteActorCredentialSaving.Gemini.GpmAndPassbox.Result",
        R::Cancelled,
        1,
    );
}

#[test]
fn cancel_after_posted_error_does_not_overwrite_logged_result() {
    let mut f = Fixture::new();
    f.histograms = Histograms::default();
    f.set_managed_credentials_enabled(false);

    let controller = f.controller();
    controller.set_actor_parameters(RemoteActorType::Gemini, "", None);
    controller.start(make_params(true, false), must_not_run());
    assert!(controller.is_active());
    controller.cancel();
    assert!(!controller.is_active());
    f.run_until_idle();

    expect_unique_sample(&f.histograms, RESULT_HISTOGRAM, R::BlockedByPolicy, 1);
    expect_unique_sample(
        &f.histograms,
        GEMINI_RESULT_HISTOGRAM,
        R::BlockedByPolicy,
        1,
    );
}

#[test]
fn destroy_while_active_records_cancelled_once_unstarted_records_nothing() {
    let mut f = Fixture::new();
    f.histograms = Histograms::default();
    {
        let unstarted = f.controller();
        unstarted.set_actor_parameters(RemoteActorType::Gemini, "", None);
    }
    expect_total_count(&f.histograms, RESULT_HISTOGRAM, 0);

    {
        let active = f.controller();
        active.set_actor_parameters(RemoteActorType::Gemini, "", None);
        active.start(make_params(true, false), must_not_run());
    }
    f.run_until_idle();

    expect_unique_sample(&f.histograms, RESULT_HISTOGRAM, R::Cancelled, 1);
    expect_unique_sample(&f.histograms, GEMINI_RESULT_HISTOGRAM, R::Cancelled, 1);
}

#[test]
fn cancel_when_callback_owns_controller_logs_cancelled_without_use_after_free() {
    let mut f = Fixture::new();
    f.histograms = Histograms::default();

    // The callback keeps the controller alive through `cell`, as the C++ test
    // binds the controller to the callback.
    let cell: Rc<RefCell<Option<Rc<Controller>>>> = Rc::new(RefCell::new(None));
    let controller = f.controller();
    controller.set_actor_parameters(RemoteActorType::Gemini, "", None);
    let owner = cell.clone();
    controller.start(
        make_params(true, false),
        Box::new(move |_| {
            owner.borrow_mut().take();
        }),
    );
    *cell.borrow_mut() = Some(controller);

    // `Cancel()` drops the callback, which is the only other owner.
    cell.borrow()
        .as_ref()
        .expect("the controller is owned")
        .cancel();
    f.run_until_idle();

    expect_unique_sample(&f.histograms, RESULT_HISTOGRAM, R::Cancelled, 1);
    expect_unique_sample(
        &f.histograms,
        "PasswordManager.RemoteActorCredentialSaving.GpmOnly.Result",
        R::Cancelled,
        1,
    );
    expect_unique_sample(&f.histograms, GEMINI_RESULT_HISTOGRAM, R::Cancelled, 1);
    cell.borrow_mut().take();
}

#[test]
fn destroy_after_posted_error_does_not_overwrite_logged_result() {
    let mut f = Fixture::new();
    f.histograms = Histograms::default();
    f.set_managed_credentials_enabled(false);
    {
        let controller = f.controller();
        controller.set_actor_parameters(RemoteActorType::Gemini, "", None);
        controller.start(make_params(true, false), must_not_run());
    }
    f.run_until_idle();

    expect_unique_sample(&f.histograms, RESULT_HISTOGRAM, R::BlockedByPolicy, 1);
    expect_unique_sample(
        &f.histograms,
        GEMINI_RESULT_HISTOGRAM,
        R::BlockedByPolicy,
        1,
    );
}

#[test]
fn cancel_and_destroy_while_add_login_in_flight_record_cancelled_once() {
    let mut f = Fixture::new();

    // Cancel while `AddLogin()` is pending.
    {
        f.histograms = Histograms::default();
        f.set_sharing_reply(None);
        let controller = f.controller();
        controller.set_actor_parameters(RemoteActorType::Gemini, "", None);
        controller.start(make_params(true, true), must_not_run());
        f.run_until_idle();
        let share_callback = f.take_held_share().expect("the share callback is held");

        // This starts `SaveToPasswordStore()`: `AddLogin()` is queued and the
        // observer is attached.
        share_callback(true);
        controller.cancel();
        f.run_until_idle();

        expect_unique_sample(&f.histograms, RESULT_HISTOGRAM, R::Cancelled, 1);
        expect_unique_sample(&f.histograms, GEMINI_RESULT_HISTOGRAM, R::Cancelled, 1);
    }

    // Destroy while `AddLogin()` is pending, with another origin.
    {
        f.histograms = Histograms::default();
        f.set_sharing_reply(None);
        let controller = f.controller();
        controller.set_actor_parameters(RemoteActorType::Gemini, "", None);
        let mut params = make_params(true, true);
        params.domain_or_origin = "other.example.com".to_string();
        controller.start(params, must_not_run());
        f.run_until_idle();
        let share_callback = f.take_held_share().expect("the share callback is held");

        share_callback(true);
        drop(controller);
        f.run_until_idle();

        expect_unique_sample(&f.histograms, RESULT_HISTOGRAM, R::Cancelled, 1);
        expect_unique_sample(&f.histograms, GEMINI_RESULT_HISTOGRAM, R::Cancelled, 1);
    }
}

#[test]
fn manual_authentication_source_uses_independent_feature_flag_gating() {
    let f = Fixture::new();

    // With the default `saveAgentPassword` flags enabled and manual
    // authentication disabled, manual authentication is rejected without a
    // Passbox upload or a GPM write.
    init_features(
        &[
            &REMOTE_ACTOR_CREDENTIAL_SHARING_SAVE_NEW_CREDENTIAL,
            &REMOTE_ACTOR_CREDENTIAL_SHARING_UPLOAD_NEW_CREDENTIAL,
        ],
        &[&REMOTE_ACTOR_MANUAL_AUTHENTICATION],
    );
    assert_eq!(
        f.run_save(make_manual_auth_params(true, true, "example.com")),
        R::OtherError
    );
    expect_no_share(&f);
    assert!(f.all_account_logins().is_empty());

    // With only manual authentication enabled, it uploads to Passbox and saves
    // to GPM, while `kAgentSave` stays rejected.
    init_features(
        &[&REMOTE_ACTOR_MANUAL_AUTHENTICATION],
        &[
            &REMOTE_ACTOR_CREDENTIAL_SHARING_SAVE_NEW_CREDENTIAL,
            &REMOTE_ACTOR_CREDENTIAL_SHARING_UPLOAD_NEW_CREDENTIAL,
        ],
    );
    assert_eq!(f.run_save(make_params(true, true)), R::OtherError);

    // Manual authentication requires `save_to_passbox = true`.
    assert_eq!(
        f.run_save(make_manual_auth_params(true, false, "example.com")),
        R::OtherError
    );

    f.set_sharing_reply(Some(true));
    assert_eq!(
        f.run_save(make_manual_auth_params(true, true, "example.com")),
        R::Success
    );
    assert_eq!(f.sharing_calls(), 1);
    let stored = f.all_account_logins();
    assert_eq!(origin_count(&stored, "https://example.com/"), 1);
    let saved = &origin_logins(&stored, "https://example.com/")[0];
    assert_eq!(saved.username_value, u16s("alice"));
    assert_eq!(saved.password_value, pw("secret_pw"));

    // Search manual authentication is gated separately by
    // `kRemoteActorManualAuthenticationSearch`, which is disabled here.
    {
        let controller = f.controller();
        controller.set_actor_parameters(RemoteActorType::Search, "client_id", Some(41));
        let slot = start_slot(
            &f,
            &controller,
            make_manual_auth_params(false, true, "example.com"),
        );
        assert_eq!(slot.get(), Some(R::OtherError));
        assert_eq!(f.sharing_calls(), 1);
    }

    init_features(
        &[&REMOTE_ACTOR_MANUAL_AUTHENTICATION_SEARCH],
        &[&REMOTE_ACTOR_MANUAL_AUTHENTICATION],
    );
    {
        let controller = f.controller();
        controller.set_actor_parameters(RemoteActorType::Search, "client_id", Some(41));
        let slot = start_slot(
            &f,
            &controller,
            make_manual_auth_params(false, true, "example.com"),
        );
        assert_eq!(slot.get(), Some(R::Success));
        assert_eq!(f.sharing_calls(), 2);
    }
}

#[test]
fn manual_authentication_direct_overwrite_and_edge_cases() {
    let f = Fixture::new();
    init_features(&[&REMOTE_ACTOR_MANUAL_AUTHENTICATION], &[]);

    // Two stale sibling HTML logins, and one row that already matches, on
    // `https://example.com/`, with distinct paths and element names and stale
    // password issues. A "Never saved" entry on `https://neversaved.example/`,
    // and a basic-auth entry on `https://basic.example/`.
    {
        let mut first = make_credential("https://example.com/login", "alice", "old_pw");
        first.username_element = u16s("email_input");
        first.password_element = u16s("pass_input");
        first.password_issues.insert(
            InsecureType::Leaked,
            InsecurityMetadata::new(
                Time::from_time_t(1_000),
                IsMuted(false),
                TriggerBackendNotification(false),
            ),
        );
        first.notes.push(PasswordNote::new(
            u16s(PASSWORD_CHANGE_BACKUP_NOTE_NAME),
            u16s("backup_pw"),
            Time::from_time_t(1_000),
            true,
        ));
        f.add_account_login(first);

        let mut second = make_credential("https://example.com/signin", "alice", "older_pw");
        second.username_element = u16s("user");
        second.password_element = u16s("pwd");
        second.password_issues.insert(
            InsecureType::Weak,
            InsecurityMetadata::new(
                Time::from_time_t(1_000),
                IsMuted(false),
                TriggerBackendNotification(false),
            ),
        );
        f.add_account_login(second);

        let mut already_updated =
            make_credential("https://example.com/auth", "alice", "updated_pw");
        already_updated.username_element = u16s("auth_user");
        already_updated.password_element = u16s("auth_pass");
        f.add_account_login(already_updated);

        // A different username on the same origin, to check that updates are
        // limited to the submitted `(site, username)`.
        f.add_account_login(make_credential(
            "https://example.com/login",
            "bob",
            "bob_pw",
        ));
    }
    let mut never_saved = StoredCredential {
        url: url_parse_s1::gurl("https://neversaved.example/"),
        signon_realm: "https://neversaved.example/".to_string(),
        blocked_by_user: true,
        ..Default::default()
    };
    never_saved.signon_realm = "https://neversaved.example/".to_string();
    f.add_account_login(never_saved);

    let mut basic_auth = make_credential("https://basic.example/", "alice", "basic_pw");
    basic_auth.scheme = Scheme::Basic;
    f.add_account_login(basic_auth);

    // 1. `save_to_gpm = false`: uploads to Passbox only, without a GPM write.
    f.set_sharing_reply(Some(true));
    assert_eq!(
        f.run_save(make_manual_auth_params(false, true, "donotsave.example")),
        R::Success
    );
    assert!(!f
        .all_account_logins()
        .contains_key("https://donotsave.example/"));

    // 2. A Passbox failure during the overwrite leaves the GPM entries untouched.
    f.set_sharing_reply(Some(false));
    let mut params = make_manual_auth_params(true, true, "example.com");
    params.password = pw("never_written_pw");
    assert_eq!(f.run_save(params), R::SharingFailed);
    {
        let stored = f.all_account_logins();
        assert_eq!(origin_rows(&stored, "https://example.com").len(), 4);
        for form in origin_rows(&stored, "https://example.com") {
            assert_ne!(form.password_value, pw("never_written_pw"));
        }
    }

    // 3. `save_to_gpm = true` on an existing `(site, username)`, with an exact
    //    match and stale siblings: the Passbox upload happens, and every stale
    //    matching HTML row is overwritten. Primary keys, element names and
    //    sibling usernames are kept, and the stale issues and backup notes are
    //    cleared.
    f.set_sharing_reply(Some(true));
    let mut params = make_manual_auth_params(true, true, "example.com");
    params.password = pw("updated_pw");
    assert_eq!(f.run_save(params), R::Success);
    {
        let stored = f.all_account_logins();
        let rows = origin_rows(&stored, "https://example.com");
        assert_eq!(rows.len(), 4);
        let (mut saw_login, mut saw_signin, mut saw_auth, mut saw_bob) =
            (false, false, false, false);
        for form in rows {
            if form.username_value == u16s("bob") {
                saw_bob = true;
                assert_eq!(form.password_value, pw("bob_pw"));
                continue;
            }
            assert_eq!(form.password_value, pw("updated_pw"));
            assert!(form.password_issues.is_empty());
            assert_eq!(form.get_password_backup(), None);
            if spec_of(&form.url) == "https://example.com/login" {
                saw_login = true;
                assert_eq!(form.username_element, u16s("email_input"));
                assert_eq!(form.password_element, u16s("pass_input"));
            } else if spec_of(&form.url) == "https://example.com/signin" {
                saw_signin = true;
                assert_eq!(form.username_element, u16s("user"));
                assert_eq!(form.password_element, u16s("pwd"));
            } else if spec_of(&form.url) == "https://example.com/auth" {
                saw_auth = true;
            }
        }
        assert!(saw_login && saw_signin && saw_auth && saw_bob);
    }

    // 4. An exact `(site, username, password)` match with no stale siblings is a
    //    GPM no-op, which leaves the timestamps alone. It still uploads to
    //    Passbox.
    f.set_sharing_reply(Some(true));
    let mut params = make_manual_auth_params(true, true, "example.com");
    params.password = pw("updated_pw");
    assert_eq!(f.run_save(params), R::Success);
    {
        let stored = f.all_account_logins();
        assert_eq!(origin_rows(&stored, "https://example.com").len(), 4);
        for form in origin_rows(&stored, "https://example.com") {
            if spec_of(&form.url) == "https://example.com/auth" {
                assert!(form.date_password_modified.is_null());
            }
        }
    }

    // 5. A "Never saved" (`blocked_by_user`) site skips the GPM write, and
    //    still uploads to Passbox.
    f.set_sharing_reply(Some(true));
    let mut params = make_manual_auth_params(true, true, "neversaved.example");
    params.username = u16s("bob");
    params.password = pw("pw_never");
    assert_eq!(f.run_save(params), R::Success);
    {
        let stored = f.all_account_logins();
        let rows = origin_rows(&stored, "https://neversaved.example");
        assert_eq!(rows.len(), 1);
        assert!(rows[0].blocked_by_user);
    }

    // 6. A non-updatable unique-key collision with a basic-auth entry skips the
    //    overwrite of that row, and still uploads to Passbox.
    f.set_sharing_reply(Some(true));
    let mut params = make_manual_auth_params(true, true, "basic.example");
    params.password = pw("pw_html");
    assert_eq!(f.run_save(params), R::Success);
    {
        let stored = f.all_account_logins();
        let rows = origin_rows(&stored, "https://basic.example");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].scheme, Scheme::Basic);
        assert_eq!(rows[0].password_value, pw("basic_pw"));
    }

    // 7. A real GPM federated entry (a `federation://` signon realm) is kept,
    //    while a new HTML entry is inserted for the HTTPS signon realm.
    {
        let mut real_federated = make_credential("https://federated.example/", "alice", "");
        real_federated.signon_realm = "federation://federated.example/idp.example".to_string();
        real_federated.federation_origin =
            SchemeHostPort::from_gurl(&Url::default(), &url_parse_s1::gurl("https://idp.example"));
        f.add_account_login(real_federated);
    }
    f.set_sharing_reply(Some(true));
    let mut params = make_manual_auth_params(true, true, "federated.example");
    params.password = pw("pw_html");
    assert_eq!(f.run_save(params), R::Success);
    {
        let stored = f.all_account_logins();
        let rows = origin_rows(&stored, "https://federated.example");
        let html: Vec<_> = rows
            .iter()
            .filter(|r| r.signon_realm.starts_with("https://"))
            .collect();
        assert_eq!(html.len(), 1);
        assert_eq!(html[0].password_value, pw("pw_html"));
        let federated: Vec<_> = rows
            .iter()
            .filter(|r| r.signon_realm.starts_with("federation://"))
            .collect();
        assert_eq!(federated.len(), 1);
        assert!(federated[0].federation_origin.is_valid());
    }
}

#[test]
fn manual_authentication_degrades_to_passbox_only_when_gpm_unavailable() {
    let mut f = Fixture::new();
    init_features(&[&REMOTE_ACTOR_MANUAL_AUTHENTICATION], &[]);
    f.histograms = Histograms::default();

    // Runs a manual save whose Passbox upload is held. `mutate` changes the
    // state while the upload is in flight.
    let run_during_passbox_share = |domain_or_origin: &str, mutate: &dyn Fn(&Fixture)| -> R {
        f.set_sharing_reply(None);
        let controller = f.controller();
        let slot = start_slot(
            &f,
            &controller,
            make_manual_auth_params(true, true, domain_or_origin),
        );
        let share_callback = f.take_held_share().expect("the share callback is held");
        mutate(&f);
        share_callback(true);
        f.run_until_idle();
        slot.get().expect("the controller finished")
    };

    // 1a. A managed `kCredentialsEnableService = false` degrades to Passbox only.
    f.set_managed_credentials_enabled(false);
    f.set_sharing_reply(Some(true));
    assert_eq!(
        f.run_save(make_manual_auth_params(true, true, "managedoff.example")),
        R::Success
    );
    assert!(!f
        .all_account_logins()
        .contains_key("https://managedoff.example/"));
    f.remove_managed_credentials_enabled();

    // 1b. A user `kCredentialsEnableService = false` set before `Start()` also
    //     degrades to Passbox only.
    f.set_user_credentials_enabled(false);
    f.set_sharing_reply(Some(true));
    assert_eq!(
        f.run_save(make_manual_auth_params(true, true, "userprefoff.example")),
        R::Success
    );
    assert!(!f
        .all_account_logins()
        .contains_key("https://userprefoff.example/"));
    f.set_user_credentials_enabled(true);

    // 1c. A locked vault (trusted vault key required) degrades to Passbox only.
    f.sync.settings.trusted_vault_key_required.set(true);
    f.set_sharing_reply(Some(true));
    assert_eq!(
        f.run_save(make_manual_auth_params(true, true, "trustedvault.example")),
        R::Success
    );
    assert!(!f
        .all_account_logins()
        .contains_key("https://trustedvault.example/"));
    f.sync.settings.trusted_vault_key_required.set(false);

    // 2. Password sync or account storage disabled degrades to Passbox only.
    f.sync.set_selected_passwords(false);
    f.set_sharing_reply(Some(true));
    assert_eq!(
        f.run_save(make_manual_auth_params(true, true, "nosync.example")),
        R::Success
    );
    assert!(!f
        .all_account_logins()
        .contains_key("https://nosync.example/"));
    f.sync.set_selected_passwords(true);

    // 3. A `GetLogins()` backend error degrades to Passbox only.
    f.account_store
        .return_error_on_request(Some(PasswordStoreBackendErrorType::Uncategorized));
    f.account_store.set_error(ActionableError::NoError);
    f.set_sharing_reply(Some(true));
    assert_eq!(
        f.run_save(make_manual_auth_params(true, true, "storeerr.example")),
        R::Success
    );
    f.account_store.return_error_on_request(None);
    assert!(!f
        .all_account_logins()
        .contains_key("https://storeerr.example/"));

    // 4. `kCredentialsEnableService` flipped to false while `GetLogins()` is
    //    still queued clears the pending updates, and degrades to Passbox only.
    f.add_account_login(make_credential(
        "https://queuedpref.example/",
        "alice",
        "old_pw",
    ));
    f.set_sharing_reply(Some(true));
    {
        let controller = f.controller();
        let mut params = make_manual_auth_params(true, true, "queuedpref.example");
        params.password = pw("new_pw");
        let slot = start_no_run(&controller, params);
        f.set_user_credentials_enabled(false);
        f.run_until_idle();
        assert_eq!(slot.get(), Some(R::Success));
    }
    f.set_user_credentials_enabled(true);
    {
        let stored = f.all_account_logins();
        let rows = origin_logins(&stored, "https://queuedpref.example/");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].password_value, pw("old_pw"));
    }

    // 5. The identity degrades while `GetLogins()` is still queued: this aborts
    //    before the Passbox upload and the GPM write.
    let before = f.sharing_calls();
    {
        let controller = f.controller();
        let slot = start_no_run(
            &controller,
            make_manual_auth_params(true, true, "queuedidentity.example"),
        );
        f.sync.persistent_auth_error.set(true);
        f.run_until_idle();
        assert_eq!(slot.get(), Some(R::UserIdentityOrSyncStateInvalid));
        f.sync.persistent_auth_error.set(false);
    }
    assert_eq!(f.sharing_calls(), before);
    assert!(!f
        .all_account_logins()
        .contains_key("https://queuedidentity.example/"));

    // 6. The policy is flipped to disabled while `SharePassword` is in flight:
    //    the GPM write after the Passbox upload degrades to `kSuccess`.
    assert_eq!(
        run_during_passbox_share("postpassboxpolicy.example", &|f| f
            .set_managed_credentials_enabled(false)),
        R::Success
    );
    assert!(!f
        .all_account_logins()
        .contains_key("https://postpassboxpolicy.example/"));
    f.remove_managed_credentials_enabled();

    // 7. An `AddLogin()` backend failure after `SharePassword` succeeds degrades
    //    to `kSuccess`.
    assert_eq!(
        run_during_passbox_share("postpassboxwriteerr.example", &|f| {
            f.account_store
                .return_error_on_request(Some(PasswordStoreBackendErrorType::Uncategorized));
            f.account_store.set_error(ActionableError::NoError);
        }),
        R::Success
    );
    f.account_store.return_error_on_request(None);
    assert!(!f
        .all_account_logins()
        .contains_key("https://postpassboxwriteerr.example/"));

    // 8. The user `kCredentialsEnableService = false` is set while
    //    `SharePassword` is in flight: the GPM write degrades to `kSuccess`.
    assert_eq!(
        run_during_passbox_share("postpassboxuserpref.example", &|f| f
            .set_user_credentials_enabled(false)),
        R::Success
    );
    assert!(!f
        .all_account_logins()
        .contains_key("https://postpassboxuserpref.example/"));
    f.set_user_credentials_enabled(true);

    // 9. A locked vault (custom passphrase required) degrades to Passbox only.
    f.sync.settings.passphrase_required.set(true);
    f.set_sharing_reply(Some(true));
    assert_eq!(
        f.run_save(make_manual_auth_params(true, true, "passphrase.example")),
        R::Success
    );
    assert!(!f
        .all_account_logins()
        .contains_key("https://passphrase.example/"));

    // Manual authentication does not record into the `saveAgentPassword`
    // histograms.
    expect_total_count(&f.histograms, RESULT_HISTOGRAM, 0);
}
