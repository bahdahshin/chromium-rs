// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/internal/identity_manager/profile_oauth2_token_service.{h,cc}`.
//!
//! `ProfileOAuth2TokenService` keeps the refresh tokens of a profile by calling
//! its delegate, and starts the access token requests through an
//! `OAuth2AccessTokenManager`. Neither class has a crate, and neither `.cc` is in
//! this slice. They are taken here as the traits
//! [`ProfileOAuth2TokenServiceDelegate`] and [`OAuth2AccessTokenManagerForService`].
//! The caller supplies the implementations.
//!
//! The C++ class is the `OAuth2AccessTokenManager::Delegate` of the token manager,
//! and the observer of its delegate. The Rust type does not wire these itself.
//! The caller forwards the notifications: [`ProfileOAuth2TokenService`] exposes the
//! methods of both interfaces, and implements [`ProfileOAuth2TokenServiceObserver`].
//!
//! The `OAuthMultiloginTokenRequest` class has no crate either. It is the trait
//! [`OAuthMultiloginTokenRequest`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// Called when a refresh token is available from the source, with the account,
/// whether the token is new, and the source.
pub type RefreshTokenAvailableFromSourceCallback = Rc<dyn Fn(&CoreAccountId, bool, &str)>;

/// Called when a refresh token is revoked from the source, with the account and
/// the source.
pub type RefreshTokenRevokedFromSourceCallback = Rc<dyn Fn(&CoreAccountId, &str)>;

use chromium_base::task::TaskQueue;
use components_metrics_s2::device_id_helper::recreate_signin_scoped_device_id;
use components_metrics_s2::oauth_multilogin_token_response::OAuthMultiloginTokenResponse;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::binding_key_registration_token_result::BindingKeyRegistrationTokenResult;
use components_signin_s1::load_credentials_state::LoadCredentialsState;
use components_signin_s1::signin_pref_names::GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID;
use components_signin_s1::token_binding_info::TokenBindingInfo;
use components_signin_s2::signin_metrics::SourceForRefreshTokenOperation;
use components_signin_s5::access_token_fetcher::ScopeSet;
use components_signin_s5::profile_oauth2_token_service_observer::ProfileOAuth2TokenServiceObserver;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_constants::{
    OAUTH1_LOGIN_SCOPE, TOKEN_BINDING_ASSERTION_FAILED_PLACEHOLDER,
    TOKEN_BINDING_ASSERTION_SENTINEL,
};
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

/// `ProfileOAuth2TokenServiceDelegate`: the store of the refresh tokens of the
/// profile. Its header is not in any crate, so the methods that the service calls
/// are taken here.
pub trait ProfileOAuth2TokenServiceDelegate {
    /// `crypto::sign::SignatureKind`.
    type SignatureKind: Copy;
    /// `net::BackoffEntry`.
    type BackoffEntry: ?Sized;
    /// `network::SharedURLLoaderFactory`, as the handle that is cloned.
    type UrlLoaderFactory: Clone;
    /// `ProfileOAuth2TokenServiceObserver`, as the handle that the delegate keeps.
    type Observer: ?Sized;

    /// `HasObserver()`: true when an observer is registered.
    fn has_observer(&self) -> bool;
    /// `SetOnRefreshTokenRevokedNotified`: the callback that the delegate runs
    /// when a revocation is notified.
    fn set_on_refresh_token_revoked_notified(&mut self, callback: Rc<dyn Fn(&CoreAccountId)>);
    /// `SetRefreshTokenAvailableFromSourceCallback`. The callback gets the
    /// account, whether the refresh token is valid, and the source.
    fn set_refresh_token_available_from_source_callback(
        &mut self,
        callback: RefreshTokenAvailableFromSourceCallback,
    );
    /// `SetRefreshTokenRevokedFromSourceCallback`. The callback gets the account
    /// and the source.
    fn set_refresh_token_revoked_from_source_callback(
        &mut self,
        callback: RefreshTokenRevokedFromSourceCallback,
    );
    /// `OnAccessTokenInvalidated`: the delegate is told that an access token was
    /// invalidated.
    fn on_access_token_invalidated(
        &mut self,
        account_id: &CoreAccountId,
        client_id: &str,
        scopes: &ScopeSet,
        access_token: &str,
    );
    /// `Shutdown()`: called when the service is destroyed.
    fn shutdown(&mut self);
    /// `AddObserver`.
    fn add_observer(&mut self, observer: Rc<RefCell<Self::Observer>>);
    /// `RemoveObserver`. The observer is the same handle.
    fn remove_observer(&mut self, observer: &Rc<RefCell<Self::Observer>>);
    /// The service observes the delegate: `token_service_observation_.Observe(delegate_)`
    /// of the C++ constructor. The delegate keeps `observer` as a `Weak` handle, and
    /// notifies it of the changes of the refresh tokens. The default does nothing,
    /// for a delegate whose notifications the caller forwards by hand.
    fn set_token_service_observer(&mut self, _observer: Weak<RefCell<Self::Observer>>) {}
    /// `load_credentials_state()`.
    fn load_credentials_state(&self) -> LoadCredentialsState;
    /// `LoadCredentials`.
    fn load_credentials(&mut self, primary_account_id: &CoreAccountId);
    /// `UpdateCredentials`.
    fn update_credentials(
        &mut self,
        account_id: &CoreAccountId,
        refresh_token: &str,
        source: SourceForRefreshTokenOperation,
        token_binding_info: &TokenBindingInfo,
    );
    /// `RevokeCredentials`.
    fn revoke_credentials(
        &mut self,
        account_id: &CoreAccountId,
        source: SourceForRefreshTokenOperation,
    );
    /// `RevokeAllCredentials`.
    fn revoke_all_credentials(&mut self, source: SourceForRefreshTokenOperation);
    /// `BackoffEntry()`: the backoff of the delegate, if it has one.
    fn backoff_entry(&self) -> Option<&Self::BackoffEntry>;
    /// `ExtractCredentials`: moves the credentials of `account_id` to `to`, without
    /// revoking them.
    fn extract_credentials(&mut self, to: &mut Self, account_id: &CoreAccountId)
    where
        Self: Sized;
    /// `GetAccounts`.
    fn get_accounts(&self) -> Vec<CoreAccountId>;
    /// `RefreshTokenIsAvailable`.
    fn refresh_token_is_available(&self, account_id: &CoreAccountId) -> bool;
    /// `GetAuthError`.
    fn get_auth_error(&self, account_id: &CoreAccountId) -> GoogleServiceAuthError;
    /// `UpdateAuthError`.
    fn update_auth_error(&mut self, account_id: &CoreAccountId, error: &GoogleServiceAuthError);
    /// `FixAccountErrorIfPossible`.
    fn fix_account_error_if_possible(&mut self);
    /// `GetTokenForMultilogin`: the refresh token, or an empty string.
    fn get_token_for_multilogin(&self, account_id: &CoreAccountId) -> String;
    /// `IsRefreshTokenBoundToKey`.
    fn is_refresh_token_bound_to_key(&self, account_id: &CoreAccountId) -> bool;
    /// `GenerateRefreshTokenBindingKeyAssertionForMultilogin`. `on_done` gets the
    /// assertion, which is empty when signing failed.
    fn generate_refresh_token_binding_key_assertion_for_multilogin(
        &mut self,
        account_id: &CoreAccountId,
        token_binding_challenge: &str,
        ephemeral_public_key: &str,
        on_done: Box<dyn FnOnce(String)>,
    );
    /// `InvalidateTokenForMultilogin`.
    fn invalidate_token_for_multilogin(
        &mut self,
        failed_account: &CoreAccountId,
        error: &GoogleServiceAuthError,
    );
    /// `GenerateBindingKeyRegistrationToken`. Returns false when it cannot start.
    fn generate_binding_key_registration_token(
        &mut self,
        supported_algorithms: &[Self::SignatureKind],
        auth_code: &str,
        callback: Box<dyn FnOnce(Option<BindingKeyRegistrationTokenResult>)>,
    ) -> bool;
    /// `GetWrappedBindingKey`.
    fn get_wrapped_binding_key(&self, account_id: &CoreAccountId) -> Vec<u8>;
    /// `IsRefreshTokenBoundToMtls`.
    fn is_refresh_token_bound_to_mtls(&self, account_id: &CoreAccountId) -> bool;
    /// `AllBoundTokensShareSameBindingKey`.
    fn all_bound_tokens_share_same_binding_key(&self) -> bool;
    /// `GetURLLoaderFactory`.
    fn get_url_loader_factory(&self) -> Self::UrlLoaderFactory;
    /// The access token fetcher that the delegate creates, for the consumer `C`
    /// that gets its result (`OAuth2AccessTokenConsumer*` in the C++ code).
    type AccessTokenFetcher<C>;
    /// `CreateAccessTokenFetcher`, with the URL loader factory and the consumer.
    fn create_access_token_fetcher<C>(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: Self::UrlLoaderFactory,
        consumer: C,
        token_binding_challenge: &str,
    ) -> Self::AccessTokenFetcher<C>;
}

/// `OAuth2AccessTokenManager`, as the service uses it.
///
/// The request and consumer types are associated types: the request owns the
/// consumer, and dropping the request cancels it.
pub trait OAuth2AccessTokenManagerForService {
    /// `OAuth2AccessTokenManager::Request`.
    type Request;
    /// `OAuth2AccessTokenManager::Consumer`, the object that gets the result.
    type Consumer;
    /// `OAuth2AccessTokenManager::DiagnosticsObserver`.
    type DiagnosticsObserver: ?Sized;
    /// `network::SharedURLLoaderFactory`.
    type UrlLoaderFactory;

    /// `StartRequest`.
    fn start_request(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        consumer: Self::Consumer,
    ) -> Self::Request;
    /// `StartRequestForClient`.
    fn start_request_for_client(
        &self,
        account_id: &CoreAccountId,
        client_id: &str,
        client_secret: &str,
        scopes: &ScopeSet,
        consumer: Self::Consumer,
    ) -> Self::Request;
    /// `StartRequestWithContext`.
    fn start_request_with_context(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: Self::UrlLoaderFactory,
        scopes: &ScopeSet,
        consumer: Self::Consumer,
    ) -> Self::Request;
    /// `InvalidateAccessToken`.
    fn invalidate_access_token(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        access_token: &str,
    );
    /// `CancelRequestsForAccount`.
    fn cancel_requests_for_account(
        &self,
        account_id: &CoreAccountId,
        error: GoogleServiceAuthError,
    );
    /// `ClearCacheForAccount`.
    fn clear_cache_for_account(&self, account_id: &CoreAccountId);
    /// `AddDiagnosticsObserver`.
    fn add_diagnostics_observer(&self, observer: Rc<RefCell<Self::DiagnosticsObserver>>);
    /// `RemoveDiagnosticsObserver`.
    fn remove_diagnostics_observer(&self, observer: &Rc<RefCell<Self::DiagnosticsObserver>>);
    /// `set_max_authorization_token_fetch_retries_for_testing`.
    fn set_max_authorization_token_fetch_retries_for_testing(&self, max_retries: i32);
}

/// `OAuthMultiloginTokenRequest`: a request for the token of one account, for
/// the Gaia multilogin endpoint. The service holds it through a `Weak`, so a
/// request that is dropped before its result gets no call.
pub trait OAuthMultiloginTokenRequest<M: OAuth2AccessTokenManagerForService> {
    /// `account_id()`.
    fn account_id(&self) -> &CoreAccountId;
    /// `StartAccessTokenRequest(token_manager, scopes)`: the request starts an
    /// access token request, with itself as the consumer.
    fn start_access_token_request(&mut self, token_manager: &M, scopes: ScopeSet);
    /// `InvokeCallbackWithResult`: delivers the response, or the error of the
    /// access token request that it started.
    fn invoke_callback_with_result(
        &mut self,
        result: Result<OAuthMultiloginTokenResponse, GoogleServiceAuthError>,
    );
}

/// `ProfileOAuth2TokenService`.
pub struct ProfileOAuth2TokenService<
    D: ProfileOAuth2TokenServiceDelegate,
    M: OAuth2AccessTokenManagerForService,
> {
    /// `user_prefs_`.
    user_prefs: Rc<PrefService>,
    /// `delegate_`.
    delegate: D,
    /// `all_credentials_loaded_`.
    all_credentials_loaded: bool,
    /// `token_manager_`. It is `None` only while the service is being destroyed.
    token_manager: Option<Rc<M>>,
    /// The token manager that the revoked-notified callback of the delegate
    /// uses. It holds a `Weak` handle, so the delegate does not keep the manager
    /// alive, and it follows `OverrideAccessTokenManagerForTesting`, as the C++
    /// callback reads `token_manager_` each time it runs.
    token_manager_slot: Rc<RefCell<Weak<M>>>,
    /// The sequence that posts the multilogin responses. It is the
    /// `SingleThreadTaskRunner::GetCurrentDefault()` of the C++ code.
    task_queue: TaskQueue,
    /// Whether `RecreateDeviceIdIfNeeded` does anything. It is true on Linux,
    /// Windows and the other platforms. ChromeOS sets it to false with
    /// [`ProfileOAuth2TokenService::set_device_id_recreation_enabled`], since
    /// the C++ `#if !BUILDFLAG(IS_CHROMEOS)` makes it a no-op there.
    device_id_recreation_enabled: bool,
}

impl<D, M> ProfileOAuth2TokenService<D, M>
where
    D: ProfileOAuth2TokenServiceDelegate,
    M: OAuth2AccessTokenManagerForService,
{
    /// The constructor. `make_token_manager` builds the `OAuth2AccessTokenManager`
    /// with the service as its delegate: the caller forwards the delegate methods
    /// of this type to it.
    ///
    /// The delegate must not have an observer yet, since the service must be the
    /// first one. The C++ code has a DCHECK for this, which is a `debug_assert!`
    /// here.
    pub fn new(
        user_prefs: Rc<PrefService>,
        mut delegate: D,
        task_queue: TaskQueue,
        make_token_manager: impl FnOnce() -> M,
    ) -> Self
    where
        M: 'static,
    {
        let token_manager = Rc::new(make_token_manager());
        let token_manager_slot = Rc::new(RefCell::new(Rc::downgrade(&token_manager)));
        debug_assert!(
            !delegate.has_observer(),
            "the service must be the first observer"
        );
        // `SetOnRefreshTokenRevokedNotified(BindRepeating(
        // &ProfileOAuth2TokenService::OnRefreshTokenRevokedNotified))`: the
        // callback cancels the requests of the account at once, with the
        // account-not-found error, in the same way as
        // `on_refresh_token_revoked_notified`. It holds no handle to the service.
        let slot = Rc::clone(&token_manager_slot);
        delegate.set_on_refresh_token_revoked_notified(Rc::new(move |account_id| {
            let manager = slot.borrow().upgrade();
            if let Some(token_manager) = manager {
                token_manager.cancel_requests_for_account(
                    account_id,
                    GoogleServiceAuthError::create_account_not_found(),
                );
            }
        }));
        ProfileOAuth2TokenService {
            user_prefs,
            delegate,
            all_credentials_loaded: false,
            token_manager: Some(token_manager),
            token_manager_slot,
            task_queue,
            device_id_recreation_enabled: true,
        }
    }

    /// `token_service_observation_.Observe(delegate_)`, which the C++ constructor
    /// does. `new` returns the service by value, so it cannot hand out a `Weak`
    /// handle to itself: the caller puts the service in an `Rc<RefCell<_>>` and
    /// calls this once, before any delegate notification.
    ///
    /// The delegate notifies the service from inside its own methods, so the
    /// caller must not hold a borrow of the service while it calls the delegate.
    pub fn observe_delegate(service: &Rc<RefCell<Self>>)
    where
        D: ProfileOAuth2TokenServiceDelegate<Observer = dyn ProfileOAuth2TokenServiceObserver>
            + 'static,
        M: 'static,
    {
        let strong = Rc::clone(service) as Rc<RefCell<dyn ProfileOAuth2TokenServiceObserver>>;
        let observer = Rc::downgrade(&strong);
        service
            .borrow_mut()
            .delegate
            .set_token_service_observer(observer);
    }

    /// Switches `RecreateDeviceIdIfNeeded` on or off. It is on by default, which
    /// is the C++ behaviour outside ChromeOS. The ChromeOS build turns it off:
    /// there the C++ function does nothing, since the device ID is not managed by
    /// the token service.
    pub fn set_device_id_recreation_enabled(&mut self, enabled: bool) {
        self.device_id_recreation_enabled = enabled;
    }

    /// Whether `RecreateDeviceIdIfNeeded` does anything. See
    /// [`ProfileOAuth2TokenService::set_device_id_recreation_enabled`].
    pub fn device_id_recreation_enabled(&self) -> bool {
        self.device_id_recreation_enabled
    }

    /// `RegisterProfilePrefs`.
    pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
        registry.register_string_pref(GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID, "", 0);
    }

    /// `GetDelegate()`.
    pub fn get_delegate(&self) -> &D {
        &self.delegate
    }

    /// `GetDelegate()`, mutable.
    pub fn get_delegate_mut(&mut self) -> &mut D {
        &mut self.delegate
    }

    /// The token manager. It is present unless the service is being destroyed.
    ///
    /// # Panics
    ///
    /// Panics on a missing token manager, which the C++ code does not allow.
    fn token_manager(&self) -> &M {
        match self.token_manager.as_deref() {
            Some(token_manager) => token_manager,
            None => panic!("the token manager is missing"),
        }
    }

    /// `OAuth2AccessTokenManager::Delegate::CreateAccessTokenFetcher`.
    pub fn create_access_token_fetcher<C>(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: D::UrlLoaderFactory,
        consumer: C,
        token_binding_challenge: &str,
    ) -> D::AccessTokenFetcher<C> {
        self.delegate.create_access_token_fetcher(
            account_id,
            url_loader_factory,
            consumer,
            token_binding_challenge,
        )
    }

    /// `FixAccountErrorIfPossible`.
    fn fix_account_error_if_possible(&mut self) {
        self.delegate.fix_account_error_if_possible();
    }

    /// `OAuth2AccessTokenManager::Delegate::GetURLLoaderFactory`.
    pub fn get_url_loader_factory(&self) -> D::UrlLoaderFactory {
        self.delegate.get_url_loader_factory()
    }

    /// `OAuth2AccessTokenManager::Delegate::OnAccessTokenInvalidated`.
    pub fn on_access_token_invalidated(
        &mut self,
        account_id: &CoreAccountId,
        client_id: &str,
        scopes: &ScopeSet,
        access_token: &str,
    ) {
        self.delegate
            .on_access_token_invalidated(account_id, client_id, scopes, access_token);
    }

    /// `OAuth2AccessTokenManager::Delegate::OnAccessTokenFetched`: updates the
    /// auth error of the account, and fixes it when the error is persistent.
    pub fn on_access_token_fetched(
        &mut self,
        account_id: &CoreAccountId,
        error: &GoogleServiceAuthError,
    ) {
        // Update the auth error state so auth errors are appropriately
        // communicated to the user.
        self.delegate.update_auth_error(account_id, error);
        if error.is_persistent_error() {
            // Needed for Enterprise on Windows to allow
            // `signin_util::ReauthWithCredentialProviderIfPossible()` to fix the
            // account.
            self.fix_account_error_if_possible();
        }
    }

    /// `OAuth2AccessTokenManager::Delegate::HasRefreshToken`.
    pub fn has_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        self.refresh_token_is_available(account_id)
    }

    /// `AddObserver`.
    pub fn add_observer(&mut self, observer: Rc<RefCell<D::Observer>>) {
        self.delegate.add_observer(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&mut self, observer: &Rc<RefCell<D::Observer>>) {
        self.delegate.remove_observer(observer);
    }

    /// `AddAccessTokenDiagnosticsObserver`.
    pub fn add_access_token_diagnostics_observer(
        &self,
        observer: Rc<RefCell<M::DiagnosticsObserver>>,
    ) {
        self.token_manager().add_diagnostics_observer(observer);
    }

    /// `RemoveAccessTokenDiagnosticsObserver`.
    pub fn remove_access_token_diagnostics_observer(
        &self,
        observer: &Rc<RefCell<M::DiagnosticsObserver>>,
    ) {
        self.token_manager().remove_diagnostics_observer(observer);
    }

    /// `StartRequest`: a cached access token, or a new request for one.
    pub fn start_request(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        consumer: M::Consumer,
    ) -> M::Request {
        self.token_manager()
            .start_request(account_id, scopes, consumer)
    }

    /// `StartRequestForMultilogin`. Gets the refresh token from the delegate and
    /// gives it to `request`, or starts an access token request when there is
    /// no refresh token. The result is delivered on the task queue of the
    /// service, so it never runs inside this call.
    pub fn start_request_for_multilogin<R>(
        &mut self,
        request: &Rc<RefCell<R>>,
        token_binding_challenge: &str,
        ephemeral_public_key: &str,
    ) where
        R: OAuthMultiloginTokenRequest<M> + 'static,
    {
        let account_id = request.borrow().account_id().clone();
        let refresh_token = self.delegate.get_token_for_multilogin(&account_id);
        if refresh_token.is_empty() {
            // If we can't get refresh token from the delegate, start request for
            // access token.
            let mut scopes = ScopeSet::new();
            scopes.insert(OAUTH1_LOGIN_SCOPE.to_string());
            request
                .borrow_mut()
                .start_access_token_request(self.token_manager(), scopes);
            return;
        }

        let is_bound = self.delegate.is_refresh_token_bound_to_key(&account_id);

        // Sign `token_binding_challenge` asynchronously if it's required.
        if is_bound && !token_binding_challenge.is_empty() {
            let weak: Weak<RefCell<R>> = Rc::downgrade(request);
            let task_queue = self.task_queue.clone();
            self.delegate
                .generate_refresh_token_binding_key_assertion_for_multilogin(
                    &account_id,
                    token_binding_challenge,
                    ephemeral_public_key,
                    Box::new(move |assertion| {
                        let assertion = if assertion.is_empty() {
                            // Even if the assertion failed, the server request is
                            // made, because the server doesn't verify assertions
                            // during dark launch.
                            TOKEN_BINDING_ASSERTION_FAILED_PLACEHOLDER.to_string()
                        } else {
                            assertion
                        };
                        let response = OAuthMultiloginTokenResponse::new(refresh_token, assertion);
                        // BindPostTaskToCurrentDefault: the result runs on the queue.
                        task_queue.post(move || {
                            if let Some(request) = weak.upgrade() {
                                request
                                    .borrow_mut()
                                    .invoke_callback_with_result(Ok(response));
                            }
                        });
                    }),
                );
            return;
        }

        let response = if is_bound {
            OAuthMultiloginTokenResponse::new(
                refresh_token,
                TOKEN_BINDING_ASSERTION_SENTINEL.to_string(),
            )
        } else {
            OAuthMultiloginTokenResponse::from_oauth_token(refresh_token)
        };

        // The response is delivered later, on the task queue.
        let weak: Weak<RefCell<R>> = Rc::downgrade(request);
        self.task_queue.post(move || {
            if let Some(request) = weak.upgrade() {
                request
                    .borrow_mut()
                    .invoke_callback_with_result(Ok(response));
            }
        });
    }

    /// `StartRequestForClient`.
    pub fn start_request_for_client(
        &self,
        account_id: &CoreAccountId,
        client_id: &str,
        client_secret: &str,
        scopes: &ScopeSet,
        consumer: M::Consumer,
    ) -> M::Request {
        self.token_manager().start_request_for_client(
            account_id,
            client_id,
            client_secret,
            scopes,
            consumer,
        )
    }

    /// `StartRequestWithContext`: like `start_request`, with the URL loader
    /// factory that is given.
    pub fn start_request_with_context(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: M::UrlLoaderFactory,
        scopes: &ScopeSet,
        consumer: M::Consumer,
    ) -> M::Request {
        self.token_manager().start_request_with_context(
            account_id,
            url_loader_factory,
            scopes,
            consumer,
        )
    }

    /// `InvalidateAccessToken`.
    ///
    /// # Panics
    ///
    /// Panics when `account_id` or `access_token` is empty, as the C++ CHECKs do.
    pub fn invalidate_access_token(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        access_token: &str,
    ) {
        assert!(!account_id.empty());
        assert!(!access_token.is_empty());
        self.token_manager()
            .invalidate_access_token(account_id, scopes, access_token);
    }

    /// `InvalidateTokenForMultilogin`: removes the token from the cache, and tells
    /// the delegate about the failure.
    pub fn invalidate_token_for_multilogin(
        &mut self,
        failed_account: &CoreAccountId,
        token: &str,
        error: &GoogleServiceAuthError,
    ) {
        // Remove from cache. This has no effect on desktop, since the token is a
        // refresh token and is not in the cache.
        let mut scopes = ScopeSet::new();
        scopes.insert(OAUTH1_LOGIN_SCOPE.to_string());
        self.invalidate_access_token(failed_account, &scopes, token);
        // For desktop, refresh tokens can be invalidated directly in the delegate.
        // This has no effect on mobile.
        self.delegate
            .invalidate_token_for_multilogin(failed_account, error);
    }

    /// `SetRefreshTokenAvailableFromSourceCallback`.
    pub fn set_refresh_token_available_from_source_callback(
        &mut self,
        callback: RefreshTokenAvailableFromSourceCallback,
    ) {
        self.delegate
            .set_refresh_token_available_from_source_callback(callback);
    }

    /// `SetRefreshTokenRevokedFromSourceCallback`.
    pub fn set_refresh_token_revoked_from_source_callback(
        &mut self,
        callback: RefreshTokenRevokedFromSourceCallback,
    ) {
        self.delegate
            .set_refresh_token_revoked_from_source_callback(callback);
    }

    /// `LoadCredentials`.
    pub fn load_credentials(&mut self, primary_account_id: &CoreAccountId) {
        self.delegate.load_credentials(primary_account_id);
    }

    /// `HasLoadCredentialsFinishedWithNoErrors`.
    pub fn has_load_credentials_finished_with_no_errors(&self) -> bool {
        match self.delegate.load_credentials_state() {
            // LoadCredentials has not finished.
            LoadCredentialsState::NotStarted | LoadCredentialsState::InProgress => false,
            // LoadCredentials finished, but with errors.
            LoadCredentialsState::FinishedWithDbCannotBeOpened
            | LoadCredentialsState::FinishedWithDbErrors
            | LoadCredentialsState::FinishedWithDecryptErrors
            | LoadCredentialsState::FinishedWithUnknownErrors => false,
            // LoadCredentials finished with success.
            LoadCredentialsState::FinishedWithSuccess
            | LoadCredentialsState::FinishedWithNoTokenForPrimaryAccount => true,
        }
    }

    /// `UpdateCredentials`.
    pub fn update_credentials(
        &mut self,
        account_id: &CoreAccountId,
        refresh_token: &str,
        source: SourceForRefreshTokenOperation,
        token_binding_info: &TokenBindingInfo,
    ) {
        self.delegate
            .update_credentials(account_id, refresh_token, source, token_binding_info);
    }

    /// `RevokeCredentials`.
    pub fn revoke_credentials(
        &mut self,
        account_id: &CoreAccountId,
        source: SourceForRefreshTokenOperation,
    ) {
        self.delegate.revoke_credentials(account_id, source);
    }

    /// `RevokeAllCredentials`.
    pub fn revoke_all_credentials(&mut self, source: SourceForRefreshTokenOperation) {
        self.delegate.revoke_all_credentials(source);
    }

    /// `GetDelegateBackoffEntry`.
    pub fn get_delegate_backoff_entry(&self) -> Option<&D::BackoffEntry> {
        self.delegate.backoff_entry()
    }

    /// `ExtractCredentials`: moves the credentials of `account_id` to `to_service`.
    pub fn extract_credentials(&mut self, to_service: &mut Self, account_id: &CoreAccountId) {
        self.delegate
            .extract_credentials(&mut to_service.delegate, account_id);
    }

    /// `AreAllCredentialsLoaded`.
    pub fn are_all_credentials_loaded(&self) -> bool {
        self.all_credentials_loaded
    }

    /// `set_all_credentials_loaded_for_testing`.
    pub fn set_all_credentials_loaded_for_testing(&mut self, loaded: bool) {
        self.all_credentials_loaded = loaded;
    }

    /// `GetAccounts`: the accounts of the profile. Empty until the tokens are
    /// loaded.
    pub fn get_accounts(&self) -> Vec<CoreAccountId> {
        if !self.are_all_credentials_loaded() {
            return Vec::new();
        }
        self.delegate.get_accounts()
    }

    /// `RefreshTokenIsAvailable`.
    pub fn refresh_token_is_available(&self, account_id: &CoreAccountId) -> bool {
        self.delegate.refresh_token_is_available(account_id)
    }

    /// `GetAuthError`: the persistent auth error of the account.
    pub fn get_auth_error(&self, account_id: &CoreAccountId) -> GoogleServiceAuthError {
        let error = self.delegate.get_auth_error(account_id);
        debug_assert!(!error.is_transient_error());
        error
    }

    /// `UpdateAuthErrorForTesting`.
    pub fn update_auth_error_for_testing(
        &mut self,
        account_id: &CoreAccountId,
        error: &GoogleServiceAuthError,
    ) {
        self.delegate.update_auth_error(account_id, error);
    }

    /// `GenerateBindingKeyRegistrationToken`.
    pub fn generate_binding_key_registration_token(
        &mut self,
        supported_algorithms: &[D::SignatureKind],
        auth_code: &str,
        callback: Box<dyn FnOnce(Option<BindingKeyRegistrationTokenResult>)>,
    ) -> bool {
        self.delegate.generate_binding_key_registration_token(
            supported_algorithms,
            auth_code,
            callback,
        )
    }

    /// `GetWrappedBindingKey`.
    pub fn get_wrapped_binding_key(&self, account_id: &CoreAccountId) -> Vec<u8> {
        self.delegate.get_wrapped_binding_key(account_id)
    }

    /// `IsRefreshTokenBoundToMtls`.
    pub fn is_refresh_token_bound_to_mtls(&self, account_id: &CoreAccountId) -> bool {
        self.delegate.is_refresh_token_bound_to_mtls(account_id)
    }

    /// `AllBoundTokensShareSameBindingKey`.
    pub fn all_bound_tokens_share_same_binding_key(&self) -> bool {
        self.delegate.all_bound_tokens_share_same_binding_key()
    }

    /// `set_max_authorization_token_fetch_retries_for_testing`.
    pub fn set_max_authorization_token_fetch_retries_for_testing(&self, max_retries: i32) {
        self.token_manager()
            .set_max_authorization_token_fetch_retries_for_testing(max_retries);
    }

    /// `GetAccessTokenManager`: the token manager, or `None` while the service is
    /// being destroyed.
    pub fn get_access_token_manager(&self) -> Option<&M> {
        self.token_manager.as_deref()
    }

    /// `OverrideAccessTokenManagerForTesting`.
    pub fn override_access_token_manager_for_testing(&mut self, token_manager: M) {
        let token_manager = Rc::new(token_manager);
        *self.token_manager_slot.borrow_mut() = Rc::downgrade(&token_manager);
        self.token_manager = Some(token_manager);
    }

    /// `IsFakeProfileOAuth2TokenServiceForTesting`: false for the real service.
    pub fn is_fake_profile_oauth2_token_service_for_testing(&self) -> bool {
        false
    }

    /// `OnRefreshTokenRevokedNotified`: cancels the requests of the account with
    /// the account-not-found error. The delegate calls this.
    pub fn on_refresh_token_revoked_notified(&self, account_id: &CoreAccountId) {
        self.token_manager().cancel_requests_for_account(
            account_id,
            GoogleServiceAuthError::create_account_not_found(),
        );
    }

    /// `RecreateDeviceIdIfNeeded`: creates a new device ID when there are no
    /// accounts, or when the current device ID is empty.
    fn recreate_device_id_if_needed(&self) {
        if !self.device_id_recreation_enabled {
            return;
        }
        if self.are_all_credentials_loaded()
            && self.has_load_credentials_finished_with_no_errors()
            && self.get_accounts().is_empty()
        {
            recreate_signin_scoped_device_id(&self.user_prefs);
        }
    }
}

impl<D, M> ProfileOAuth2TokenServiceObserver for ProfileOAuth2TokenService<D, M>
where
    D: ProfileOAuth2TokenServiceDelegate,
    M: OAuth2AccessTokenManagerForService,
{
    /// `OnRefreshTokenAvailable`: cancels the pending requests and clears the cache.
    fn on_refresh_token_available(&mut self, account_id: &CoreAccountId) {
        if let Some(token_manager) = self.token_manager.as_ref() {
            token_manager.cancel_requests_for_account(
                account_id,
                GoogleServiceAuthError::create_request_canceled(),
            );
            token_manager.clear_cache_for_account(account_id);
        }
    }

    /// `OnRefreshTokenRevoked`: recreates the device ID if this was the last
    /// token, and clears the cache of the account.
    fn on_refresh_token_revoked(&mut self, account_id: &CoreAccountId) {
        // If this was the last token, recreate the device ID.
        self.recreate_device_id_if_needed();
        if let Some(token_manager) = self.token_manager.as_ref() {
            token_manager.clear_cache_for_account(account_id);
        }
    }

    /// `OnRefreshTokensLoaded`: the credentials are loaded.
    fn on_refresh_tokens_loaded(&mut self) {
        self.all_credentials_loaded = true;

        let state = self.delegate.load_credentials_state();
        debug_assert!(state != LoadCredentialsState::NotStarted);
        debug_assert!(state != LoadCredentialsState::InProgress);

        // Ensure the device ID is not empty, and recreate it if all tokens were
        // cleared during the loading process.
        self.recreate_device_id_if_needed();
    }
}

impl<D, M> Drop for ProfileOAuth2TokenService<D, M>
where
    D: ProfileOAuth2TokenServiceDelegate,
    M: OAuth2AccessTokenManagerForService,
{
    /// The destructor: the token manager goes first, then the delegate shuts down.
    fn drop(&mut self) {
        self.token_manager = None;
        self.delegate.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_set_uses_the_login_scope() {
        let mut scopes = ScopeSet::new();
        scopes.insert(OAUTH1_LOGIN_SCOPE.to_string());
        assert!(scopes.contains(OAUTH1_LOGIN_SCOPE));
    }
}

#[cfg(test)]
mod unittests;
