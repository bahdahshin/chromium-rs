// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the tests of `profile_oauth2_token_service_unittest.cc` that the
//! service and a fake delegate decide.
//!
//! The C++ fixture uses `FakeProfileOAuth2TokenServiceDelegate`, a subclass of
//! `ProfileOAuth2TokenServiceDelegate`. The base class is not in any slice, so
//! [`FakeDelegate`] has the behaviour the tests need: refresh tokens, accounts
//! that appear once the credentials are loaded, auth errors, the binding keys,
//! and the binding-key registration. The Desktop variant of the C++ fake is the
//! one implemented: `get_token_for_multilogin` returns the refresh token only
//! when there is no auth error, and invalidation sets the auth error.
//!
//! The access token manager is not modelled. [`NoTokenManager`] is only the
//! `M` of the service: the tests here never reach it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use chromium_mojom::components::unexportable_keys::mojom::unexportable_key_service::UnexportableSigningKeyId;
use components_metrics_s2::oauth_multilogin_token_response::OAuthMultiloginTokenResponse;
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_signin_s1::binding_key_registration_token_result::BindingKeyRegistrationTokenResult;
use components_signin_s1::load_credentials_state::LoadCredentialsState;
use components_signin_s1::token_binding_info::TokenBindingInfo;
use components_signin_s2::signin_metrics::SourceForRefreshTokenOperation;
use components_signin_s5::access_token_fetcher::ScopeSet;
use components_signin_s5::profile_oauth2_token_service_observer::ProfileOAuth2TokenServiceObserver;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, InvalidGaiaCredentialsReason, State as AuthErrorState,
};

use super::*;

/// The `M` of the service, for the tests that do not use the token manager.
struct NoTokenManager;

impl OAuth2AccessTokenManagerForService for NoTokenManager {
    type Request = ();
    type Consumer = ();
    type DiagnosticsObserver = ();
    type UrlLoaderFactory = ();

    fn start_request(&self, _: &CoreAccountId, _: &ScopeSet, _: ()) {}
    fn start_request_for_client(&self, _: &CoreAccountId, _: &str, _: &str, _: &ScopeSet, _: ()) {}
    fn start_request_with_context(&self, _: &CoreAccountId, _: (), _: &ScopeSet, _: ()) {}
    fn invalidate_access_token(&self, _: &CoreAccountId, _: &ScopeSet, _: &str) {}
    fn cancel_requests_for_account(&self, _: &CoreAccountId, _: GoogleServiceAuthError) {}
    fn clear_cache_for_account(&self, _: &CoreAccountId) {}
    fn add_diagnostics_observer(&self, _: Rc<RefCell<()>>) {}
    fn remove_diagnostics_observer(&self, _: &Rc<RefCell<()>>) {}
    fn set_max_authorization_token_fetch_retries_for_testing(&self, _: i32) {}
}

/// The revoked-notified callback of the delegate.
type RevokedNotifiedCallback = Rc<dyn Fn(&CoreAccountId)>;

/// The callback of a binding-key registration.
type RegistrationCallback = Box<dyn FnOnce(Option<BindingKeyRegistrationTokenResult>)>;

/// One notification that an observer got, in the order it got it.
#[derive(Debug, PartialEq)]
enum Notification {
    RefreshTokenAvailable {
        observer: usize,
        account: CoreAccountId,
    },
    AuthErrorChanged {
        observer: usize,
        account: CoreAccountId,
        state: AuthErrorState,
        error: GoogleServiceAuthError,
        source: SourceForRefreshTokenOperation,
    },
    RefreshTokenRevoked {
        observer: usize,
        account: CoreAccountId,
    },
    EndBatchChanges {
        observer: usize,
    },
    /// The error of a request of the test consumer.
    RequestFailed {
        error: GoogleServiceAuthError,
    },
}

/// A `ProfileOAuth2TokenServiceObserver` that writes what it gets to a log that
/// all observers of a test share.
struct RecordingObserver {
    id: usize,
    log: Rc<RefCell<Vec<Notification>>>,
}

impl ProfileOAuth2TokenServiceObserver for RecordingObserver {
    fn on_refresh_token_available(&mut self, account_id: &CoreAccountId) {
        self.log
            .borrow_mut()
            .push(Notification::RefreshTokenAvailable {
                observer: self.id,
                account: account_id.clone(),
            });
    }

    fn on_refresh_token_revoked(&mut self, account_id: &CoreAccountId) {
        self.log
            .borrow_mut()
            .push(Notification::RefreshTokenRevoked {
                observer: self.id,
                account: account_id.clone(),
            });
    }

    fn on_end_batch_changes(&mut self) {
        self.log
            .borrow_mut()
            .push(Notification::EndBatchChanges { observer: self.id });
    }

    fn on_auth_error_changed(
        &mut self,
        account_id: &CoreAccountId,
        auth_error: &GoogleServiceAuthError,
        source: SourceForRefreshTokenOperation,
    ) {
        self.log.borrow_mut().push(Notification::AuthErrorChanged {
            observer: self.id,
            account: account_id.clone(),
            state: auth_error.state(),
            error: auth_error.clone(),
            source,
        });
    }
}

/// The delegate of the tests. See the module documentation.
///
/// The notifications follow `ProfileOAuth2TokenServiceDelegate` of the C++
/// code: `UpdateCredentials` and `RevokeCredentials` fire them to every observer
/// of the delegate, inside a batch of changes.
struct FakeDelegate {
    loaded: bool,
    /// The Desktop behaviour of the C++ `FakeProfileOAuth2TokenServiceDelegateDesktop`:
    /// the refresh token is given for multilogin, and an invalidated token sets
    /// the auth error. Without it, the delegate is the base fake, which does
    /// neither.
    desktop: bool,
    /// The accounts that the service lists.
    account_ids: Vec<CoreAccountId>,
    /// Shared with the access token manager, which reads the refresh tokens.
    refresh_tokens: Rc<RefCell<BTreeMap<CoreAccountId, String>>>,
    /// Shared with the access token manager, which reads the auth errors.
    auth_errors: Rc<RefCell<BTreeMap<CoreAccountId, GoogleServiceAuthError>>>,
    wrapped_binding_keys: BTreeMap<CoreAccountId, Vec<u8>>,
    /// `update_refresh_token_source_`: the source of the operation that is running.
    update_source: SourceForRefreshTokenOperation,
    /// `batch_change_depth_`: the end-of-batch call is made at depth zero.
    batch_depth: usize,
    observers: Vec<Rc<RefCell<dyn ProfileOAuth2TokenServiceObserver>>>,
    /// The assertion generator fails, as the C++ subclass of the test does.
    fails_binding_assertion: bool,
    token_binding_registration_enabled: bool,
    pending_registration: BTreeMap<String, RegistrationCallback>,
    /// `on_refresh_token_revoked_notified_callback_`, set by the caller.
    revoked_notified: Option<RevokedNotifiedCallback>,
    /// The service that observes this delegate, as given by
    /// `set_token_service_observer`.
    service_observer: Option<Weak<RefCell<dyn ProfileOAuth2TokenServiceObserver>>>,
    /// `fix_account_if_possible_`: the callback that `FixAccountErrorIfPossible`
    /// runs, set by a test.
    fix_request: Option<Rc<dyn Fn()>>,
    /// The callback of the last `FixAccountErrorIfPossible`, which the caller runs
    /// once the service call has returned.
    fix_to_run: Option<Rc<dyn Fn()>>,
}

impl Default for FakeDelegate {
    fn default() -> Self {
        FakeDelegate {
            loaded: false,
            desktop: false,
            account_ids: Vec::new(),
            refresh_tokens: Rc::new(RefCell::new(BTreeMap::new())),
            auth_errors: Rc::new(RefCell::new(BTreeMap::new())),
            wrapped_binding_keys: BTreeMap::new(),
            update_source: SourceForRefreshTokenOperation::Unknown,
            batch_depth: 0,
            observers: Vec::new(),
            fails_binding_assertion: false,
            token_binding_registration_enabled: false,
            pending_registration: BTreeMap::new(),
            revoked_notified: None,
            service_observer: None,
            fix_request: None,
            fix_to_run: None,
        }
    }
}

impl FakeDelegate {
    /// Takes the callback of the last `FixAccountErrorIfPossible`.
    fn take_fix_to_run(&mut self) -> Option<Rc<dyn Fn()>> {
        self.fix_to_run.take()
    }

    fn refresh_token(&self, account_id: &CoreAccountId) -> String {
        self.refresh_tokens
            .borrow()
            .get(account_id)
            .cloned()
            .unwrap_or_default()
    }

    /// `ScopedBatchChange` starts.
    fn start_batch(&mut self) {
        self.batch_depth += 1;
    }

    /// `ScopedBatchChange` ends. The observers get `OnEndBatchChanges` at depth zero.
    fn end_batch(&mut self) {
        self.batch_depth = self.batch_depth.saturating_sub(1);
        if self.batch_depth == 0 {
            for observer in &self.observers {
                observer.borrow_mut().on_end_batch_changes();
            }
        }
    }

    /// `FireRefreshTokenAvailable`: every observer gets `OnRefreshTokenAvailable`,
    /// then `OnAuthErrorChanged`, in a batch.
    fn fire_refresh_token_available(&mut self, account_id: &CoreAccountId) {
        let token_error = self.get_auth_error(account_id);
        let source = self.update_source;
        self.start_batch();
        for observer in &self.observers {
            let mut observer = observer.borrow_mut();
            observer.on_refresh_token_available(account_id);
            // Always called when the refresh token is updated.
            observer.on_auth_error_changed(account_id, &token_error, source);
        }
        self.end_batch();
    }

    /// `FireRefreshTokenRevoked`: every observer gets `OnRefreshTokenRevoked`, in
    /// a batch.
    /// The revoked-notified callback runs last, inside the same batch, as the
    /// C++ `FireRefreshTokenRevoked` does.
    fn fire_refresh_token_revoked(&mut self, account_id: &CoreAccountId) {
        self.start_batch();
        for observer in &self.observers {
            observer.borrow_mut().on_refresh_token_revoked(account_id);
        }
        if let Some(callback) = self.revoked_notified.clone() {
            callback(account_id);
        }
        self.end_batch();
    }

    /// `FireRefreshTokensLoaded`.
    fn fire_refresh_tokens_loaded(&mut self) {
        for observer in &self.observers {
            observer.borrow_mut().on_refresh_tokens_loaded();
        }
    }

    /// `FireAuthErrorChanged`.
    fn fire_auth_error_changed(&self, account_id: &CoreAccountId, error: &GoogleServiceAuthError) {
        for observer in &self.observers {
            observer
                .borrow_mut()
                .on_auth_error_changed(account_id, error, self.update_source);
        }
    }

    /// `ProfileOAuth2TokenServiceDelegate::UpdateAuthError`: stores the error of
    /// the account, and fires `OnAuthErrorChanged` when `fire` is set.
    fn update_auth_error_with_notification(
        &mut self,
        account_id: &CoreAccountId,
        error: &GoogleServiceAuthError,
        fire: bool,
    ) {
        if !self.refresh_token_is_available(account_id) {
            return;
        }
        // Connection errors are not auth errors, and scope errors only concern
        // the request that had them.
        if error.is_transient_error() || error.is_scope_persistent_error() {
            return;
        }
        if error.state() == AuthErrorState::None {
            if self.auth_errors.borrow_mut().remove(account_id).is_none() {
                return;
            }
        } else {
            if self.auth_errors.borrow().get(account_id) == Some(error) {
                return;
            }
            self.auth_errors
                .borrow_mut()
                .insert(account_id.clone(), error.clone());
        }
        if fire {
            self.fire_auth_error_changed(account_id, error);
        }
    }

    /// `IssueRefreshTokenForUser`: stores the token, or revokes the account when
    /// the token is empty, and fires the notifications.
    fn issue_refresh_token_for_user(
        &mut self,
        account_id: &CoreAccountId,
        token: &str,
        token_binding_info: &TokenBindingInfo,
    ) {
        if token.is_empty() {
            self.remove_account(account_id);
            self.refresh_tokens.borrow_mut().remove(account_id);
            self.wrapped_binding_keys.remove(account_id);
            // `ClearAuthError(account_id)`.
            self.auth_errors.borrow_mut().remove(account_id);
            self.fire_refresh_token_revoked(account_id);
        } else {
            // The account is listed once, and listed even before the credentials
            // are loaded.
            if !self.account_ids.contains(account_id) {
                self.account_ids.push(account_id.clone());
            }
            self.refresh_tokens
                .borrow_mut()
                .insert(account_id.clone(), token.to_owned());
            self.wrapped_binding_keys.insert(
                account_id.clone(),
                token_binding_info.wrapped_binding_key.clone(),
            );
            // The C++ fake sets CREDENTIALS_REJECTED_BY_CLIENT for the invalid
            // token value. This fake has no such token, so the error is none.
            self.update_auth_error_with_notification(
                account_id,
                &GoogleServiceAuthError::auth_error_none(),
                false,
            );
            self.fire_refresh_token_available(account_id);
        }
    }

    fn remove_account(&mut self, account_id: &CoreAccountId) {
        self.account_ids.retain(|id| id != account_id);
    }

    fn enable_token_binding_registration(&mut self) {
        self.token_binding_registration_enabled = true;
    }

    /// `IssueTokenBindingRegistrationTokenForAuthCode`.
    fn issue_token_binding_registration_token_for_auth_code(
        &mut self,
        auth_code: &str,
        result: Option<BindingKeyRegistrationTokenResult>,
    ) {
        let callback = self
            .pending_registration
            .remove(auth_code)
            .expect("the auth code has a pending callback");
        callback(result);
    }
}

impl ProfileOAuth2TokenServiceDelegate for FakeDelegate {
    type SignatureKind = &'static str;
    type BackoffEntry = ();
    type UrlLoaderFactory = ();
    type Observer = dyn ProfileOAuth2TokenServiceObserver;
    type AccessTokenFetcher<C> = ();

    fn has_observer(&self) -> bool {
        !self.observers.is_empty()
    }
    fn set_on_refresh_token_revoked_notified(&mut self, callback: RevokedNotifiedCallback) {
        self.revoked_notified = Some(callback);
    }
    fn set_refresh_token_available_from_source_callback(
        &mut self,
        _callback: RefreshTokenAvailableFromSourceCallback,
    ) {
    }
    fn set_refresh_token_revoked_from_source_callback(
        &mut self,
        _callback: RefreshTokenRevokedFromSourceCallback,
    ) {
    }
    fn on_access_token_invalidated(
        &mut self,
        _account_id: &CoreAccountId,
        _client_id: &str,
        _scopes: &ScopeSet,
        _access_token: &str,
    ) {
    }
    fn shutdown(&mut self) {}
    fn add_observer(&mut self, observer: Rc<RefCell<dyn ProfileOAuth2TokenServiceObserver>>) {
        self.observers.push(observer);
    }
    fn remove_observer(&mut self, observer: &Rc<RefCell<dyn ProfileOAuth2TokenServiceObserver>>) {
        self.observers.retain(|other| !Rc::ptr_eq(other, observer));
    }
    fn set_token_service_observer(
        &mut self,
        observer: Weak<RefCell<dyn ProfileOAuth2TokenServiceObserver>>,
    ) {
        self.service_observer = Some(observer);
    }

    fn load_credentials_state(&self) -> LoadCredentialsState {
        if self.loaded {
            LoadCredentialsState::FinishedWithSuccess
        } else {
            LoadCredentialsState::NotStarted
        }
    }

    /// `LoadCredentialsInternal`: the credentials are loaded, and the observers
    /// are told so.
    fn load_credentials(&mut self, _primary_account_id: &CoreAccountId) {
        self.loaded = true;
        self.fire_refresh_tokens_loaded();
    }

    fn update_credentials(
        &mut self,
        account_id: &CoreAccountId,
        refresh_token: &str,
        source: SourceForRefreshTokenOperation,
        token_binding_info: &TokenBindingInfo,
    ) {
        // `base::AutoReset` of the source of the operation.
        let previous = std::mem::replace(&mut self.update_source, source);
        self.issue_refresh_token_for_user(account_id, refresh_token, token_binding_info);
        self.update_source = previous;
    }

    fn revoke_credentials(
        &mut self,
        account_id: &CoreAccountId,
        source: SourceForRefreshTokenOperation,
    ) {
        self.update_credentials(account_id, "", source, &TokenBindingInfo::default());
    }

    /// `RevokeAllCredentialsInternal`: the accounts are revoked in one batch.
    fn revoke_all_credentials(&mut self, source: SourceForRefreshTokenOperation) {
        let accounts = self.account_ids.clone();
        if accounts.is_empty() {
            return;
        }
        self.start_batch();
        for account in &accounts {
            self.revoke_credentials(account, source);
        }
        self.end_batch();
    }

    fn backoff_entry(&self) -> Option<&()> {
        None
    }

    fn extract_credentials(&mut self, _to: &mut Self, _account_id: &CoreAccountId) {}

    fn get_accounts(&self) -> Vec<CoreAccountId> {
        self.account_ids.clone()
    }

    fn refresh_token_is_available(&self, account_id: &CoreAccountId) -> bool {
        !self.refresh_token(account_id).is_empty()
    }

    fn get_auth_error(&self, account_id: &CoreAccountId) -> GoogleServiceAuthError {
        self.auth_errors
            .borrow()
            .get(account_id)
            .cloned()
            .unwrap_or_else(GoogleServiceAuthError::auth_error_none)
    }

    fn update_auth_error(&mut self, account_id: &CoreAccountId, error: &GoogleServiceAuthError) {
        self.update_auth_error_with_notification(account_id, error, true);
    }

    fn fix_account_error_if_possible(&mut self) {
        // The service is borrowed while it calls the delegate, so the callback
        // runs after that call, from the caller of the service.
        self.fix_to_run = self.fix_request.clone();
    }

    /// The Desktop fake: the refresh token, unless there is an auth error. The
    /// base fake gives no token.
    fn get_token_for_multilogin(&self, account_id: &CoreAccountId) -> String {
        if self.desktop && self.get_auth_error(account_id).state() == AuthErrorState::None {
            self.refresh_token(account_id)
        } else {
            String::new()
        }
    }

    fn is_refresh_token_bound_to_key(&self, account_id: &CoreAccountId) -> bool {
        self.wrapped_binding_keys
            .get(account_id)
            .is_some_and(|key| !key.is_empty())
    }

    /// Appends `.signed` to the challenge, or returns nothing when the test
    /// makes the assertion fail.
    fn generate_refresh_token_binding_key_assertion_for_multilogin(
        &mut self,
        _account_id: &CoreAccountId,
        token_binding_challenge: &str,
        _ephemeral_public_key: &str,
        on_done: Box<dyn FnOnce(String)>,
    ) {
        if self.fails_binding_assertion {
            on_done(String::new());
        } else {
            on_done(format!("{token_binding_challenge}.signed"));
        }
    }

    /// The Desktop fake sets the auth error of the failed account. The base fake
    /// does nothing.
    fn invalidate_token_for_multilogin(
        &mut self,
        failed_account: &CoreAccountId,
        error: &GoogleServiceAuthError,
    ) {
        if self.desktop {
            self.update_auth_error(failed_account, error);
        }
    }

    fn generate_binding_key_registration_token(
        &mut self,
        _supported_algorithms: &[&'static str],
        auth_code: &str,
        callback: RegistrationCallback,
    ) -> bool {
        if !self.token_binding_registration_enabled {
            return false;
        }
        self.pending_registration
            .insert(auth_code.to_owned(), callback);
        true
    }

    fn get_wrapped_binding_key(&self, account_id: &CoreAccountId) -> Vec<u8> {
        self.wrapped_binding_keys
            .get(account_id)
            .cloned()
            .unwrap_or_default()
    }

    fn is_refresh_token_bound_to_mtls(&self, _account_id: &CoreAccountId) -> bool {
        false
    }

    fn all_bound_tokens_share_same_binding_key(&self) -> bool {
        let mut first: Option<&Vec<u8>> = None;
        for key in self
            .wrapped_binding_keys
            .values()
            .filter(|key| !key.is_empty())
        {
            match first {
                None => first = Some(key),
                Some(other) if other != key => return false,
                Some(_) => {}
            }
        }
        true
    }

    fn get_url_loader_factory(&self) {}

    fn create_access_token_fetcher<C>(
        &self,
        _account_id: &CoreAccountId,
        _url_loader_factory: (),
        _consumer: C,
        _token_binding_challenge: &str,
    ) {
    }
}

/// The response that the multilogin request gets, as the C++ `callback` does.
struct TestMultiloginRequest {
    account_id: CoreAccountId,
    response: Rc<RefCell<Option<Result<OAuthMultiloginTokenResponse, GoogleServiceAuthError>>>>,
}

impl OAuthMultiloginTokenRequest<NoTokenManager> for TestMultiloginRequest {
    fn account_id(&self) -> &CoreAccountId {
        &self.account_id
    }

    fn start_access_token_request(&mut self, _token_manager: &NoTokenManager, _scopes: ScopeSet) {
        // Not reached by the ported tests: they all have a refresh token.
        panic!("the access token manager is not modelled");
    }

    fn invoke_callback_with_result(
        &mut self,
        result: Result<OAuthMultiloginTokenResponse, GoogleServiceAuthError>,
    ) {
        *self.response.borrow_mut() = Some(result);
    }
}

/// The user prefs of the tests: an in-memory store, which keeps the values that
/// the service writes, such as the signin-scoped device ID.
#[derive(Default)]
struct MemoryPrefStore {
    values: RefCell<BTreeMap<String, Value>>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}
    fn remove_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}
    fn has_observers(&self) -> bool {
        false
    }
    fn get_value(&self, key: &str) -> Option<Value> {
        self.values.borrow().get(key).cloned()
    }
    fn get_values(&self) -> Dict {
        Dict::default()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, _flags: u32) {
        self.values.borrow_mut().insert(key.to_string(), value);
    }
    fn remove_value(&self, _key: &str, _flags: u32) {}
    fn get_mutable_value(&self, _key: &str, _visit: &mut dyn FnMut(&mut Value)) -> bool {
        false
    }
    fn report_value_changed(&self, _key: &str, _flags: u32) {}
    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        self.values.borrow_mut().insert(key.to_string(), value);
    }
    fn remove_values_by_prefix_silently(&self, _prefix: &str) {}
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

/// The prefs with the signin-scoped device ID registered, as
/// `ProfileOAuth2TokenService::RegisterProfilePrefs` does.
fn make_prefs_with_device_id() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    registry.register_preference(
        GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID,
        Value::String(String::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

fn make_prefs() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

/// `ProfileOAuth2TokenServiceTest`: the service with the fake delegate.
struct Fixture {
    queue: TaskQueue,
    service: ProfileOAuth2TokenService<FakeDelegate, NoTokenManager>,
    account_id: CoreAccountId,
}

impl Fixture {
    /// The fixture with the Desktop fake, which the multilogin tests of the C++
    /// code use.
    fn new() -> Self {
        Self::with_delegate(FakeDelegate {
            desktop: true,
            ..FakeDelegate::default()
        })
    }

    fn with_delegate(delegate: FakeDelegate) -> Self {
        Self::with_delegate_and_prefs(delegate, make_prefs())
    }

    fn with_delegate_and_prefs(delegate: FakeDelegate, prefs: Rc<PrefService>) -> Self {
        let queue = TaskQueue::default();
        let service =
            ProfileOAuth2TokenService::new(prefs, delegate, queue.clone(), || NoTokenManager);
        Fixture {
            queue,
            service,
            account_id: CoreAccountId::from_gaia_id(&GaiaId::new("test_user".to_owned())),
        }
    }

    /// `StartRequestForMultilogin(request, challenge, key)` and the result.
    fn multilogin(
        &mut self,
        account_id: &CoreAccountId,
        challenge: &str,
        ephemeral_public_key: &str,
    ) -> Option<OAuthMultiloginTokenResponse> {
        let response = Rc::new(RefCell::new(None));
        let request = Rc::new(RefCell::new(TestMultiloginRequest {
            account_id: account_id.clone(),
            response: Rc::clone(&response),
        }));
        self.service
            .start_request_for_multilogin(&request, challenge, ephemeral_public_key);
        // `EXPECT_FALSE(future.IsReady())`: the result is posted, not given now.
        assert!(response.borrow().is_none());
        self.queue.run_until_idle();
        let result = response.borrow_mut().take();
        result.map(|result| result.expect("the request gets a token response"))
    }
}

/// `GetAccounts`.
#[test]
fn get_accounts() {
    let mut fx = Fixture::new();
    // Accounts should start off empty.
    assert!(fx.service.get_accounts().is_empty());

    // Add an account.
    fx.service.get_delegate_mut().update_credentials(
        &fx.account_id,
        "refreshToken",
        SourceForRefreshTokenOperation::Unknown,
        &TokenBindingInfo::default(),
    );

    // Accounts should still be empty as tokens have not yet been loaded from disk.
    assert!(fx.service.get_accounts().is_empty());

    // Load tokens from disk. The delegate then tells its observers that the
    // tokens are loaded, and the service is the first of them.
    fx.service
        .get_delegate_mut()
        .load_credentials(&CoreAccountId::default());
    fx.service.on_refresh_tokens_loaded();

    // The account should now be visible in the accounts.
    assert_eq!(vec![fx.account_id.clone()], fx.service.get_accounts());
}

/// The first block of `ProfileOAuth2TokenServiceTest.StartRequestForMultiloginDesktop`:
/// an account with a refresh token and no error. The second and third blocks are
/// in `start_request_for_multilogin_desktop_auth_error_and_unknown_account`.
#[test]
fn start_request_for_multilogin_desktop_with_refresh_token() {
    let mut fx = Fixture::new();
    fx.service.get_delegate_mut().update_credentials(
        &fx.account_id,
        "refreshToken",
        SourceForRefreshTokenOperation::Unknown,
        &TokenBindingInfo::default(),
    );
    let response = fx
        .multilogin(&fx.account_id.clone(), "", "")
        .expect("a response");
    assert_eq!(response.oauth_token(), "refreshToken");
    assert_eq!(response.token_binding_assertion(), "");
}

/// `StartRequestForMultiloginDesktopBoundToken`.
#[test]
fn start_request_for_multilogin_desktop_bound_token() {
    let mut fx = Fixture::new();
    fx.service.get_delegate_mut().update_credentials(
        &fx.account_id,
        "refreshToken",
        SourceForRefreshTokenOperation::Unknown,
        &TokenBindingInfo::new(vec![1, 2, 3], false),
    );

    let account_id = fx.account_id.clone();
    let response = fx.multilogin(&account_id, "", "").expect("a response");
    assert_eq!(response.oauth_token(), "refreshToken");
    assert_eq!(
        response.token_binding_assertion(),
        "DBSC_CHALLENGE_IF_REQUIRED"
    );

    let response = fx
        .multilogin(&account_id, "challenge", "ephemeral_pubkey")
        .expect("a response");
    assert_eq!(response.oauth_token(), "refreshToken");
    // The fake "signs" challenges by appending ".signed".
    assert_eq!(response.token_binding_assertion(), "challenge.signed");
}

/// `StartRequestForMultiloginBoundTokenAssertionFails`.
#[test]
fn start_request_for_multilogin_bound_token_assertion_fails() {
    let mut fx = Fixture::with_delegate(FakeDelegate {
        desktop: true,
        fails_binding_assertion: true,
        ..FakeDelegate::default()
    });
    fx.service.get_delegate_mut().update_credentials(
        &fx.account_id,
        "refreshToken",
        SourceForRefreshTokenOperation::Unknown,
        &TokenBindingInfo::new(vec![1, 2, 3], false),
    );

    let account_id = fx.account_id.clone();
    let response = fx
        .multilogin(&account_id, "challenge", "ephemeral_pubkey")
        .expect("a response");
    assert_eq!(response.oauth_token(), "refreshToken");
    assert_eq!(response.token_binding_assertion(), "SIGNATURE_FAILED");
}

/// `GenerateBindingKeyRegistrationToken`.
#[test]
fn generate_binding_key_registration_token() {
    let mut fx = Fixture::new();
    let result: Rc<RefCell<Option<Option<BindingKeyRegistrationTokenResult>>>> =
        Rc::new(RefCell::new(None));
    let callback = |result: Rc<RefCell<Option<Option<BindingKeyRegistrationTokenResult>>>>| {
        Box::new(move |value| *result.borrow_mut() = Some(value))
            as Box<dyn FnOnce(Option<BindingKeyRegistrationTokenResult>)>
    };

    // Not enabled: the call fails and the callback is never run.
    assert!(!fx.service.generate_binding_key_registration_token(
        &["ECDSA_SHA256"],
        "test_code",
        callback(Rc::clone(&result)),
    ));

    fx.service
        .get_delegate_mut()
        .enable_token_binding_registration();
    assert!(fx.service.generate_binding_key_registration_token(
        &["ECDSA_SHA256"],
        "test_code",
        callback(Rc::clone(&result)),
    ));
    assert!(result.borrow().is_none());

    fx.service
        .get_delegate_mut()
        .issue_token_binding_registration_token_for_auth_code(
            "test_code",
            Some(BindingKeyRegistrationTokenResult::new(
                UnexportableSigningKeyId::default(),
                vec![1, 2, 3],
                "test_registration_token".to_owned(),
            )),
        );
    let value = result.borrow_mut().take().expect("the callback ran");
    let value = value.expect("a result");
    assert_eq!(vec![1, 2, 3], value.wrapped_binding_key);
    assert_eq!("test_registration_token", value.registration_token);
}

/// Adds `count` recording observers to the delegate of `fx`, and returns their
/// shared log. Observer `i` is `RecordingObserver { id: i }`.
fn add_recording_observers(fx: &mut Fixture, count: usize) -> Rc<RefCell<Vec<Notification>>> {
    let log = Rc::new(RefCell::new(Vec::new()));
    for id in 0..count {
        let observer: Rc<RefCell<dyn ProfileOAuth2TokenServiceObserver>> =
            Rc::new(RefCell::new(RecordingObserver {
                id,
                log: Rc::clone(&log),
            }));
        fx.service.add_observer(observer);
    }
    log
}

/// `ProfileOAuth2TokenServiceTest.NotificationOrderOnRefreshTokenAdded`.
#[test]
fn notification_order_on_refresh_token_added() {
    let mut fx = Fixture::new();
    let log = add_recording_observers(&mut fx, 5);
    let account_id = fx.account_id.clone();

    fx.service.get_delegate_mut().update_credentials(
        &account_id,
        "first refreshToken",
        SourceForRefreshTokenOperation::Unknown,
        &TokenBindingInfo::default(),
    );

    // First, every observer gets `OnRefreshTokenAvailable` and
    // `OnAuthErrorChanged`. Then, every observer gets `OnEndBatchChanges`.
    let mut expected = Vec::new();
    for observer in 0..5 {
        expected.push(Notification::RefreshTokenAvailable {
            observer,
            account: account_id.clone(),
        });
        expected.push(Notification::AuthErrorChanged {
            observer,
            account: account_id.clone(),
            state: AuthErrorState::None,
            error: GoogleServiceAuthError::auth_error_none(),
            source: SourceForRefreshTokenOperation::Unknown,
        });
    }
    for observer in 0..5 {
        expected.push(Notification::EndBatchChanges { observer });
    }
    assert_eq!(expected, *log.borrow());
}

/// The observer half of `ProfileOAuth2TokenServiceTest.NotificationOrderOnRefreshTokenRevoked`.
/// The C++ test also expects the ongoing request to fail with
/// `CreateAccountNotFound`, which needs `OAuth2AccessTokenManager`, so that part
/// is not ported here (see lib.rs).
#[test]
fn notification_order_on_refresh_token_revoked_observers() {
    let mut fx = Fixture::new();
    fx.service.get_delegate_mut().update_credentials(
        &fx.account_id.clone(),
        "first refreshToken",
        SourceForRefreshTokenOperation::Unknown,
        &TokenBindingInfo::default(),
    );
    let log = add_recording_observers(&mut fx, 5);
    let account_id = fx.account_id.clone();

    // `OnAuthErrorChanged()` is not called when the refresh token is revoked.
    fx.service
        .revoke_credentials(&account_id, SourceForRefreshTokenOperation::Unknown);

    let mut expected = Vec::new();
    for observer in 0..5 {
        expected.push(Notification::RefreshTokenRevoked {
            observer,
            account: account_id.clone(),
        });
    }
    for observer in 0..5 {
        expected.push(Notification::EndBatchChanges { observer });
    }
    assert_eq!(expected, *log.borrow());
}

/// A token manager that records the accounts of its `cancel_requests_for_account`
/// calls, for the tests of the revoked-notified callback.
struct CancelRecordingManager {
    cancelled: Rc<RefCell<Vec<CoreAccountId>>>,
}

impl OAuth2AccessTokenManagerForService for CancelRecordingManager {
    type Request = ();
    type Consumer = ();
    type DiagnosticsObserver = ();
    type UrlLoaderFactory = ();

    fn start_request(&self, _: &CoreAccountId, _: &ScopeSet, _: ()) {}
    fn start_request_for_client(&self, _: &CoreAccountId, _: &str, _: &str, _: &ScopeSet, _: ()) {}
    fn start_request_with_context(&self, _: &CoreAccountId, _: (), _: &ScopeSet, _: ()) {}
    fn invalidate_access_token(&self, _: &CoreAccountId, _: &ScopeSet, _: &str) {}
    fn cancel_requests_for_account(
        &self,
        account_id: &CoreAccountId,
        error: GoogleServiceAuthError,
    ) {
        // `CreateAccountNotFound()` is the only error that the callback passes.
        assert!(error == GoogleServiceAuthError::create_account_not_found());
        self.cancelled.borrow_mut().push(account_id.clone());
    }
    fn clear_cache_for_account(&self, _: &CoreAccountId) {}
    fn add_diagnostics_observer(&self, _: Rc<RefCell<()>>) {}
    fn remove_diagnostics_observer(&self, _: &Rc<RefCell<()>>) {}
    fn set_max_authorization_token_fetch_retries_for_testing(&self, _: i32) {}
}

/// The revoked-notified callback of the delegate cancels the requests of the
/// account in the same call, as the C++ `OnRefreshTokenRevokedNotified` does.
/// The service is not told about it: the callback is wired by `new`.
#[test]
fn revoked_notified_callback_cancels_requests_at_once() {
    let cancelled = Rc::new(RefCell::new(Vec::new()));
    let manager_cancelled = Rc::clone(&cancelled);
    let delegate = FakeDelegate {
        desktop: true,
        ..FakeDelegate::default()
    };
    let mut service =
        ProfileOAuth2TokenService::new(make_prefs(), delegate, TaskQueue::default(), move || {
            CancelRecordingManager {
                cancelled: manager_cancelled,
            }
        });
    let account_id = CoreAccountId::from_gaia_id(&GaiaId::new("test_user".to_owned()));
    service.get_delegate_mut().update_credentials(
        &account_id,
        "refreshToken",
        SourceForRefreshTokenOperation::Unknown,
        &TokenBindingInfo::default(),
    );
    // Adding a token does not revoke it.
    assert!(cancelled.borrow().is_empty());

    // The revocation runs the callback inside the delegate call.
    service.revoke_credentials(&account_id, SourceForRefreshTokenOperation::Unknown);
    assert_eq!(vec![account_id.clone()], *cancelled.borrow());
}

/// After `OverrideAccessTokenManagerForTesting`, the callback cancels on the new
/// manager, and not on the old one, since the C++ callback reads `token_manager_`
/// each time it runs.
#[test]
fn revoked_notified_callback_follows_the_overridden_token_manager() {
    let old_cancelled = Rc::new(RefCell::new(Vec::new()));
    let new_cancelled = Rc::new(RefCell::new(Vec::new()));
    let manager_cancelled = Rc::clone(&old_cancelled);
    let delegate = FakeDelegate {
        desktop: true,
        ..FakeDelegate::default()
    };
    let mut service =
        ProfileOAuth2TokenService::new(make_prefs(), delegate, TaskQueue::default(), move || {
            CancelRecordingManager {
                cancelled: manager_cancelled,
            }
        });
    service.override_access_token_manager_for_testing(CancelRecordingManager {
        cancelled: Rc::clone(&new_cancelled),
    });
    let account_id = CoreAccountId::from_gaia_id(&GaiaId::new("test_user".to_owned()));
    service.get_delegate_mut().update_credentials(
        &account_id,
        "refreshToken",
        SourceForRefreshTokenOperation::Unknown,
        &TokenBindingInfo::default(),
    );
    service.revoke_credentials(&account_id, SourceForRefreshTokenOperation::Unknown);
    assert!(old_cancelled.borrow().is_empty());
    assert_eq!(vec![account_id.clone()], *new_cancelled.borrow());
}

/// The device ID is recreated when the credentials have loaded and there are no
/// accounts, unless `RecreateDeviceIdIfNeeded` is switched off. The ChromeOS build
/// switches it off, since the C++ code does nothing there.
#[test]
fn device_id_is_recreated_only_when_recreation_is_on() {
    for (enabled, recreated) in [(true, true), (false, false)] {
        let mut fx = Fixture::with_delegate_and_prefs(
            FakeDelegate {
                desktop: true,
                ..FakeDelegate::default()
            },
            make_prefs_with_device_id(),
        );
        fx.service.set_device_id_recreation_enabled(enabled);
        assert_eq!(fx.service.device_id_recreation_enabled(), enabled);
        let account = fx.account_id.clone();
        fx.service.load_credentials(&account);
        fx.service.on_refresh_tokens_loaded();
        let device_id = fx
            .service
            .user_prefs
            .get_string(GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID);
        assert_eq!(!device_id.is_empty(), recreated, "enabled: {enabled}");
    }
}

/// `ProfileOAuth2TokenServiceTest.InvalidateTokensForMultiloginDesktop`.
#[test]
fn invalidate_tokens_for_multilogin_desktop() {
    let mut fx = Fixture::new();
    let account_id = fx.account_id.clone();
    let account_id_2 = CoreAccountId::from_gaia_id(&GaiaId::new("account_id_2".to_owned()));
    let log = add_recording_observers(&mut fx, 1);

    let source = SourceForRefreshTokenOperation::DiceResponseHandlerSignin;
    fx.service.get_delegate_mut().update_credentials(
        &account_id,
        "refreshToken",
        source,
        &TokenBindingInfo::default(),
    );
    fx.service.get_delegate_mut().update_credentials(
        &account_id_2,
        "refreshToken2",
        source,
        &TokenBindingInfo::default(),
    );
    // Only the notifications of the invalidation are checked.
    log.borrow_mut().clear();

    let error = GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
        InvalidGaiaCredentialsReason::Unknown,
    );
    fx.service
        .invalidate_token_for_multilogin(&account_id, "refreshToken", &error);

    // The observer is told once, with the source of the operation: none.
    assert_eq!(
        vec![Notification::AuthErrorChanged {
            observer: 0,
            account: account_id.clone(),
            state: AuthErrorState::InvalidGaiaCredentials,
            error: error.clone(),
            source: SourceForRefreshTokenOperation::Unknown,
        }],
        *log.borrow()
    );
    // The refresh tokens of the failed account are in error, and the others are not.
    assert_eq!(
        AuthErrorState::InvalidGaiaCredentials,
        fx.service.get_auth_error(&account_id).state()
    );
    assert_eq!(
        AuthErrorState::None,
        fx.service.get_auth_error(&account_id_2).state()
    );
}

/// `ProfileOAuth2TokenServiceTest.InvalidateTokensForMultiloginMobile`: the base
/// delegate ignores the invalidation.
#[test]
fn invalidate_tokens_for_multilogin_mobile() {
    let mut fx = Fixture::with_delegate(FakeDelegate::default());
    let account_id = fx.account_id.clone();
    let account_id_2 = CoreAccountId::from_gaia_id(&GaiaId::new("account_id_2".to_owned()));
    let log = add_recording_observers(&mut fx, 1);

    fx.service.get_delegate_mut().update_credentials(
        &account_id,
        "refreshToken",
        SourceForRefreshTokenOperation::Unknown,
        &TokenBindingInfo::default(),
    );
    fx.service.get_delegate_mut().update_credentials(
        &account_id_2,
        "refreshToken2",
        SourceForRefreshTokenOperation::Unknown,
        &TokenBindingInfo::default(),
    );
    log.borrow_mut().clear();

    let error = GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
        InvalidGaiaCredentialsReason::Unknown,
    );
    fx.service
        .invalidate_token_for_multilogin(&account_id, "refreshToken", &error);

    // No `OnAuthErrorChanged()`, and no auth error for either account.
    assert!(log.borrow().is_empty());
    assert_eq!(
        AuthErrorState::None,
        fx.service.get_auth_error(&account_id).state()
    );
    assert_eq!(
        AuthErrorState::None,
        fx.service.get_auth_error(&account_id_2).state()
    );
}

/// The constructor of the C++ service observes its delegate
/// (`token_service_observation_.Observe(delegate_)`). The Rust constructor cannot
/// hand out a handle to the service, so the caller calls `observe_delegate` on
/// the service in an `Rc<RefCell<_>>`. The delegate then keeps a `Weak` handle to
/// that same service, and the handle can be upgraded and borrowed.
#[test]
fn service_is_registered_with_its_delegate_by_observe_delegate() {
    let service = Rc::new(RefCell::new(ProfileOAuth2TokenService::new(
        make_prefs(),
        FakeDelegate::default(),
        TaskQueue::default(),
        || NoTokenManager,
    )));
    assert!(service.borrow().get_delegate().service_observer.is_none());

    ProfileOAuth2TokenService::observe_delegate(&service);

    let strong = Rc::clone(&service) as Rc<RefCell<dyn ProfileOAuth2TokenServiceObserver>>;
    let expected = Rc::downgrade(&strong);
    let registered = service
        .borrow()
        .get_delegate()
        .service_observer
        .clone()
        .expect("the delegate holds the service as its observer");
    assert!(Weak::ptr_eq(&registered, &expected));
    let observer = registered.upgrade().expect("the service is alive");
    assert!(observer.try_borrow_mut().is_ok());
}

// ---------------------------------------------------------------------------
// Access token requests through the real `OAuth2AccessTokenManager`, with the
// test URL loader of `services/network/test/test_url_loader_factory.cc`.

use crate::oauth2_access_token_fetcher_impl::{
    FetcherConfig, OAuth2AccessTokenFetcherImpl, TokenLoadResult, TokenRequest, TokenUrlLoader,
};
use crate::oauth2_access_token_manager::{
    Consumer, Latencies, OAuth2AccessTokenConsumer, OAuth2AccessTokenFetcher,
    OAuth2AccessTokenManager, OAuth2AccessTokenManagerDelegate, RequestImpl, RequestParameters,
    TokenResponse,
};
use std::any::Any;
use std::cell::Cell;

/// The token endpoint of the tests. The fetcher and the fake loader both use it.
/// `GaiaUrls` needs a whole environment, which these tests do not use.
const TOKEN_URL: &str = "https://accounts.google.com/o/oauth2/token";

/// `GetValidTokenResponse(token, expiration)`.
fn get_valid_token_response(token: &str, expiration: i64) -> String {
    format!(
        "{{\n  \"access_token\": \"{token}\",\n  \"expires_in\": {expiration},\n  \"token_type\": \"Bearer\"\n}}\n"
    )
}

fn scope_set(items: &[&str]) -> ScopeSet {
    items.iter().map(|item| (*item).to_owned()).collect()
}

/// A canned answer of the fake loader.
#[derive(Clone)]
struct FakeResponse {
    body: Vec<u8>,
    status: i32,
}

/// The callback of one request, which is taken out when the request is answered
/// or cancelled.
type LoadSlot = Rc<RefCell<Option<Box<dyn FnOnce(TokenLoadResult)>>>>;

/// A request that waits for an answer.
struct PendingLoad {
    url: String,
    slot: LoadSlot,
}

/// The handle of one request in the fake loader. Dropping it cancels the request.
struct FakeLoadHandle {
    slot: LoadSlot,
}

impl Drop for FakeLoadHandle {
    fn drop(&mut self) {
        // Drop the callback after the borrow ends.
        let callback = self.slot.borrow_mut().take();
        drop(callback);
    }
}

/// `network::TestURLLoaderFactory`: a request gets the canned answer of its URL at
/// once, and otherwise waits until a response is added for its URL. Answers are
/// delivered on the task queue, as the mojo pipes of the C++ code deliver them.
struct TestUrlLoaderFactory {
    queue: TaskQueue,
    responses: RefCell<BTreeMap<String, FakeResponse>>,
    pending: RefCell<Vec<PendingLoad>>,
}

impl TestUrlLoaderFactory {
    fn new(queue: TaskQueue) -> Self {
        TestUrlLoaderFactory {
            queue,
            responses: RefCell::new(BTreeMap::new()),
            pending: RefCell::new(Vec::new()),
        }
    }

    /// `AddResponse(url, content, status)`: the answer of `url` from now on. The
    /// requests that wait for `url` get it.
    fn add_response(&self, url: &str, body: &str, status: i32) {
        let response = FakeResponse {
            body: body.as_bytes().to_vec(),
            status,
        };
        self.responses
            .borrow_mut()
            .insert(url.to_owned(), response.clone());
        let mut answered = Vec::new();
        {
            let mut pending = self.pending.borrow_mut();
            pending.retain(|load| load.slot.borrow().is_some());
            let mut index = 0;
            while index < pending.len() {
                if pending[index].url == url {
                    answered.push(pending.remove(index).slot);
                } else {
                    index += 1;
                }
            }
        }
        for slot in answered {
            self.answer_later(slot, response.clone());
        }
    }

    /// `ClearResponses()`.
    fn clear_responses(&self) {
        self.responses.borrow_mut().clear();
    }

    /// `NumPending()`: the requests that wait and are not cancelled.
    fn num_pending(&self) -> usize {
        self.pending
            .borrow()
            .iter()
            .filter(|load| load.slot.borrow().is_some())
            .count()
    }

    /// `SimulateResponseForPendingRequest(url, ..., kMostRecentMatch)`: answers the
    /// most recent waiting request for `url`, and runs the answer. Returns false
    /// when no request waits for `url`.
    fn simulate_response_for_pending_request(&self, url: &str, body: &str, status: i32) -> bool {
        let slot = {
            let mut pending = self.pending.borrow_mut();
            pending.retain(|load| load.slot.borrow().is_some());
            let index = pending.iter().rposition(|load| load.url == url);
            index.map(|index| pending.remove(index).slot)
        };
        let Some(slot) = slot else {
            return false;
        };
        self.answer_later(
            slot,
            FakeResponse {
                body: body.as_bytes().to_vec(),
                status,
            },
        );
        self.queue.run_until_idle();
        true
    }

    /// Posts the answer, so that it arrives after the caller returns.
    fn answer_later(&self, slot: LoadSlot, response: FakeResponse) {
        self.queue.post(move || {
            let callback = slot.borrow_mut().take();
            if let Some(callback) = callback {
                callback(TokenLoadResult {
                    net_error: 0,
                    response_code: Some(response.status),
                    body: Some(response.body),
                });
            }
        });
    }
}

impl TokenUrlLoader for Rc<TestUrlLoaderFactory> {
    fn download_to_string(
        &self,
        request: TokenRequest,
        on_done: Box<dyn FnOnce(TokenLoadResult)>,
    ) -> Box<dyn Any> {
        let slot: LoadSlot = Rc::new(RefCell::new(Some(on_done)));
        let response = self.responses.borrow().get(&request.url).cloned();
        match response {
            Some(response) => self.answer_later(Rc::clone(&slot), response),
            None => self.pending.borrow_mut().push(PendingLoad {
                url: request.url,
                slot: Rc::clone(&slot),
            }),
        }
        Box::new(FakeLoadHandle { slot })
    }
}

/// The fetcher of a refused request, which fails at once, as the C++
/// `OAuth2AccessTokenFetcherImmediateError` does.
struct ImmediateErrorFetcher {
    queue: TaskQueue,
    consumer: Rc<dyn OAuth2AccessTokenConsumer>,
    error: GoogleServiceAuthError,
    alive: Rc<Cell<bool>>,
}

impl Drop for ImmediateErrorFetcher {
    fn drop(&mut self) {
        self.alive.set(false);
    }
}

impl OAuth2AccessTokenFetcher for ImmediateErrorFetcher {
    fn start(&self, _client_id: &str, _client_secret: &str, _scopes: &[String]) {
        let consumer = Rc::clone(&self.consumer);
        let error = self.error.clone();
        let alive = Rc::clone(&self.alive);
        self.queue.post(move || {
            if alive.get() {
                consumer.on_get_token_failure(&error);
            }
        });
    }

    fn cancel_request(&self) {}

    fn get_latencies(&self) -> Latencies {
        Latencies::default()
    }
}

/// The delegate of the access token manager. It reads the refresh tokens and the
/// auth errors of the fake delegate of the service, which share them.
struct TokenManagerDelegate {
    queue: TaskQueue,
    loader: Rc<TestUrlLoaderFactory>,
    refresh_tokens: Rc<RefCell<BTreeMap<CoreAccountId, String>>>,
    auth_errors: Rc<RefCell<BTreeMap<CoreAccountId, GoogleServiceAuthError>>>,
    /// The Desktop fake: a persistent auth error fails the fetch at once.
    desktop: bool,
    /// The service, which is the `OAuth2AccessTokenManager::Delegate` of the C++
    /// code. It is set once the service exists.
    service: Rc<RefCell<Weak<RefCell<TokenService>>>>,
}

impl OAuth2AccessTokenManagerDelegate for TokenManagerDelegate {
    type UrlLoaderFactory = Rc<TestUrlLoaderFactory>;

    fn create_access_token_fetcher(
        &self,
        account_id: &CoreAccountId,
        _url_loader_factory: Option<Rc<TestUrlLoaderFactory>>,
        consumer: Rc<dyn OAuth2AccessTokenConsumer>,
        _token_binding_challenge: &str,
    ) -> Box<dyn OAuth2AccessTokenFetcher> {
        let auth_error = self
            .auth_errors
            .borrow()
            .get(account_id)
            .cloned()
            .unwrap_or_else(GoogleServiceAuthError::auth_error_none);
        if self.desktop && auth_error.is_persistent_error() {
            return Box::new(ImmediateErrorFetcher {
                queue: self.queue.clone(),
                consumer,
                error: auth_error,
                alive: Rc::new(Cell::new(true)),
            });
        }
        let refresh_token = self
            .refresh_tokens
            .borrow()
            .get(account_id)
            .cloned()
            .unwrap_or_default();
        let loader: Rc<dyn TokenUrlLoader> = Rc::new(Rc::clone(&self.loader));
        Box::new(OAuth2AccessTokenFetcherImpl::new(
            FetcherConfig {
                token_url: TOKEN_URL.to_owned(),
                gaia_histograms: true,
                chromeos_rapt_errors: false,
            },
            self.queue.clone(),
            consumer,
            loader,
            &refresh_token,
            "",
        ))
    }

    fn has_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        self.refresh_tokens.borrow().contains_key(account_id)
    }

    fn get_url_loader_factory(&self) -> Option<Rc<TestUrlLoaderFactory>> {
        Some(Rc::clone(&self.loader))
    }

    /// `OnAccessTokenFetched`: the service updates the auth error of the account,
    /// and fixes it if it can. The fix runs once the service call has returned.
    ///
    /// The manager also reports the requests that a service call cancels, such as
    /// the revocation of the refresh token. The caller holds the service then, so
    /// the report is not forwarded: the test harness cannot borrow the service
    /// twice. The tests that cancel requests do not depend on the auth error of
    /// those cancellations.
    fn on_access_token_fetched(&self, account_id: &CoreAccountId, error: &GoogleServiceAuthError) {
        let Some(service) = self.service.borrow().upgrade() else {
            return;
        };
        let Ok(mut service_ref) = service.try_borrow_mut() else {
            return;
        };
        service_ref.on_access_token_fetched(account_id, error);
        let fix = service_ref.get_delegate_mut().take_fix_to_run();
        drop(service_ref);
        if let Some(fix) = fix {
            fix();
        }
    }
}

/// `TestingOAuth2AccessTokenManagerConsumer`: counts the results.
#[derive(Default)]
struct TestingConsumer {
    successes: Cell<i32>,
    errors: Cell<i32>,
    last_token: RefCell<String>,
}

impl Consumer for TestingConsumer {
    fn id(&self) -> String {
        "test".to_owned()
    }

    fn on_get_token_success(&self, _request: &RequestImpl, token_response: &TokenResponse) {
        *self.last_token.borrow_mut() = token_response.access_token.clone();
        self.successes.set(self.successes.get() + 1);
    }

    fn on_get_token_failure(&self, _request: &RequestImpl, _error: &GoogleServiceAuthError) {
        self.errors.set(self.errors.get() + 1);
    }
}

/// The service with the real access token manager.
type TokenService =
    ProfileOAuth2TokenService<FakeDelegate, OAuth2AccessTokenManager<TokenManagerDelegate>>;

/// The fixture of the tests that send access token requests.
struct FetchFixture {
    queue: TaskQueue,
    loader: Rc<TestUrlLoaderFactory>,
    service: Rc<RefCell<TokenService>>,
    consumer: Rc<TestingConsumer>,
    account_id: CoreAccountId,
}

impl FetchFixture {
    fn new() -> Self {
        Self::with_delegate(FakeDelegate::default())
    }

    fn with_delegate(delegate: FakeDelegate) -> Self {
        let queue = TaskQueue::default();
        let loader = Rc::new(TestUrlLoaderFactory::new(queue.clone()));
        let refresh_tokens = Rc::clone(&delegate.refresh_tokens);
        let auth_errors = Rc::clone(&delegate.auth_errors);
        let desktop = delegate.desktop;
        let manager_queue = queue.clone();
        let manager_loader = Rc::clone(&loader);
        let task_queue = queue.clone();
        let service_slot: Rc<RefCell<Weak<RefCell<TokenService>>>> =
            Rc::new(RefCell::new(Weak::new()));
        let manager_service = Rc::clone(&service_slot);
        let service =
            ProfileOAuth2TokenService::new(make_prefs(), delegate, queue.clone(), move || {
                OAuth2AccessTokenManager::new(
                    TokenManagerDelegate {
                        queue: manager_queue,
                        loader: manager_loader,
                        refresh_tokens,
                        auth_errors,
                        desktop,
                        service: manager_service,
                    },
                    task_queue,
                    "test_client_id",
                    "test_client_secret",
                )
            });
        let service = Rc::new(RefCell::new(service));
        *service_slot.borrow_mut() = Rc::downgrade(&service);
        FetchFixture {
            queue,
            loader,
            service,
            consumer: Rc::new(TestingConsumer::default()),
            account_id: CoreAccountId::from_gaia_id(&GaiaId::new("test_user".to_owned())),
        }
    }

    /// `StartRequest(account, scopes, &consumer_)`.
    fn start(&self, scopes: &ScopeSet) -> RequestImpl {
        let consumer: Rc<dyn Consumer> = self.consumer.clone();
        self.service
            .borrow()
            .start_request(&self.account_id, scopes, consumer)
    }

    /// `UpdateCredentials(account, token)` on the delegate.
    fn update_credentials(&self, token: &str) {
        self.service
            .borrow_mut()
            .get_delegate_mut()
            .update_credentials(
                &self.account_id,
                token,
                SourceForRefreshTokenOperation::Unknown,
                &TokenBindingInfo::default(),
            );
    }

    /// `SimulateOAuthTokenResponse(body, status)`.
    fn simulate_oauth_token_response(&self, body: &str, status: i32) {
        self.loader.add_response(TOKEN_URL, body, status);
    }

    fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }
}

/// `ProfileOAuth2TokenServiceTest.NoOAuth2RefreshToken`: without a refresh token,
/// the request fails.
#[test]
fn no_oauth2_refresh_token() {
    let fx = FetchFixture::new();
    let _request = fx.start(&ScopeSet::new());
    fx.run_until_idle();
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(1, fx.consumer.errors.get());
}

/// `ProfileOAuth2TokenServiceTest.FailureShouldNotRetry`.
#[test]
fn failure_should_not_retry() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");
    let _request = fx.start(&ScopeSet::new());
    assert_eq!(0, fx.consumer.successes.get());
    fx.simulate_oauth_token_response("", 401);
    fx.run_until_idle();
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(1, fx.consumer.errors.get());
    assert_eq!(0, fx.loader.num_pending());
}

/// `ProfileOAuth2TokenServiceTest.SuccessWithoutCaching`.
#[test]
fn success_without_caching() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");
    let _request = fx.start(&ScopeSet::new());
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    fx.simulate_oauth_token_response(&get_valid_token_response("token", 3600), 200);
    fx.run_until_idle();
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token", *fx.consumer.last_token.borrow());
}

/// `ProfileOAuth2TokenServiceTest.SuccessWithCaching`: the same scopes in another
/// order get the cached token, and other scopes get a new one.
#[test]
fn success_with_caching() {
    let fx = FetchFixture::new();
    let scopes1 = scope_set(&["s1", "s2"]);
    let scopes1_same = scope_set(&["s2", "s1"]);
    let scopes2 = scope_set(&["s3"]);
    fx.update_credentials("refreshToken");

    // First request.
    fx.simulate_oauth_token_response(&get_valid_token_response("token", 3600), 200);
    let _request = fx.start(&scopes1);
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    fx.run_until_idle();
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token", *fx.consumer.last_token.borrow());

    // Second request to the same set of scopes returns the same token without a
    // network request.
    let _request2 = fx.start(&scopes1_same);
    fx.run_until_idle();
    assert_eq!(2, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token", *fx.consumer.last_token.borrow());

    // Third request to a new set of scopes returns another token.
    fx.simulate_oauth_token_response(&get_valid_token_response("token2", 3600), 200);
    let _request3 = fx.start(&scopes2);
    assert_eq!(2, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    fx.run_until_idle();
    assert_eq!(3, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token2", *fx.consumer.last_token.borrow());
}

/// `ProfileOAuth2TokenServiceTest.SuccessAndExpirationAndFailure`: a token that
/// expires at once is fetched again, and that fetch fails.
#[test]
fn success_and_expiration_and_failure() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");

    // First request.
    fx.simulate_oauth_token_response(&get_valid_token_response("token", 0), 200);
    let _request = fx.start(&ScopeSet::new());
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    fx.run_until_idle();
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token", *fx.consumer.last_token.borrow());

    // The second request goes to the network, since the token has expired.
    fx.simulate_oauth_token_response("", 401);
    let _request2 = fx.start(&ScopeSet::new());
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    fx.run_until_idle();
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(1, fx.consumer.errors.get());
}

/// `ProfileOAuth2TokenServiceTest.SuccessAndExpirationAndSuccess`.
#[test]
fn success_and_expiration_and_success() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");

    // First request.
    fx.simulate_oauth_token_response(&get_valid_token_response("token", 0), 200);
    let _request = fx.start(&ScopeSet::new());
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    fx.run_until_idle();
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token", *fx.consumer.last_token.borrow());

    // The second request goes to the network, since the token has expired.
    fx.simulate_oauth_token_response(&get_valid_token_response("another token", 0), 200);
    let _request2 = fx.start(&ScopeSet::new());
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    fx.run_until_idle();
    assert_eq!(2, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("another token", *fx.consumer.last_token.borrow());
}

/// `ProfileOAuth2TokenServiceTest.RequestDeletedBeforeCompletion`: a request that
/// is deleted while it waits is cancelled, and its answer is not delivered.
#[test]
fn request_deleted_before_completion() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");
    let request = fx.start(&ScopeSet::new());
    fx.run_until_idle();
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!(1, fx.loader.num_pending());
    drop(request);
    fx.simulate_oauth_token_response(&get_valid_token_response("token", 3600), 200);
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
}

/// `ProfileOAuth2TokenServiceTest.RequestDeletedAfterCompletion`: deleting a
/// finished request changes nothing.
#[test]
fn request_deleted_after_completion() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");
    fx.simulate_oauth_token_response(&get_valid_token_response("token", 3600), 200);
    let request = fx.start(&ScopeSet::new());
    fx.run_until_idle();
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token", *fx.consumer.last_token.borrow());
    drop(request);
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token", *fx.consumer.last_token.borrow());
}

/// `ProfileOAuth2TokenServiceTest.MultipleRequestsForTheSameScopesWithOneDeleted`:
/// the second request gets the answer of the shared fetch after the first one is
/// deleted.
#[test]
fn multiple_requests_for_the_same_scopes_with_one_deleted() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");
    let request = fx.start(&ScopeSet::new());
    fx.run_until_idle();
    let _request2 = fx.start(&ScopeSet::new());
    fx.run_until_idle();
    drop(request);
    fx.simulate_oauth_token_response(&get_valid_token_response("token", 3600), 200);
    fx.run_until_idle();
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
}

/// `ProfileOAuth2TokenServiceTest.ClearedRefreshTokenFailsSubsequentRequests`.
#[test]
fn cleared_refresh_token_fails_subsequent_requests() {
    // We have a valid refresh token; the first request is successful.
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");
    let request = fx.start(&ScopeSet::new());
    fx.simulate_oauth_token_response(&get_valid_token_response("token", 3600), 200);
    fx.run_until_idle();
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token", *fx.consumer.last_token.borrow());
    drop(request);

    // The refresh token is no longer available, so the next request fails.
    fx.update_credentials("");
    let _request2 = fx.start(&ScopeSet::new());
    fx.run_until_idle();
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(1, fx.consumer.errors.get());
}

/// `ProfileOAuth2TokenServiceTest.ChangedRefreshTokenCancelsInFlightRequests`.
///
/// The C++ delegate notifies the service of the change from inside
/// `UpdateCredentials`. The fake delegate here has no observer, so the test passes
/// the notification to the service itself, after the update.
#[test]
fn changed_refresh_token_cancels_in_flight_requests() {
    let fx = FetchFixture::new();
    fx.update_credentials("first refreshToken");
    let scopes = scope_set(&["s1", "s2", "s3", "s4"]);
    let request = fx.start(&scopes);
    fx.run_until_idle();
    assert_eq!(1, fx.loader.num_pending());

    // The request is still pending when the refresh token changes.
    fx.update_credentials("second refreshToken");
    fx.service
        .borrow_mut()
        .on_refresh_token_available(&fx.account_id);
    // The change cancels the request with an error, and no request waits any more.
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(1, fx.consumer.errors.get());
    assert_eq!(0, fx.loader.num_pending());
    drop(request);

    // A request started after the change can complete.
    let consumer2 = Rc::new(TestingConsumer::default());
    let consumer2_dyn: Rc<dyn Consumer> = consumer2.clone();
    let _request2 =
        fx.service
            .borrow()
            .start_request(&fx.account_id, &ScopeSet::new(), consumer2_dyn);
    fx.run_until_idle();
    assert!(fx.loader.simulate_response_for_pending_request(
        TOKEN_URL,
        &get_valid_token_response("second token", 3600),
        200
    ));
    assert_eq!(1, consumer2.successes.get());
    assert_eq!(0, consumer2.errors.get());
    assert_eq!("second token", *consumer2.last_token.borrow());
}

/// `ProfileOAuth2TokenServiceTest.ServiceShutDownBeforeFetchComplete`: destroying
/// the service cancels the fetches in flight.
#[test]
fn service_shut_down_before_fetch_complete() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");
    let request = fx.start(&ScopeSet::new());
    fx.run_until_idle();
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    let FetchFixture {
        service, consumer, ..
    } = fx;
    // The destructor cancels all in-flight fetchers.
    drop(service);
    assert_eq!(0, consumer.successes.get());
    assert_eq!(1, consumer.errors.get());
    drop(request);
}

/// `ProfileOAuth2TokenServiceTest.RetryingConsumer`: a consumer that starts a new
/// request on failure gets two failures, and the third one is not counted.
#[test]
fn retrying_consumer() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");
    let consumer = Rc::new_cyclic(|me| RetryingConsumer {
        me: me.clone(),
        service: Rc::clone(&fx.service),
        account_id: fx.account_id.clone(),
        retry_counter: Cell::new(2),
        successes: Cell::new(0),
        errors: Cell::new(0),
        request: RefCell::new(None),
    });
    let consumer_dyn: Rc<dyn Consumer> = consumer.clone();
    let _request =
        fx.service
            .borrow()
            .start_request(&fx.account_id, &ScopeSet::new(), consumer_dyn);
    assert_eq!(0, consumer.successes.get());
    assert_eq!(0, consumer.errors.get());
    fx.simulate_oauth_token_response("", 401);
    fx.run_until_idle();
    assert_eq!(0, consumer.successes.get());
    assert_eq!(2, consumer.errors.get());
}

/// `RetryingConsumer` of the C++ test: a consumer that starts another request when
/// its request fails, up to a number of retries.
struct RetryingConsumer {
    me: Weak<RetryingConsumer>,
    service: Rc<RefCell<TokenService>>,
    account_id: CoreAccountId,
    retry_counter: Cell<i32>,
    successes: Cell<i32>,
    errors: Cell<i32>,
    /// The request that the last retry started. The consumer keeps it, as the C++
    /// test keeps `request_`.
    request: RefCell<Option<RequestImpl>>,
}

impl Consumer for RetryingConsumer {
    fn id(&self) -> String {
        "test".to_owned()
    }

    fn on_get_token_success(&self, _request: &RequestImpl, _token_response: &TokenResponse) {
        self.successes.set(self.successes.get() + 1);
    }

    fn on_get_token_failure(&self, _request: &RequestImpl, _error: &GoogleServiceAuthError) {
        if self.retry_counter.get() <= 0 {
            return;
        }
        self.retry_counter.set(self.retry_counter.get() - 1);
        self.errors.set(self.errors.get() + 1);
        let me: Rc<RetryingConsumer> = self.me.upgrade().expect("the consumer is alive");
        let me: Rc<dyn Consumer> = me;
        let request = self
            .service
            .borrow()
            .start_request(&self.account_id, &ScopeSet::new(), me);
        *self.request.borrow_mut() = Some(request);
    }
}

/// `ProfileOAuth2TokenServiceTest.InvalidateToken`: after the token is
/// invalidated, the next request fetches a new one.
#[test]
fn invalidate_token() {
    let fx = FetchFixture::new();
    let scopes = ScopeSet::new();
    fx.update_credentials("refreshToken");

    // First request.
    let _request = fx.start(&scopes);
    fx.run_until_idle();
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    fx.simulate_oauth_token_response(&get_valid_token_response("token", 3600), 200);
    fx.run_until_idle();
    assert_eq!(1, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token", *fx.consumer.last_token.borrow());

    // Second request returns the same token without a network request.
    let _request2 = fx.start(&scopes);
    fx.run_until_idle();
    assert_eq!(2, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token", *fx.consumer.last_token.borrow());

    // Clear the response, so that the next request waits for a new one.
    fx.loader.clear_responses();
    let token = fx.consumer.last_token.borrow().clone();
    fx.service
        .borrow()
        .invalidate_access_token(&fx.account_id, &scopes, &token);
    let _request3 = fx.start(&scopes);
    fx.run_until_idle();
    assert_eq!(2, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    fx.simulate_oauth_token_response(&get_valid_token_response("token2", 3600), 200);
    fx.run_until_idle();
    assert_eq!(3, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    assert_eq!("token2", *fx.consumer.last_token.borrow());
}

/// `ProfileOAuth2TokenServiceTest.SameScopesRequestedForDifferentClients`: the
/// requests of one client are counted apart from those of another client.
#[test]
fn same_scopes_requested_for_different_clients() {
    let fx = FetchFixture::new();
    let scopes = scope_set(&["scope1", "scope2"]);
    fx.update_credentials("refreshToken");
    let _request1 = fx.service.borrow().start_request_for_client(
        &fx.account_id,
        "client1",
        "secret1",
        &scopes,
        fx.consumer.clone(),
    );
    let _request2 = fx.service.borrow().start_request_for_client(
        &fx.account_id,
        "client2",
        "secret2",
        &scopes,
        fx.consumer.clone(),
    );
    // A request that duplicates the first one.
    let _request3 = fx.service.borrow().start_request_for_client(
        &fx.account_id,
        "client1",
        "secret1",
        &scopes,
        fx.consumer.clone(),
    );
    fx.run_until_idle();
    let service = fx.service.borrow();
    let manager = service
        .get_access_token_manager()
        .expect("the token manager is present");
    assert_eq!(
        2,
        manager.get_num_pending_requests_for_testing("client1", &fx.account_id, &scopes)
    );
    assert_eq!(
        1,
        manager.get_num_pending_requests_for_testing("client2", &fx.account_id, &scopes)
    );
}

/// `ProfileOAuth2TokenServiceTest.RequestParametersOrderTest`: the order of the
/// request parameters is by client, then account, then scopes.
#[test]
fn request_parameters_order_test() {
    let set0 = ScopeSet::new();
    let set1 = scope_set(&["1"]);
    let account0 = CoreAccountId::from_gaia_id(&GaiaId::new("0".to_owned()));
    let account1 = CoreAccountId::from_gaia_id(&GaiaId::new("1".to_owned()));
    let params = [
        RequestParameters::new("0", &account0, &set0),
        RequestParameters::new("0", &account0, &set1),
        RequestParameters::new("0", &account1, &set0),
        RequestParameters::new("0", &account1, &set1),
        RequestParameters::new("1", &account0, &set0),
        RequestParameters::new("1", &account0, &set1),
        RequestParameters::new("1", &account1, &set0),
        RequestParameters::new("1", &account1, &set1),
    ];
    for i in 0..params.len() {
        for j in 0..params.len() {
            if i == j {
                assert!(!(params[i] < params[j]), "i={i}, j={j}");
                assert!(!(params[j] < params[i]), "i={i}, j={j}");
            } else if i < j {
                assert!(params[i] < params[j], "i={i}, j={j}");
                assert!(!(params[j] < params[i]), "i={i}, j={j}");
            } else {
                assert!(params[j] < params[i], "i={i}, j={j}");
                assert!(!(params[i] < params[j]), "i={i}, j={j}");
            }
        }
    }
}

/// The result of a multilogin request: the token response, or the error.
type MultiloginResult = Option<Result<OAuthMultiloginTokenResponse, GoogleServiceAuthError>>;

/// A multilogin request of the tests with the real access token manager. Its
/// access token request reports to `result`, as the C++ request does when it is
/// its own consumer.
struct FetchMultiloginRequest {
    account_id: CoreAccountId,
    result: Rc<RefCell<MultiloginResult>>,
    access_token_request: Option<RequestImpl>,
}

/// The consumer of the access token request of a multilogin request.
struct MultiloginTokenConsumer {
    result: Rc<RefCell<MultiloginResult>>,
}

impl Consumer for MultiloginTokenConsumer {
    fn id(&self) -> String {
        "multilogin".to_owned()
    }

    fn on_get_token_success(&self, _request: &RequestImpl, token_response: &TokenResponse) {
        *self.result.borrow_mut() = Some(Ok(OAuthMultiloginTokenResponse::from_oauth_token(
            token_response.access_token.clone(),
        )));
    }

    fn on_get_token_failure(&self, _request: &RequestImpl, error: &GoogleServiceAuthError) {
        *self.result.borrow_mut() = Some(Err(error.clone()));
    }
}

impl OAuthMultiloginTokenRequest<OAuth2AccessTokenManager<TokenManagerDelegate>>
    for FetchMultiloginRequest
{
    fn account_id(&self) -> &CoreAccountId {
        &self.account_id
    }

    fn start_access_token_request(
        &mut self,
        token_manager: &OAuth2AccessTokenManager<TokenManagerDelegate>,
        scopes: ScopeSet,
    ) {
        let consumer: Rc<dyn Consumer> = Rc::new(MultiloginTokenConsumer {
            result: Rc::clone(&self.result),
        });
        self.access_token_request =
            Some(token_manager.start_request(&self.account_id, &scopes, consumer));
    }

    fn invoke_callback_with_result(
        &mut self,
        result: Result<OAuthMultiloginTokenResponse, GoogleServiceAuthError>,
    ) {
        *self.result.borrow_mut() = Some(result);
    }
}

impl FetchFixture {
    /// `StartRequestForMultilogin(request, challenge, key)`. The request is
    /// returned, since dropping it cancels its access token request. The result
    /// is not there until the queue runs.
    fn start_multilogin(
        &self,
        account_id: &CoreAccountId,
        challenge: &str,
        ephemeral_public_key: &str,
    ) -> (
        Rc<RefCell<FetchMultiloginRequest>>,
        Rc<RefCell<MultiloginResult>>,
    ) {
        let result = Rc::new(RefCell::new(None));
        let request = Rc::new(RefCell::new(FetchMultiloginRequest {
            account_id: account_id.clone(),
            result: Rc::clone(&result),
            access_token_request: None,
        }));
        self.service.borrow_mut().start_request_for_multilogin(
            &request,
            challenge,
            ephemeral_public_key,
        );
        assert!(result.borrow().is_none());
        (request, result)
    }
}

/// `ProfileOAuth2TokenServiceTest.StartRequestForMultiloginDesktop`, second and
/// third blocks: an account with an auth error gets that error, and an unknown
/// account gets `CreateAccountNotFound`.
#[test]
fn start_request_for_multilogin_desktop_auth_error_and_unknown_account() {
    let fx = FetchFixture::with_delegate(FakeDelegate {
        desktop: true,
        ..FakeDelegate::default()
    });
    let account_id_2 = CoreAccountId::from_gaia_id(&GaiaId::new("account_id_2".to_owned()));
    fx.service
        .borrow_mut()
        .get_delegate_mut()
        .update_credentials(
            &account_id_2,
            "refreshToken",
            SourceForRefreshTokenOperation::Unknown,
            &TokenBindingInfo::default(),
        );
    fx.service
        .borrow_mut()
        .get_delegate_mut()
        .update_auth_error(
            &account_id_2,
            &GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
                InvalidGaiaCredentialsReason::Unknown,
            ),
        );

    let (_request2, result2) = fx.start_multilogin(&account_id_2, "", "");
    fx.run_until_idle();
    assert_eq!(
        Some(Err(
            GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
                InvalidGaiaCredentialsReason::Unknown
            )
        )),
        *result2.borrow()
    );

    let unknown = CoreAccountId::from_gaia_id(&GaiaId::new("unknown_account".to_owned()));
    let (_request3, result3) = fx.start_multilogin(&unknown, "", "");
    fx.run_until_idle();
    assert_eq!(
        Some(Err(GoogleServiceAuthError::create_account_not_found())),
        *result3.borrow()
    );
}

/// `ProfileOAuth2TokenServiceTest.StartRequestForMultiloginBoundTokenWithAuthError`:
/// a bound token with an auth error gets that error, and no assertion.
#[test]
fn start_request_for_multilogin_bound_token_with_auth_error() {
    let fx = FetchFixture::with_delegate(FakeDelegate {
        desktop: true,
        ..FakeDelegate::default()
    });
    let account_id = fx.account_id.clone();
    fx.service
        .borrow_mut()
        .get_delegate_mut()
        .update_credentials(
            &account_id,
            "refreshToken",
            SourceForRefreshTokenOperation::Unknown,
            &TokenBindingInfo::new(vec![2, 3, 4], false),
        );
    fx.service
        .borrow_mut()
        .get_delegate_mut()
        .update_auth_error(
            &account_id,
            &GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
                InvalidGaiaCredentialsReason::Unknown,
            ),
        );
    let (_request, result) = fx.start_multilogin(&account_id, "challenge", "ephemeral_pubkey");
    fx.run_until_idle();
    assert_eq!(
        Some(Err(
            GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
                InvalidGaiaCredentialsReason::Unknown
            )
        )),
        *result.borrow()
    );
}

/// `ProfileOAuth2TokenServiceTest.StartRequestForMultiloginMobile`: without a
/// refresh token from the delegate, the request asks the token endpoint for an
/// access token, which is the answer.
#[test]
fn start_request_for_multilogin_mobile() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");
    let (_request, result) = fx.start_multilogin(&fx.account_id.clone(), "", "");
    fx.simulate_oauth_token_response(&get_valid_token_response("second token", 3600), 200);
    fx.run_until_idle();
    let borrowed = result.borrow();
    match &*borrowed {
        Some(Ok(response)) => assert_eq!(response.oauth_token(), "second token"),
        _ => panic!("expected the token"),
    }
}

/// The consumer of a request that records its failure in the log of the observers,
/// so that the order of the notifications can be checked.
struct LoggingConsumer {
    log: Rc<RefCell<Vec<Notification>>>,
}

impl Consumer for LoggingConsumer {
    fn id(&self) -> String {
        "logging".to_owned()
    }

    fn on_get_token_success(&self, _request: &RequestImpl, _token_response: &TokenResponse) {}

    fn on_get_token_failure(&self, _request: &RequestImpl, error: &GoogleServiceAuthError) {
        self.log.borrow_mut().push(Notification::RequestFailed {
            error: error.clone(),
        });
    }
}

/// `ProfileOAuth2TokenServiceTest.NotificationOrderOnRefreshTokenRevoked`, with
/// the consumer part: the observers are told of the revocation, then the ongoing
/// request fails with `CreateAccountNotFound`, then the batch ends.
#[test]
fn notification_order_on_refresh_token_revoked_consumer() {
    let fx = FetchFixture::new();
    fx.update_credentials("first refreshToken");
    let log = Rc::new(RefCell::new(Vec::new()));
    for id in 0..5 {
        let observer: Rc<RefCell<dyn ProfileOAuth2TokenServiceObserver>> =
            Rc::new(RefCell::new(RecordingObserver {
                id,
                log: Rc::clone(&log),
            }));
        fx.service.borrow_mut().add_observer(observer);
    }
    let consumer: Rc<dyn Consumer> = Rc::new(LoggingConsumer {
        log: Rc::clone(&log),
    });
    let _request =
        fx.service
            .borrow()
            .start_request(&fx.account_id, &scope_set(&["s1", "s2"]), consumer);

    // `OnAuthErrorChanged()` is not called when the refresh token is revoked.
    fx.service
        .borrow_mut()
        .revoke_credentials(&fx.account_id, SourceForRefreshTokenOperation::Unknown);

    let mut expected = Vec::new();
    for observer in 0..5 {
        expected.push(Notification::RefreshTokenRevoked {
            observer,
            account: fx.account_id.clone(),
        });
    }
    expected.push(Notification::RequestFailed {
        error: GoogleServiceAuthError::create_account_not_found(),
    });
    for observer in 0..5 {
        expected.push(Notification::EndBatchChanges { observer });
    }
    assert_eq!(expected, *log.borrow());
}

/// `ProfileOAuth2TokenServiceTest.FixAccountErrorIfPossible`: a persistent error
/// of a fetch gives the auth error to the observers, then the fix runs and the
/// observers are told that the error is gone. The request fails once.
#[test]
fn fix_account_error_if_possible() {
    let fx = FetchFixture::new();
    fx.update_credentials("refreshToken");
    let weak = Rc::downgrade(&fx.service);
    let account = fx.account_id.clone();
    let fix: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(service) = weak.upgrade() {
            service.borrow_mut().get_delegate_mut().update_credentials(
                &account,
                "validRefreshToken",
                SourceForRefreshTokenOperation::Unknown,
                &TokenBindingInfo::default(),
            );
        }
    });
    fx.service.borrow_mut().get_delegate_mut().fix_request = Some(fix);
    let log = Rc::new(RefCell::new(Vec::new()));
    for id in 0..1 {
        let observer: Rc<RefCell<dyn ProfileOAuth2TokenServiceObserver>> =
            Rc::new(RefCell::new(RecordingObserver {
                id,
                log: Rc::clone(&log),
            }));
        fx.service.borrow_mut().add_observer(observer);
    }

    let _request = fx.start(&ScopeSet::new());
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(0, fx.consumer.errors.get());
    fx.simulate_oauth_token_response("", 401);
    fx.run_until_idle();
    assert_eq!(0, fx.consumer.successes.get());
    assert_eq!(1, fx.consumer.errors.get());

    // The observers get the service error, then the cleared error. The whole
    // error is compared, as the C++ test compares `FromServiceError("")`.
    let errors: Vec<GoogleServiceAuthError> = log
        .borrow()
        .iter()
        .filter_map(|notification| match notification {
            Notification::AuthErrorChanged { error, .. } => Some(error.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        vec![
            GoogleServiceAuthError::from_service_error(""),
            GoogleServiceAuthError::auth_error_none(),
        ],
        errors
    );
}
