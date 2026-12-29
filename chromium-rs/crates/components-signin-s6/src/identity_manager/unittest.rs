// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/identity_manager_unittest.cc`.
//!
//! The fixture, [`Env`], builds an [`IdentityManager`] on the fake services of
//! [`super::fake`]. The helpers of [`Env`] do what the helpers of
//! `identity_test_utils.cc` do for these tests, and deliver the events that the
//! fake services queue, as the C++ observers are called. Each test has the same
//! name, inputs and expected values as its C++ test, in snake case.
//!
//! The tests that check the Gaia cookie jar, the account info fetch, the
//! primary account change event types, the OAuth2 access token requests and
//! the platform-only tests are named in lib.rs, with the reason.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{TestClock, Time};
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s1::set_accounts_in_cookie_result::SetAccountsInCookieResult;
use components_signin_s1::token_binding_info::TokenBindingInfo;
use components_signin_s2::primary_account_mutator::PrimaryAccountMutator;
use components_signin_s2::signin_metrics;
use components_signin_s2::signin_metrics::{
    AccessPoint, ProfileSignout, SourceForRefreshTokenOperation,
};
use components_signin_s3::signin_switches::{
    AVOID_AUTO_TRIGGER_LIST_ACCOUNTS_ON_STALE, ENABLE_MTLS_TOKEN_BINDING,
};
use components_signin_s5::access_token_fetcher::{Mode, ScopeSet, Source, TokenResponse};
use components_signin_s5::account_info::{AccountInfo, CoreAccountInfo};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_constants::CHROME_SYNC_OAUTH2_SCOPE;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, InvalidGaiaCredentialsReason,
};

use super::fake::{
    Event, FakeCookieChange, FakePrimaryMutator, FakeServices, GaiaSource, ListAccountsResponse,
    ListedAccountParams, MultiloginMode, SharedWorld, TestCapabilities, World,
};
use super::PrimaryAccountChangeEvent;
use super::{DiagnosticsObserver, IdentityManager, IdentityManagerServices, Observer};
use crate::primary_account_change_event::PrimaryAccountChangeEvent as ChangeEvent;
use crate::primary_account_change_event::Type as ChangeType;
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;

/// `kTestGaiaId`.
fn test_gaia_id() -> GaiaId {
    GaiaId::new("dummyId".to_owned())
}

/// `kTestGaiaId2`.
fn test_gaia_id2() -> GaiaId {
    GaiaId::new("dummyId2".to_owned())
}

/// `kTestGaiaId3`.
fn test_gaia_id3() -> GaiaId {
    GaiaId::new("dummyId3".to_owned())
}

/// `kTestEmail`.
const TEST_EMAIL: &str = "me@gmail.com";
/// `kTestEmail2`.
const TEST_EMAIL2: &str = "me2@gmail.com";
/// `kTestEmail3`.
const TEST_EMAIL3: &str = "me3@gmail.com";

/// `GetTestGaiaIdForEmail`: `"gaia_id_for_" + email`, with '@' replaced by '_'.
fn test_gaia_id_for_email(email: &str) -> GaiaId {
    GaiaId::new(format!("gaia_id_for_{email}").replace('@', "_"))
}

/// The `IdentityManager::Observer` of the tests. It records the callbacks
/// that the C++ `TestIdentityManagerObserver` records.
#[derive(Default)]
pub struct RecordingObserver {
    refresh_token_updated: RefCell<Vec<CoreAccountInfo>>,
    refresh_token_removed: RefCell<Vec<CoreAccountId>>,
    error_state: RefCell<Vec<(CoreAccountInfo, GoogleServiceAuthError)>>,
    tokens_loaded: Cell<usize>,
    accounts_removed: RefCell<Vec<AccountInfo<TestCapabilities>>>,
    accounts_in_cookie: RefCell<Vec<(AccountsInCookieJarInfo, GoogleServiceAuthError)>>,
    cookie_deleted_by_user: Cell<usize>,
    accounts_updated: RefCell<Vec<AccountInfo<TestCapabilities>>>,
    /// The last `OnPrimaryAccountChanged` event, as a copy.
    last_primary_event: RefCell<Option<ChangeEvent>>,
    /// The batches of refresh token changes, as `TestIdentityManagerObserver`
    /// records them: the accounts of each batch, oldest batch first.
    batch_change_records: RefCell<Vec<Vec<CoreAccountId>>>,
    inside_batch: Cell<bool>,
    /// How many times `OnIdentityManagerShutdown` was called.
    shutdowns: Cell<usize>,
}

impl RecordingObserver {
    /// Records the account of a refresh token change in the current batch,
    /// which starts with the first change.
    fn record_batch_change(&self, account_id: &CoreAccountId) {
        if !self.inside_batch.get() {
            self.inside_batch.set(true);
            self.batch_change_records.borrow_mut().push(Vec::new());
        }
        if let Some(batch) = self.batch_change_records.borrow_mut().last_mut() {
            batch.push(account_id.clone());
        }
    }
}

impl Observer<TestCapabilities> for RecordingObserver {
    fn on_accounts_in_cookie_updated(
        &self,
        accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
        error: &GoogleServiceAuthError,
    ) {
        self.accounts_in_cookie
            .borrow_mut()
            .push((accounts_in_cookie_jar_info.clone(), error.clone()));
    }

    fn on_accounts_cookie_deleted_by_user_action(&self) {
        self.cookie_deleted_by_user
            .set(self.cookie_deleted_by_user.get() + 1);
    }

    fn on_refresh_token_updated_for_account(&self, account_info: &CoreAccountInfo) {
        self.record_batch_change(&account_info.account_id);
        self.refresh_token_updated
            .borrow_mut()
            .push(account_info.clone());
    }

    fn on_refresh_token_removed_for_account(&self, account_id: &CoreAccountId) {
        self.record_batch_change(account_id);
        self.refresh_token_removed
            .borrow_mut()
            .push(account_id.clone());
    }

    fn on_end_batch_of_refresh_token_state_changes(&self) {
        self.inside_batch.set(false);
    }

    fn on_primary_account_changed(&self, event_details: &dyn PrimaryAccountChangeEvent) {
        *self.last_primary_event.borrow_mut() = Some(event_details.to_event());
    }

    fn on_extended_account_info_updated(&self, info: &AccountInfo<TestCapabilities>) {
        self.accounts_updated.borrow_mut().push(info.clone());
    }

    fn on_error_state_of_refresh_token_updated_for_account(
        &self,
        account_info: &CoreAccountInfo,
        error: &GoogleServiceAuthError,
        _token_operation_source: SourceForRefreshTokenOperation,
    ) {
        self.error_state
            .borrow_mut()
            .push((account_info.clone(), error.clone()));
    }

    fn on_refresh_tokens_loaded(&self) {
        self.tokens_loaded.set(self.tokens_loaded.get() + 1);
    }

    fn on_extended_account_info_removed(&self, info: &AccountInfo<TestCapabilities>) {
        self.accounts_removed.borrow_mut().push(info.clone());
    }

    fn on_identity_manager_shutdown(&self) {
        self.shutdowns.set(self.shutdowns.get() + 1);
    }
}

/// The `IdentityManager::DiagnosticsObserver` of the tests.
#[derive(Default)]
pub struct RecordingDiagnostics {
    removed_from_cache: RefCell<Vec<(CoreAccountId, ScopeSet)>>,
    /// The last `OnAccessTokenRequested`: the account, the consumer and the scopes.
    requested: RefCell<Option<(CoreAccountId, String, ScopeSet)>>,
    /// The last `OnAccessTokenRequestCompleted`: the account, the consumer, the
    /// scopes and the error.
    request_completed: RefCell<Option<(CoreAccountId, String, ScopeSet, GoogleServiceAuthError)>>,
}

impl DiagnosticsObserver for RecordingDiagnostics {
    fn on_access_token_requested(
        &self,
        account_id: &CoreAccountId,
        consumer_id: &str,
        scopes: &ScopeSet,
    ) {
        *self.requested.borrow_mut() =
            Some((account_id.clone(), consumer_id.to_owned(), scopes.clone()));
    }

    fn on_access_token_request_completed(
        &self,
        account_id: &CoreAccountId,
        consumer_id: &str,
        scopes: &ScopeSet,
        error: &GoogleServiceAuthError,
        _expiration_time: Time,
    ) {
        *self.request_completed.borrow_mut() = Some((
            account_id.clone(),
            consumer_id.to_owned(),
            scopes.clone(),
            error.clone(),
        ));
    }

    fn on_access_token_removed_from_cache(&self, account_id: &CoreAccountId, scopes: &ScopeSet) {
        self.removed_from_cache
            .borrow_mut()
            .push((account_id.clone(), scopes.clone()));
    }
}

/// `IdentityManagerTest`: the identity manager with the fake services, and the
/// state that the constructor of the C++ fixture sets up.
pub struct Env {
    world: SharedWorld,
    im: Rc<IdentityManager<FakeServices>>,
    observer: Rc<RecordingObserver>,
    diagnostics: Rc<RecordingDiagnostics>,
    primary_account_id: CoreAccountId,
    /// Whether `kAvoidAutoTriggerListAccountsOnStale` is enabled.
    avoid_auto_trigger: bool,
}

impl Env {
    /// The fixture constructor: the primary account is `TEST_EMAIL` with sync
    /// consent, and it was set before the identity manager was created, so no
    /// observer was told about it.
    pub fn new() -> Env {
        let world: SharedWorld = Rc::new(RefCell::new(World {
            all_credentials_loaded: true,
            ..World::default()
        }));
        let primary = {
            let mut state = world.borrow_mut();
            let account_id = state.seed_account(&test_gaia_id(), TEST_EMAIL);
            state.primary = state
                .accounts
                .get(&account_id)
                .map(|info| info.get_core_account_info().clone());
            state.sync_consent = true;
            account_id
        };
        let clock: Rc<dyn chromium_base::time::Clock> = Rc::new(TestClock::default());
        let features = FeatureList::default();
        let avoid_auto_trigger = features.is_enabled(&AVOID_AUTO_TRIGGER_LIST_ACCOUNTS_ON_STALE);
        let im = Rc::new(IdentityManager::new(
            FakeServices::new(Rc::clone(&world)),
            features,
            clock,
        ));
        let observer = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn Observer<TestCapabilities>> = observer.clone();
        im.add_observer(&observer_dyn);
        let diagnostics = Rc::new(RecordingDiagnostics::default());
        let diagnostics_dyn: Rc<dyn DiagnosticsObserver> = diagnostics.clone();
        im.add_diagnostics_observer(&diagnostics_dyn);
        Env {
            world,
            im,
            observer,
            diagnostics,
            primary_account_id: primary,
            avoid_auto_trigger,
        }
    }

    /// The identity manager.
    pub fn im(&self) -> &IdentityManager<FakeServices> {
        &self.im
    }

    /// `primary_account_id()`.
    pub fn primary_account_id(&self) -> CoreAccountId {
        self.primary_account_id.clone()
    }

    /// The observer of the test.
    pub fn observer(&self) -> &RecordingObserver {
        &self.observer
    }

    /// The diagnostics observer of the test.
    pub fn diagnostics(&self) -> &RecordingDiagnostics {
        &self.diagnostics
    }

    /// The feature list of the token service. The mTLS feature is read from it.
    pub fn set_feature_enabled(&self, enabled: bool) {
        self.world
            .borrow_mut()
            .features
            .set_enabled(&ENABLE_MTLS_TOKEN_BINDING, enabled);
    }

    /// Delivers the queued events to the identity manager. The state is not
    /// borrowed while the observers run, since they call back into the services.
    fn flush(&self) {
        loop {
            let events = std::mem::take(&mut self.world.borrow_mut().events);
            if events.is_empty() {
                break;
            }
            for event in events {
                match event {
                    Event::PrimaryChanged(change) => self.im.on_primary_account_changed(&change),
                    Event::RefreshTokenAvailable(account_id) => {
                        self.im.on_refresh_token_available(&account_id);
                    }
                    Event::RefreshTokenRevoked(account_id) => {
                        // The account fetcher observes the token service too.
                        self.im
                            .services()
                            .account_fetcher()
                            .on_refresh_token_revoked(&account_id);
                        self.im.on_refresh_token_revoked(&account_id);
                    }
                    Event::AuthErrorChanged(account_id, error) => {
                        self.im.on_auth_error_changed(
                            &account_id,
                            &error,
                            SourceForRefreshTokenOperation::Unknown,
                        );
                    }
                    Event::RefreshTokensLoaded => self.im.on_refresh_tokens_loaded(),
                    Event::AccountRemoved(info) => self.im.on_account_removed(&info),
                    Event::AccessTokenRemoved(account_id, scopes) => {
                        self.im.on_access_token_removed(&account_id, &scopes);
                    }
                    Event::AccountUpdated(info) => self.im.on_account_updated(&info),
                    Event::EndBatchChanges => self.im.on_end_batch_changes(),
                    Event::AccessTokenRequested(account_id, consumer, scopes) => {
                        self.im
                            .on_access_token_requested(&account_id, &consumer, &scopes);
                    }
                    Event::AccessTokenRequestCompleted(
                        account_id,
                        consumer,
                        scopes,
                        error,
                        expiry,
                    ) => {
                        self.im.on_fetch_access_token_complete(
                            &account_id,
                            &consumer,
                            &scopes,
                            &error,
                            expiry,
                        );
                    }
                    Event::CookieListUpdated(info, error) => {
                        // The cache takes the accounts before the observers run.
                        self.world.borrow_mut().cookie_cache = Some(info.clone());
                        self.im.on_gaia_accounts_in_cookie_updated(&info, &error);
                    }
                    Event::CookieDeletedByUser => self.im.on_gaia_cookie_deleted_by_user_action(),
                }
            }
        }
    }

    /// `AccountTrackerService::SeedAccountInfo`.
    pub fn seed_account(&self, gaia_id: &GaiaId, email: &str) -> CoreAccountId {
        self.world.borrow_mut().seed_account(gaia_id, email)
    }

    /// `AccountTrackerService::FindAccountInfoByGaiaId`, by Gaia id.
    pub fn account_info_by_gaia_id(&self, gaia_id: &GaiaId) -> AccountInfo<TestCapabilities> {
        self.world.borrow().find_by_gaia_id(gaia_id)
    }

    /// `SetRefreshTokenForAccount(identity_manager, account_id, token, binding)`.
    /// An empty token gets a generated one.
    pub fn set_refresh_token_for_account(
        &self,
        account_id: &CoreAccountId,
        binding: TokenBindingInfo,
    ) {
        {
            let mut world = self.world.borrow_mut();
            let error = world
                .tokens
                .get(account_id)
                .map(|token| token.error.clone())
                .unwrap_or_else(GoogleServiceAuthError::auth_error_none);
            world.tokens.insert(
                account_id.clone(),
                super::fake::TokenRecord { binding, error },
            );
            world
                .events
                .push(Event::RefreshTokenAvailable(account_id.clone()));
            world.events.push(Event::EndBatchChanges);
        }
        self.flush();
    }

    /// `SetRefreshTokenForAccount(identity_manager, account_id)`.
    pub fn set_refresh_token(&self, account_id: &CoreAccountId) {
        self.set_refresh_token_for_account(account_id, TokenBindingInfo::default());
    }

    /// `SetRefreshTokenForPrimaryAccount(identity_manager)`.
    pub fn set_refresh_token_for_primary_account(&self) {
        let account_id = self.im.get_primary_account_id(ConsentLevel::Signin);
        self.set_refresh_token(&account_id);
    }

    /// `SetInvalidRefreshTokenForAccount(identity_manager, account_id)`.
    pub fn set_invalid_refresh_token_for_account(&self, account_id: &CoreAccountId) {
        self.set_refresh_token_for_account(account_id, TokenBindingInfo::default());
    }

    /// `SetInvalidRefreshTokenForPrimaryAccount(identity_manager)`.
    pub fn set_invalid_refresh_token_for_primary_account(&self) {
        let account_id = self.im.get_primary_account_id(ConsentLevel::Signin);
        self.set_invalid_refresh_token_for_account(&account_id);
    }

    /// `RemoveRefreshTokenForAccount(identity_manager, account_id)`.
    pub fn remove_refresh_token_for_account(&self, account_id: &CoreAccountId) {
        if !self.im.has_account_with_refresh_token(account_id) {
            return;
        }
        {
            let mut world = self.world.borrow_mut();
            world.tokens.remove(account_id);
            world
                .events
                .push(Event::RefreshTokenRevoked(account_id.clone()));
            // The token service cancels the requests of the account, and the
            // diagnostics are told that they failed.
            let pending = std::mem::take(&mut world.pending_token_requests);
            for request in pending {
                if &request.account_id == account_id {
                    world.events.push(Event::AccessTokenRequestCompleted(
                        request.account_id,
                        request.consumer_name,
                        request.scopes,
                        GoogleServiceAuthError::create_account_not_found(),
                        Time::default(),
                    ));
                } else {
                    world.pending_token_requests.push(request);
                }
            }
        }
        self.flush();
    }

    /// `RemoveRefreshTokenForPrimaryAccount(identity_manager)`.
    pub fn remove_refresh_token_for_primary_account(&self) {
        if !self.im.has_primary_account(ConsentLevel::Signin) {
            return;
        }
        let account_id = self.im.get_primary_account_id(ConsentLevel::Signin);
        self.remove_refresh_token_for_account(&account_id);
    }

    /// `ProfileOAuth2TokenService::UpdateAuthErrorForTesting`. A transient
    /// error does not change the state, so the observers are not told.
    pub fn update_auth_error(&self, account_id: &CoreAccountId, error: GoogleServiceAuthError) {
        if error.is_transient_error() {
            return;
        }
        {
            let mut world = self.world.borrow_mut();
            if let Some(token) = world.tokens.get_mut(account_id) {
                token.error = error.clone();
            }
            world
                .events
                .push(Event::AuthErrorChanged(account_id.clone(), error));
        }
        self.flush();
    }

    /// `ClearPrimaryAccount(identity_manager)`.
    pub fn clear_primary_account(&self) {
        if !self.im.has_primary_account(ConsentLevel::Signin) {
            return;
        }
        let mut mutator = FakePrimaryMutator::new(Rc::clone(&self.world));
        mutator.clear_primary_account(ProfileSignout::PrefChanged);
        self.flush();
    }

    /// `MakeAccountAvailable(identity_manager, email)` with the default
    /// options: the Gaia id is the test one for the email, and a refresh
    /// token is generated.
    pub fn make_account_available(&self, email: &str) -> AccountInfo<TestCapabilities> {
        let account_id = self.make_account_available_without_token(email);
        self.set_refresh_token(&account_id);
        self.world.borrow().account_info(&account_id)
    }

    /// The seeding part of `MakeAccountAvailable`: the account is seeded
    /// unless it is known already.
    fn make_account_available_without_token(&self, email: &str) -> CoreAccountId {
        let known = self.world.borrow().find_account_id_by_email(email);
        if let Some(account_id) = known {
            return account_id;
        }
        self.seed_account(&test_gaia_id_for_email(email), email)
    }

    /// `RemoveAccessTokenFromCache(account_id, kSync, token)` on the identity
    /// manager.
    pub fn remove_access_token_from_cache(&self, account_id: &CoreAccountId, token: &str) {
        self.im
            .remove_access_token_from_cache(account_id, OAuthConsumerId::Sync, token);
        self.flush();
    }

    /// `AccountFetcherService::EnableAccountRemovalForTest`.
    pub fn enable_account_removal_for_test(&self) {
        self.im
            .services()
            .account_fetcher()
            .enable_account_removal_for_test();
    }

    /// `ProfileOAuth2TokenService::RevokeCredentials` for an account that has
    /// no token.
    pub fn revoke_credentials(&self, account_id: &CoreAccountId) {
        self.world
            .borrow_mut()
            .events
            .push(Event::RefreshTokenRevoked(account_id.clone()));
        self.flush();
    }

    /// `ProfileOAuth2TokenService::LoadCredentials`: the tokens are loaded
    /// again, and the observers are told.
    pub fn load_credentials(&self) {
        {
            let mut world = self.world.borrow_mut();
            world.all_credentials_loaded = true;
            world.events.push(Event::RefreshTokensLoaded);
        }
        self.flush();
    }

    /// `ProfileOAuth2TokenService::set_all_credentials_loaded_for_testing`.
    pub fn set_all_credentials_loaded(&self, loaded: bool) {
        self.world.borrow_mut().all_credentials_loaded = loaded;
    }

    /// The account tracker has the account fetched, as after
    /// `SimulateSuccessfulFetchOfAccountInfo`: the observers are told about the
    /// updated account. The fake keeps the seeded fields of the account, which
    /// the tests here do not check.
    pub fn simulate_successful_fetch_of_account_info(&self, account_id: &CoreAccountId) {
        {
            let mut world = self.world.borrow_mut();
            let info = world.account_info(account_id);
            world.events.push(Event::AccountUpdated(info));
        }
        self.flush();
    }

    /// `AccountTrackerService::RemoveAccount`.
    pub fn remove_account(&self, account_id: &CoreAccountId) {
        {
            let mut world = self.world.borrow_mut();
            if let Some(info) = world.accounts.remove(account_id) {
                world.events.push(Event::AccountRemoved(info));
            }
        }
        self.flush();
    }

    /// `GetAccountsWithRefreshTokens()` as core account info.
    pub fn accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
        self.im.get_accounts_with_refresh_tokens()
    }

    /// `GetPrimaryAccountMutator()->SetPrimaryAccount(primary_account_id(),
    /// kSync, kStartPage)`, for an account whose info is seeded.
    pub fn set_primary_account_with_mutator(&self, account_id: &CoreAccountId) {
        self.set_primary_with_mutator(account_id, ConsentLevel::Sync);
    }

    /// `SetPrimaryAccount(identity_manager, email, consent_level)`: the account
    /// of `email` is the primary account, and the observers are told.
    fn set_primary_account_for_email(&self, email: &str, consent_level: ConsentLevel) {
        let account_id = self.make_account_available_without_token(email);
        self.set_primary_with_mutator(&account_id, consent_level);
    }

    /// `PrimaryAccountMutator::SetPrimaryAccount` with the access point of the
    /// tests, then the observers are told.
    fn set_primary_with_mutator(&self, account_id: &CoreAccountId, consent_level: ConsentLevel) {
        // The C++ helpers ignore the result, which is an error when the primary
        // account is already set with that consent level.
        let mut mutator = FakePrimaryMutator::new(Rc::clone(&self.world));
        let _ =
            mutator.set_primary_account(account_id, consent_level, AccessPoint::StartPage, None);
        self.flush();
    }
}

/// `IdentityManager::Shutdown`, which the C++ tests do not call. The observers
/// are told, the diagnostics observer is removed from the token service once,
/// and the identity manager is consumed, so its services are released.
#[test]
fn shutdown_notifies_observers_and_removes_diagnostics_observer() {
    let world: SharedWorld = Rc::new(RefCell::new(World {
        all_credentials_loaded: true,
        ..World::default()
    }));
    let clock: Rc<dyn chromium_base::time::Clock> = Rc::new(TestClock::default());
    let im = IdentityManager::new(
        FakeServices::new(Rc::clone(&world)),
        FeatureList::default(),
        clock,
    );
    let observer = Rc::new(RecordingObserver::default());
    let observer_dyn: Rc<dyn Observer<TestCapabilities>> = observer.clone();
    im.add_observer(&observer_dyn);
    assert_eq!(observer.shutdowns.get(), 0);
    assert_eq!(world.borrow().diagnostics_observer_removals, 0);

    im.shutdown();

    assert_eq!(observer.shutdowns.get(), 1);
    assert_eq!(world.borrow().diagnostics_observer_removals, 1);
}

/// `TEST_F(IdentityManagerTest, Construct)`.
#[test]
fn construct() {
    // The C++ test also expects `GetDeviceAccountsSynchronizer()` to be null on
    // this platform and `GetAccountManagerFacade()` to be non-null on ChromeOS.
    // The accessors here return references, so only the presence of the
    // services is checked (see "Differences from the C++" in lib.rs).
    let env = Env::new();
    let im = env.im();
    // The services of the identity manager are all there.
    let _ = im.services();
    let _ = im.get_accounts_mutator();
    let _ = im.get_accounts_cookie_mutator();
    let _ = im.get_device_accounts_synchronizer();
    let _ = im.get_primary_account_mutator();
    let _ = im.get_diagnostics_provider();
}

/// `TEST_F(IdentityManagerTest, PrimaryAccountInfoAtStartup)`.
#[test]
fn primary_account_info_at_startup() {
    let env = Env::new();
    let primary_account_info = env.im().get_primary_account_info(ConsentLevel::Sync);
    assert_eq!(test_gaia_id(), primary_account_info.gaia);
    assert_eq!(TEST_EMAIL, primary_account_info.email);

    // Primary account is by definition also unconsented primary account.
    assert_eq!(
        primary_account_info,
        env.im().get_primary_account_info(ConsentLevel::Signin)
    );
}

/// `TEST_F(IdentityManagerTest, QueryingOfRefreshTokensInteractionWithPrimaryAccount)`.
#[test]
fn querying_of_refresh_tokens_interaction_with_primary_account() {
    let env = Env::new();
    let account_info = env.im().get_primary_account_info(ConsentLevel::Sync);

    // Should not have a refresh token for the primary account at initialization.
    assert!(!env
        .im()
        .has_account_with_refresh_token(&account_info.account_id));
    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));

    // Add a refresh token for the primary account and check that it affects this
    // state.
    env.set_refresh_token_for_primary_account();

    assert!(env
        .im()
        .has_account_with_refresh_token(&account_info.account_id));
    assert!(env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));

    // Update the token and check that it doesn't change the state (or blow up).
    env.set_refresh_token_for_primary_account();

    assert!(env
        .im()
        .has_account_with_refresh_token(&account_info.account_id));
    assert!(env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));

    // Remove the token for the primary account and check that this is likewise
    // reflected.
    env.remove_refresh_token_for_primary_account();

    assert!(!env
        .im()
        .has_account_with_refresh_token(&account_info.account_id));
    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));
}

/// `TEST_F(IdentityManagerTest, QueryingOfRefreshTokensReflectsEmptyInitialState)`.
#[test]
fn querying_of_refresh_tokens_reflects_empty_initial_state() {
    let env = Env::new();
    let account_info = env.im().get_primary_account_info(ConsentLevel::Sync);

    assert!(!env
        .im()
        .has_account_with_refresh_token(&account_info.account_id));
    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));

    env.set_refresh_token_for_primary_account();

    assert!(env
        .im()
        .has_account_with_refresh_token(&account_info.account_id));
    assert!(env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));
}

/// `TEST_F(IdentityManagerTest, GetAccountsInteractionWithPrimaryAccount)`.
#[test]
fn get_accounts_interaction_with_primary_account() {
    let env = Env::new();
    // Should not have any refresh tokens at initialization.
    assert!(env.accounts_with_refresh_tokens().is_empty());

    // Add a refresh token for the primary account and check that it shows up in
    // GetAccountsWithRefreshTokens().
    env.set_refresh_token_for_primary_account();

    let accounts_after_update = env.accounts_with_refresh_tokens();
    assert_eq!(1, accounts_after_update.len());
    assert_eq!(
        accounts_after_update[0].account_id,
        env.primary_account_id()
    );
    assert_eq!(accounts_after_update[0].gaia, test_gaia_id());
    assert_eq!(accounts_after_update[0].email, TEST_EMAIL);

    // Update the token and check that it doesn't change the state (or blow up).
    env.set_refresh_token_for_primary_account();

    let accounts_after_second_update = env.accounts_with_refresh_tokens();
    assert_eq!(1, accounts_after_second_update.len());
    assert_eq!(
        accounts_after_second_update[0].account_id,
        env.primary_account_id()
    );
    assert_eq!(accounts_after_second_update[0].gaia, test_gaia_id());
    assert_eq!(accounts_after_second_update[0].email, TEST_EMAIL);

    // Remove the token for the primary account and check that this is likewise
    // reflected.
    env.remove_refresh_token_for_primary_account();

    assert!(env.accounts_with_refresh_tokens().is_empty());
}

/// `TEST_F(IdentityManagerTest, GetAccountsInteractionWithSecondaryAccounts)`.
#[test]
fn get_accounts_interaction_with_secondary_accounts() {
    let env = Env::new();
    // Should not have any refresh tokens at initialization.
    assert!(env.accounts_with_refresh_tokens().is_empty());

    // Add a refresh token for a secondary account and check that it shows up in
    // GetAccountsWithRefreshTokens().
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();
    env.set_refresh_token(&account_id2);

    let accounts_after_update = env.accounts_with_refresh_tokens();
    assert_eq!(1, accounts_after_update.len());
    assert_eq!(accounts_after_update[0].account_id, account_id2);
    assert_eq!(accounts_after_update[0].gaia, test_gaia_id2());
    assert_eq!(accounts_after_update[0].email, TEST_EMAIL2);

    // Add a refresh token for a different secondary account and check that it
    // also shows up in GetAccountsWithRefreshTokens().
    env.seed_account(&test_gaia_id3(), TEST_EMAIL3);
    let account_id3 = env
        .account_info_by_gaia_id(&test_gaia_id3())
        .get_account_id()
        .clone();
    env.set_refresh_token(&account_id3);

    let accounts_after_second_update = env.accounts_with_refresh_tokens();
    assert_eq!(2, accounts_after_second_update.len());

    for account_info in &accounts_after_second_update {
        if account_info.account_id == account_id2 {
            assert_eq!(account_info.gaia, test_gaia_id2());
            assert_eq!(account_info.email, TEST_EMAIL2);
        } else {
            assert_eq!(account_info.gaia, test_gaia_id3());
            assert_eq!(account_info.email, TEST_EMAIL3);
        }
    }

    // Remove the token for account2 and check that account3 is still present.
    env.remove_refresh_token_for_account(&account_id2);

    let accounts_after_third_update = env.accounts_with_refresh_tokens();
    assert_eq!(1, accounts_after_third_update.len());
    assert_eq!(accounts_after_third_update[0].account_id, account_id3);
    assert_eq!(accounts_after_third_update[0].gaia, test_gaia_id3());
    assert_eq!(accounts_after_third_update[0].email, TEST_EMAIL3);
}

/// `TEST_F(IdentityManagerTest, HasPrimaryAccountWithRefreshTokenInteractionWithSecondaryAccounts)`.
#[test]
fn has_primary_account_with_refresh_token_interaction_with_secondary_accounts() {
    let env = Env::new();
    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));

    // Adding a refresh token for a secondary account shouldn't change anything
    // about the primary account
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();
    env.set_refresh_token(&account_id2);

    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));

    // Adding a refresh token for a different secondary account should not do so
    // either.
    env.seed_account(&test_gaia_id3(), TEST_EMAIL3);
    let account_id3 = env
        .account_info_by_gaia_id(&test_gaia_id3())
        .get_account_id()
        .clone();
    env.set_refresh_token(&account_id3);

    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));

    // Removing the token for account2 should have no effect.
    env.remove_refresh_token_for_account(&account_id2);

    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));
}

/// `TEST_F(IdentityManagerTest, HasAccountWithRefreshTokenInteractionWithSecondaryAccounts)`.
#[test]
fn has_account_with_refresh_token_interaction_with_secondary_accounts() {
    let env = Env::new();
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_info2 = env.account_info_by_gaia_id(&test_gaia_id2());

    assert!(!env
        .im()
        .has_account_with_refresh_token(account_info2.get_account_id()));

    // Add a refresh token for account_info2 and check that this is reflected by
    // HasAccountWithRefreshToken(.account_id).
    env.set_refresh_token(account_info2.get_account_id());

    assert!(env
        .im()
        .has_account_with_refresh_token(account_info2.get_account_id()));

    // Go through the same process for a different secondary account.
    env.seed_account(&test_gaia_id3(), TEST_EMAIL3);
    let account_info3 = env.account_info_by_gaia_id(&test_gaia_id3());

    assert!(env
        .im()
        .has_account_with_refresh_token(account_info2.get_account_id()));
    assert!(!env
        .im()
        .has_account_with_refresh_token(account_info3.get_account_id()));

    env.set_refresh_token(account_info3.get_account_id());

    assert!(env
        .im()
        .has_account_with_refresh_token(account_info2.get_account_id()));
    assert!(env
        .im()
        .has_account_with_refresh_token(account_info3.get_account_id()));

    // Remove the token for account2.
    env.remove_refresh_token_for_account(account_info2.get_account_id());

    assert!(!env
        .im()
        .has_account_with_refresh_token(account_info2.get_account_id()));
    assert!(env
        .im()
        .has_account_with_refresh_token(account_info3.get_account_id()));
}

/// `TEST_F(IdentityManagerTest, GetAccountsInteractionBetweenPrimaryAndSecondaryAccounts)`.
#[test]
fn get_accounts_interaction_between_primary_and_secondary_accounts() {
    let env = Env::new();
    // Should not have any refresh tokens at initialization.
    assert!(env.accounts_with_refresh_tokens().is_empty());
    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));

    // Add a refresh token for a secondary account and check that it shows up in
    // GetAccountsWithRefreshTokens().
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();
    env.set_refresh_token(&account_id2);

    let accounts_after_update = env.accounts_with_refresh_tokens();
    assert_eq!(1, accounts_after_update.len());
    assert_eq!(accounts_after_update[0].account_id, account_id2);
    assert_eq!(accounts_after_update[0].gaia, test_gaia_id2());
    assert_eq!(accounts_after_update[0].email, TEST_EMAIL2);

    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));

    // The user still has a primary account.
    assert_eq!(
        env.im().get_primary_account_info(ConsentLevel::Sync).email,
        TEST_EMAIL
    );
    assert_eq!(
        env.im()
            .get_primary_account_info(ConsentLevel::Signin)
            .email,
        TEST_EMAIL
    );

    // Add a refresh token for the primary account and check that it
    // also shows up in GetAccountsWithRefreshTokens().
    env.set_refresh_token_for_primary_account();

    let accounts_after_second_update = env.accounts_with_refresh_tokens();
    assert_eq!(2, accounts_after_second_update.len());

    for account_info in &accounts_after_second_update {
        if account_info.account_id == account_id2 {
            assert_eq!(account_info.gaia, test_gaia_id2());
            assert_eq!(account_info.email, TEST_EMAIL2);
        } else {
            assert_eq!(account_info.gaia, test_gaia_id());
            assert_eq!(account_info.email, TEST_EMAIL);
        }
    }

    assert!(env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));
    assert_eq!(
        env.im().get_primary_account_info(ConsentLevel::Sync).email,
        TEST_EMAIL
    );
    assert_eq!(
        env.im()
            .get_primary_account_info(ConsentLevel::Signin)
            .email,
        TEST_EMAIL
    );

    // Remove the token for the primary account and check that account2 is still
    // present.
    env.remove_refresh_token_for_primary_account();

    let accounts_after_third_update = env.accounts_with_refresh_tokens();
    assert_eq!(1, accounts_after_third_update.len());
    assert_eq!(accounts_after_update[0].account_id, account_id2);
    assert_eq!(accounts_after_update[0].gaia, test_gaia_id2());
    assert_eq!(accounts_after_update[0].email, TEST_EMAIL2);

    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));
    // The user still has a primary account.
    assert_eq!(
        env.im().get_primary_account_info(ConsentLevel::Sync).email,
        TEST_EMAIL
    );
    assert_eq!(
        env.im()
            .get_primary_account_info(ConsentLevel::Signin)
            .email,
        TEST_EMAIL
    );
}

/// `TEST_F(IdentityManagerTest, HasPrimaryAccountWithRefreshTokenInteractionBetweenPrimaryAndSecondaryAccounts)`.
#[test]
fn has_primary_account_with_refresh_token_interaction_between_primary_and_secondary_accounts() {
    let env = Env::new();
    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));
    assert!(env.im().has_primary_account(ConsentLevel::Signin));

    // Add a refresh token for a secondary account and check that it doesn't
    // impact the above state.
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();
    env.set_refresh_token(&account_id2);

    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));
    assert!(env.im().has_primary_account(ConsentLevel::Signin));

    // Add a refresh token for the primary account and check that it
    // *does* impact the state of
    // HasPrimaryAccountWithRefreshToken(signin::ConsentLevel::kSync).
    env.set_refresh_token_for_primary_account();

    assert!(env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));
    assert!(env.im().has_primary_account(ConsentLevel::Signin));

    // Remove the token for the secondary account and check that this doesn't flip
    // the state.
    env.remove_refresh_token_for_account(&account_id2);

    assert!(env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));
    assert!(env.im().has_primary_account(ConsentLevel::Signin));

    // Remove the token for the primary account and check that this flips the
    // state.
    env.remove_refresh_token_for_primary_account();

    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Sync));
    assert!(env.im().has_primary_account(ConsentLevel::Signin));
}

/// `TEST_F(IdentityManagerTest, HasAccountWithRefreshTokenInteractionBetweenPrimaryAndSecondaryAccounts)`.
#[test]
fn has_account_with_refresh_token_interaction_between_primary_and_secondary_accounts() {
    let env = Env::new();
    let primary_account_info = env.im().get_primary_account_info(ConsentLevel::Sync);

    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_info2 = env.account_info_by_gaia_id(&test_gaia_id2());
    let account_id2 = account_info2.get_account_id().clone();

    assert!(!env
        .im()
        .has_account_with_refresh_token(&primary_account_info.account_id));
    assert!(!env
        .im()
        .has_account_with_refresh_token(account_info2.get_account_id()));

    // Add a refresh token for account_info2 and check that this is reflected by
    // HasAccountWithRefreshToken(.account_id).
    env.set_refresh_token(&account_id2);

    assert!(!env
        .im()
        .has_account_with_refresh_token(&primary_account_info.account_id));
    assert!(env
        .im()
        .has_account_with_refresh_token(account_info2.get_account_id()));

    // Go through the same process for the primary account.
    env.set_refresh_token_for_primary_account();

    assert!(env
        .im()
        .has_account_with_refresh_token(&primary_account_info.account_id));
    assert!(env
        .im()
        .has_account_with_refresh_token(account_info2.get_account_id()));

    // Remove the token for account2.
    env.remove_refresh_token_for_account(&account_id2);

    assert!(env
        .im()
        .has_account_with_refresh_token(&primary_account_info.account_id));
    assert!(!env
        .im()
        .has_account_with_refresh_token(account_info2.get_account_id()));
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnUpdateToErrorStateOfRefreshTokenForAccount)`.
#[test]
fn callback_sent_on_update_to_error_state_of_refresh_token_for_account() {
    let env = Env::new();
    let primary_account_info = env.im().get_primary_account_info(ConsentLevel::Sync);
    let primary_account_id = primary_account_info.account_id.clone();
    env.set_refresh_token_for_primary_account();

    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();
    env.set_refresh_token(&account_id2);

    let account_not_found_error = GoogleServiceAuthError::create_account_not_found();
    let invalid_gaia_credentials_error =
        GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            InvalidGaiaCredentialsReason::Unknown,
        );
    let transient_error = GoogleServiceAuthError::from_service_unavailable("");

    // Set a persistent error for |account_id2| and check that it's reflected.
    env.update_auth_error(&account_id2, account_not_found_error.clone());
    {
        let errors = env.observer().error_state.borrow();
        let (info, error) = errors.last().expect("a callback was sent");
        assert_eq!(account_id2, info.account_id);
        assert!(account_not_found_error == *error);
    }

    // A transient error should not cause a callback.
    let count = env.observer().error_state.borrow().len();
    env.update_auth_error(&primary_account_id, transient_error);
    assert_eq!(count, env.observer().error_state.borrow().len());
    {
        let errors = env.observer().error_state.borrow();
        let (info, error) = errors.last().expect("a callback was sent");
        assert_eq!(account_id2, info.account_id);
        assert!(account_not_found_error == *error);
    }

    // Set a different persistent error for the primary account and check that
    // it's reflected.
    env.update_auth_error(&primary_account_id, invalid_gaia_credentials_error.clone());
    {
        let errors = env.observer().error_state.borrow();
        let (info, error) = errors.last().expect("a callback was sent");
        assert_eq!(primary_account_id, info.account_id);
        assert!(invalid_gaia_credentials_error == *error);
    }
}

/// `TEST_F(IdentityManagerTest, GetWrappedBindingKeyReturnsEmptyVectorIfNoAccountIsBound)`.
#[test]
fn get_wrapped_binding_key_returns_empty_vector_if_no_account_is_bound() {
    let env = Env::new();
    // Set a refresh token for the primary account.
    let primary = env.im().get_primary_account_id(ConsentLevel::Signin);
    env.set_refresh_token_for_account(&primary, TokenBindingInfo::default());
    // Add a secondary account and set a refresh token for it.
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();
    env.set_refresh_token_for_account(&account_id2, TokenBindingInfo::default());

    assert!(env.im().get_wrapped_binding_key().is_empty());
}

/// `TEST_F(IdentityManagerTest, GetWrappedBindingKeyReturnsTheWrappedBindingKeyOfThePrimaryAccount)`.
#[test]
fn get_wrapped_binding_key_returns_the_wrapped_binding_key_of_the_primary_account() {
    let env = Env::new();
    let primary_account_wrapped_binding_key: Vec<u8> = vec![1, 2, 3];
    // Set a refresh token for the primary account.
    let primary = env.im().get_primary_account_id(ConsentLevel::Signin);
    env.set_refresh_token_for_account(
        &primary,
        TokenBindingInfo::new(primary_account_wrapped_binding_key.clone(), false),
    );
    // Add a secondary account and set a refresh token for it.
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    // NOTE: This should NOT happen in production as all accounts are supposed to
    // use the same wrapped binding key.
    let secondary_account_wrapped_binding_key: Vec<u8> = vec![4, 5, 6];
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();
    env.set_refresh_token_for_account(
        &account_id2,
        TokenBindingInfo::new(secondary_account_wrapped_binding_key, false),
    );

    assert_eq!(
        env.im().get_wrapped_binding_key(),
        primary_account_wrapped_binding_key
    );
}

/// `TEST_F(IdentityManagerTest, GetWrappedBindingKeyReturnsTheWrappedBindingKeyOfTheSecondaryAccount)`.
#[test]
fn get_wrapped_binding_key_returns_the_wrapped_binding_key_of_the_secondary_account() {
    let env = Env::new();
    // Set a refresh token for the primary account.
    let primary = env.im().get_primary_account_id(ConsentLevel::Signin);
    env.set_refresh_token_for_account(&primary, TokenBindingInfo::default());
    // Add a secondary account and set a refresh token for it.
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let secondary_account_wrapped_binding_key: Vec<u8> = vec![1, 2, 3];
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();
    env.set_refresh_token_for_account(
        &account_id2,
        TokenBindingInfo::new(secondary_account_wrapped_binding_key.clone(), false),
    );

    assert_eq!(
        env.im().get_wrapped_binding_key(),
        secondary_account_wrapped_binding_key
    );
}

/// `TEST_F(IdentityManagerTest, HasAccountWithRefreshTokenBoundToMtls)`.
#[test]
fn has_account_with_refresh_token_bound_to_mtls() {
    let env = Env::new();
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();

    // Non-existent token should return false.
    assert!(!env
        .im()
        .has_account_with_refresh_token_bound_to_mtls(&account_id2));

    env.set_feature_enabled(true);

    // Unbound token should return false.
    env.set_refresh_token(&account_id2);
    assert!(!env
        .im()
        .has_account_with_refresh_token_bound_to_mtls(&account_id2));

    // Set the token with mtls_token_binding = true.
    env.set_refresh_token_for_account(&account_id2, TokenBindingInfo::new(Vec::new(), true));
    assert!(env
        .im()
        .has_account_with_refresh_token_bound_to_mtls(&account_id2));

    // Disable the feature and check it returns false.
    env.set_feature_enabled(false);
    assert!(!env
        .im()
        .has_account_with_refresh_token_bound_to_mtls(&account_id2));

    // Remove the token and check it returns false.
    env.set_feature_enabled(true);
    env.remove_refresh_token_for_account(&account_id2);
    assert!(!env
        .im()
        .has_account_with_refresh_token_bound_to_mtls(&account_id2));
}

/// `TEST_F(IdentityManagerTest, GetErrorStateOfRefreshTokenForAccount)`.
#[test]
fn get_error_state_of_refresh_token_for_account() {
    let env = Env::new();
    let primary_account_id = env
        .im()
        .get_primary_account_info(ConsentLevel::Sync)
        .account_id;

    // A primary account without a refresh token should not be in an error
    // state, and setting a refresh token should not affect that.
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&primary_account_id)
            == GoogleServiceAuthError::auth_error_none()
    );
    assert!(!env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&primary_account_id));

    env.set_refresh_token_for_primary_account();
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&primary_account_id)
            == GoogleServiceAuthError::auth_error_none()
    );
    assert!(!env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&primary_account_id));

    // A secondary account without a refresh token should not be in an error
    // state, and setting a refresh token should not affect that.
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&account_id2)
            == GoogleServiceAuthError::auth_error_none()
    );
    assert!(!env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&account_id2));

    env.set_refresh_token(&account_id2);
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&account_id2)
            == GoogleServiceAuthError::auth_error_none()
    );
    assert!(!env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&account_id2));

    let account_not_found_error = GoogleServiceAuthError::create_account_not_found();
    let invalid_gaia_credentials_error =
        GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            InvalidGaiaCredentialsReason::Unknown,
        );
    let transient_error = GoogleServiceAuthError::from_service_unavailable("");

    // Set a persistent error for |account_id2| and check that it's reflected.
    env.update_auth_error(&account_id2, account_not_found_error.clone());
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&account_id2)
            == account_not_found_error
    );
    assert!(env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&account_id2));
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&primary_account_id)
            == GoogleServiceAuthError::auth_error_none()
    );
    assert!(!env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&primary_account_id));

    // A transient error should cause no change in the error state.
    env.update_auth_error(&primary_account_id, transient_error);
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&primary_account_id)
            == GoogleServiceAuthError::auth_error_none()
    );
    assert!(!env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&primary_account_id));

    // Set a different persistent error for the primary account and check that
    // it's reflected.
    env.update_auth_error(&primary_account_id, invalid_gaia_credentials_error.clone());
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&account_id2)
            == account_not_found_error
    );
    assert!(env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&account_id2));
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&primary_account_id)
            == invalid_gaia_credentials_error
    );
    assert!(env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&primary_account_id));

    // Remove the token for account2 and check that it goes back to having no
    // error.
    env.remove_refresh_token_for_account(&account_id2);
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&account_id2)
            == GoogleServiceAuthError::auth_error_none()
    );
    assert!(!env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&account_id2));
    assert!(
        env.im()
            .get_error_state_of_refresh_token_for_account(&primary_account_id)
            == invalid_gaia_credentials_error
    );
    assert!(env
        .im()
        .has_account_with_refresh_token_in_persistent_error_state(&primary_account_id));
}

/// `TEST_F(IdentityManagerTest, RemoveAccessTokenFromCache)`.
#[test]
fn remove_access_token_from_cache() {
    let env = Env::new();
    let access_token = "access_token";

    env.seed_account(&test_gaia_id(), TEST_EMAIL);
    let primary_account_id = env.primary_account_id();
    env.set_primary_account_with_mutator(&primary_account_id);
    env.set_refresh_token_for_account(&primary_account_id, TokenBindingInfo::default());

    env.remove_access_token_from_cache(&primary_account_id, access_token);

    // The token is handed to the token service to be invalidated.
    assert_eq!(
        Some(access_token.to_owned()),
        env.world.borrow().invalidated_access_token
    );

    // RemoveAccessTokenFromCache should lead to OnAccessTokenRemovedFromCache
    // from IdentityManager::DiagnosticsObserver.
    let removed = env.diagnostics().removed_from_cache.borrow();
    let (account_id, scopes) = removed.last().expect("a removal was observed");
    assert_eq!(primary_account_id, *account_id);
    assert_eq!(
        ScopeSet::from([CHROME_SYNC_OAUTH2_SCOPE.to_owned()]),
        *scopes
    );
}

/// `TEST_F(IdentityManagerTest, CreateAccessTokenFetcher)`.
#[test]
fn create_access_token_fetcher() {
    let env = Env::new();
    let primary = env.im().get_primary_account_id(ConsentLevel::Sync);
    // The C++ test checks that the fetcher is not null. The fetcher of the port
    // is a value, so it is created here and not checked for null.
    let _token_fetcher = env.im().create_access_token_fetcher_for_account(
        &primary,
        OAuthConsumerId::Sync,
        Box::new(|_error, _info| {}),
        Mode::Immediate,
        Source::Profile,
    );
}

/// `TEST_F(IdentityManagerTest, GetAccountsCookieMutator)`.
#[test]
fn get_accounts_cookie_mutator() {
    let env = Env::new();
    // The mutator is handed out, as the C++ test checks that it is not null.
    let _mutator = env.im().get_accounts_cookie_mutator();
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnPrimaryAccountRefreshTokenUpdateWithValidToken)`.
#[test]
fn callback_sent_on_primary_account_refresh_token_update_with_valid_token() {
    let env = Env::new();
    env.set_refresh_token_for_primary_account();

    let account_info = env
        .observer()
        .refresh_token_updated
        .borrow()
        .last()
        .cloned()
        .expect("a callback");
    assert_eq!(test_gaia_id(), account_info.gaia);
    assert_eq!(TEST_EMAIL, account_info.email);
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnPrimaryAccountRefreshTokenUpdateWithInvalidToken)`.
#[test]
fn callback_sent_on_primary_account_refresh_token_update_with_invalid_token() {
    let env = Env::new();
    env.set_invalid_refresh_token_for_primary_account();

    let account_info = env
        .observer()
        .refresh_token_updated
        .borrow()
        .last()
        .cloned()
        .expect("a callback");
    assert_eq!(test_gaia_id(), account_info.gaia);
    assert_eq!(TEST_EMAIL, account_info.email);
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnPrimaryAccountRefreshTokenRemoval)`.
#[test]
fn callback_sent_on_primary_account_refresh_token_removal() {
    let env = Env::new();
    env.set_refresh_token_for_primary_account();

    env.remove_refresh_token_for_primary_account();

    assert_eq!(
        env.primary_account_id(),
        *env.observer()
            .refresh_token_removed
            .borrow()
            .last()
            .expect("a callback")
    );
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnSecondaryAccountRefreshTokenUpdateWithValidToken)`.
#[test]
fn callback_sent_on_secondary_account_refresh_token_update_with_valid_token() {
    let expected_account_info = Env::new();
    let env = expected_account_info;
    let expected = env.make_account_available(TEST_EMAIL2);
    assert_eq!(TEST_EMAIL2, expected.get_email());

    let account_info = env
        .observer()
        .refresh_token_updated
        .borrow()
        .last()
        .cloned()
        .expect("a callback");
    assert_eq!(expected.get_account_id(), &account_info.account_id);
    assert_eq!(expected.get_gaia_id(), &account_info.gaia);
    assert_eq!(expected.get_email(), account_info.email);
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnSecondaryAccountRefreshTokenUpdateWithInvalidToken)`.
#[test]
fn callback_sent_on_secondary_account_refresh_token_update_with_invalid_token() {
    let env = Env::new();
    let expected = env.make_account_available(TEST_EMAIL2);
    assert_eq!(TEST_EMAIL2, expected.get_email());

    env.set_invalid_refresh_token_for_account(expected.get_account_id());

    let account_info = env
        .observer()
        .refresh_token_updated
        .borrow()
        .last()
        .cloned()
        .expect("a callback");
    assert_eq!(expected.get_account_id(), &account_info.account_id);
    assert_eq!(expected.get_gaia_id(), &account_info.gaia);
    assert_eq!(expected.get_email(), account_info.email);
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnSecondaryAccountRefreshTokenRemoval)`.
#[test]
fn callback_sent_on_secondary_account_refresh_token_removal() {
    let env = Env::new();
    let expected = env.make_account_available(TEST_EMAIL2);
    assert_eq!(TEST_EMAIL2, expected.get_email());

    env.remove_refresh_token_for_account(expected.get_account_id());

    assert_eq!(
        expected.get_account_id(),
        env.observer()
            .refresh_token_removed
            .borrow()
            .last()
            .expect("a callback")
    );
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnRefreshTokenRemovalOfUnknownAccount)`.
#[test]
fn callback_sent_on_refresh_token_removal_of_unknown_account() {
    let env = Env::new();
    // When the token service is still loading credentials, it may send token
    // revoked callbacks for accounts that it has never sent a token available
    // callback. Our common test setup actually completes this loading, so use the
    // for_testing() method below to simulate the race condition and ensure that
    // IdentityManager passes on the callback in this case.
    env.set_all_credentials_loaded(false);

    let dummy_account_id = CoreAccountId::from_gaia_id(&GaiaId::new("dummy_account".to_owned()));
    env.revoke_credentials(&dummy_account_id);

    assert_eq!(
        dummy_account_id,
        *env.observer()
            .refresh_token_removed
            .borrow()
            .last()
            .expect("a callback")
    );
}

/// `TEST_F(IdentityManagerTest, IdentityManagerGetsTokensLoadedEvent)`.
#[test]
fn identity_manager_gets_tokens_loaded_event() {
    let env = Env::new();
    // Credentials are already loaded in PrimaryAccountManager::Initialize()
    // which runs even before the IdentityManager is created. That's why
    // we fake the credentials loaded state and force another load in
    // order to be able to capture the TokensLoaded event.
    env.set_all_credentials_loaded(false);
    env.load_credentials();
    assert_eq!(1, env.observer().tokens_loaded.get());
}

/// `TEST_F(IdentityManagerTest, RevokeEmptyAccessToken)`.
#[test]
fn revoke_empty_access_token() {
    let env = Env::new();
    env.seed_account(&test_gaia_id(), TEST_EMAIL);
    let primary_account_id = env.primary_account_id();
    env.set_primary_account_with_mutator(&primary_account_id);
    // Passing an empty access token does not crash.
    env.remove_access_token_from_cache(&primary_account_id, "");
    assert!(env.diagnostics().removed_from_cache.borrow().is_empty());
}

/// `TEST_F(IdentityManagerTest, FindExtendedAccountInfo)`.
#[test]
fn find_extended_account_info() {
    let env = Env::new();
    let account_info = CoreAccountInfo {
        email: TEST_EMAIL2.to_owned(),
        gaia: test_gaia_id2(),
        account_id: env
            .im()
            .pick_account_id_for_account(&test_gaia_id2(), TEST_EMAIL2),
        ..CoreAccountInfo::default()
    };

    // FindExtendedAccountInfo() returns empty if the account_info is invalid.
    assert!(env
        .im()
        .find_extended_account_info(&CoreAccountInfo::default())
        .is_empty());

    // FindExtendedAccountInfo() returns empty if the account_info is unknown.
    assert!(env
        .im()
        .find_extended_account_info(&account_info)
        .is_empty());

    // Insert the core account information in the AccountTrackerService.
    let account_id = env.seed_account(&account_info.gaia, &account_info.email);
    assert_eq!(account_info.account_id, account_id);

    // FindExtendedAccountInfo() returns extended account information if the
    // account is known, even if the account has no refresh token.
    assert!(!env
        .im()
        .has_account_with_refresh_token(&account_info.account_id));
    let extended_account_info = env.im().find_extended_account_info(&account_info);
    assert!(!extended_account_info.is_empty());
    assert_eq!(account_info.gaia, *extended_account_info.get_gaia_id());
    assert_eq!(account_info.email, extended_account_info.get_email());
    assert_eq!(
        account_info.account_id,
        *extended_account_info.get_account_id()
    );
}

/// `TEST_F(IdentityManagerTest, FindExtendedAccountInfoByAccountId)`.
#[test]
fn find_extended_account_info_by_account_id() {
    let env = Env::new();
    let account_id = env
        .im()
        .pick_account_id_for_account(&test_gaia_id2(), TEST_EMAIL2);

    // Account is unknown.
    assert!(env
        .im()
        .find_extended_account_info_by_account_id(&account_id)
        .is_empty());

    // Account is known. It has no refresh token.
    let seeded = env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    assert!(!env.im().has_account_with_refresh_token(&seeded));
    let maybe_account_info = env
        .im()
        .find_extended_account_info_by_account_id(&account_id);
    assert!(!maybe_account_info.is_empty());
    assert_eq!(account_id, *maybe_account_info.get_account_id());
    assert_eq!(TEST_EMAIL2, maybe_account_info.get_email());
    assert_eq!(test_gaia_id2(), *maybe_account_info.get_gaia_id());
}

/// `TEST_F(IdentityManagerTest, FindExtendedAccountInfoByEmailAddress)`.
#[test]
fn find_extended_account_info_by_email_address() {
    let env = Env::new();
    let account_id = env
        .im()
        .pick_account_id_for_account(&test_gaia_id2(), TEST_EMAIL2);

    // Account is unknown.
    assert!(env
        .im()
        .find_extended_account_info_by_email_address(TEST_EMAIL2)
        .is_empty());

    // Account is known. It has no refresh token.
    let seeded = env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    assert!(!env.im().has_account_with_refresh_token(&seeded));
    let maybe_account_info = env
        .im()
        .find_extended_account_info_by_email_address(TEST_EMAIL2);
    assert!(!maybe_account_info.is_empty());
    assert_eq!(account_id, *maybe_account_info.get_account_id());
    assert_eq!(TEST_EMAIL2, maybe_account_info.get_email());
    assert_eq!(test_gaia_id2(), *maybe_account_info.get_gaia_id());
}

/// `TEST_F(IdentityManagerTest, FindExtendedAccountInfoByGaiaId)`.
#[test]
fn find_extended_account_info_by_gaia_id() {
    let env = Env::new();
    let account_id = env
        .im()
        .pick_account_id_for_account(&test_gaia_id2(), TEST_EMAIL2);

    // Account is unknown.
    assert!(env
        .im()
        .find_extended_account_info_by_gaia_id(&test_gaia_id2())
        .is_empty());

    // Account is known. It has no refresh token.
    let seeded = env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    assert!(!env.im().has_account_with_refresh_token(&seeded));
    let maybe_account_info = env
        .im()
        .find_extended_account_info_by_gaia_id(&test_gaia_id2());
    assert!(!maybe_account_info.is_empty());
    assert_eq!(account_id, *maybe_account_info.get_account_id());
    assert_eq!(TEST_EMAIL2, maybe_account_info.get_email());
    assert_eq!(test_gaia_id2(), *maybe_account_info.get_gaia_id());
}

/// `TEST_F(IdentityManagerTest, FindExtendedPrimaryAccountInfo)`.
#[test]
fn find_extended_primary_account_info() {
    let env = Env::new();
    // AccountInfo found for primary account, even without token.
    env.remove_refresh_token_for_primary_account();
    assert!(env.im().has_primary_account(ConsentLevel::Signin));
    assert!(!env
        .im()
        .has_primary_account_with_refresh_token(ConsentLevel::Signin));

    let extended_info = env
        .im()
        .find_extended_primary_account_info(ConsentLevel::Signin);
    let core_info = env.im().get_primary_account_info(ConsentLevel::Signin);
    assert!(!extended_info.is_empty());
    assert_eq!(core_info.account_id, *extended_info.get_account_id());
    assert_eq!(core_info.email, extended_info.get_email());
    assert_eq!(core_info.gaia, *extended_info.get_gaia_id());

    // It's not possible to sign out on Ash.
    env.clear_primary_account();
    env.set_refresh_token_for_account(&core_info.account_id, TokenBindingInfo::default());

    // No info found if there is no primary account.
    assert!(!env.im().has_primary_account(ConsentLevel::Signin));
    assert!(env
        .im()
        .has_account_with_refresh_token(&core_info.account_id));
    assert!(env
        .im()
        .find_extended_primary_account_info(ConsentLevel::Signin)
        .is_empty());
}

/// `TEST_F(IdentityManagerTest, AreRefreshTokensLoaded)`.
#[test]
fn are_refresh_tokens_loaded() {
    let env = Env::new();
    // Credentials are already loaded in PrimaryAccountManager::Initialize()
    // which runs even before the IdentityManager is created. That's why
    // we fake the credentials loaded state and force another load in
    // order to test AreRefreshTokensLoaded.
    env.set_all_credentials_loaded(false);
    assert!(!env.im().are_refresh_tokens_loaded());
    env.load_credentials();
    assert_eq!(1, env.observer().tokens_loaded.get());
    assert!(env.im().are_refresh_tokens_loaded());
}

/// `TEST_F(IdentityManagerTest, TestOnAccountRemovedWithInfoCallback)`.
#[test]
fn test_on_account_removed_with_info_callback() {
    let env = Env::new();
    let account_info = env.make_account_available(TEST_EMAIL2);
    assert_eq!(TEST_EMAIL2, account_info.get_email());

    env.remove_account(account_info.get_account_id());

    // Check if OnAccountRemovedWithInfo is called after removing |account_info|
    // by RemoveAccount().
    let removed = env.observer().accounts_removed.borrow();
    let passed = removed.last().expect("a callback was sent");
    // Check if the passed AccountInfo is the same to the removing one.
    assert_eq!(account_info.get_account_id(), passed.get_account_id());
    assert_eq!(account_info.get_email(), passed.get_email());
}

/// `TEST_F(IdentityManagerTest, TestPickAccountIdForAccount)`.
#[test]
fn test_pick_account_id_for_account() {
    let env = Env::new();
    assert_eq!(
        CoreAccountId::from_gaia_id(&test_gaia_id()),
        env.im()
            .pick_account_id_for_account(&test_gaia_id(), TEST_EMAIL)
    );
}

/// The parameters of one account of a list-accounts response, as the
/// `SetListAccountsResponseWithParams` helper of the C++ tests takes them.
fn listed(email: &str, gaia_id: GaiaId, signed_out: bool) -> ListedAccountParams {
    ListedAccountParams {
        email: email.to_owned(),
        gaia_id,
        valid: true,
        signed_out,
        verified: true,
    }
}

impl Env {
    /// `SetListAccountsResponseWithParams`: the response of the Gaia service to
    /// the next list-accounts requests.
    fn set_list_accounts_response(&self, response: ListAccountsResponse) {
        self.world.borrow_mut().list_accounts_response = Some(response);
    }

    /// The cookie manager of the identity manager.
    fn cookie_manager(&self) -> &super::fake::FakeCookieManager {
        self.im.services().cookie_manager()
    }

    /// The accounts-in-cookie-jar updates that the observer got, oldest first.
    fn accounts_in_cookie_updates(&self) -> Vec<(AccountsInCookieJarInfo, GoogleServiceAuthError)> {
        self.observer.accounts_in_cookie.borrow().clone()
    }

    /// The access token requests that wait for their response.
    fn pending_token_requests(&self) -> Vec<super::fake::PendingTokenRequest> {
        self.world.borrow().pending_token_requests.clone()
    }

    /// `ProfileOAuth2TokenService` answers each access token request at once.
    fn set_auto_post_fetch_response(&self, enabled: bool) {
        self.world.borrow_mut().auto_post_fetch_response = enabled;
    }

    /// The info of the last accounts-in-cookie update that the observer got.
    /// This is `AccountsInfoFromAccountsInCookieUpdatedCallback`.
    fn last_accounts_in_cookie_info(&self) -> AccountsInCookieJarInfo {
        self.accounts_in_cookie_updates()
            .last()
            .map(|(info, _)| info.clone())
            .expect("a callback was sent")
    }

    /// `MakeAccountAvailable` with `WithGaiaId(gaia_id)`, `WithCookie(true)`
    /// and the default refresh token, which is generated.
    fn make_account_available_with_cookie(
        &self,
        email: &str,
        gaia_id: &GaiaId,
    ) -> AccountInfo<TestCapabilities> {
        let account_id = self.seed_account(gaia_id, email);
        self.set_refresh_token(&account_id);
        // `AddCookieAccount`: the cookie jar lists the account, and the
        // observers are told.
        self.set_list_accounts_response(ListAccountsResponse::Accounts(vec![listed(
            email,
            gaia_id.clone(),
            false,
        )]));
        self.cookie_manager().trigger_list_accounts();
        self.flush();
        self.world.borrow().account_info(&account_id)
    }
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnUpdateToAccountsInCookieWithNoAccounts)`.
#[test]
fn callback_sent_on_update_to_accounts_in_cookie_with_no_accounts() {
    let env = Env::new();
    env.set_list_accounts_response(ListAccountsResponse::Accounts(Vec::new()));
    env.cookie_manager().trigger_list_accounts();
    env.flush();

    let info = env.last_accounts_in_cookie_info();
    assert!(info.are_accounts_fresh());
    assert!(info.get_potentially_invalid_signed_in_accounts().is_empty());
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnUpdateToAccountsInCookieWithOneAccount)`.
#[test]
fn callback_sent_on_update_to_accounts_in_cookie_with_one_account() {
    let env = Env::new();
    env.set_list_accounts_response(ListAccountsResponse::Accounts(vec![listed(
        TEST_EMAIL,
        test_gaia_id(),
        false,
    )]));
    env.cookie_manager().trigger_list_accounts();
    env.flush();

    let info = env.last_accounts_in_cookie_info();
    assert!(info.are_accounts_fresh());
    assert_eq!(1, info.get_potentially_invalid_signed_in_accounts().len());
    assert!(info.get_signed_out_accounts().is_empty());

    let listed_account = &info.get_potentially_invalid_signed_in_accounts()[0];
    assert_eq!(
        env.im()
            .pick_account_id_for_account(&test_gaia_id(), TEST_EMAIL),
        listed_account.id
    );
    assert_eq!(test_gaia_id(), listed_account.gaia_id);
    assert_eq!(TEST_EMAIL, listed_account.email);
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnUpdateToAccountsInCookieWithTwoAccounts)`.
#[test]
fn callback_sent_on_update_to_accounts_in_cookie_with_two_accounts() {
    let env = Env::new();
    env.set_list_accounts_response(ListAccountsResponse::Accounts(vec![
        listed(TEST_EMAIL, test_gaia_id(), false),
        listed(TEST_EMAIL2, test_gaia_id2(), false),
    ]));
    env.cookie_manager().trigger_list_accounts();
    env.flush();

    let info = env.last_accounts_in_cookie_info();
    assert!(info.are_accounts_fresh());
    assert_eq!(2, info.get_potentially_invalid_signed_in_accounts().len());
    assert!(info.get_signed_out_accounts().is_empty());

    // Both accounts are present, in the order of the response.
    let listed_account1 = &info.get_potentially_invalid_signed_in_accounts()[0];
    assert_eq!(
        env.im()
            .pick_account_id_for_account(&test_gaia_id(), TEST_EMAIL),
        listed_account1.id
    );
    assert_eq!(test_gaia_id(), listed_account1.gaia_id);
    assert_eq!(TEST_EMAIL, listed_account1.email);

    let account_info2 = &info.get_potentially_invalid_signed_in_accounts()[1];
    assert_eq!(
        env.im()
            .pick_account_id_for_account(&test_gaia_id2(), TEST_EMAIL2),
        account_info2.id
    );
    assert_eq!(test_gaia_id2(), account_info2.gaia_id);
    assert_eq!(TEST_EMAIL2, account_info2.email);
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnUpdateToAccountsInCookieWithStaleAccounts)`.
#[test]
fn callback_sent_on_update_to_accounts_in_cookie_with_stale_accounts() {
    let env = Env::new();
    // The list request gets a permanent Gaia error.
    env.set_list_accounts_response(ListAccountsResponse::Unexpected);
    env.cookie_manager().trigger_list_accounts();
    env.flush();

    let info = env.last_accounts_in_cookie_info();
    assert!(!info.are_accounts_fresh());
    assert!(info.get_potentially_invalid_signed_in_accounts().is_empty());
    assert!(info.get_signed_out_accounts().is_empty());
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnUpdateToSignOutAccountsInCookie)`.
#[test]
fn callback_sent_on_update_to_sign_out_accounts_in_cookie() {
    let signed_out_status_set = [(false, false), (true, false), (false, true), (true, true)];
    let env = Env::new();
    for (account_1, account_2) in signed_out_status_set {
        env.set_list_accounts_response(ListAccountsResponse::Accounts(vec![
            listed(TEST_EMAIL, test_gaia_id(), account_1),
            listed(TEST_EMAIL2, test_gaia_id2(), account_2),
        ]));
        env.cookie_manager().trigger_list_accounts();
        env.flush();

        let info = env.last_accounts_in_cookie_info();
        let accounts_signed_out = usize::from(account_1) + usize::from(account_2);
        assert!(info.are_accounts_fresh());
        assert_eq!(
            2 - accounts_signed_out,
            info.get_potentially_invalid_signed_in_accounts().len()
        );
        assert_eq!(accounts_signed_out, info.get_signed_out_accounts().len());

        // The accounts are listed in the order of the response, the signed out
        // ones in the signed out list and the others in the signed in list.
        let mut i = 0;
        let mut j = 0;
        let listed_account1 = if account_1 {
            i += 1;
            info.get_signed_out_accounts()[i - 1].clone()
        } else {
            j += 1;
            info.get_potentially_invalid_signed_in_accounts()[j - 1].clone()
        };
        if !account_1 {
            assert_eq!(
                env.im()
                    .pick_account_id_for_account(&test_gaia_id(), TEST_EMAIL),
                listed_account1.id
            );
        }
        assert_eq!(test_gaia_id(), listed_account1.gaia_id);
        assert_eq!(TEST_EMAIL, listed_account1.email);

        let listed_account2 = if account_2 {
            i += 1;
            info.get_signed_out_accounts()[i - 1].clone()
        } else {
            j += 1;
            info.get_potentially_invalid_signed_in_accounts()[j - 1].clone()
        };
        if !account_2 {
            assert_eq!(
                env.im()
                    .pick_account_id_for_account(&test_gaia_id2(), TEST_EMAIL2),
                listed_account2.id
            );
        }
        assert_eq!(test_gaia_id2(), listed_account2.gaia_id);
        assert_eq!(TEST_EMAIL2, listed_account2.email);
    }
}

/// `TEST_F(IdentityManagerTest, GetAccountsInCookieJarWithNoAccounts)`.
#[test]
fn get_accounts_in_cookie_jar_with_no_accounts() {
    let env = Env::new();
    env.set_list_accounts_response(ListAccountsResponse::Accounts(Vec::new()));

    // The first call returns no accounts. Without `kAvoidAutoTriggerListAccountsOnStale`
    // it also triggers an update, which tells the observers.
    let accounts_in_cookie_jar = env.im().get_accounts_in_cookie_jar();
    assert!(!accounts_in_cookie_jar.are_accounts_fresh());
    assert!(accounts_in_cookie_jar
        .get_potentially_invalid_signed_in_accounts()
        .is_empty());
    assert!(accounts_in_cookie_jar.get_signed_out_accounts().is_empty());

    if env.avoid_auto_trigger {
        env.im()
            .get_accounts_cookie_mutator()
            .trigger_cookie_jar_update();
    }
    env.flush();

    // The state of the accounts now reflects the update.
    let updated = env.im().get_accounts_in_cookie_jar();
    assert!(updated.are_accounts_fresh());
    assert!(updated
        .get_potentially_invalid_signed_in_accounts()
        .is_empty());
    assert!(updated.get_signed_out_accounts().is_empty());
}

/// `TEST_F(IdentityManagerTest, GetAccountsInCookieJarWithOneAccount)`.
#[test]
fn get_accounts_in_cookie_jar_with_one_account() {
    let env = Env::new();
    env.set_list_accounts_response(ListAccountsResponse::Accounts(vec![listed(
        TEST_EMAIL,
        test_gaia_id(),
        false,
    )]));

    let accounts_in_cookie_jar = env.im().get_accounts_in_cookie_jar();
    assert!(!accounts_in_cookie_jar.are_accounts_fresh());
    assert!(accounts_in_cookie_jar
        .get_potentially_invalid_signed_in_accounts()
        .is_empty());
    assert!(accounts_in_cookie_jar.get_signed_out_accounts().is_empty());

    if env.avoid_auto_trigger {
        env.im()
            .get_accounts_cookie_mutator()
            .trigger_cookie_jar_update();
    }
    env.flush();

    let updated = env.im().get_accounts_in_cookie_jar();
    assert!(updated.are_accounts_fresh());
    assert_eq!(
        1,
        updated.get_potentially_invalid_signed_in_accounts().len()
    );
    assert!(updated.get_signed_out_accounts().is_empty());

    let listed_account = &updated.get_potentially_invalid_signed_in_accounts()[0];
    assert_eq!(
        env.im()
            .pick_account_id_for_account(&test_gaia_id(), TEST_EMAIL),
        listed_account.id
    );
    assert_eq!(test_gaia_id(), listed_account.gaia_id);
    assert_eq!(TEST_EMAIL, listed_account.email);
}

/// `TEST_F(IdentityManagerTest, GetAccountsInCookieJarWithTwoAccounts)`.
#[test]
fn get_accounts_in_cookie_jar_with_two_accounts() {
    let env = Env::new();
    env.set_list_accounts_response(ListAccountsResponse::Accounts(vec![
        listed(TEST_EMAIL, test_gaia_id(), false),
        listed(TEST_EMAIL2, test_gaia_id2(), false),
    ]));

    let accounts_in_cookie_jar = env.im().get_accounts_in_cookie_jar();
    assert!(!accounts_in_cookie_jar.are_accounts_fresh());
    assert!(accounts_in_cookie_jar
        .get_potentially_invalid_signed_in_accounts()
        .is_empty());
    assert!(accounts_in_cookie_jar.get_signed_out_accounts().is_empty());

    if env.avoid_auto_trigger {
        env.im()
            .get_accounts_cookie_mutator()
            .trigger_cookie_jar_update();
    }
    env.flush();

    let updated = env.im().get_accounts_in_cookie_jar();
    assert!(updated.are_accounts_fresh());
    assert_eq!(
        2,
        updated.get_potentially_invalid_signed_in_accounts().len()
    );
    assert!(updated.get_signed_out_accounts().is_empty());

    let listed_account1 = &updated.get_potentially_invalid_signed_in_accounts()[0];
    assert_eq!(
        env.im()
            .pick_account_id_for_account(&test_gaia_id(), TEST_EMAIL),
        listed_account1.id
    );
    assert_eq!(test_gaia_id(), listed_account1.gaia_id);
    assert_eq!(TEST_EMAIL, listed_account1.email);

    let listed_account2 = &updated.get_potentially_invalid_signed_in_accounts()[1];
    assert_eq!(
        env.im()
            .pick_account_id_for_account(&test_gaia_id2(), TEST_EMAIL2),
        listed_account2.id
    );
    assert_eq!(test_gaia_id2(), listed_account2.gaia_id);
    assert_eq!(TEST_EMAIL2, listed_account2.email);
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnSetAccountsInCookieCompleted_Success)`.
#[test]
fn callback_sent_on_set_accounts_in_cookie_completed_success() {
    let env = Env::new();
    let test_account_id = CoreAccountId::from_gaia_id(&test_gaia_id());
    let test_account_id2 = CoreAccountId::from_gaia_id(&test_gaia_id2());
    let accounts = vec![
        (test_account_id.clone(), test_gaia_id()),
        (test_account_id2.clone(), test_gaia_id2()),
    ];

    let error_from_completion = Rc::new(Cell::new(None));
    let error_sink = Rc::clone(&error_from_completion);
    env.cookie_manager().set_accounts_in_cookie(
        MultiloginMode::UpdateCookieAccountsOrder,
        accounts.clone(),
        GaiaSource::Chrome,
        Box::new(move |error| error_sink.set(Some(error))),
    );
    assert_eq!(
        vec![accounts],
        env.cookie_manager().pending_set_accounts_requests()
    );
    assert_eq!(
        vec![(
            MultiloginMode::UpdateCookieAccountsOrder,
            GaiaSource::Chrome
        )],
        env.cookie_manager()
            .pending_set_accounts_modes_and_sources()
    );

    env.cookie_manager()
        .simulate_oauth_multilogin_finished(SetAccountsInCookieResult::Success);

    assert_eq!(
        Some(SetAccountsInCookieResult::Success),
        error_from_completion.get()
    );
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnSetAccountsInCookieCompleted_Failure)`.
#[test]
fn callback_sent_on_set_accounts_in_cookie_completed_failure() {
    let env = Env::new();
    let test_account_id = CoreAccountId::from_gaia_id(&test_gaia_id());
    let test_account_id2 = CoreAccountId::from_gaia_id(&test_gaia_id2());
    let accounts = vec![
        (test_account_id, test_gaia_id()),
        (test_account_id2, test_gaia_id2()),
    ];

    let error_from_completion = Rc::new(Cell::new(None));
    let error_sink = Rc::clone(&error_from_completion);
    env.cookie_manager().set_accounts_in_cookie(
        MultiloginMode::UpdateCookieAccountsOrder,
        accounts,
        GaiaSource::Chrome,
        Box::new(move |error| error_sink.set(Some(error))),
    );

    // Sample an erroneous response.
    let error = SetAccountsInCookieResult::PersistentError;
    env.cookie_manager()
        .simulate_oauth_multilogin_finished(error);

    assert_eq!(Some(error), error_from_completion.get());
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnAccountsCookieDeletedByUserAction)`.
#[test]
fn callback_sent_on_accounts_cookie_deleted_by_user_action() {
    let env = Env::new();
    // The C++ test builds the `SAPISID` cookie of `.google.com` and an
    // EXPLICIT change of it.
    env.cookie_manager()
        .simulate_cookie_deleted_by_user(&FakeCookieChange::signin_cookie_deleted_by_user());
    env.flush();

    assert_eq!(1, env.observer().cookie_deleted_by_user.get());
}

/// `TEST_F(IdentityManagerTest, OnNetworkInitialized)`.
#[test]
fn on_network_initialized() {
    let env = Env::new();
    env.im().on_network_initialized();

    // The cookie listener is set up, so a change of the cookie that the user
    // deleted reaches the identity manager.
    env.cookie_manager()
        .dispatch_cookie_change_through_listener(&FakeCookieChange::signin_cookie_deleted_by_user());
    env.flush();

    assert_eq!(1, env.observer().cookie_deleted_by_user.get());
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnSecondaryAccountRefreshTokenUpdateWithValidTokenWhenNoPrimaryAccount)`.
#[test]
fn callback_sent_on_secondary_account_refresh_token_update_with_valid_token_when_no_primary_account(
) {
    let env = Env::new();
    env.clear_primary_account();

    // Add an unconsented primary account, incl. proper cookies.
    let expected = env.make_account_available_with_cookie(TEST_EMAIL2, &test_gaia_id2());
    assert_eq!(TEST_EMAIL2, expected.get_email());

    let account_info = env
        .observer()
        .refresh_token_updated
        .borrow()
        .last()
        .cloned()
        .expect("a callback");
    assert_eq!(expected.get_account_id(), &account_info.account_id);
    assert_eq!(expected.get_gaia_id(), &account_info.gaia);
    assert_eq!(expected.get_email(), account_info.email);
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnSecondaryAccountRefreshTokenUpdateWithInvalidTokenWhenNoPrimaryAccount)`.
#[test]
fn callback_sent_on_secondary_account_refresh_token_update_with_invalid_token_when_no_primary_account(
) {
    let env = Env::new();
    env.clear_primary_account();

    // Add an unconsented primary account, incl. proper cookies.
    let expected = env.make_account_available_with_cookie(TEST_EMAIL2, &test_gaia_id2());
    assert_eq!(TEST_EMAIL2, expected.get_email());

    env.set_invalid_refresh_token_for_account(expected.get_account_id());

    let account_info = env
        .observer()
        .refresh_token_updated
        .borrow()
        .last()
        .cloned()
        .expect("a callback");
    assert_eq!(expected.get_account_id(), &account_info.account_id);
    assert_eq!(expected.get_gaia_id(), &account_info.gaia);
    assert_eq!(expected.get_email(), account_info.email);
}

/// `TEST_F(IdentityManagerTest, CallbackSentOnSecondaryAccountRefreshTokenRemovalWhenNoPrimaryAccount)`.
#[test]
fn callback_sent_on_secondary_account_refresh_token_removal_when_no_primary_account() {
    let env = Env::new();
    env.clear_primary_account();

    // Add an unconsented primary account, incl. proper cookies.
    let expected = env.make_account_available_with_cookie(TEST_EMAIL2, &test_gaia_id2());
    assert_eq!(TEST_EMAIL2, expected.get_email());

    env.remove_refresh_token_for_account(expected.get_account_id());

    assert_eq!(
        expected.get_account_id(),
        env.observer()
            .refresh_token_removed
            .borrow()
            .last()
            .expect("a callback")
    );
}

/// The scopes of the sync consumer, `{kChromeSyncOAuth2Scope}`.
fn sync_scopes() -> ScopeSet {
    [CHROME_SYNC_OAUTH2_SCOPE.to_owned()].into_iter().collect()
}

/// `TEST_F(IdentityManagerTest, CreateAccessTokenFetcherWithCustomURLLoaderFactory)`.
#[test]
fn create_access_token_fetcher_with_custom_url_loader_factory() {
    let env = Env::new();
    env.set_refresh_token_for_primary_account();

    // The URL loader factory of the caller is the one of the pending request.
    let url_loader_factory = Rc::new(());
    let _token_fetcher = env
        .im()
        .create_access_token_fetcher_for_account_with_url_loader_factory(
            &env.primary_account_id(),
            OAuthConsumerId::Sync,
            Rc::clone(&url_loader_factory),
            Box::new(|_, _| {}),
            Mode::Immediate,
        );
    env.flush();

    let pending = env.pending_token_requests();
    assert_eq!(1, pending.len());
    let pending_factory = pending[0]
        .url_loader_factory
        .as_ref()
        .expect("the request has a URL loader factory");
    assert!(Rc::ptr_eq(pending_factory, &url_loader_factory));

    // The account ID and the consumer's name match the data passed as well.
    let (account_id, consumer, _) = env
        .diagnostics()
        .requested
        .borrow()
        .clone()
        .expect("a callback");
    assert_eq!(env.primary_account_id(), account_id);
    assert_eq!("sync", consumer);

    // A second fetcher for another account, without a custom factory, uses the
    // token service's default factory (`None` here). The C++ test cancels the
    // first request before this; the pending requests are filtered by account
    // instead, which checks the same factories.
    env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    let account_id2 = env
        .account_info_by_gaia_id(&test_gaia_id2())
        .get_account_id()
        .clone();
    env.set_refresh_token(&account_id2);
    let _token_fetcher2 = env.im().create_access_token_fetcher_for_account(
        &account_id2,
        OAuthConsumerId::Sync,
        Box::new(|_, _| {}),
        Mode::Immediate,
        Source::Profile,
    );
    env.flush();

    let pending2: Vec<_> = env
        .pending_token_requests()
        .into_iter()
        .filter(|request| request.account_id == account_id2)
        .collect();
    assert_eq!(1, pending2.len());
    assert!(pending2[0].url_loader_factory.is_none());

    let (account_id, consumer, _) = env
        .diagnostics()
        .requested
        .borrow()
        .clone()
        .expect("a callback");
    assert_eq!(account_id2, account_id);
    assert_eq!("sync", consumer);
}

/// `TEST_F(IdentityManagerTest, ObserveAccessTokenFetch)`.
#[test]
fn observe_access_token_fetch() {
    let env = Env::new();
    env.set_refresh_token_for_primary_account();

    let _token_fetcher = env.im().create_access_token_fetcher_for_account(
        &env.primary_account_id(),
        OAuthConsumerId::Sync,
        Box::new(|_, _| {}),
        Mode::Immediate,
        Source::Profile,
    );
    env.flush();

    let (account_id, consumer, scopes) = env
        .diagnostics()
        .requested
        .borrow()
        .clone()
        .expect("a callback");
    assert_eq!(env.primary_account_id(), account_id);
    assert_eq!("sync", consumer);
    assert_eq!(sync_scopes(), scopes);
}

/// `TEST_F(IdentityManagerTest, ObserveAccessTokenRequestCompletionWithoutRefreshToken)`.
#[test]
fn observe_access_token_request_completion_without_refresh_token() {
    let env = Env::new();

    // The account has no refresh token.
    let _token_fetcher = env.im().create_access_token_fetcher_for_account(
        &env.primary_account_id(),
        OAuthConsumerId::Sync,
        Box::new(|_, _| {}),
        Mode::Immediate,
        Source::Profile,
    );
    env.flush();

    let (_, _, _, error) = env
        .diagnostics()
        .request_completed
        .borrow()
        .clone()
        .expect("a callback");
    assert_eq!(GoogleServiceAuthError::create_account_not_found(), error);
}

/// `TEST_F(IdentityManagerTest, ObserveAccessTokenRequestCompletionWithRefreshToken)`.
#[test]
fn observe_access_token_request_completion_with_refresh_token() {
    let env = Env::new();
    env.set_refresh_token_for_primary_account();
    // The token service answers the request with a token.
    env.set_auto_post_fetch_response(true);

    let mut token_fetcher = env.im().create_access_token_fetcher_for_account(
        &env.primary_account_id(),
        OAuthConsumerId::Sync,
        Box::new(|_, _| {}),
        Mode::Immediate,
        Source::Profile,
    );
    env.flush();

    // The consumer gets the token from the token service.
    token_fetcher.on_get_token_success(TokenResponse {
        access_token: "access_token".to_owned(),
        ..TokenResponse::default()
    });

    let (account_id, consumer, scopes, error) = env
        .diagnostics()
        .request_completed
        .borrow()
        .clone()
        .expect("a callback");
    assert_eq!(env.primary_account_id(), account_id);
    assert_eq!("sync", consumer);
    assert_eq!(sync_scopes(), scopes);
    assert_eq!(GoogleServiceAuthError::auth_error_none(), error);

    let histograms = signin_metrics::histograms();
    assert_eq!(
        vec![0],
        histograms.samples("Signin.AccessTokenFetch.Success")
    );
    assert_eq!(
        1,
        histograms.total("Signin.AccessTokenFetch.Latency.Request.Success")
    );
    assert_eq!(
        1,
        histograms.total("Signin.AccessTokenFetch.Latency.EndToEnd.Success")
    );
    assert_eq!(
        0,
        histograms.total("Signin.AccessTokenFetch.Latency.Request.Failure")
    );
    assert_eq!(
        0,
        histograms.total("Signin.AccessTokenFetch.Latency.EndToEnd.Failure")
    );
}

/// `TEST_F(IdentityManagerTest, ObserveAccessTokenRequestCompletionAfterRevokingRefreshToken)`.
#[test]
fn observe_access_token_request_completion_after_revoking_refresh_token() {
    let env = Env::new();
    let account_id2 = env.seed_account(&test_gaia_id2(), TEST_EMAIL2);
    env.set_refresh_token(&account_id2);

    // This starts a request for an access token, which is pending.
    let mut token_fetcher = env.im().create_access_token_fetcher_for_account(
        &account_id2,
        OAuthConsumerId::Sync,
        Box::new(|_, _| {}),
        Mode::Immediate,
        Source::Profile,
    );
    env.flush();

    // Revoking the refresh token cancels the request.
    env.remove_refresh_token_for_account(&account_id2);

    // The token service fails the request for the consumer.
    token_fetcher.on_get_token_failure(GoogleServiceAuthError::create_account_not_found());

    let (_, _, _, error) = env
        .diagnostics()
        .request_completed
        .borrow()
        .clone()
        .expect("a callback");
    assert_eq!(GoogleServiceAuthError::create_account_not_found(), error);

    let histograms = signin_metrics::histograms();
    assert_eq!(
        vec![0],
        histograms.samples("Signin.AccessTokenFetch.Failure.AccountNotFound")
    );
    assert_eq!(
        1,
        histograms.total("Signin.AccessTokenFetch.Latency.Request.Failure")
    );
    assert_eq!(
        1,
        histograms.total("Signin.AccessTokenFetch.Latency.EndToEnd.Failure")
    );
    assert_eq!(
        0,
        histograms.total("Signin.AccessTokenFetch.Latency.Request.Success")
    );
    assert_eq!(
        0,
        histograms.total("Signin.AccessTokenFetch.Latency.EndToEnd.Success")
    );
}

/// `TEST_F(IdentityManagerTest, IdentityManagerReflectsUpdatedEmailAddress)`,
/// which is compiled only for ChromeOS, and is ported as the ChromeOS side of
/// the code.
#[test]
fn identity_manager_reflects_updated_email_address() {
    let env = Env::new();
    env.set_primary_account_for_email(TEST_EMAIL, ConsentLevel::Sync);
    let primary_account_info = env.im().get_primary_account_info(ConsentLevel::Sync);
    assert_eq!(TEST_EMAIL, primary_account_info.email);
    let gaia_id = primary_account_info.gaia.clone();

    // Simulate the flow wherein the user's email address was updated to the
    // originally-created non-normalized version.
    let normalized_email = "m.e@gmail.com";
    env.world
        .borrow_mut()
        .replace_account_email(&primary_account_info.account_id, normalized_email);
    env.simulate_successful_fetch_of_account_info(&primary_account_info.account_id);

    // Verify that IdentityManager reflects the update.
    let primary_account_info = env.im().get_primary_account_info(ConsentLevel::Sync);
    assert_eq!(gaia_id, primary_account_info.gaia);
    assert_eq!(normalized_email, primary_account_info.email);
    assert_eq!(
        env.im().get_primary_account_info(ConsentLevel::Signin),
        primary_account_info
    );
}

/// `TEST_F(IdentityManagerTest, ObserveOnAccountUpdated)`.
#[test]
fn observe_on_account_updated() {
    let env = Env::new();
    let account_info = env.make_account_available(TEST_EMAIL3);

    env.simulate_successful_fetch_of_account_info(account_info.get_account_id());

    let updated = env
        .observer()
        .accounts_updated
        .borrow()
        .last()
        .cloned()
        .expect("a callback");
    assert_eq!(account_info.get_account_id(), updated.get_account_id());
    assert_eq!(account_info.get_email(), updated.get_email());
}

/// `TEST_F(IdentityManagerTest, BatchChangeObserversAreNotifiedOnCredentialsUpdate)`.
#[test]
fn batch_change_observers_are_notified_on_credentials_update() {
    let env = Env::new();
    let primary = env.primary_account_id();
    env.seed_account(&test_gaia_id(), TEST_EMAIL);
    env.set_primary_account_with_mutator(&primary);
    env.set_refresh_token(&primary);

    let records = env.observer().batch_change_records.borrow().clone();
    assert_eq!(1, records.len());
    assert_eq!(1, records[0].len());
    assert_eq!(primary, records[0][0]);
}

/// The last primary account change that the observer got.
fn last_primary_event(env: &Env) -> ChangeEvent {
    env.observer()
        .last_primary_event
        .borrow()
        .clone()
        .expect("a callback")
}

/// `TEST_F(IdentityManagerTest, PrimaryAccountInfoAfterSignin)`.
#[test]
fn primary_account_info_after_signin() {
    let env = Env::new();
    env.clear_primary_account();

    env.set_primary_account_for_email(TEST_EMAIL, ConsentLevel::Sync);
    let event = last_primary_event(&env);
    assert_eq!(
        ChangeType::Set,
        event.get_event_type_for(ConsentLevel::Sync)
    );
    assert_eq!(
        ChangeType::Set,
        event.get_event_type_for(ConsentLevel::Signin)
    );

    let primary_account_from_set_callback = &event.get_current_state().primary_account;
    assert_eq!(&test_gaia_id(), &primary_account_from_set_callback.gaia);
    assert_eq!(TEST_EMAIL, primary_account_from_set_callback.email);

    let primary_account_info = env.im().get_primary_account_info(ConsentLevel::Sync);
    assert_eq!(test_gaia_id(), primary_account_info.gaia);
    assert_eq!(TEST_EMAIL, primary_account_info.email);

    // The primary account is by definition also the unconsented primary account.
    assert_eq!(
        primary_account_info,
        env.im().get_primary_account_info(ConsentLevel::Signin)
    );

    let primary_account_id = env.im().get_primary_account_id(ConsentLevel::Sync);
    assert_eq!(
        primary_account_id,
        CoreAccountId::from_gaia_id(&test_gaia_id())
    );
    assert_eq!(primary_account_id, primary_account_info.account_id);
    assert_eq!(
        primary_account_id,
        env.im().get_primary_account_id(ConsentLevel::Signin)
    );
}

/// `TEST_F(IdentityManagerTest, PrimaryAccountInfoAfterSigninAndSignout)`.
#[test]
fn primary_account_info_after_signin_and_signout() {
    let env = Env::new();
    env.clear_primary_account();

    // First ensure that the user is signed in from the POV of the IdentityManager.
    env.set_primary_account_for_email(TEST_EMAIL, ConsentLevel::Sync);

    // Sign the user out and check that the IdentityManager responds.
    env.clear_primary_account();
    let event = last_primary_event(&env);
    assert_eq!(
        ChangeType::Cleared,
        event.get_event_type_for(ConsentLevel::Sync)
    );
    assert_eq!(
        ChangeType::Cleared,
        event.get_event_type_for(ConsentLevel::Signin)
    );

    let primary_account_from_cleared_callback = &event.get_previous_state().primary_account;
    assert_eq!(&test_gaia_id(), &primary_account_from_cleared_callback.gaia);
    assert_eq!(TEST_EMAIL, primary_account_from_cleared_callback.email);

    // After the sign-out, there is no unconsented primary account.
    assert!(env
        .im()
        .get_primary_account_info(ConsentLevel::Signin)
        .is_empty());

    let primary_account_info = env.im().get_primary_account_info(ConsentLevel::Sync);
    assert!(primary_account_info.gaia.empty());
    assert_eq!("", primary_account_info.email);
    assert_eq!(
        primary_account_info,
        env.im().get_primary_account_info(ConsentLevel::Signin)
    );

    let primary_account_id = env.im().get_primary_account_id(ConsentLevel::Sync);
    assert!(primary_account_id.empty());
    assert_eq!(primary_account_id, primary_account_info.account_id);
    assert_eq!(
        primary_account_id,
        env.im().get_primary_account_id(ConsentLevel::Signin)
    );
}

/// `TEST_F(IdentityManagerTest, PrimaryAccountInfoAfterSigninAndRefreshTokenRemoval)`.
///
/// The account is removed from the account tracker on revoke, since removal
/// is enabled, and the identity manager still returns the primary account info
/// it stores.
#[test]
fn primary_account_info_after_signin_and_refresh_token_removal() {
    let env = Env::new();
    env.clear_primary_account();

    // First ensure that the user is signed in from the POV of the IdentityManager.
    env.set_primary_account_for_email(TEST_EMAIL, ConsentLevel::Sync);

    env.enable_account_removal_for_test();
    // Revoke the primary's account credentials from the token service and
    // check that the returned CoreAccountInfo is still valid since the
    // identity manager stores it.
    env.revoke_credentials(&env.im().get_primary_account_id(ConsentLevel::Sync));
    // The account tracker stopped tracking the account.
    assert!(!env
        .world
        .borrow()
        .accounts
        .contains_key(&CoreAccountId::from_gaia_id(&test_gaia_id())));

    let primary_account_info = env.im().get_primary_account_info(ConsentLevel::Sync);
    assert_eq!(test_gaia_id(), primary_account_info.gaia);
    assert_eq!(TEST_EMAIL, primary_account_info.email);
    assert_eq!(
        CoreAccountId::from_gaia_id(&test_gaia_id()),
        primary_account_info.account_id
    );
    assert_eq!(
        primary_account_info,
        env.im().get_primary_account_info(ConsentLevel::Signin)
    );

    let primary_account_id = env.im().get_primary_account_id(ConsentLevel::Sync);
    assert_eq!(
        primary_account_id,
        CoreAccountId::from_gaia_id(&test_gaia_id())
    );
    assert_eq!(
        primary_account_id,
        env.im().get_primary_account_id(ConsentLevel::Signin)
    );
}

/// `TEST_F(IdentityManagerTest, HasPrimaryAccount)`.
#[test]
fn has_primary_account() {
    let env = Env::new();
    assert!(env.im().has_primary_account(ConsentLevel::Sync));
    assert!(env.im().has_primary_account(ConsentLevel::Signin));

    // Removing the account from the AccountTrackerService should not cause
    // IdentityManager to think that there is no longer a primary account.
    env.remove_account(&env.im().get_primary_account_id(ConsentLevel::Sync));
    assert!(env.im().has_primary_account(ConsentLevel::Sync));
    assert!(env.im().has_primary_account(ConsentLevel::Signin));

    // Signing out should cause IdentityManager to recognize that there is no
    // longer a primary account.
    env.clear_primary_account();
    assert!(!env.im().has_primary_account(ConsentLevel::Sync));
    assert!(!env.im().has_primary_account(ConsentLevel::Signin));
    assert!(!last_primary_event(&env)
        .get_previous_state()
        .primary_account
        .is_empty());
}
