// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fake internal services for the tests of the identity manager.
//!
//! The internal services of the C++ identity manager (`PrimaryAccountManager`,
//! `AccountTrackerService`, `ProfileOAuth2TokenService`, `GaiaCookieManagerService`
//! and the mutators) have no crate. This module models the state that those
//! services keep, for the calls that the tests make. The services do not call
//! the identity manager directly. They put the events of the C++ observer
//! callbacks into a queue in [`World`], and the test fixture delivers them with
//! the fixture of `testing::env`, after the borrow of the state is released, as the
//! C++ observers run after the state changed.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::binding_key_registration_token_result::BindingKeyRegistrationTokenResult;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::diagnostics_provider::DiagnosticsProvider;
use components_signin_s1::load_credentials_state::LoadCredentialsState;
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

use components_signin_s6::identity_manager::{
    AccountFetcherForIdentityManager, AccountTrackerForIdentityManager,
    GaiaCookieManagerForIdentityManager, IdentityManagerServices, PrimaryAccountChangeEvent,
    PrimaryAccountManagerForIdentityManager, SigninClientForIdentityManager,
    TokenServiceForIdentityManager,
};
use components_signin_s6::primary_account_change_event::{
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
    /// `OAuth2AccessTokenManager::Diagnostics::OnAccessTokenRemoved`.
    AccessTokenRemoved(CoreAccountId, ScopeSet),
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
    /// The accounts of the Gaia cookie jar, in order.
    pub cookie_accounts: Vec<ListedAccount>,
}

impl World {
    /// `AccountTrackerService::SeedAccountInfo`: the account id is the Gaia id.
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

impl ProfileOAuth2TokenService for FakeTokenService {
    type Request = FakeRequest;
    type UrlLoaderFactory = ();

    fn refresh_token_is_available(&self, account_id: &CoreAccountId) -> bool {
        self.world.borrow().tokens.contains_key(account_id)
    }

    fn start_request(
        &self,
        _account_id: &CoreAccountId,
        _scopes: &ScopeSet,
        _consumer_name: &str,
    ) -> Option<FakeRequest> {
        Some(FakeRequest)
    }

    fn start_request_with_context(
        &self,
        _account_id: &CoreAccountId,
        _url_loader_factory: &Rc<()>,
        _scopes: &ScopeSet,
        _consumer_name: &str,
    ) -> Option<FakeRequest> {
        Some(FakeRequest)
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
        _access_token: &str,
    ) {
        self.world
            .borrow_mut()
            .events
            .push(Event::AccessTokenRemoved(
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

    fn remove_access_token_diagnostics_observer(&self) {}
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
/// does not have, so it does nothing.
pub struct FakeAccountFetcher;

impl AccountFetcherForIdentityManager for FakeAccountFetcher {
    fn on_network_initialized(&self) {}

    fn destroy_fetchers(&self, _account_id: &CoreAccountId) {}

    fn prepare_for_fetching_account_capabilities(&self) {}
}

/// `GaiaCookieManagerService`. The cookie jar is not fetched, so it is empty
/// and not fresh.
/// The Gaia cookie manager: the accounts of the cookie jar are in the world.
pub struct FakeCookieManager {
    world: SharedWorld,
}

impl GaiaCookieManagerForIdentityManager for FakeCookieManager {
    fn init_cookie_listener(&self) {}

    fn list_accounts(&self) -> AccountsInCookieJarInfo {
        AccountsInCookieJarInfo::new(true, &self.world.borrow().cookie_accounts)
    }

    fn get_cached_list_accounts(&self) -> AccountsInCookieJarInfo {
        AccountsInCookieJarInfo::new(true, &self.world.borrow().cookie_accounts)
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

    fn update_primary_account_info(&self) {}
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

    fn remove_primary_account_but_keep_tokens(&mut self, source_metric: ProfileSignout) -> bool {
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
pub struct FakeAccountsCookieMutator;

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
            fetcher: FakeAccountFetcher,
            cookies: FakeCookieManager {
                world: Rc::clone(&world),
            },
            pam: FakePrimaryAccountManager {
                world: Rc::clone(&world),
            },
            client: FakeSigninClient,
            diagnostics: FakeDiagnosticsProvider,
            primary_mutator: FakePrimaryMutator {
                world: Rc::clone(&world),
            },
            accounts_mutator: FakeAccountsMutator { world },
            accounts_cookie_mutator: FakeAccountsCookieMutator,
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
