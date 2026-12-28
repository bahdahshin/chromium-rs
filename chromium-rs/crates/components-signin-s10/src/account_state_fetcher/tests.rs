// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `account_state_fetcher_unittest.cc`.
//!
//! The C++ fixture uses `IdentityTestEnvironment`, which no crate ports. The
//! identity manager here runs on fake services, which keep the accounts of the
//! account tracker in a map. `MakeAccountAvailable` and
//! `UpdateAccountInfoForAccount` are the fixture helpers below: the first seeds
//! the account, and the second stores the new info and tells the identity
//! manager, which notifies its observers as the C++ does.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{TestClock, TimeDelta};
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::binding_key_registration_token_result::BindingKeyRegistrationTokenResult;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::diagnostics_provider::DiagnosticsProvider;
use components_signin_s1::load_credentials_state::LoadCredentialsState;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s1::tribool::Tribool;
use components_signin_s2::accounts_mutator::AccountsMutator;
use components_signin_s2::primary_account_mutator::{PrimaryAccountError, PrimaryAccountMutator};
use components_signin_s2::signin_metrics::{
    AccessPoint, ProfileSignout, SourceForRefreshTokenOperation,
};
use components_signin_s5::access_token_fetcher::{
    OAuthConsumer, PrimaryAccountManager, ProfileOAuth2TokenService, ScopeSet,
};
use components_signin_s5::account_info::{AccountInfo, AccountInfoBuilder, CoreAccountInfo};
use components_signin_s6::identity_manager::{
    AccountFetcherForIdentityManager, AccountTrackerForIdentityManager,
    GaiaCookieManagerForIdentityManager, IdentityManager, IdentityManagerServices,
    PrimaryAccountManagerForIdentityManager, SigninClientForIdentityManager,
    TokenServiceForIdentityManager,
};
use crypto_obsolete_s1::sign::SignatureKind;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

use super::{AccountInfoFetchedCallback, AccountStateCallback, AccountStateFetcher};
use crate::account_capabilities::AccountCapabilities;

const TEST_EMAIL: &str = "test@example.com";

/// The account info of the fake identity manager.
type TestAccountInfo = AccountInfo<AccountCapabilities>;

/// The accounts that the fake account tracker knows.
type AccountMap = Rc<RefCell<BTreeMap<CoreAccountId, TestAccountInfo>>>;

/// `ProfileOAuth2TokenService` with no refresh token and no request.
struct FakeTokenService;

impl ProfileOAuth2TokenService for FakeTokenService {
    type Request = ();
    type UrlLoaderFactory = ();

    fn refresh_token_is_available(&self, _account_id: &CoreAccountId) -> bool {
        false
    }

    fn start_request(
        &self,
        _account_id: &CoreAccountId,
        _scopes: &ScopeSet,
        _consumer_name: &str,
    ) -> Option<()> {
        None
    }

    fn start_request_with_context(
        &self,
        _account_id: &CoreAccountId,
        _url_loader_factory: &Rc<()>,
        _scopes: &ScopeSet,
        _consumer_name: &str,
    ) -> Option<()> {
        None
    }
}

impl TokenServiceForIdentityManager for FakeTokenService {
    fn get_accounts(&self) -> Vec<CoreAccountId> {
        Vec::new()
    }

    fn are_all_credentials_loaded(&self) -> bool {
        true
    }

    fn get_auth_error(&self, _account_id: &CoreAccountId) -> GoogleServiceAuthError {
        GoogleServiceAuthError::auth_error_none()
    }

    fn invalidate_access_token(
        &self,
        _account_id: &CoreAccountId,
        _scopes: &ScopeSet,
        _access_token: &str,
    ) {
    }

    fn get_wrapped_binding_key(&self, _account_id: &CoreAccountId) -> Vec<u8> {
        Vec::new()
    }

    fn is_refresh_token_bound_to_mtls(&self, _account_id: &CoreAccountId) -> bool {
        false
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

/// `AccountTrackerService`, with the accounts it knows.
struct FakeAccountTracker {
    accounts: AccountMap,
}

impl AccountTrackerForIdentityManager for FakeAccountTracker {
    type Capabilities = AccountCapabilities;

    fn get_account_info(&self, account_id: &CoreAccountId) -> TestAccountInfo {
        self.accounts
            .borrow()
            .get(account_id)
            .cloned()
            .unwrap_or_default()
    }

    fn find_account_info_by_email(&self, email: &str) -> TestAccountInfo {
        self.accounts
            .borrow()
            .values()
            .find(|info| info.get_email() == email)
            .cloned()
            .unwrap_or_default()
    }

    fn find_account_info_by_gaia_id(&self, gaia_id: &GaiaId) -> TestAccountInfo {
        self.accounts
            .borrow()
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

/// `AccountFetcherService`. The network is not used by these tests.
struct FakeAccountFetcher;

impl AccountFetcherForIdentityManager for FakeAccountFetcher {
    fn on_network_initialized(&self) {}

    fn destroy_fetchers(&self, _account_id: &CoreAccountId) {}

    fn prepare_for_fetching_account_capabilities(&self) {}
}

/// `GaiaCookieManagerService`, with no accounts in the cookie jar.
struct FakeCookieManager;

impl GaiaCookieManagerForIdentityManager for FakeCookieManager {
    fn init_cookie_listener(&self) {}

    fn list_accounts(&self) -> AccountsInCookieJarInfo {
        AccountsInCookieJarInfo::default()
    }

    fn get_cached_list_accounts(&self) -> AccountsInCookieJarInfo {
        AccountsInCookieJarInfo::default()
    }
}

/// `PrimaryAccountManager`, with no primary account.
struct FakePrimaryAccountManager;

impl PrimaryAccountManager for FakePrimaryAccountManager {
    fn has_primary_account(&self, _consent_level: ConsentLevel) -> bool {
        false
    }
}

impl PrimaryAccountManagerForIdentityManager for FakePrimaryAccountManager {
    fn get_primary_account_info(&self, _consent_level: ConsentLevel) -> CoreAccountInfo {
        CoreAccountInfo::default()
    }

    fn update_primary_account_info(&self) {}
}

/// An OAuth consumer that has no scopes.
struct FakeConsumer {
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

/// `SigninClient`, which allows clearing the primary account.
struct FakeSigninClient;

impl SigninClientForIdentityManager for FakeSigninClient {
    fn is_clear_primary_account_allowed(&self) -> bool {
        true
    }

    fn get_oauth_consumer_from_id(
        &self,
        _oauth_consumer_id: OAuthConsumerId,
    ) -> Box<dyn OAuthConsumer> {
        Box::new(FakeConsumer {
            name: String::new(),
            scopes: ScopeSet::default(),
        })
    }

    fn get_oauth_consumer_for_dynamic_scopes(
        &self,
        _oauth_consumer_id: OAuthConsumerId,
        scopes: &ScopeSet,
    ) -> Box<dyn OAuthConsumer> {
        Box::new(FakeConsumer {
            name: String::new(),
            scopes: scopes.clone(),
        })
    }
}

/// The diagnostics of the token loading, with the values of a idle service.
struct FakeDiagnosticsProvider;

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

/// `PrimaryAccountMutator`. The tests do not change the primary account.
struct FakePrimaryMutator;

impl PrimaryAccountMutator for FakePrimaryMutator {
    fn set_primary_account(
        &mut self,
        _account_id: &CoreAccountId,
        _consent_level: ConsentLevel,
        _access_point: AccessPoint,
        _prefs_committed_callback: Option<Box<dyn FnOnce()>>,
    ) -> PrimaryAccountError {
        PrimaryAccountError::NoError
    }

    fn revoke_sync_consent(&mut self, _source_metric: ProfileSignout) {}

    fn clear_primary_account(&mut self, _source_metric: ProfileSignout) -> bool {
        false
    }

    fn remove_primary_account_but_keep_tokens(&mut self, _source_metric: ProfileSignout) -> bool {
        false
    }
}

/// `AccountsMutator`. The tests do not add or remove accounts through it.
struct FakeAccountsMutator;

impl AccountsMutator for FakeAccountsMutator {
    #[allow(clippy::too_many_arguments)]
    fn add_or_update_account(
        &mut self,
        _gaia_id: &GaiaId,
        _email: &str,
        _refresh_token: &str,
        _is_under_advanced_protection: bool,
        _access_point: Option<AccessPoint>,
        _source: SourceForRefreshTokenOperation,
        _info: &components_signin_s1::token_binding_info::TokenBindingInfo,
    ) -> CoreAccountId {
        CoreAccountId::default()
    }

    fn update_account_info(
        &mut self,
        _account_id: &CoreAccountId,
        _is_child_account: Tribool,
        _is_under_advanced_protection: Tribool,
    ) {
    }

    fn remove_account(
        &mut self,
        _account_id: &CoreAccountId,
        _source: SourceForRefreshTokenOperation,
    ) {
    }

    fn remove_all_accounts(&mut self, _source: SourceForRefreshTokenOperation) {}

    fn invalidate_refresh_token_for_primary_account(
        &mut self,
        _source: SourceForRefreshTokenOperation,
    ) {
    }

    fn move_account(&mut self, _target: &mut dyn AccountsMutator, _account_id: &CoreAccountId) {}

    fn seed_account_info(&mut self, _gaia: &GaiaId, _email: &str) -> CoreAccountId {
        CoreAccountId::default()
    }
}

/// The services of the fake identity manager.
struct FakeServices {
    token: FakeTokenService,
    tracker: FakeAccountTracker,
    fetcher: FakeAccountFetcher,
    cookies: FakeCookieManager,
    pam: FakePrimaryAccountManager,
    client: FakeSigninClient,
    diagnostics: FakeDiagnosticsProvider,
    primary_mutator: FakePrimaryMutator,
    accounts_mutator: FakeAccountsMutator,
}

impl IdentityManagerServices for FakeServices {
    type Capabilities = AccountCapabilities;
    type TokenService = FakeTokenService;
    type AccountTracker = FakeAccountTracker;
    type AccountFetcher = FakeAccountFetcher;
    type CookieManager = FakeCookieManager;
    type PrimaryAccountManager = FakePrimaryAccountManager;
    type SigninClient = FakeSigninClient;
    type DiagnosticsProvider = FakeDiagnosticsProvider;
    type PrimaryAccountMutator = FakePrimaryMutator;
    type AccountsMutator = FakeAccountsMutator;
    type AccountsCookieMutator = ();
    type DeviceAccountsSynchronizer = ();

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

    fn accounts_cookie_mutator(&self) -> &() {
        &()
    }

    fn device_accounts_synchronizer(&self) -> &() {
        &()
    }
}

/// The fixture of `AccountStateFetcherTest`.
struct Fixture {
    identity_manager: Rc<IdentityManager<FakeServices>>,
    accounts: AccountMap,
    /// The queue of the fetcher's timeout. Its time is the mock time.
    task_queue: TaskQueue,
    /// The state that the callback of the fetcher reports.
    account_info_state: Rc<Cell<Tribool>>,
    /// The test account, as the test last made it available or updated it.
    test_account: TestAccountInfo,
}

impl Fixture {
    /// The fixture constructor. The test account is made available.
    fn new() -> Self {
        let accounts: AccountMap = Rc::new(RefCell::new(BTreeMap::new()));
        let services = FakeServices {
            token: FakeTokenService,
            tracker: FakeAccountTracker {
                accounts: Rc::clone(&accounts),
            },
            fetcher: FakeAccountFetcher,
            cookies: FakeCookieManager,
            pam: FakePrimaryAccountManager,
            client: FakeSigninClient,
            diagnostics: FakeDiagnosticsProvider,
            primary_mutator: FakePrimaryMutator,
            accounts_mutator: FakeAccountsMutator,
        };
        let identity_manager = Rc::new(IdentityManager::new(
            services,
            FeatureList::default(),
            Rc::new(TestClock::default()),
        ));
        let mut fixture = Self {
            identity_manager,
            accounts,
            task_queue: TaskQueue::default(),
            account_info_state: Rc::new(Cell::new(Tribool::Unknown)),
            test_account: TestAccountInfo::default(),
        };
        fixture.test_account = fixture.make_account_available(TEST_EMAIL);
        fixture
    }

    /// `MakeAccountAvailable(identity_manager, email)`: seeds the account with
    /// the Gaia ID of the email, and returns it.
    fn make_account_available(&self, email: &str) -> TestAccountInfo {
        let gaia_id = GaiaId::new(format!("gaia_id_for_{email}").replace('@', "_"));
        let account_id = CoreAccountId::from_gaia_id(&gaia_id);
        let info = AccountInfoBuilder::<AccountCapabilities>::create_with_possibly_empty_gaia_id_and_email(
            &gaia_id,
            email,
            &FeatureList::default(),
        )
        .set_account_id(&account_id)
        .build(&FeatureList::default());
        self.accounts.borrow_mut().insert(account_id, info.clone());
        info
    }

    /// `UpdateAccountInfoForAccount(identity_manager, account_info)`: stores the
    /// new info of the account, and notifies the identity manager.
    fn update_account_info_for_account(&self, info: &TestAccountInfo) {
        self.accounts
            .borrow_mut()
            .insert(info.get_account_id().clone(), info.clone());
        self.identity_manager.on_account_updated(info);
    }

    /// `set_account_info_state`: sets the state that the callback reports, and
    /// changes the full name of the test account, so that the next update of
    /// the account is a real change.
    fn set_account_info_state(&mut self, state: Tribool) {
        self.account_info_state.set(state);
        self.test_account = AccountInfoBuilder::from_account_info(&self.test_account)
            .set_full_name(&format!("name{state:?}"))
            .build(&FeatureList::default());
    }

    /// `get_account_state_callback()`: the callback reads the state of the
    /// fixture.
    fn get_account_state_callback(&self) -> AccountStateCallback<AccountCapabilities> {
        let state = Rc::clone(&self.account_info_state);
        Box::new(move |_info| state.get())
    }

    /// A fetcher for the test account, which reports into `result`.
    fn make_fetcher(
        &self,
        result: &Rc<RefCell<Option<Tribool>>>,
    ) -> Rc<AccountStateFetcher<FakeServices>> {
        let result = Rc::clone(result);
        let callback: AccountInfoFetchedCallback = Box::new(move |value| {
            assert!(result.borrow().is_none(), "the callback runs once");
            *result.borrow_mut() = Some(value);
        });
        AccountStateFetcher::with_task_queue(
            &self.identity_manager,
            self.test_account.get_core_account_info().clone(),
            self.get_account_state_callback(),
            callback,
            self.task_queue.clone(),
        )
    }
}

fn new_result() -> Rc<RefCell<Option<Tribool>>> {
    Rc::new(RefCell::new(None))
}

/// Tests that the callback is executed immediately if the account info is already
/// known.
#[test]
fn runs_callback_when_account_info_already_known() {
    let mut fixture = Fixture::new();
    fixture.set_account_info_state(Tribool::True);
    let result = new_result();
    let fetcher = fixture.make_fetcher(&result);
    fetcher.fetch_account_info();
    assert_eq!(*result.borrow(), Some(Tribool::True));
}

/// Tests that the fetcher waits for an account info update.
#[test]
fn runs_callback_when_account_info_becomes_available() {
    let mut fixture = Fixture::new();
    let result = new_result();
    let fetcher = fixture.make_fetcher(&result);

    // Start the fetching. No callback is executed because the
    // account info's value is unknown.
    fetcher.fetch_account_info();
    assert_eq!(*result.borrow(), None);

    // Setting the account info triggers the callback.
    fixture.set_account_info_state(Tribool::True);
    let test_account = fixture.test_account.clone();
    fixture.update_account_info_for_account(&test_account);
    assert_eq!(*result.borrow(), Some(Tribool::True));
}

/// Tests that the fetcher correctly handles a timeout.
#[test]
fn runs_callback_on_timeout() {
    let fixture = Fixture::new();
    let result = new_result();
    let fetcher = fixture.make_fetcher(&result);

    // Start the fetching. No callback is executed because the
    // account info's value is unknown.
    fetcher.fetch_account_info();
    assert_eq!(*result.borrow(), None);

    // Expect the callback to be called after the timeout.
    fixture.task_queue.fast_forward_by(TimeDelta::from_secs(5));
    assert_eq!(*result.borrow(), Some(Tribool::Unknown));
}

#[test]
fn ignores_update_for_other_account() {
    let mut fixture = Fixture::new();
    let result = new_result();
    let fetcher = fixture.make_fetcher(&result);
    fetcher.fetch_account_info();
    fixture.set_account_info_state(Tribool::True);

    // Simulate an update for an unrelated account.
    let other_account = fixture.make_account_available("other@example.com");
    fixture.update_account_info_for_account(&other_account);

    // The callback has not been executed.
    assert_eq!(*result.borrow(), None);
}
