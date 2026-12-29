// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/access_token_fetcher.{h,cc}`:
//! [`AccessTokenFetcher`], which obtains one OAuth2 access token for an account
//! and an OAuth consumer.
//!
//! The collaborators that have no crate yet are traits:
//! - [`ProfileOAuth2TokenService`] is `ProfileOAuth2TokenService`, with its
//!   `OAuth2AccessTokenManager` requests. Its `Request` associated type is the
//!   request handle; dropping the handle cancels the request.
//! - [`PrimaryAccountManager`] is `PrimaryAccountManager`, with only
//!   `HasPrimaryAccount`.
//! - [`OAuthConsumer`] is `signin::OAuthConsumer`: a name and a set of scopes.
//!
//! The C++ calls back into the fetcher. In this port the embedder calls the
//! same methods: [`AccessTokenFetcher::on_refresh_token_available`] for the
//! observer, and [`AccessTokenFetcher::on_get_token_success`] and
//! [`AccessTokenFetcher::on_get_token_failure`] for the consumer. The
//! C++ destructor removes the observation. Here the embedder must drop the
//! fetcher to stop it.
//!
//! The IOS-only `Source::kDevice` is left out.

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeTicks};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s2::signin_metrics;
use components_signin_s4::access_token_restriction::{
    get_oauth2_scope_restriction, is_consumer_allowlisted_for_scope, is_privileged_oauth2_consumer,
    OAuth2ScopeRestriction,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

/// `signin::AccessTokenFetcher::Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `kImmediate`: makes one-shot immediate request.
    Immediate,
    /// `kWaitUntilRefreshTokenAvailable`: waits for the account to have a
    /// refresh token before making the request.
    WaitUntilRefreshTokenAvailable,
}

/// `signin::AccessTokenFetcher::Source`. Only the profile source is ported:
/// `kDevice` is compiled only for iOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Profile,
}

/// The token response of `OAuth2AccessTokenConsumer::TokenResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenResponse {
    pub access_token: String,
    pub expiration_time: Time,
    pub id_token: String,
}

/// `std::set<std::string>` of OAuth2 scopes. A sorted set, as in C++.
pub type ScopeSet = BTreeSet<String>;

/// `signin::OAuthConsumer`: the name and the OAuth2 scopes of a consumer.
pub trait OAuthConsumer {
    /// `OAuthConsumer::GetName`.
    fn get_name(&self) -> &str;

    /// `OAuthConsumer::GetScopes`.
    fn get_scopes(&self) -> &ScopeSet;
}

/// `PrimaryAccountManager`, with the only method the fetcher calls.
pub trait PrimaryAccountManager {
    /// `PrimaryAccountManager::HasPrimaryAccount`.
    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool;
}

/// `ProfileOAuth2TokenService` and the `OAuth2AccessTokenManager` requests that
/// the fetcher starts.
pub trait ProfileOAuth2TokenService {
    /// `OAuth2AccessTokenManager::Request`. Dropping it cancels the request.
    type Request;
    /// `network::SharedURLLoaderFactory`.
    type UrlLoaderFactory: ?Sized;

    /// `ProfileOAuth2TokenService::RefreshTokenIsAvailable`.
    fn refresh_token_is_available(&self, account_id: &CoreAccountId) -> bool;

    /// `ProfileOAuth2TokenService::StartRequest`. The consumer is named by
    /// `consumer_name`, and its results come back through the fetcher.
    fn start_request(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        consumer_name: &str,
    ) -> Option<Self::Request>;

    /// `ProfileOAuth2TokenService::StartRequestWithContext`.
    fn start_request_with_context(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: &Rc<Self::UrlLoaderFactory>,
        scopes: &ScopeSet,
        consumer_name: &str,
    ) -> Option<Self::Request>;
}

/// `AccessTokenFetcher::Callback`: `TokenCallback`, called with the error and
/// the token info once the request completes.
pub type TokenCallback = Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>;

/// `ErrorToString`: the name of an error state, used in histogram names.
fn error_to_string(error_state: State) -> &'static str {
    match error_state {
        State::InvalidGaiaCredentials => "InvalidGaiaCredentials",
        State::AccountNotFound => "AccountNotFound",
        State::ConnectionFailed => "ConnectionFailed",
        State::ServiceUnavailable => "ServiceUnavailable",
        State::RequestCanceled => "RequestCanceled",
        State::UnexpectedServiceResponse => "UnexpectedServiceResponse",
        State::ServiceError => "ServiceError",
        State::ScopeLimitedUnrecoverableError => "ScopeLimitedUnrecoverableError",
        State::ChallengeResponseRequired => "ChallengeResponseRequired",
        State::DeviceManagementError => "DeviceManagementError",
        State::None => {
            // NOTREACHED in C++: a failure never has state NONE.
            debug_assert!(false, "Unexpected error state: None");
            "Unknown"
        }
    }
}

/// `signin::AccessTokenFetcher`: obtains one access token.
///
/// `T` is the token service, `P` the primary account manager. The fetcher does
/// not own them: they outlive it, as in C++.
pub struct AccessTokenFetcher<'a, T: ProfileOAuth2TokenService, P: PrimaryAccountManager> {
    account_id: CoreAccountId,
    token_service: &'a T,
    primary_account_manager: &'a P,
    url_loader_factory: Option<Rc<T::UrlLoaderFactory>>,
    scopes: ScopeSet,
    consumer_name: String,
    callback: Option<TokenCallback>,
    mode: Mode,
    token_source: Source,
    /// `token_service_observation_`: true while the fetcher observes the token
    /// service, waiting for a refresh token.
    observing_token_service: bool,
    access_token_request: Option<T::Request>,
    /// `fetch_start_time_`: defaults to the creation time.
    fetch_start_time: TimeTicks,
    /// `access_token_request_start_time_`: null until the request starts.
    access_token_request_start_time: TimeTicks,
    oauth_consumer_id: OAuthConsumerId,
    features: FeatureList,
    clock: Rc<dyn Clock>,
}

impl<'a, T: ProfileOAuth2TokenService, P: PrimaryAccountManager> AccessTokenFetcher<'a, T, P> {
    /// `AccessTokenFetcher(account_id, oauth_consumer_id, oauth_consumer,
    /// token_service, primary_account_manager, callback, mode, token_source)`:
    /// the fetcher without a URL loader factory.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        oauth_consumer: &dyn OAuthConsumer,
        token_service: &'a T,
        primary_account_manager: &'a P,
        callback: TokenCallback,
        mode: Mode,
        token_source: Source,
        features: &FeatureList,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self::with_url_loader_factory_option(
            account_id,
            oauth_consumer_id,
            oauth_consumer,
            token_service,
            primary_account_manager,
            None,
            callback,
            mode,
            token_source,
            features,
            clock,
        )
    }

    /// `AccessTokenFetcher(..., url_loader_factory, ...)`: the fetcher that
    /// uses the URL loader factory of the caller.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_url_loader_factory(
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        oauth_consumer: &dyn OAuthConsumer,
        token_service: &'a T,
        primary_account_manager: &'a P,
        url_loader_factory: Rc<T::UrlLoaderFactory>,
        callback: TokenCallback,
        mode: Mode,
        token_source: Source,
        features: &FeatureList,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self::with_url_loader_factory_option(
            account_id,
            oauth_consumer_id,
            oauth_consumer,
            token_service,
            primary_account_manager,
            Some(url_loader_factory),
            callback,
            mode,
            token_source,
            features,
            clock,
        )
    }

    /// The constructor that both public ones call. It starts the request at
    /// once, or waits for a refresh token.
    #[allow(clippy::too_many_arguments)]
    fn with_url_loader_factory_option(
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        oauth_consumer: &dyn OAuthConsumer,
        token_service: &'a T,
        primary_account_manager: &'a P,
        url_loader_factory: Option<Rc<T::UrlLoaderFactory>>,
        callback: TokenCallback,
        mode: Mode,
        token_source: Source,
        features: &FeatureList,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let fetch_start_time = clock.now_ticks();
        let mut fetcher = Self {
            account_id: account_id.clone(),
            token_service,
            primary_account_manager,
            url_loader_factory,
            scopes: oauth_consumer.get_scopes().clone(),
            consumer_name: oauth_consumer.get_name().to_owned(),
            callback: Some(callback),
            mode,
            token_source,
            observing_token_service: false,
            access_token_request: None,
            fetch_start_time,
            access_token_request_start_time: TimeTicks::default(),
            oauth_consumer_id,
            features: features.clone(),
            clock,
        };
        if mode == Mode::Immediate || fetcher.is_refresh_token_available() {
            fetcher.start_access_token_request();
            return fetcher;
        }
        // Start observing the token service. The observation ends when a
        // refresh token is obtained and a request is started, or when the
        // fetcher is dropped.
        fetcher.observing_token_service = true;
        fetcher
    }

    /// `AccessTokenFetcher::SetFetchStartTime`. The start time is ignored when
    /// it is null, or after the access token request has started.
    ///
    /// The C++ `base::PassKey<PrimaryAccountAccessTokenFetcher>` argument is
    /// not modeled: the owner of the fetcher calls this method.
    pub fn set_fetch_start_time(&mut self, fetch_start_time: TimeTicks) {
        if fetch_start_time.is_null() || fetch_start_time > self.access_token_request_start_time {
            return;
        }
        self.fetch_start_time = fetch_start_time;
    }

    /// `AccessTokenFetcher::VerifyScopeAccess`.
    ///
    /// # Panics
    ///
    /// Panics (`CHECK`, `NOTREACHED`) when the consumer may not access a
    /// requested scope, as in C++.
    fn verify_scope_access(&self) {
        if self.account_id.empty() {
            // Fetching access tokens for an empty account should fail, but not
            // crash. Verifying the OAuth scopes is thus not needed.
            return;
        }
        // The consumer has privileged access to all scopes.
        if is_privileged_oauth2_consumer(self.oauth_consumer_id) {
            return;
        }
        let is_signed_in = self
            .primary_account_manager
            .has_primary_account(ConsentLevel::Signin);
        // A consumer may access the requested scopes if EVERY scope is either
        // allowlisted for this consumer, unrestricted, or satisfies the sign-in
        // requirements. A forbidden scope triggers a CHECK or NOTREACHED.
        for scope in &self.scopes {
            if is_consumer_allowlisted_for_scope(self.oauth_consumer_id, scope) {
                continue;
            }
            match get_oauth2_scope_restriction(&self.features, scope) {
                OAuth2ScopeRestriction::NoRestriction => continue,
                OAuth2ScopeRestriction::SignedIn => {
                    assert!(
                        is_signed_in,
                        "Consumer '{}' is requesting scope '{scope}' that requires user \
                         to be signed in to the browser. Please check that the user is \
                         signed in to the browser before using this API.",
                        self.consumer_name
                    );
                }
                OAuth2ScopeRestriction::PrivilegedOAuth2Consumer => {
                    panic!(
                        "You are attempting to access a privileged scope '{scope}' without \
                         the required access, please file a bug for access at \
                         https://bugs.chromium.org/p/chromium/issues/list?q=component:\
                         Services>SignIn."
                    );
                }
            }
        }
    }

    /// `AccessTokenFetcher::IsRefreshTokenAvailable`. Only valid in mode
    /// `WaitUntilRefreshTokenAvailable`.
    fn is_refresh_token_available(&self) -> bool {
        debug_assert_eq!(self.mode, Mode::WaitUntilRefreshTokenAvailable);
        match self.token_source {
            Source::Profile => self
                .token_service
                .refresh_token_is_available(&self.account_id),
        }
    }

    /// `AccessTokenFetcher::StartAccessTokenRequest`.
    fn start_access_token_request(&mut self) {
        debug_assert!(self.mode == Mode::Immediate || self.is_refresh_token_available());
        // By the time of starting a request, the fetcher no longer observes the
        // token service.
        debug_assert!(!self.observing_token_service);
        debug_assert!(self.access_token_request.is_none());
        // The token service may fail the request with an error code, which the
        // client gets, so the request is started even without a refresh token.
        self.verify_scope_access();
        self.access_token_request_start_time = self.clock.now_ticks();
        let request = match &self.url_loader_factory {
            Some(factory) => self.token_service.start_request_with_context(
                &self.account_id,
                factory,
                &self.scopes,
                &self.consumer_name,
            ),
            None => self.token_service.start_request(
                &self.account_id,
                &self.scopes,
                &self.consumer_name,
            ),
        };
        self.access_token_request = request;
    }

    /// `OnRefreshTokenAvailable`: called by the embedder when the token service
    /// has a refresh token for `account_id`.
    pub fn on_refresh_token_available(&mut self, account_id: &CoreAccountId) {
        let _ = account_id;
        debug_assert_eq!(self.mode, Mode::WaitUntilRefreshTokenAvailable);
        if !self.is_refresh_token_available() {
            return;
        }
        debug_assert!(self.observing_token_service);
        self.observing_token_service = false;
        self.start_access_token_request();
    }

    /// `OnGetTokenSuccess`: called by the embedder when the request succeeds.
    pub fn on_get_token_success(&mut self, token_response: TokenResponse) {
        // As in C++, the request is destroyed only when this function returns,
        // after the callback has run.
        let _access_token_request = self.access_token_request.take();
        signin_metrics::histograms().record(
            "Signin.AccessTokenFetch.Success",
            self.oauth_consumer_id as i64,
        );
        self.record_latency(true);
        self.run_callback_and_maybe_die(
            GoogleServiceAuthError::auth_error_none(),
            AccessTokenInfo::new(
                token_response.access_token,
                token_response.expiration_time,
                token_response.id_token,
            ),
        );
    }

    /// `OnGetTokenFailure`: called by the embedder when the request fails.
    ///
    /// # Panics
    ///
    /// Panics if `error` has state NONE (`CHECK`).
    pub fn on_get_token_failure(&mut self, error: GoogleServiceAuthError) {
        // As in C++, the request is destroyed only when this function returns,
        // after the callback has run.
        let _access_token_request = self.access_token_request.take();
        assert!(error.state() != State::None);
        let error_str = error_to_string(error.state());
        signin_metrics::histograms().record(
            &format!("Signin.AccessTokenFetch.Failure.{error_str}"),
            self.oauth_consumer_id as i64,
        );
        self.record_latency(false);
        self.run_callback_and_maybe_die(error, AccessTokenInfo::default());
    }

    /// `AccessTokenFetcher::RecordLatency`: records the request, end-to-end and
    /// refresh-token-wait latencies, in milliseconds.
    fn record_latency(&mut self, success: bool) {
        // The start time is always set here. The C++ CHECK is not fatal yet, so
        // a null start time returns early.
        if self.access_token_request_start_time.is_null() {
            return;
        }
        let now = self.clock.now_ticks();
        let request_latency = now - self.access_token_request_start_time;
        let end_to_end_latency = now - self.fetch_start_time;
        let refresh_token_wait_latency =
            self.access_token_request_start_time - self.fetch_start_time;
        let histograms = signin_metrics::histograms();
        let suffix = if success { "Success" } else { "Failure" };
        histograms.record(
            &format!("Signin.AccessTokenFetch.Latency.Request.{suffix}"),
            request_latency.in_millis(),
        );
        histograms.record(
            &format!("Signin.AccessTokenFetch.Latency.EndToEnd.{suffix}"),
            end_to_end_latency.in_millis(),
        );
        histograms.record(
            &format!("Signin.AccessTokenFetch.Latency.RefreshTokenWait.{suffix}"),
            refresh_token_wait_latency.in_millis(),
        );
        // Guard against recording the same request twice.
        self.access_token_request_start_time = TimeTicks::default();
    }

    /// `AccessTokenFetcher::RunCallbackAndMaybeDie`. The callback runs once. The
    /// embedder may drop the fetcher inside it, so nothing runs after it.
    fn run_callback_and_maybe_die(&mut self, error: GoogleServiceAuthError, info: AccessTokenInfo) {
        if let Some(callback) = self.callback.take() {
            callback(error, info);
        }
    }
}

#[cfg(test)]
mod tests {
    //! The C++ tests of `access_token_fetcher_unittest.cc`.
    //!
    //! The C++ fixture uses the real token service, primary account manager and
    //! account tracker. Here [`FakeTokenService`] and [`FakePrimaryAccountManager`]
    //! take their place, and the test calls the methods that the C++ token
    //! service calls back into the fetcher: [`AccessTokenFetcher::on_get_token_success`],
    //! [`AccessTokenFetcher::on_get_token_failure`] and
    //! [`AccessTokenFetcher::on_refresh_token_available`]. The C++ run loops are
    //! not needed, since those calls are synchronous. A request that the C++
    //! token service fails at once is still pending here, and the test delivers
    //! its failure, as the posted task does in C++.

    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    use chromium_base::metrics::Histograms;
    use chromium_base::time::{TestClock, TimeDelta};
    use components_signin_s2::signin_metrics;
    use google_apis_gaia_s1::gaia_constants::{
        ANY_API_OAUTH2_SCOPE, CHROME_SYNC_OAUTH2_SCOPE, GOOGLE_USER_INFO_EMAIL,
        GOOGLE_USER_INFO_PROFILE, OAUTH1_LOGIN_SCOPE,
    };
    use google_apis_gaia_s1::gaia_id::GaiaId;

    /// `kIdTokenEmptyServices`: used just to check that the ID token is passed on.
    const ID_TOKEN_EMPTY_SERVICES: &str = "dummy-header.eyAic2VydmljZXMiOiBbXSB9.dummy-signature";
    const TEST_GAIA_ID: &str = "dummyId";
    const TEST_GAIA_ID2: &str = "dummyId2";

    /// The URL loader factory of the tests. Each one is a different object, so
    /// that the tests can compare them with `Rc::ptr_eq`.
    #[derive(Debug)]
    struct FakeUrlLoaderFactory;

    /// A request that the fake token service has not answered yet.
    struct PendingRequest {
        id: u64,
        account_id: CoreAccountId,
        url_loader_factory: Rc<FakeUrlLoaderFactory>,
    }

    /// The request handle. Dropping it cancels the request, as in C++.
    struct FakeRequest {
        id: u64,
        pending: Rc<RefCell<Vec<PendingRequest>>>,
    }

    impl Drop for FakeRequest {
        fn drop(&mut self) {
            self.pending
                .borrow_mut()
                .retain(|request| request.id != self.id);
        }
    }

    /// The `ProfileOAuth2TokenService` of the tests.
    struct FakeTokenService {
        refresh_tokens: RefCell<Vec<CoreAccountId>>,
        pending: Rc<RefCell<Vec<PendingRequest>>>,
        next_id: Cell<u64>,
        default_factory: Rc<FakeUrlLoaderFactory>,
    }

    impl FakeTokenService {
        fn new() -> Self {
            Self {
                refresh_tokens: RefCell::new(Vec::new()),
                pending: Rc::new(RefCell::new(Vec::new())),
                next_id: Cell::new(0),
                default_factory: Rc::new(FakeUrlLoaderFactory),
            }
        }

        /// `UpdateCredentials`: stores a refresh token for `account_id`. The
        /// embedder then calls `on_refresh_token_available` on the fetchers.
        fn update_credentials(&self, account_id: &CoreAccountId) {
            let mut tokens = self.refresh_tokens.borrow_mut();
            if !tokens.contains(account_id) {
                tokens.push(account_id.clone());
            }
        }

        /// `RevokeCredentials`: removes the refresh token. The pending requests
        /// of the account are answered by the embedder, with an error.
        fn revoke_credentials(&self, account_id: &CoreAccountId) {
            self.refresh_tokens
                .borrow_mut()
                .retain(|account| account != account_id);
        }

        /// The number of requests of `account_id` that are still pending.
        fn pending_count(&self, account_id: &CoreAccountId) -> usize {
            self.pending
                .borrow()
                .iter()
                .filter(|request| &request.account_id == account_id)
                .count()
        }

        /// The URL loader factory of each pending request, in order.
        fn pending_url_loader_factories(&self) -> Vec<Rc<FakeUrlLoaderFactory>> {
            self.pending
                .borrow()
                .iter()
                .map(|request| Rc::clone(&request.url_loader_factory))
                .collect()
        }

        fn default_url_loader_factory(&self) -> Rc<FakeUrlLoaderFactory> {
            Rc::clone(&self.default_factory)
        }

        fn start(
            &self,
            account_id: &CoreAccountId,
            url_loader_factory: Rc<FakeUrlLoaderFactory>,
        ) -> Option<FakeRequest> {
            let id = self.next_id.get();
            self.next_id.set(id + 1);
            self.pending.borrow_mut().push(PendingRequest {
                id,
                account_id: account_id.clone(),
                url_loader_factory,
            });
            Some(FakeRequest {
                id,
                pending: Rc::clone(&self.pending),
            })
        }
    }

    impl ProfileOAuth2TokenService for FakeTokenService {
        type Request = FakeRequest;
        type UrlLoaderFactory = FakeUrlLoaderFactory;

        fn refresh_token_is_available(&self, account_id: &CoreAccountId) -> bool {
            self.refresh_tokens.borrow().contains(account_id)
        }

        fn start_request(
            &self,
            account_id: &CoreAccountId,
            _scopes: &ScopeSet,
            _consumer_name: &str,
        ) -> Option<FakeRequest> {
            self.start(account_id, self.default_url_loader_factory())
        }

        fn start_request_with_context(
            &self,
            account_id: &CoreAccountId,
            url_loader_factory: &Rc<FakeUrlLoaderFactory>,
            _scopes: &ScopeSet,
            _consumer_name: &str,
        ) -> Option<FakeRequest> {
            self.start(account_id, Rc::clone(url_loader_factory))
        }
    }

    /// The primary account manager of the tests.
    #[derive(Default)]
    struct FakePrimaryAccountManager {
        primary_account: RefCell<Option<CoreAccountId>>,
    }

    impl PrimaryAccountManager for FakePrimaryAccountManager {
        /// Every consent level sees the one primary account of the tests.
        fn has_primary_account(&self, _consent_level: ConsentLevel) -> bool {
            self.primary_account.borrow().is_some()
        }
    }

    /// An `OAuthConsumer` with a name and scopes, as in the C++ registry.
    struct FakeConsumer {
        name: String,
        scopes: ScopeSet,
    }

    impl FakeConsumer {
        fn new(name: &str, scopes: &[&str]) -> Self {
            Self {
                name: name.to_owned(),
                scopes: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
            }
        }
    }

    impl OAuthConsumer for FakeConsumer {
        fn get_name(&self) -> &str {
            &self.name
        }

        fn get_scopes(&self) -> &ScopeSet {
            &self.scopes
        }
    }

    /// `OAuthConsumerRegistry::GetOAuthConsumerFromId` for the consumers that the
    /// tests use.
    fn consumer_for(consumer_id: OAuthConsumerId) -> FakeConsumer {
        match consumer_id {
            OAuthConsumerId::Sync => FakeConsumer::new("sync", &[CHROME_SYNC_OAUTH2_SCOPE]),
            OAuthConsumerId::TokenHandleService => {
                FakeConsumer::new("token_handle_service", &[OAUTH1_LOGIN_SCOPE])
            }
            OAuthConsumerId::ProfileDownloader => FakeConsumer::new(
                "profile_downloader",
                &[GOOGLE_USER_INFO_PROFILE, GOOGLE_USER_INFO_EMAIL],
            ),
            OAuthConsumerId::ExtensionsIdentityAPI => {
                FakeConsumer::new("extensions_identity_api", &[ANY_API_OAUTH2_SCOPE])
            }
            OAuthConsumerId::SyncDeviceStatisticsMetrics => FakeConsumer::new(
                "sync_device_statistics_metrics",
                &[CHROME_SYNC_OAUTH2_SCOPE],
            ),
            other => FakeConsumer::new(&format!("{other:?}"), &[]),
        }
    }

    type Fetcher<'a> = AccessTokenFetcher<'a, FakeTokenService, FakePrimaryAccountManager>;
    /// The results that the callbacks of the tests received, in order.
    type CallbackLog = Rc<RefCell<Vec<(GoogleServiceAuthError, AccessTokenInfo)>>>;

    fn new_callback_log() -> CallbackLog {
        Rc::new(RefCell::new(Vec::new()))
    }

    fn token_callback(log: &CallbackLog) -> TokenCallback {
        let log = Rc::clone(log);
        Box::new(move |error, info| log.borrow_mut().push((error, info)))
    }

    /// `access_token_info()` of the C++ fixture.
    fn access_token_info() -> AccessTokenInfo {
        AccessTokenInfo::new(
            "access token".to_owned(),
            Time::UNIX_EPOCH + TimeDelta::from_secs(3600),
            ID_TOKEN_EMPTY_SERVICES.to_owned(),
        )
    }

    /// The response that the token service gives for `access_token_info()`.
    fn token_response() -> TokenResponse {
        let info = access_token_info();
        TokenResponse {
            access_token: info.token.clone(),
            expiration_time: info.expiration_time,
            id_token: info.id_token.clone(),
        }
    }

    /// The results of `log`, compared with `expected`.
    fn callbacks_are(
        log: &CallbackLog,
        expected: &[(GoogleServiceAuthError, AccessTokenInfo)],
    ) -> bool {
        let received = log.borrow();
        received.len() == expected.len()
            && received
                .iter()
                .zip(expected)
                .all(|((error, info), (want_error, want_info))| {
                    error == want_error && info == want_info
                })
    }

    /// The message of the panic that `check` raises, if it panics.
    fn panic_message(check: impl FnOnce()) -> Option<String> {
        let payload = catch_unwind(AssertUnwindSafe(check)).err()?;
        if let Some(message) = payload.downcast_ref::<String>() {
            return Some(message.clone());
        }
        payload
            .downcast_ref::<&str>()
            .map(|message| (*message).to_owned())
    }

    /// `base::HistogramTester`: looks only at the samples that were recorded
    /// after it was created.
    struct HistogramTester {
        histograms: Histograms,
        start: BTreeMap<&'static str, usize>,
    }

    /// Every histogram of the access token fetcher, for the prefix check.
    const FETCHER_HISTOGRAMS: [&str; 9] = [
        "Signin.AccessTokenFetch.Latency.EndToEnd.Success",
        "Signin.AccessTokenFetch.Latency.EndToEnd.Failure",
        "Signin.AccessTokenFetch.Latency.Request.Success",
        "Signin.AccessTokenFetch.Latency.Request.Failure",
        "Signin.AccessTokenFetch.Latency.RefreshTokenWait.Success",
        "Signin.AccessTokenFetch.Latency.RefreshTokenWait.Failure",
        "Signin.AccessTokenFetch.Success",
        "Signin.AccessTokenFetch.Failure.RequestCanceled",
        "Signin.AccessTokenFetch.Failure.ServiceUnavailable",
    ];

    impl HistogramTester {
        fn new() -> Self {
            let histograms = signin_metrics::histograms();
            let start = FETCHER_HISTOGRAMS
                .iter()
                .map(|name| (*name, histograms.total(name)))
                .collect();
            Self { histograms, start }
        }

        fn samples(&self, name: &str) -> Vec<i64> {
            let start = self.start.get(name).copied().unwrap_or(0);
            self.histograms
                .samples(name)
                .into_iter()
                .skip(start)
                .collect()
        }

        fn expect_unique_time_sample(&self, name: &str, delta: TimeDelta, count: usize) {
            assert!(
                self.samples(name) == vec![delta.in_millis(); count],
                "{name}: {:?}",
                self.samples(name)
            );
        }

        fn expect_total_count(&self, name: &str, count: usize) {
            assert_eq!(self.samples(name).len(), count, "{name}");
        }
    }

    /// The fixture: the fake token service, the primary account manager, the
    /// clock and the features.
    struct Fixture {
        token_service: FakeTokenService,
        primary_account_manager: FakePrimaryAccountManager,
        clock: TestClock,
        features: FeatureList,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                token_service: FakeTokenService::new(),
                primary_account_manager: FakePrimaryAccountManager::default(),
                clock: TestClock::default(),
                features: FeatureList::default(),
            }
        }

        /// `FastForwardBy`.
        fn fast_forward_by(&self, delta: TimeDelta) {
            self.clock.advance(delta);
        }

        /// The account ID of a Gaia ID. The account tracker is not needed for it.
        fn account(gaia_id: &str) -> CoreAccountId {
            CoreAccountId::from_gaia_id(&GaiaId::new(gaia_id.to_owned()))
        }

        /// `SetPrimaryAccount`: returns the account ID.
        fn set_primary_account(&self, gaia_id: &str) -> CoreAccountId {
            let account_id = Self::account(gaia_id);
            *self.primary_account_manager.primary_account.borrow_mut() = Some(account_id.clone());
            account_id
        }

        /// A fetcher for `account_id`, with `consumer`. It starts a request, or
        /// waits for a refresh token, as `mode` says.
        fn create_fetcher(
            &self,
            account_id: &CoreAccountId,
            consumer_id: OAuthConsumerId,
            consumer: &FakeConsumer,
            url_loader_factory: Option<Rc<FakeUrlLoaderFactory>>,
            mode: Mode,
            log: &CallbackLog,
        ) -> Fetcher<'_> {
            let clock: Rc<dyn Clock> = Rc::new(self.clock.clone());
            match url_loader_factory {
                None => AccessTokenFetcher::new(
                    account_id,
                    consumer_id,
                    consumer,
                    &self.token_service,
                    &self.primary_account_manager,
                    token_callback(log),
                    mode,
                    Source::Profile,
                    &self.features,
                    clock,
                ),
                Some(factory) => AccessTokenFetcher::new_with_url_loader_factory(
                    account_id,
                    consumer_id,
                    consumer,
                    &self.token_service,
                    &self.primary_account_manager,
                    factory,
                    token_callback(log),
                    mode,
                    Source::Profile,
                    &self.features,
                    clock,
                ),
            }
        }

        /// `CreateFetcher(account_id, callback, mode)`: the sync consumer.
        fn sync_fetcher(
            &self,
            account_id: &CoreAccountId,
            mode: Mode,
            log: &CallbackLog,
        ) -> Fetcher<'_> {
            self.create_fetcher(
                account_id,
                OAuthConsumerId::Sync,
                &consumer_for(OAuthConsumerId::Sync),
                None,
                mode,
                log,
            )
        }

        /// The C++ `VerifyScopeAccess`: the fetcher for `consumer` must start a
        /// request for `account_id`, which succeeds.
        fn verify_scope_access(
            &self,
            account_id: &CoreAccountId,
            consumer_id: OAuthConsumerId,
            consumer: &FakeConsumer,
        ) {
            let log = new_callback_log();
            self.token_service.update_credentials(account_id);
            let fetcher = self.create_fetcher(
                account_id,
                consumer_id,
                consumer,
                None,
                Mode::WaitUntilRefreshTokenAvailable,
                &log,
            );
            assert_eq!(self.token_service.pending_count(account_id), 1);
            let mut fetcher = fetcher;
            fetcher.on_get_token_success(token_response());
            assert!(callbacks_are(
                &log,
                &[(
                    GoogleServiceAuthError::auth_error_none(),
                    access_token_info()
                )]
            ));
        }
    }

    #[test]
    fn empty_account_fails_but_does_not_crash() {
        let fixture = Fixture::new();
        let log = new_callback_log();

        // The request is started, and the token service fails it, since there is
        // no refresh token for the empty account.
        let mut fetcher = fixture.sync_fetcher(&CoreAccountId::default(), Mode::Immediate, &log);
        assert_eq!(
            fixture
                .token_service
                .pending_count(&CoreAccountId::default()),
            1
        );
        fetcher.on_get_token_failure(GoogleServiceAuthError::create_account_not_found());

        assert!(callbacks_are(
            &log,
            &[(
                GoogleServiceAuthError::create_account_not_found(),
                AccessTokenInfo::default()
            )]
        ));
    }

    #[test]
    fn one_shot_should_call_back_on_fulfilled_request() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let mut fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);
        assert_eq!(fixture.token_service.pending_count(&account_id), 1);

        fetcher.on_get_token_success(token_response());
        assert!(callbacks_are(
            &log,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info()
            )]
        ));
    }

    #[test]
    fn wait_until_available_should_call_back_on_fulfilled_request() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        // The refresh token is already available, so the request starts at once.
        let mut fetcher =
            fixture.sync_fetcher(&account_id, Mode::WaitUntilRefreshTokenAvailable, &log);
        assert_eq!(fixture.token_service.pending_count(&account_id), 1);

        fetcher.on_get_token_success(token_response());
        assert!(callbacks_are(
            &log,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info()
            )]
        ));
    }

    #[test]
    fn wait_until_available_should_call_back_on_fulfilled_request_after_token_available() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);

        // Without a refresh token, the fetcher only waits for it.
        let mut fetcher =
            fixture.sync_fetcher(&account_id, Mode::WaitUntilRefreshTokenAvailable, &log);
        assert_eq!(fixture.token_service.pending_count(&account_id), 0);
        assert!(log.borrow().is_empty());

        // Once the refresh token is available, the request starts.
        fixture.token_service.update_credentials(&account_id);
        fetcher.on_refresh_token_available(&account_id);
        assert_eq!(fixture.token_service.pending_count(&account_id), 1);
        assert!(log.borrow().is_empty());

        fetcher.on_get_token_success(token_response());
        assert!(callbacks_are(
            &log,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info()
            )]
        ));
    }

    #[test]
    fn wait_until_available_should_ignore_refresh_token_for_different_account() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        let other_account_id = Fixture::account(TEST_GAIA_ID2);

        let mut fetcher =
            fixture.sync_fetcher(&account_id, Mode::WaitUntilRefreshTokenAvailable, &log);

        // A refresh token for a different account makes no difference.
        fixture.token_service.update_credentials(&other_account_id);
        fetcher.on_refresh_token_available(&other_account_id);
        assert_eq!(fixture.token_service.pending_count(&account_id), 0);
        assert_eq!(fixture.token_service.pending_count(&other_account_id), 0);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn should_not_reply_if_destroyed() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);
        assert_eq!(fixture.token_service.pending_count(&account_id), 1);

        // Destroying the fetcher cancels its request, so no answer reaches it.
        drop(fetcher);
        assert_eq!(fixture.token_service.pending_count(&account_id), 0);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn returns_error_when_account_has_no_refresh_token() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);

        // The account has no refresh token, so the token service fails the request.
        let mut fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);
        assert_eq!(fixture.token_service.pending_count(&account_id), 1);
        fetcher.on_get_token_failure(GoogleServiceAuthError::create_account_not_found());

        assert!(callbacks_are(
            &log,
            &[(
                GoogleServiceAuthError::create_account_not_found(),
                AccessTokenInfo::default()
            )]
        ));
    }

    #[test]
    fn canceled_access_token_request() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let mut fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);

        // A canceled access token request results in a callback.
        fetcher.on_get_token_failure(GoogleServiceAuthError::create_request_canceled());
        assert!(callbacks_are(
            &log,
            &[(
                GoogleServiceAuthError::create_request_canceled(),
                AccessTokenInfo::default()
            )]
        ));
    }

    #[test]
    fn refresh_token_revoked() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let mut fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);

        // Revoking the refresh token leaves the request pending until the token
        // service fails it. The fetcher does not retry.
        fixture.token_service.revoke_credentials(&account_id);
        assert!(!fixture
            .token_service
            .refresh_token_is_available(&account_id));
        assert_eq!(fixture.token_service.pending_count(&account_id), 1);
        fetcher.on_get_token_failure(GoogleServiceAuthError::create_account_not_found());
        assert!(callbacks_are(
            &log,
            &[(
                GoogleServiceAuthError::create_account_not_found(),
                AccessTokenInfo::default()
            )]
        ));
        assert_eq!(fixture.token_service.pending_count(&account_id), 0);
    }

    #[test]
    fn failed_access_token_request() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let mut fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);

        // The callback gets an empty access token.
        let error = GoogleServiceAuthError::from_service_unavailable("");
        fetcher.on_get_token_failure(error.clone());
        assert!(callbacks_are(&log, &[(error, AccessTokenInfo::default())]));
    }

    #[test]
    fn records_end_to_end_and_request_latency() {
        let fixture = Fixture::new();
        let histogram_tester = HistogramTester::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);

        // The refresh token is not available yet, so the fetcher waits for it.
        let mut fetcher =
            fixture.sync_fetcher(&account_id, Mode::WaitUntilRefreshTokenAvailable, &log);
        fixture.fast_forward_by(TimeDelta::from_secs(1));

        // The refresh token becomes available, which starts the request.
        fixture.token_service.update_credentials(&account_id);
        fetcher.on_refresh_token_available(&account_id);
        assert_eq!(fixture.token_service.pending_count(&account_id), 1);

        // The request completes 200ms later.
        fixture.fast_forward_by(TimeDelta::from_millis(200));
        fetcher.on_get_token_success(token_response());
        assert!(callbacks_are(
            &log,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info()
            )]
        ));

        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.EndToEnd.Success",
            TimeDelta::from_millis(1200),
            1,
        );
        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.Request.Success",
            TimeDelta::from_millis(200),
            1,
        );
        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.RefreshTokenWait.Success",
            TimeDelta::from_secs(1),
            1,
        );
        histogram_tester.expect_total_count("Signin.AccessTokenFetch.Latency.EndToEnd.Failure", 0);
        histogram_tester.expect_total_count("Signin.AccessTokenFetch.Latency.Request.Failure", 0);
        histogram_tester.expect_total_count(
            "Signin.AccessTokenFetch.Latency.RefreshTokenWait.Failure",
            0,
        );
    }

    #[test]
    fn records_zero_refresh_token_wait_when_no_wait_needed() {
        let fixture = Fixture::new();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        for mode in [Mode::WaitUntilRefreshTokenAvailable, Mode::Immediate] {
            let histogram_tester = HistogramTester::new();
            let log = new_callback_log();
            let mut fetcher = fixture.sync_fetcher(&account_id, mode, &log);
            assert_eq!(fixture.token_service.pending_count(&account_id), 1);

            fixture.fast_forward_by(TimeDelta::from_millis(200));
            fetcher.on_get_token_success(token_response());
            assert!(callbacks_are(
                &log,
                &[(
                    GoogleServiceAuthError::auth_error_none(),
                    access_token_info()
                )]
            ));

            histogram_tester.expect_unique_time_sample(
                "Signin.AccessTokenFetch.Latency.RefreshTokenWait.Success",
                TimeDelta::default(),
                1,
            );
            histogram_tester.expect_total_count(
                "Signin.AccessTokenFetch.Latency.RefreshTokenWait.Failure",
                0,
            );
        }
    }

    #[test]
    fn records_refresh_token_wait_latency_on_failure() {
        let fixture = Fixture::new();
        let histogram_tester = HistogramTester::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);

        let mut fetcher =
            fixture.sync_fetcher(&account_id, Mode::WaitUntilRefreshTokenAvailable, &log);
        fixture.fast_forward_by(TimeDelta::from_millis(500));

        fixture.token_service.update_credentials(&account_id);
        fetcher.on_refresh_token_available(&account_id);
        fixture.fast_forward_by(TimeDelta::from_millis(300));

        let error = GoogleServiceAuthError::from_service_unavailable("");
        fetcher.on_get_token_failure(error.clone());
        assert!(callbacks_are(&log, &[(error, AccessTokenInfo::default())]));

        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.EndToEnd.Failure",
            TimeDelta::from_millis(800),
            1,
        );
        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.Request.Failure",
            TimeDelta::from_millis(300),
            1,
        );
        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.RefreshTokenWait.Failure",
            TimeDelta::from_millis(500),
            1,
        );
        histogram_tester.expect_total_count(
            "Signin.AccessTokenFetch.Latency.RefreshTokenWait.Success",
            0,
        );
    }

    #[test]
    fn records_latency_on_failure() {
        let fixture = Fixture::new();
        let histogram_tester = HistogramTester::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let mut fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);
        fixture.fast_forward_by(TimeDelta::from_millis(300));

        let error = GoogleServiceAuthError::from_service_unavailable("");
        fetcher.on_get_token_failure(error.clone());
        assert!(callbacks_are(&log, &[(error, AccessTokenInfo::default())]));

        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.EndToEnd.Failure",
            TimeDelta::from_millis(300),
            1,
        );
        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.Request.Failure",
            TimeDelta::from_millis(300),
            1,
        );
        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.RefreshTokenWait.Failure",
            TimeDelta::default(),
            1,
        );
    }

    #[test]
    fn records_request_canceled_error_as_failure() {
        let fixture = Fixture::new();
        let histogram_tester = HistogramTester::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let mut fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);
        fixture.fast_forward_by(TimeDelta::from_millis(100));

        let error = GoogleServiceAuthError::create_request_canceled();
        fetcher.on_get_token_failure(error.clone());
        assert!(callbacks_are(&log, &[(error, AccessTokenInfo::default())]));

        histogram_tester.expect_total_count("Signin.AccessTokenFetch.Failure.RequestCanceled", 1);
        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.EndToEnd.Failure",
            TimeDelta::from_millis(100),
            1,
        );
        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.Request.Failure",
            TimeDelta::from_millis(100),
            1,
        );
        histogram_tester.expect_unique_time_sample(
            "Signin.AccessTokenFetch.Latency.RefreshTokenWait.Failure",
            TimeDelta::default(),
            1,
        );
    }

    #[test]
    fn does_not_record_latency_if_destroyed() {
        let fixture = Fixture::new();
        let histogram_tester = HistogramTester::new();
        let log = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);
        drop(fetcher);

        for name in FETCHER_HISTOGRAMS {
            if name.starts_with("Signin.AccessTokenFetch.Latency.") {
                histogram_tester.expect_total_count(name, 0);
            }
        }
    }

    #[test]
    fn multiple_requests_for_same_account_fulfilled() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let log2 = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let mut fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);
        let mut fetcher2 = fixture.sync_fetcher(&account_id, Mode::Immediate, &log2);
        assert_eq!(fixture.token_service.pending_count(&account_id), 2);

        fetcher.on_get_token_success(token_response());
        fetcher2.on_get_token_success(token_response());
        let expected = [(
            GoogleServiceAuthError::auth_error_none(),
            access_token_info(),
        )];
        assert!(callbacks_are(&log, &expected));
        assert!(callbacks_are(&log2, &expected));
    }

    #[test]
    fn multiple_requests_for_different_accounts_fulfilled() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let log2 = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let mut fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);

        // A second account gets its own request.
        let account_id2 = Fixture::account(TEST_GAIA_ID2);
        fixture.token_service.update_credentials(&account_id2);
        let mut fetcher2 = fixture.sync_fetcher(&account_id2, Mode::Immediate, &log2);
        assert_eq!(fixture.token_service.pending_count(&account_id), 1);
        assert_eq!(fixture.token_service.pending_count(&account_id2), 1);

        fetcher.on_get_token_success(token_response());
        assert!(callbacks_are(
            &log,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info()
            )]
        ));
        fetcher2.on_get_token_success(token_response());
        assert!(callbacks_are(
            &log2,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info()
            )]
        ));
    }

    #[test]
    fn multiple_requests_for_different_accounts_canceled_and_fulfilled() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let log2 = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let mut fetcher = fixture.sync_fetcher(&account_id, Mode::Immediate, &log);

        let account_id2 = Fixture::account(TEST_GAIA_ID2);
        fixture.token_service.update_credentials(&account_id2);
        let mut fetcher2 = fixture.sync_fetcher(&account_id2, Mode::Immediate, &log2);

        // Canceling the first request calls back the first fetcher only.
        let error = GoogleServiceAuthError::create_request_canceled();
        fetcher.on_get_token_failure(error.clone());
        assert!(callbacks_are(&log, &[(error, AccessTokenInfo::default())]));
        assert!(log2.borrow().is_empty());

        fetcher2.on_get_token_success(token_response());
        assert!(callbacks_are(
            &log2,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info()
            )]
        ));
    }

    #[test]
    fn fetcher_with_custom_url_loader_factory() {
        let fixture = Fixture::new();
        let log = new_callback_log();
        let log2 = new_callback_log();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        // The request uses the URL loader factory that the caller gives.
        let factory = Rc::new(FakeUrlLoaderFactory);
        let mut fetcher = fixture.create_fetcher(
            &account_id,
            OAuthConsumerId::Sync,
            &consumer_for(OAuthConsumerId::Sync),
            Some(Rc::clone(&factory)),
            Mode::Immediate,
            &log,
        );
        let pending = fixture.token_service.pending_url_loader_factories();
        assert_eq!(pending.len(), 1);
        assert!(Rc::ptr_eq(&pending[0], &factory));

        fetcher.on_get_token_success(token_response());
        assert!(callbacks_are(
            &log,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info()
            )]
        ));

        // Without a factory, the request uses the default one of the token service.
        let account_id2 = Fixture::account(TEST_GAIA_ID2);
        fixture.token_service.update_credentials(&account_id2);
        let mut fetcher2 = fixture.sync_fetcher(&account_id2, Mode::Immediate, &log2);
        let pending2 = fixture.token_service.pending_url_loader_factories();
        assert_eq!(pending2.len(), 1);
        assert!(Rc::ptr_eq(
            &pending2[0],
            &fixture.token_service.default_url_loader_factory()
        ));

        fetcher2.on_get_token_success(token_response());
        assert!(callbacks_are(
            &log2,
            &[(
                GoogleServiceAuthError::auth_error_none(),
                access_token_info()
            )]
        ));
    }

    #[test]
    fn fetcher_with_unrestricted_oauth2_scope() {
        let fixture = Fixture::new();
        let account_id = Fixture::account(TEST_GAIA_ID);
        assert!(!fixture
            .primary_account_manager
            .has_primary_account(ConsentLevel::Signin));
        fixture.verify_scope_access(
            &account_id,
            OAuthConsumerId::ProfileDownloader,
            &consumer_for(OAuthConsumerId::ProfileDownloader),
        );
    }

    /// A request with a signed-in client accessing an OAuth2 API that requires
    /// sign-in is fulfilled.
    #[test]
    fn fetcher_with_signed_in_client_access_to_consent_api() {
        let fixture = Fixture::new();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.verify_scope_access(
            &account_id,
            OAuthConsumerId::TokenHandleService,
            &consumer_for(OAuthConsumerId::TokenHandleService),
        );
    }

    /// A request with a privileged client accessing a privileged OAuth2 API is
    /// fulfilled.
    #[test]
    fn fetcher_with_privileged_client_access_to_privileged_api() {
        let fixture = Fixture::new();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.verify_scope_access(
            &account_id,
            OAuthConsumerId::ExtensionsIdentityAPI,
            &consumer_for(OAuthConsumerId::ExtensionsIdentityAPI),
        );
    }

    /// A request with a privileged client accessing an OAuth2 API that requires
    /// sign-in is fulfilled.
    #[test]
    fn fetcher_with_privileged_client_access_to_consent_api() {
        let fixture = Fixture::new();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.verify_scope_access(
            &account_id,
            OAuthConsumerId::ExtensionsIdentityAPI,
            &consumer_for(OAuthConsumerId::TokenHandleService),
        );
    }

    /// A request with a signed-in client accessing a privileged OAuth2 API fails.
    #[test]
    fn fetcher_with_signed_in_client_access_to_privileged_api() {
        let fixture = Fixture::new();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        let message = panic_message(|| {
            fixture.verify_scope_access(
                &account_id,
                OAuthConsumerId::TokenHandleService,
                &consumer_for(OAuthConsumerId::ExtensionsIdentityAPI),
            );
        });
        assert!(message.is_some_and(
            |message| message.contains("You are attempting to access a privileged scope")
        ));
    }

    /// A request with an allowlisted consumer accessing an OAuth2 API that
    /// requires sign-in is fulfilled even if the user is not signed in as
    /// primary. A forbidden scope or consumer fails.
    #[test]
    fn fetcher_with_allowlisted_consumer_access_to_signed_in_api() {
        let fixture = Fixture::new();
        let account_id = Fixture::account(TEST_GAIA_ID);
        assert!(!fixture
            .primary_account_manager
            .has_primary_account(ConsentLevel::Signin));
        fixture.verify_scope_access(
            &account_id,
            OAuthConsumerId::SyncDeviceStatisticsMetrics,
            &consumer_for(OAuthConsumerId::SyncDeviceStatisticsMetrics),
        );

        let message = panic_message(|| {
            fixture.verify_scope_access(
                &account_id,
                OAuthConsumerId::SyncDeviceStatisticsMetrics,
                &FakeConsumer::new("sync_device_statistics_metrics", &[OAUTH1_LOGIN_SCOPE]),
            );
        });
        assert!(message.is_some_and(
            |message| message.contains("requires user to be signed in to the browser")
        ));

        let message = panic_message(|| {
            fixture.verify_scope_access(
                &account_id,
                OAuthConsumerId::OptimizationGuideGetHints,
                &consumer_for(OAuthConsumerId::SyncDeviceStatisticsMetrics),
            );
        });
        assert!(message.is_some_and(
            |message| message.contains("requires user to be signed in to the browser")
        ));
    }

    /// The request is destroyed only after the callback has run, as in C++: while
    /// the callback runs, the token service still holds the request.
    #[test]
    fn request_is_destroyed_after_callback_runs() {
        let fixture = Fixture::new();
        let account_id = fixture.set_primary_account(TEST_GAIA_ID);
        fixture.token_service.update_credentials(&account_id);

        let pending = Rc::clone(&fixture.token_service.pending);
        let pending_in_callback = Rc::new(Cell::new(None));
        let seen = Rc::clone(&pending_in_callback);
        let callback_pending = Rc::clone(&pending);
        let callback: TokenCallback = Box::new(move |_error, _info| {
            seen.set(Some(callback_pending.borrow().len()));
        });
        let consumer = consumer_for(OAuthConsumerId::Sync);
        let mut fetcher = AccessTokenFetcher::new(
            &account_id,
            OAuthConsumerId::Sync,
            &consumer,
            &fixture.token_service,
            &fixture.primary_account_manager,
            callback,
            Mode::Immediate,
            Source::Profile,
            &fixture.features,
            Rc::new(fixture.clock.clone()),
        );
        assert_eq!(fixture.token_service.pending_count(&account_id), 1);

        fetcher.on_get_token_success(token_response());
        assert_eq!(pending_in_callback.get(), Some(1));
        assert_eq!(fixture.token_service.pending_count(&account_id), 0);
    }

    /// A request with an allowlisted consumer accessing a mix of allowlisted and
    /// unrestricted scopes is fulfilled, but fails if any forbidden scope is
    /// requested.
    #[test]
    fn fetcher_with_mixed_scopes() {
        let fixture = Fixture::new();
        let account_id = Fixture::account(TEST_GAIA_ID);
        assert!(!fixture
            .primary_account_manager
            .has_primary_account(ConsentLevel::Signin));

        // Allowlisted and public scopes: the request succeeds.
        fixture.verify_scope_access(
            &account_id,
            OAuthConsumerId::SyncDeviceStatisticsMetrics,
            &FakeConsumer::new(
                "sync_device_statistics_metrics",
                &[CHROME_SYNC_OAUTH2_SCOPE, GOOGLE_USER_INFO_EMAIL],
            ),
        );

        // Allowlisted and forbidden scopes: the request fails.
        let message = panic_message(|| {
            fixture.verify_scope_access(
                &account_id,
                OAuthConsumerId::SyncDeviceStatisticsMetrics,
                &FakeConsumer::new(
                    "sync_device_statistics_metrics",
                    &[CHROME_SYNC_OAUTH2_SCOPE, OAUTH1_LOGIN_SCOPE],
                ),
            );
        });
        assert!(message.is_some_and(
            |message| message.contains("requires user to be signed in to the browser")
        ));
    }
}
