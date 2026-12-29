// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fake internal services for the tests of [`super::IdentityManager`].
//!
//! The internal services of the C++ identity manager (`PrimaryAccountManager`,
//! `AccountTrackerService`, `ProfileOAuth2TokenService`, `GaiaCookieManagerService`
//! and the mutators) have no crate. This module models the state that those
//! services keep, for the calls that the tests make. The services do not call
//! the identity manager directly. They put the events of the C++ observer
//! callbacks into a queue in [`World`], and the test fixture delivers them with
//! [`super::unittest::Env`], after the borrow of the state is released, as the
//! C++ observers run after the state changed.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::binding_key_registration_token_result::BindingKeyRegistrationTokenResult;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::diagnostics_provider::DiagnosticsProvider;
use components_signin_s1::load_credentials_state::LoadCredentialsState;
use components_signin_s1::set_accounts_in_cookie_result::SetAccountsInCookieResult;
use components_signin_s1::token_binding_info::TokenBindingInfo;
use components_signin_s1::tribool::Tribool;
use components_signin_s2::accounts_mutator::AccountsMutator;
use components_signin_s2::primary_account_mutator::{PrimaryAccountError, PrimaryAccountMutator};
use components_signin_s2::signin_metrics::{
    AccessPoint, ProfileSignout, SourceForRefreshTokenOperation,
};
use components_signin_s3::signin_switches::ENABLE_MTLS_TOKEN_BINDING;
use components_signin_s5::access_token_fetcher::{
    OAuthConsumer, PrimaryAccountManager, ProfileOAuth2TokenService, ScopeSet,
};
use components_signin_s5::account_info::{AccountCapabilitiesApi, AccountInfo, CoreAccountInfo};
use crypto_obsolete_s1::sign::SignatureKind;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::ListedAccount;
use google_apis_gaia_s1::gaia_constants::CHROME_SYNC_OAUTH2_SCOPE;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

use super::{
    AccountFetcherForIdentityManager, AccountTrackerForIdentityManager,
    GaiaCookieManagerForIdentityManager, IdentityManagerServices, PrimaryAccountChangeEvent,
    PrimaryAccountManagerForIdentityManager, SigninClientForIdentityManager,
    TokenServiceForIdentityManager,
};
use crate::primary_account_change_event::{
    EventSource, PrimaryAccountChangeEvent as ChangeEvent, State as PrimaryState,
};

/// The capabilities of the fake accounts. None is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TestCapabilities;

impl AccountCapabilitiesApi for TestCapabilities {
    fn update_with(&mut self, _other: &Self) -> bool {
        false
    }
    fn is_subject_to_enterprise_features(&self) -> Tribool {
        Tribool::Unknown
    }
    fn can_use_edu_features(&self) -> Tribool {
        Tribool::Unknown
    }
    fn can_have_email_address_displayed(&self) -> Tribool {
        Tribool::Unknown
    }
}

/// `CreateAccountNotFound` and the other states that a token can be in.
#[derive(Clone)]
pub struct TokenRecord {
    /// The binding of the token.
    pub binding: TokenBindingInfo,
    /// The persistent error of the token. `AuthErrorNone` when there is none.
    pub error: GoogleServiceAuthError,
}

/// The primary account change of the fake `PrimaryAccountManager`: the port
/// of the `PrimaryAccountChangeEvent` that the C++ manager sends.
#[derive(Clone, Debug, PartialEq)]
pub struct FakePrimaryEvent {
    event: ChangeEvent,
}

impl PrimaryAccountChangeEvent for FakePrimaryEvent {
    fn current_primary_account_id(&self) -> CoreAccountId {
        self.event
            .get_current_state()
            .primary_account
            .account_id
            .clone()
    }
    fn current_consent_level(&self) -> ConsentLevel {
        self.event.get_current_state().consent_level
    }
    fn to_event(&self) -> ChangeEvent {
        self.event.clone()
    }
}

/// The state of the fake primary account before a change: the primary account,
/// with the consent level of the sync flag.
fn previous_primary_state(world: &World) -> PrimaryState {
    let consent_level = if world.sync_consent {
        ConsentLevel::Sync
    } else {
        ConsentLevel::Signin
    };
    PrimaryState::new(world.primary.clone().unwrap_or_default(), consent_level)
}

/// A notification that the fake services owe to the identity manager.
pub enum Event {
    /// `PrimaryAccountManager::Observer::OnPrimaryAccountChanged`.
    PrimaryChanged(FakePrimaryEvent),
    /// `ProfileOAuth2TokenService::Observer::OnRefreshTokenAvailable`.
    RefreshTokenAvailable(CoreAccountId),
    /// `ProfileOAuth2TokenService::Observer::OnRefreshTokenRevoked`.
    RefreshTokenRevoked(CoreAccountId),
    /// `ProfileOAuth2TokenService::Observer::OnAuthErrorChanged`.
    AuthErrorChanged(CoreAccountId, GoogleServiceAuthError),
    /// `ProfileOAuth2TokenService::Observer::OnRefreshTokensLoaded`.
    RefreshTokensLoaded,
    /// `AccountTrackerService::Observer::OnAccountRemoved`.
    AccountRemoved(AccountInfo<TestCapabilities>),
    /// `OAuth2AccessTokenManager::Diagnostics::OnAccessTokenRemoved`.
    AccessTokenRemoved(CoreAccountId, ScopeSet),
    /// `OAuth2AccessTokenManager::Diagnostics::OnAccessTokenRequested`, with the
    /// account, the consumer name and the scopes of the request.
    AccessTokenRequested(CoreAccountId, String, ScopeSet),
    /// `OAuth2AccessTokenManager::Diagnostics::OnAccessTokenRequestCompleted`,
    /// with the account, the consumer name, the scopes, the error and the
    /// expiration time of the token.
    AccessTokenRequestCompleted(
        CoreAccountId,
        String,
        ScopeSet,
        GoogleServiceAuthError,
        Time,
    ),
    /// `IdentityManager::OnAccountUpdated`: the account tracker has an updated
    /// account.
    AccountUpdated(AccountInfo<TestCapabilities>),
    /// `ProfileOAuth2TokenService::Observer::OnEndBatchChanges`: the end of the
    /// batch of refresh token changes.
    EndBatchChanges,
    /// `GaiaCookieManagerService::Observer::OnGaiaAccountsInCookieUpdated`, with
    /// the accounts that the list request returned and its error. The cache of
    /// the cookie manager takes the accounts when the event is delivered.
    CookieListUpdated(AccountsInCookieJarInfo, GoogleServiceAuthError),
    /// `GaiaCookieManagerService::Observer::OnCookieChange` for the cookie that
    /// the user deleted, which is `OnGaiaCookieDeletedByUserAction`.
    CookieDeletedByUser,
}

/// The response of the fake Gaia service to a list-accounts request.
#[derive(Clone, Debug)]
pub enum ListAccountsResponse {
    /// The service lists these accounts.
    Accounts(Vec<ListedAccountParams>),
    /// The response cannot be parsed, even after the retry.
    Unexpected,
}

/// The parameters of one listed account, as the Gaia test helpers take them.
#[derive(Clone, Debug)]
pub struct ListedAccountParams {
    /// The email of the account.
    pub email: String,
    /// The Gaia id of the account.
    pub gaia_id: GaiaId,
    /// Whether the session of the account is valid.
    pub valid: bool,
    /// Whether the account is signed out.
    pub signed_out: bool,
    /// Whether the account is verified.
    pub verified: bool,
}

/// The state of the fake services.
#[derive(Default)]
pub struct World {
    /// The accounts of `AccountTrackerService`.
    pub accounts: BTreeMap<CoreAccountId, AccountInfo<TestCapabilities>>,
    /// The primary account of `PrimaryAccountManager`, with or without sync.
    pub primary: Option<CoreAccountInfo>,
    /// Whether the primary account has sync consent.
    pub sync_consent: bool,
    /// The refresh tokens of `ProfileOAuth2TokenService`.
    pub tokens: BTreeMap<CoreAccountId, TokenRecord>,
    /// `ProfileOAuth2TokenService::AreAllCredentialsLoaded`.
    pub all_credentials_loaded: bool,
    /// The feature list of the token service, which checks the mTLS feature.
    pub features: FeatureList,
    /// Notifications that were not delivered yet.
    pub events: Vec<Event>,
    /// The response of the Gaia service to a list-accounts request.
    pub list_accounts_response: Option<ListAccountsResponse>,
    /// The accounts of the cookie cache of `GaiaCookieManagerService`. Empty
    /// and not fresh until the first list-accounts response is delivered.
    pub cookie_cache: Option<AccountsInCookieJarInfo>,
    /// Whether `GaiaCookieManagerService::InitCookieListener` was called.
    pub cookie_listener_initialized: bool,
    /// The access token requests that are waiting for a response, in the order
    /// of the requests.
    pub pending_token_requests: Vec<PendingTokenRequest>,
    /// Whether the token service answers each access token request at once, with
    /// a token, as the C++ `set_auto_post_fetch_response_on_message_loop`.
    pub auto_post_fetch_response: bool,
    /// How many times `RemoveAccessTokenDiagnosticsObserver` was called on the
    /// token service.
    pub diagnostics_observer_removals: usize,
    /// The access token given to the last `InvalidateAccessToken` call.
    pub invalidated_access_token: Option<String>,
}

/// An access token request that waits for its response.
#[derive(Clone, Debug)]
pub struct PendingTokenRequest {
    /// The account of the request.
    pub account_id: CoreAccountId,
    /// The scopes of the request.
    pub scopes: ScopeSet,
    /// The name of the consumer.
    pub consumer_name: String,
    /// The URL loader factory of the request, if the consumer gave one.
    pub url_loader_factory: Option<Rc<()>>,
}

impl World {
    /// `AccountTrackerService::SeedAccountInfo`: the account id is the Gaia id.
    /// The account tracker fetched the account again, and its email is now
    /// `email`, as `SimulateSuccessfulFetchOfAccountInfo` makes it.
    pub fn replace_account_email(&mut self, account_id: &CoreAccountId, email: &str) {
        if let Some(gaia_id) = self
            .accounts
            .get(account_id)
            .map(|account| account.get_gaia_id().clone())
        {
            let info =
                components_signin_s5::account_info::AccountInfoBuilder::<TestCapabilities>::new(
                    &gaia_id, email,
                )
                .build(&self.features);
            self.accounts.insert(account_id.clone(), info);
        }
    }

    /// `AccountTrackerService::SeedAccountInfo`: the account of `gaia_id`, with `email`.
    pub fn seed_account(&mut self, gaia_id: &GaiaId, email: &str) -> CoreAccountId {
        let account_id = CoreAccountId::from_gaia_id(gaia_id);
        if !self.accounts.contains_key(&account_id) {
            let info =
                components_signin_s5::account_info::AccountInfoBuilder::<TestCapabilities>::new(
                    gaia_id, email,
                )
                .build(&self.features);
            self.accounts.insert(account_id.clone(), info);
        }
        account_id
    }

    /// `AccountTrackerService::GetAccountInfo`: empty when the account is unknown.
    pub fn account_info(&self, account_id: &CoreAccountId) -> AccountInfo<TestCapabilities> {
        self.accounts.get(account_id).cloned().unwrap_or_default()
    }

    /// `AccountTrackerService::FindAccountInfoByGaiaId`.
    pub fn find_by_gaia_id(&self, gaia_id: &GaiaId) -> AccountInfo<TestCapabilities> {
        self.accounts
            .values()
            .find(|info| info.get_gaia_id() == gaia_id)
            .cloned()
            .unwrap_or_default()
    }

    /// `AccountTrackerService::FindAccountInfoByEmail`, as the account id.
    pub fn find_account_id_by_email(&self, email: &str) -> Option<CoreAccountId> {
        self.accounts
            .iter()
            .find(|(_, info)| info.get_email() == email)
            .map(|(account_id, _)| account_id.clone())
    }

    /// The core info of the primary account for `consent_level`.
    pub fn primary_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo {
        match (&self.primary, consent_level) {
            (Some(info), ConsentLevel::Signin) => info.clone(),
            (Some(info), ConsentLevel::Sync) if self.sync_consent => info.clone(),
            _ => CoreAccountInfo::default(),
        }
    }
}

/// The shared state, held by every fake service and by the fixture.
pub type SharedWorld = Rc<RefCell<World>>;

/// The `OAuthConsumer` that the fake signin client gives out.
pub struct FakeConsumer {
    name: String,
    scopes: ScopeSet,
}

impl OAuthConsumer for FakeConsumer {
    fn get_name(&self) -> &str {
        &self.name
    }
    fn get_scopes(&self) -> &ScopeSet {
        &self.scopes
    }
}

/// `ProfileOAuth2TokenService`: the refresh tokens.
pub struct FakeTokenService {
    world: SharedWorld,
}

/// A token request of the fake. The token service does not answer requests,
/// so a request is never completed. Dropping it cancels nothing.
pub struct FakeRequest;

impl FakeTokenService {
    /// `OAuth2AccessTokenManager::StartRequest`. The diagnostics are told first.
    /// With a refresh token, the request waits for its response, or is answered
    /// at once when `auto_post_fetch_response` is set. Without one, the request
    /// fails with `CreateAccountNotFound`.
    fn start(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        consumer_name: &str,
        url_loader_factory: Option<Rc<()>>,
    ) -> Option<FakeRequest> {
        let mut world = self.world.borrow_mut();
        world.events.push(Event::AccessTokenRequested(
            account_id.clone(),
            consumer_name.to_owned(),
            scopes.clone(),
        ));
        if !world.tokens.contains_key(account_id) {
            world.events.push(Event::AccessTokenRequestCompleted(
                account_id.clone(),
                consumer_name.to_owned(),
                scopes.clone(),
                GoogleServiceAuthError::create_account_not_found(),
                Time::default(),
            ));
            return Some(FakeRequest);
        }
        world.pending_token_requests.push(PendingTokenRequest {
            account_id: account_id.clone(),
            scopes: scopes.clone(),
            consumer_name: consumer_name.to_owned(),
            url_loader_factory,
        });
        if world.auto_post_fetch_response {
            world.events.push(Event::AccessTokenRequestCompleted(
                account_id.clone(),
                consumer_name.to_owned(),
                scopes.clone(),
                GoogleServiceAuthError::auth_error_none(),
                Time::default(),
            ));
        }
        Some(FakeRequest)
    }
}

impl ProfileOAuth2TokenService for FakeTokenService {
    type Request = FakeRequest;
    type UrlLoaderFactory = ();

    fn refresh_token_is_available(&self, account_id: &CoreAccountId) -> bool {
        self.world.borrow().tokens.contains_key(account_id)
    }

    fn start_request(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        consumer_name: &str,
    ) -> Option<FakeRequest> {
        self.start(account_id, scopes, consumer_name, None)
    }

    fn start_request_with_context(
        &self,
        account_id: &CoreAccountId,
        url_loader_factory: &Rc<()>,
        scopes: &ScopeSet,
        consumer_name: &str,
    ) -> Option<FakeRequest> {
        self.start(
            account_id,
            scopes,
            consumer_name,
            Some(Rc::clone(url_loader_factory)),
        )
    }
}

impl TokenServiceForIdentityManager for FakeTokenService {
    fn get_accounts(&self) -> Vec<CoreAccountId> {
        self.world.borrow().tokens.keys().cloned().collect()
    }

    fn are_all_credentials_loaded(&self) -> bool {
        self.world.borrow().all_credentials_loaded
    }

    fn get_auth_error(&self, account_id: &CoreAccountId) -> GoogleServiceAuthError {
        self.world
            .borrow()
            .tokens
            .get(account_id)
            .map(|token| token.error.clone())
            .unwrap_or_else(GoogleServiceAuthError::auth_error_none)
    }

    fn invalidate_access_token(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        access_token: &str,
    ) {
        let mut world = self.world.borrow_mut();
        world.invalidated_access_token = Some(access_token.to_owned());
        world.events.push(Event::AccessTokenRemoved(
            account_id.clone(),
            scopes.clone(),
        ));
    }

    fn get_wrapped_binding_key(&self, account_id: &CoreAccountId) -> Vec<u8> {
        self.world
            .borrow()
            .tokens
            .get(account_id)
            .map(|token| token.binding.wrapped_binding_key.clone())
            .unwrap_or_default()
    }

    fn is_refresh_token_bound_to_mtls(&self, account_id: &CoreAccountId) -> bool {
        let world = self.world.borrow();
        world.features.is_enabled(&ENABLE_MTLS_TOKEN_BINDING)
            && world
                .tokens
                .get(account_id)
                .is_some_and(|token| token.binding.mtls_token_binding)
    }

    fn all_bound_tokens_share_same_binding_key(&self) -> bool {
        true
    }

    fn generate_binding_key_registration_token(
        &self,
        _supported_algorithms: &[SignatureKind],
        _auth_code: &str,
        _callback: Box<dyn FnOnce(Option<BindingKeyRegistrationTokenResult>)>,
    ) -> bool {
        false
    }

    fn remove_access_token_diagnostics_observer(&self) {
        self.world.borrow_mut().diagnostics_observer_removals += 1;
    }
}

/// `AccountTrackerService`.
pub struct FakeAccountTracker {
    world: SharedWorld,
}

impl AccountTrackerForIdentityManager for FakeAccountTracker {
    type Capabilities = TestCapabilities;

    fn get_account_info(&self, account_id: &CoreAccountId) -> AccountInfo<TestCapabilities> {
        self.world
            .borrow()
            .accounts
            .get(account_id)
            .cloned()
            .unwrap_or_default()
    }

    fn find_account_info_by_email(&self, email: &str) -> AccountInfo<TestCapabilities> {
        self.world
            .borrow()
            .accounts
            .values()
            .find(|info| info.get_email() == email)
            .cloned()
            .unwrap_or_default()
    }

    fn find_account_info_by_gaia_id(&self, gaia_id: &GaiaId) -> AccountInfo<TestCapabilities> {
        self.world
            .borrow()
            .accounts
            .values()
            .find(|info| info.get_gaia_id() == gaia_id)
            .cloned()
            .unwrap_or_default()
    }

    fn pick_account_id_for_account(&self, gaia_id: &GaiaId, _email: &str) -> CoreAccountId {
        CoreAccountId::from_gaia_id(gaia_id)
    }

    fn set_capability_override(
        &self,
        _account_id: &CoreAccountId,
        _capability_name: &str,
        _override_value: Option<Tribool>,
    ) {
    }
}

/// `AccountFetcherService`. Its requests go over the network, which the fake
/// does not have, so network fetches are never enabled. The fake does model
/// `AccountFetcherService::OnRefreshTokenRevoked` while network fetches are
/// disabled: it stops tracking the account when
/// `EnableAccountRemovalForTest` was called.
pub struct FakeAccountFetcher {
    world: SharedWorld,
    /// `AccountFetcherService::enable_account_removal_for_test_`.
    enable_account_removal_for_test: Cell<bool>,
}

impl FakeAccountFetcher {
    /// Services that share `world`, with account removal disabled.
    pub fn new(world: SharedWorld) -> Self {
        Self {
            world,
            enable_account_removal_for_test: Cell::new(false),
        }
    }

    /// `AccountFetcherService::EnableAccountRemovalForTest`.
    pub fn enable_account_removal_for_test(&self) {
        self.enable_account_removal_for_test.set(true);
    }

    /// `AccountFetcherService::OnRefreshTokenRevoked`, with network fetches
    /// disabled: the account stops being tracked, if removal is enabled. The
    /// `AccountRemoved` event that `StopTrackingAccount` sends is queued.
    pub fn on_refresh_token_revoked(&self, account_id: &CoreAccountId) {
        if !self.enable_account_removal_for_test.get() {
            return;
        }
        let mut world = self.world.borrow_mut();
        if let Some(info) = world.accounts.remove(account_id) {
            world.events.push(Event::AccountRemoved(info));
        }
    }
}

impl AccountFetcherForIdentityManager for FakeAccountFetcher {
    fn on_network_initialized(&self) {}

    fn destroy_fetchers(&self, _account_id: &CoreAccountId) {}

    fn prepare_for_fetching_account_capabilities(&self) {}
}

/// `GaiaCookieManagerService`. The list-accounts requests are answered by the
/// event queue, from [`ListAccountsResponse`].
pub struct FakeCookieManager {
    world: SharedWorld,
    /// The `SetAccountsInCookie` requests that were not finished yet, in the
    /// order of the requests.
    set_accounts_requests: RefCell<VecDeque<PendingSetAccounts>>,
}

/// `gaia::MultiloginMode` of `google_apis/gaia/gaia_auth_fetcher.h`: whether
/// Gaia may change the order of the accounts in the cookies. Only the value
/// that the ported tests use is defined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiloginMode {
    /// `MULTILOGIN_UPDATE_COOKIE_ACCOUNTS_ORDER`.
    UpdateCookieAccountsOrder,
}

/// `gaia::GaiaSource::Type` of `google_apis/gaia/gaia_auth_fetcher.h`: the
/// "source" parameter of the Gaia calls. Only the value that the ported tests
/// use is defined, and the suffix of the C++ class is not modelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GaiaSource {
    /// `kChrome`.
    Chrome,
}

/// A `SetAccountsInCookie` request that is waiting for its response.
pub struct PendingSetAccounts {
    /// The mode of the request.
    pub mode: MultiloginMode,
    /// The accounts that the request sets in the cookie jar, with their Gaia ids.
    pub accounts: Vec<(CoreAccountId, GaiaId)>,
    /// The source of the request.
    pub source: GaiaSource,
    /// The completion callback of the request.
    completion: Box<dyn FnOnce(SetAccountsInCookieResult)>,
}

impl FakeCookieManager {
    fn new(world: SharedWorld) -> Self {
        Self {
            world,
            set_accounts_requests: RefCell::new(VecDeque::new()),
        }
    }

    /// `GaiaCookieManagerService::ListAccounts` and `TriggerListAccounts`: the
    /// request is answered by the event queue, and the cache takes the accounts
    /// when the event is delivered.
    pub fn trigger_list_accounts(&self) {
        let mut world = self.world.borrow_mut();
        let response = world
            .list_accounts_response
            .clone()
            .unwrap_or(ListAccountsResponse::Accounts(Vec::new()));
        let (info, error) = match response {
            ListAccountsResponse::Accounts(params) => {
                let accounts: Vec<ListedAccount> = params
                    .iter()
                    .map(|param| {
                        let id = CoreAccountId::from_gaia_id(&param.gaia_id);
                        ListedAccount {
                            id,
                            email: param.email.clone(),
                            gaia_id: param.gaia_id.clone(),
                            raw_email: param.email.clone(),
                            valid: param.valid,
                            signed_out: param.signed_out,
                            verified: param.verified,
                            ..ListedAccount::default()
                        }
                    })
                    .collect();
                (
                    AccountsInCookieJarInfo::new(true, &accounts),
                    GoogleServiceAuthError::auth_error_none(),
                )
            }
            ListAccountsResponse::Unexpected => (
                AccountsInCookieJarInfo::new(false, &[]),
                GoogleServiceAuthError::from_unexpected_service_response("-"),
            ),
        };
        world.events.push(Event::CookieListUpdated(info, error));
    }

    /// `GaiaCookieManagerService::SetAccountsInCookie`. The request is queued
    /// with its mode and source, and `completion` runs when
    /// [`Self::simulate_oauth_multilogin_finished`] finishes the first queued
    /// request.
    pub fn set_accounts_in_cookie(
        &self,
        mode: MultiloginMode,
        accounts: Vec<(CoreAccountId, GaiaId)>,
        source: GaiaSource,
        completion: Box<dyn FnOnce(SetAccountsInCookieResult)>,
    ) {
        self.set_accounts_requests
            .borrow_mut()
            .push_back(PendingSetAccounts {
                mode,
                accounts,
                source,
                completion,
            });
    }

    /// The accounts of each `SetAccountsInCookie` request that is waiting.
    pub fn pending_set_accounts_requests(&self) -> Vec<Vec<(CoreAccountId, GaiaId)>> {
        self.set_accounts_requests
            .borrow()
            .iter()
            .map(|request| request.accounts.clone())
            .collect()
    }

    /// The mode and the source of each `SetAccountsInCookie` request that is
    /// waiting, in the order of the requests.
    pub fn pending_set_accounts_modes_and_sources(&self) -> Vec<(MultiloginMode, GaiaSource)> {
        self.set_accounts_requests
            .borrow()
            .iter()
            .map(|request| (request.mode, request.source))
            .collect()
    }

    /// `SimulateOAuthMultiloginFinished`: finishes the first queued
    /// `SetAccountsInCookie` request with `result`.
    pub fn simulate_oauth_multilogin_finished(&self, result: SetAccountsInCookieResult) {
        // The queue is not borrowed while the completion runs, since it may
        // queue another request.
        let request = self.set_accounts_requests.borrow_mut().pop_front();
        if let Some(request) = request {
            (request.completion)(result);
        }
    }

    /// `SimulateCookieDeletedByUser`: the cookie change is handed to the cookie
    /// manager, which tells the identity manager when the change is the user
    /// deleting the signin cookie.
    pub fn simulate_cookie_deleted_by_user(&self, change: &FakeCookieChange) {
        if change.is_deleted_by_user() {
            self.world
                .borrow_mut()
                .events
                .push(Event::CookieDeletedByUser);
        }
    }

    /// A cookie change that arrives through the cookie listener. The listener
    /// must be initialized, as in the C++ `OnNetworkInitialized`: without it,
    /// no change reaches the identity manager.
    pub fn dispatch_cookie_change_through_listener(&self, change: &FakeCookieChange) {
        let mut world = self.world.borrow_mut();
        if world.cookie_listener_initialized && change.is_deleted_by_user() {
            world.events.push(Event::CookieDeletedByUser);
        }
    }
}

/// A cookie change that the test hands to the cookie manager: the name of the
/// cookie and whether the change was `EXPLICIT`. The cookie's domain is not
/// modelled: the C++ `OnCookieChange` only DCHECKs it.
#[derive(Clone, Debug)]
pub struct FakeCookieChange {
    /// `net::CanonicalCookie::Name()`.
    pub name: String,
    /// `net::CookieChangeCause::EXPLICIT`.
    pub explicit: bool,
}

impl FakeCookieChange {
    /// The change of `SAPISID` made by the user, which the C++ tests build with
    /// `CreateUnsafeCookieForTesting` and `net::CookieChangeCause::EXPLICIT`.
    pub fn signin_cookie_deleted_by_user() -> Self {
        Self {
            name: google_apis_gaia_s1::gaia_constants::GAIA_SIGNIN_COOKIE_NAME.to_owned(),
            explicit: true,
        }
    }

    /// `GaiaCookieManagerService::OnCookieChange`: only an explicit change of
    /// the signin cookie is the deletion of the account cookies by the user
    /// (`OnGaiaCookieDeletedByUserAction`). Other changes do not reach it.
    fn is_deleted_by_user(&self) -> bool {
        self.explicit && self.name == google_apis_gaia_s1::gaia_constants::GAIA_SIGNIN_COOKIE_NAME
    }
}

impl GaiaCookieManagerForIdentityManager for FakeCookieManager {
    fn init_cookie_listener(&self) {
        self.world.borrow_mut().cookie_listener_initialized = true;
    }

    fn list_accounts(&self) -> AccountsInCookieJarInfo {
        self.trigger_list_accounts();
        self.get_cached_list_accounts()
    }

    fn get_cached_list_accounts(&self) -> AccountsInCookieJarInfo {
        self.world
            .borrow()
            .cookie_cache
            .clone()
            .unwrap_or_else(|| AccountsInCookieJarInfo::new(false, &[]))
    }
}

/// `PrimaryAccountManager`.
pub struct FakePrimaryAccountManager {
    world: SharedWorld,
}

impl PrimaryAccountManager for FakePrimaryAccountManager {
    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool {
        !self.world.borrow().primary_info(consent_level).is_empty()
    }
}

impl PrimaryAccountManagerForIdentityManager for FakePrimaryAccountManager {
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo {
        self.world.borrow().primary_info(consent_level)
    }

    fn update_primary_account_info(&self) {
        // `PrimaryAccountManager::UpdatePrimaryAccountInfo` copies the email and
        // the Gaia ID of the primary account from the account tracker.
        let mut world = self.world.borrow_mut();
        let world = &mut *world;
        let Some(primary) = world.primary.as_mut() else {
            return;
        };
        if let Some(account) = world.accounts.get(&primary.account_id) {
            primary.email = account.get_email().to_owned();
            primary.gaia = account.get_gaia_id().clone();
        }
    }
}

/// The signin client. Clearing the primary account is allowed, and the
/// consumers have the scopes of the C++ consumers.
pub struct FakeSigninClient;

impl SigninClientForIdentityManager for FakeSigninClient {
    fn is_clear_primary_account_allowed(&self) -> bool {
        true
    }

    fn get_oauth_consumer_from_id(
        &self,
        _oauth_consumer_id: components_signin_s1::oauth_consumer_id::OAuthConsumerId,
    ) -> Box<dyn OAuthConsumer> {
        Box::new(FakeConsumer {
            name: "sync".to_owned(),
            scopes: ScopeSet::from([CHROME_SYNC_OAUTH2_SCOPE.to_owned()]),
        })
    }

    fn get_oauth_consumer_for_dynamic_scopes(
        &self,
        _oauth_consumer_id: components_signin_s1::oauth_consumer_id::OAuthConsumerId,
        scopes: &ScopeSet,
    ) -> Box<dyn OAuthConsumer> {
        Box::new(FakeConsumer {
            name: "sync".to_owned(),
            scopes: scopes.clone(),
        })
    }
}

/// The diagnostics provider. The loading of the tokens is always finished.
pub struct FakeDiagnosticsProvider;

impl DiagnosticsProvider for FakeDiagnosticsProvider {
    fn get_detailed_state_of_loading_of_refresh_tokens(&self) -> LoadCredentialsState {
        LoadCredentialsState::FinishedWithSuccess
    }
    fn get_delay_before_making_access_token_requests(&self) -> TimeDelta {
        TimeDelta::ZERO
    }
    fn get_delay_before_making_cookie_requests(&self) -> TimeDelta {
        TimeDelta::ZERO
    }
}

/// `PrimaryAccountMutator`, with the set and clear calls that the tests make.
pub struct FakePrimaryMutator {
    world: SharedWorld,
}

impl FakePrimaryMutator {
    /// A mutator over the shared state.
    pub fn new(world: SharedWorld) -> Self {
        Self { world }
    }
}

impl PrimaryAccountMutator for FakePrimaryMutator {
    fn set_primary_account(
        &mut self,
        account_id: &CoreAccountId,
        consent_level: ConsentLevel,
        access_point: AccessPoint,
        _prefs_committed_callback: Option<Box<dyn FnOnce()>>,
    ) -> PrimaryAccountError {
        let mut world = self.world.borrow_mut();
        let Some(info) = world
            .accounts
            .get(account_id)
            .map(|info| info.get_core_account_info().clone())
        else {
            return PrimaryAccountError::AccountInfoEmpty;
        };
        if consent_level == ConsentLevel::Sync && world.sync_consent {
            return PrimaryAccountError::SyncConsentAlreadySet;
        }
        let previous = previous_primary_state(&world);
        world.primary = Some(info.clone());
        world.sync_consent = consent_level == ConsentLevel::Sync;
        let event = ChangeEvent::new(
            previous,
            PrimaryState::new(info, consent_level),
            EventSource::AccessPoint(access_point),
        );
        world
            .events
            .push(Event::PrimaryChanged(FakePrimaryEvent { event }));
        PrimaryAccountError::NoError
    }

    fn revoke_sync_consent(&mut self, _source_metric: ProfileSignout) {
        panic!("the identity manager tests do not revoke sync consent");
    }

    fn clear_primary_account(&mut self, source_metric: ProfileSignout) -> bool {
        let mut world = self.world.borrow_mut();
        if world.primary.is_none() {
            return false;
        }
        let previous = previous_primary_state(&world);
        world.primary = None;
        world.sync_consent = false;
        let event = ChangeEvent::new(
            previous,
            PrimaryState::new(CoreAccountInfo::default(), ConsentLevel::Signin),
            EventSource::ProfileSignout(source_metric),
        );
        world
            .events
            .push(Event::PrimaryChanged(FakePrimaryEvent { event }));
        true
    }

    fn remove_primary_account_but_keep_tokens(&mut self, _source_metric: ProfileSignout) -> bool {
        panic!("the identity manager tests do not remove the primary account");
    }
}

/// `AccountsMutator`. The identity manager tests do not call it.
pub struct FakeAccountsMutator {
    world: SharedWorld,
}

impl AccountsMutator for FakeAccountsMutator {
    fn add_or_update_account(
        &mut self,
        _gaia_id: &GaiaId,
        _email: &str,
        _refresh_token: &str,
        _is_under_advanced_protection: bool,
        _access_point: Option<AccessPoint>,
        _source: SourceForRefreshTokenOperation,
        _info: &TokenBindingInfo,
    ) -> CoreAccountId {
        panic!("the identity manager tests do not add accounts through the mutator");
    }

    fn update_account_info(
        &mut self,
        _account_id: &CoreAccountId,
        _is_child_account: Tribool,
        _is_under_advanced_protection: Tribool,
    ) {
        panic!("the identity manager tests do not update accounts through the mutator");
    }

    fn remove_account(
        &mut self,
        _account_id: &CoreAccountId,
        _source: SourceForRefreshTokenOperation,
    ) {
        panic!("the identity manager tests do not remove accounts through the mutator");
    }

    fn remove_all_accounts(&mut self, _source: SourceForRefreshTokenOperation) {
        panic!("the identity manager tests do not remove accounts through the mutator");
    }

    fn invalidate_refresh_token_for_primary_account(
        &mut self,
        _source: SourceForRefreshTokenOperation,
    ) {
        panic!("the identity manager tests do not invalidate tokens through the mutator");
    }

    fn move_account(&mut self, _target: &mut dyn AccountsMutator, _account_id: &CoreAccountId) {
        panic!("the identity manager tests do not move accounts");
    }

    fn seed_account_info(&mut self, gaia: &GaiaId, email: &str) -> CoreAccountId {
        self.world.borrow_mut().seed_account(gaia, email)
    }
}

/// `AccountsCookieMutator`, which the identity manager only hands out.
pub struct FakeAccountsCookieMutator {
    world: SharedWorld,
}

impl FakeAccountsCookieMutator {
    /// `AccountsCookieMutator::TriggerCookieJarUpdate`: a list-accounts request.
    pub fn trigger_cookie_jar_update(&self) {
        FakeCookieManager::new(Rc::clone(&self.world)).trigger_list_accounts();
    }
}

/// `DeviceAccountsSynchronizer`, which the identity manager only hands out.
pub struct FakeDeviceAccountsSynchronizer;

/// The internal services of one fake identity manager.
pub struct FakeServices {
    token: FakeTokenService,
    tracker: FakeAccountTracker,
    fetcher: FakeAccountFetcher,
    cookies: FakeCookieManager,
    pam: FakePrimaryAccountManager,
    client: FakeSigninClient,
    diagnostics: FakeDiagnosticsProvider,
    primary_mutator: FakePrimaryMutator,
    accounts_mutator: FakeAccountsMutator,
    accounts_cookie_mutator: FakeAccountsCookieMutator,
    device_synchronizer: FakeDeviceAccountsSynchronizer,
}

impl FakeServices {
    /// Services that share `world`.
    pub fn new(world: SharedWorld) -> Self {
        Self {
            token: FakeTokenService {
                world: Rc::clone(&world),
            },
            tracker: FakeAccountTracker {
                world: Rc::clone(&world),
            },
            fetcher: FakeAccountFetcher::new(Rc::clone(&world)),
            cookies: FakeCookieManager::new(Rc::clone(&world)),
            pam: FakePrimaryAccountManager {
                world: Rc::clone(&world),
            },
            client: FakeSigninClient,
            diagnostics: FakeDiagnosticsProvider,
            primary_mutator: FakePrimaryMutator {
                world: Rc::clone(&world),
            },
            accounts_mutator: FakeAccountsMutator {
                world: Rc::clone(&world),
            },
            accounts_cookie_mutator: FakeAccountsCookieMutator {
                world: Rc::clone(&world),
            },
            device_synchronizer: FakeDeviceAccountsSynchronizer,
        }
    }
}

impl IdentityManagerServices for FakeServices {
    type Capabilities = TestCapabilities;
    type TokenService = FakeTokenService;
    type AccountTracker = FakeAccountTracker;
    type AccountFetcher = FakeAccountFetcher;
    type CookieManager = FakeCookieManager;
    type PrimaryAccountManager = FakePrimaryAccountManager;
    type SigninClient = FakeSigninClient;
    type DiagnosticsProvider = FakeDiagnosticsProvider;
    type PrimaryAccountMutator = FakePrimaryMutator;
    type AccountsMutator = FakeAccountsMutator;
    type AccountsCookieMutator = FakeAccountsCookieMutator;
    type DeviceAccountsSynchronizer = FakeDeviceAccountsSynchronizer;

    fn token_service(&self) -> &FakeTokenService {
        &self.token
    }
    fn account_tracker(&self) -> &FakeAccountTracker {
        &self.tracker
    }
    fn account_fetcher(&self) -> &FakeAccountFetcher {
        &self.fetcher
    }
    fn cookie_manager(&self) -> &FakeCookieManager {
        &self.cookies
    }
    fn primary_account_manager(&self) -> &FakePrimaryAccountManager {
        &self.pam
    }
    fn signin_client(&self) -> &FakeSigninClient {
        &self.client
    }
    fn diagnostics_provider(&self) -> &FakeDiagnosticsProvider {
        &self.diagnostics
    }
    fn primary_account_mutator(&self) -> &FakePrimaryMutator {
        &self.primary_mutator
    }
    fn accounts_mutator(&self) -> &FakeAccountsMutator {
        &self.accounts_mutator
    }
    fn accounts_cookie_mutator(&self) -> &FakeAccountsCookieMutator {
        &self.accounts_cookie_mutator
    }
    fn device_accounts_synchronizer(&self) -> &FakeDeviceAccountsSynchronizer {
        &self.device_synchronizer
    }
}
