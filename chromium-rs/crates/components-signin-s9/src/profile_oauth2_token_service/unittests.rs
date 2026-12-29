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
use std::rc::Rc;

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
        source: SourceForRefreshTokenOperation,
    },
    RefreshTokenRevoked {
        observer: usize,
        account: CoreAccountId,
    },
    EndBatchChanges {
        observer: usize,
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
    refresh_tokens: BTreeMap<CoreAccountId, String>,
    auth_errors: BTreeMap<CoreAccountId, GoogleServiceAuthError>,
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
}

impl Default for FakeDelegate {
    fn default() -> Self {
        FakeDelegate {
            loaded: false,
            desktop: false,
            account_ids: Vec::new(),
            refresh_tokens: BTreeMap::new(),
            auth_errors: BTreeMap::new(),
            wrapped_binding_keys: BTreeMap::new(),
            update_source: SourceForRefreshTokenOperation::Unknown,
            batch_depth: 0,
            observers: Vec::new(),
            fails_binding_assertion: false,
            token_binding_registration_enabled: false,
            pending_registration: BTreeMap::new(),
            revoked_notified: None,
        }
    }
}

impl FakeDelegate {
    fn refresh_token(&self, account_id: &CoreAccountId) -> String {
        self.refresh_tokens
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
            if self.auth_errors.remove(account_id).is_none() {
                return;
            }
        } else {
            if self.auth_errors.get(account_id) == Some(error) {
                return;
            }
            self.auth_errors.insert(account_id.clone(), error.clone());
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
            self.refresh_tokens.remove(account_id);
            self.wrapped_binding_keys.remove(account_id);
            // `ClearAuthError(account_id)`.
            self.auth_errors.remove(account_id);
            self.fire_refresh_token_revoked(account_id);
        } else {
            // The account is listed once, and listed even before the credentials
            // are loaded.
            if !self.account_ids.contains(account_id) {
                self.account_ids.push(account_id.clone());
            }
            self.refresh_tokens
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
        _callback: RefreshTokenAvailableCallback,
    ) {
    }
    fn set_refresh_token_revoked_from_source_callback(
        &mut self,
        _callback: RefreshTokenRevokedCallback,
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
            .get(account_id)
            .cloned()
            .unwrap_or_else(GoogleServiceAuthError::auth_error_none)
    }

    fn update_auth_error(&mut self, account_id: &CoreAccountId, error: &GoogleServiceAuthError) {
        self.update_auth_error_with_notification(account_id, error, true);
    }

    fn fix_account_error_if_possible(&mut self) {}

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
    response: Rc<RefCell<Option<OAuthMultiloginTokenResponse>>>,
}

impl OAuthMultiloginTokenRequest<NoTokenManager> for TestMultiloginRequest {
    fn account_id(&self) -> &CoreAccountId {
        &self.account_id
    }

    fn start_access_token_request(&mut self, _token_manager: &NoTokenManager, _scopes: ScopeSet) {
        // Not reached by the ported tests: they all have a refresh token.
        panic!("the access token manager is not modelled");
    }

    fn invoke_callback_with_result(&mut self, response: OAuthMultiloginTokenResponse) {
        *self.response.borrow_mut() = Some(response);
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
        result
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

/// `ProfileOAuth2TokenServiceTest.StartRequestForMultiloginDesktop`, for the
/// account with a refresh token and no error. Its other two blocks need an access
/// token request, which is not modelled, so this is the first block only.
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
