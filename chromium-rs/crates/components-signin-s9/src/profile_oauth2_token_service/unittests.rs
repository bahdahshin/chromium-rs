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
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_signin_s1::binding_key_registration_token_result::BindingKeyRegistrationTokenResult;
use components_signin_s1::load_credentials_state::LoadCredentialsState;
use components_signin_s1::token_binding_info::TokenBindingInfo;
use components_signin_s2::signin_metrics::SourceForRefreshTokenOperation;
use components_signin_s5::access_token_fetcher::ScopeSet;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, State as AuthErrorState,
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

/// The callback of a binding-key registration.
type RegistrationCallback = Box<dyn FnOnce(Option<BindingKeyRegistrationTokenResult>)>;

/// The delegate of the tests. See the module documentation.
#[derive(Default)]
struct FakeDelegate {
    loaded: bool,
    /// The accounts that the service lists.
    account_ids: Vec<CoreAccountId>,
    refresh_tokens: BTreeMap<CoreAccountId, String>,
    auth_errors: BTreeMap<CoreAccountId, GoogleServiceAuthError>,
    wrapped_binding_keys: BTreeMap<CoreAccountId, Vec<u8>>,
    /// The assertion generator fails, as the C++ subclass of the test does.
    fails_binding_assertion: bool,
    token_binding_registration_enabled: bool,
    pending_registration: BTreeMap<String, RegistrationCallback>,
}

impl FakeDelegate {
    fn refresh_token(&self, account_id: &CoreAccountId) -> String {
        self.refresh_tokens
            .get(account_id)
            .cloned()
            .unwrap_or_default()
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
    type Observer = ();
    type AccessTokenFetcher = ();

    fn has_observer(&self) -> bool {
        false
    }
    fn set_on_refresh_token_revoked_notified(&mut self, _callback: Rc<dyn Fn(&CoreAccountId)>) {}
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
    fn add_observer(&mut self, _observer: Rc<RefCell<()>>) {}
    fn remove_observer(&mut self, _observer: &Rc<RefCell<()>>) {}

    fn load_credentials_state(&self) -> LoadCredentialsState {
        if self.loaded {
            LoadCredentialsState::FinishedWithSuccess
        } else {
            LoadCredentialsState::NotStarted
        }
    }

    /// The accounts appear once the credentials are loaded: the tokens that
    /// were stored before are then listed.
    fn load_credentials(&mut self, _primary_account_id: &CoreAccountId) {
        self.loaded = true;
        let mut accounts: Vec<CoreAccountId> = self
            .refresh_tokens
            .iter()
            .filter(|(_, token)| !token.is_empty())
            .map(|(id, _)| id.clone())
            .collect();
        for id in self.account_ids.drain(..) {
            if !accounts.contains(&id) {
                accounts.push(id);
            }
        }
        self.account_ids = accounts;
    }

    fn update_credentials(
        &mut self,
        account_id: &CoreAccountId,
        refresh_token: &str,
        _source: SourceForRefreshTokenOperation,
        token_binding_info: &TokenBindingInfo,
    ) {
        if refresh_token.is_empty() {
            self.remove_account(account_id);
            self.refresh_tokens.remove(account_id);
            self.wrapped_binding_keys.remove(account_id);
            self.auth_errors.remove(account_id);
            return;
        }
        self.refresh_tokens
            .insert(account_id.clone(), refresh_token.to_owned());
        self.wrapped_binding_keys.insert(
            account_id.clone(),
            token_binding_info.wrapped_binding_key.clone(),
        );
        // Accounts are listed once the credentials are loaded.
        if self.loaded && !self.account_ids.contains(account_id) {
            self.account_ids.push(account_id.clone());
        }
    }

    fn revoke_credentials(
        &mut self,
        account_id: &CoreAccountId,
        _source: SourceForRefreshTokenOperation,
    ) {
        self.update_credentials(account_id, "", _source, &TokenBindingInfo::default());
    }

    fn revoke_all_credentials(&mut self, _source: SourceForRefreshTokenOperation) {
        for id in self.account_ids.clone() {
            self.refresh_tokens.remove(&id);
        }
        self.account_ids.clear();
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
        self.auth_errors.insert(account_id.clone(), error.clone());
    }

    fn fix_account_error_if_possible(&mut self) {}

    /// The Desktop fake: the refresh token, unless there is an auth error.
    fn get_token_for_multilogin(&self, account_id: &CoreAccountId) -> String {
        if self.get_auth_error(account_id).state() == AuthErrorState::None {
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

    /// The Desktop fake sets the auth error of the failed account.
    fn invalidate_token_for_multilogin(
        &mut self,
        failed_account: &CoreAccountId,
        error: &GoogleServiceAuthError,
    ) {
        self.update_auth_error(failed_account, error);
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

    fn create_access_token_fetcher(
        &self,
        _account_id: &CoreAccountId,
        _url_loader_factory: (),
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

/// A user store that keeps nothing. The ported tests do not read preferences, so
/// the service only needs a `PrefService` to exist.
#[derive(Default)]
struct NoPrefStore;

impl PrefStore for NoPrefStore {
    fn add_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}
    fn remove_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}
    fn has_observers(&self) -> bool {
        false
    }
    fn get_value(&self, _key: &str) -> Option<Value> {
        None
    }
    fn get_values(&self) -> Dict {
        Dict::default()
    }
}

impl WriteablePrefStore for NoPrefStore {
    fn set_value(&self, _key: &str, _value: Value, _flags: u32) {}
    fn remove_value(&self, _key: &str, _flags: u32) {}
    fn get_mutable_value(&self, _key: &str, _visit: &mut dyn FnMut(&mut Value)) -> bool {
        false
    }
    fn report_value_changed(&self, _key: &str, _flags: u32) {}
    fn set_value_silently(&self, _key: &str, _value: Value, _flags: u32) {}
    fn remove_values_by_prefix_silently(&self, _prefix: &str) {}
}

impl PersistentPrefStore for NoPrefStore {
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

fn make_prefs() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(NoPrefStore)));
    factory.create(registry)
}

/// `ProfileOAuth2TokenServiceTest`: the service with the fake delegate.
struct Fixture {
    queue: TaskQueue,
    service: ProfileOAuth2TokenService<FakeDelegate, NoTokenManager>,
    account_id: CoreAccountId,
}

impl Fixture {
    fn new() -> Self {
        Self::with_delegate(FakeDelegate::default())
    }

    fn with_delegate(delegate: FakeDelegate) -> Self {
        let prefs = make_prefs();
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
