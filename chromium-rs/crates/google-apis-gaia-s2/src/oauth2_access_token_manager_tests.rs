// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `oauth2_access_token_manager`, ported from
//! `google_apis/gaia/oauth2_access_token_manager_unittest.cc`.
//!
//! The C++ fixture drives the HTTP exchange of the real
//! `GaiaAccessTokenFetcher` through `network::TestURLLoaderFactory`. That
//! fetcher is in no slice. Here [`FakeDelegate`] creates a fetcher that
//! answers with the token or the error set by the test, in a posted task.
//! The answer stays set until the test changes it, as the mock response of the
//! C++ does. While no answer is set, the fetch stays pending.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use google_apis_youtube_music_s1::oauth2_access_token_consumer::TokenResponse;

use crate::fetcher::{ConsumerRef, FetcherBase, Latencies, OAuth2AccessTokenFetcher};
use crate::fetcher_immediate_error::OAuth2AccessTokenFetcherImmediateError;
use crate::oauth2_access_token_manager::{
    AccessTokenConsumer, AccessTokenRequest, ChromeClientCredentials, Delegate,
    DiagnosticsObserver, OAuth2AccessTokenManager, RequestImpl, RequestParameters, ScopeSet,
    UrlLoaderFactory,
};

/// The client id and secret of the Chrome client in these tests.
const CHROME_CLIENT_ID: &str = "chrome_client_id";
const CHROME_CLIENT_SECRET: &str = "chrome_client_secret";

/// The account of the fixture (`kTestAccountId`).
const TEST_ACCOUNT_ID: &str = "test_user_account_id";

fn chrome_client() -> ChromeClientCredentials {
    ChromeClientCredentials {
        client_id: CHROME_CLIENT_ID.to_owned(),
        client_secret: CHROME_CLIENT_SECRET.to_owned(),
    }
}

fn account(id: &str) -> CoreAccountId {
    CoreAccountId::from_string(id)
}

fn scopes(names: &[&str]) -> ScopeSet {
    names.iter().map(|s| (*s).to_owned()).collect()
}

/// `GetValidTokenResponse(token, expires_in)`, as the TokenResponse that the
/// fetcher produces: the expiration is `expires_in` seconds after `now`.
fn valid_token(token: &str, expires_in_seconds: i64, now: Time) -> TokenResponse {
    TokenResponse {
        access_token: token.to_owned(),
        expiration_time: now + TimeDelta::from_secs(expires_in_seconds),
        ..TokenResponse::default()
    }
}

/// The answer that the fake token service gives to each fetch.
type Answer = Result<TokenResponse, GoogleServiceAuthError>;

/// A hook that runs when the delegate is told that a fetch completed.
type FetchedHook = Box<dyn FnOnce(&CoreAccountId, &GoogleServiceAuthError)>;

/// A call of `on_get_token_fetched` recorded by the observer: the account, the
/// consumer id, the scopes, the error and the expiration time.
type CompletedCall = (
    CoreAccountId,
    String,
    ScopeSet,
    GoogleServiceAuthError,
    Time,
);

/// A fetcher that answers with the answer of the delegate when it starts.
struct FakeFetcher {
    base: FetcherBase,
    queue: Rc<TaskQueue>,
    answer: Option<Answer>,
}

impl OAuth2AccessTokenFetcher for FakeFetcher {
    fn start(&mut self, _client_id: &str, _client_secret: &str, _scopes: &[String]) {
        let Some(answer) = self.answer.take() else {
            return;
        };
        let base = self.base.clone();
        self.queue.post(move || match &answer {
            Ok(token) => base.fire_on_get_token_success(token),
            Err(error) => base.fire_on_get_token_failure(error),
        });
    }

    fn cancel_request(&mut self) {}

    fn get_latencies(&self) -> Latencies {
        Latencies::default()
    }
}

/// `FakeOAuth2AccessTokenManagerDelegate`. The calls are recorded, and the
/// hooks are run in order.
struct FakeDelegate {
    queue: Rc<TaskQueue>,
    /// The accounts that have a refresh token.
    accounts: RefCell<BTreeMap<CoreAccountId, String>>,
    /// The answer of the fake token service. `None` keeps the fetch pending.
    answer: RefCell<Option<Answer>>,
    immediate_error: RefCell<Option<GoogleServiceAuthError>>,
    /// Runs in `handle_access_token_fetch`. Returns true when it handles it.
    handle_fetch: RefCell<Option<Box<dyn FnOnce() -> bool>>>,
    /// Runs in `on_access_token_fetched`, after the call is recorded.
    on_fetched_hook: RefCell<Option<FetchedHook>>,
    invalidated: RefCell<Vec<(CoreAccountId, String, ScopeSet, String)>>,
    fetched: RefCell<Vec<(CoreAccountId, GoogleServiceAuthError)>>,
}

impl FakeDelegate {
    fn new(queue: Rc<TaskQueue>) -> Self {
        Self {
            queue,
            accounts: RefCell::new(BTreeMap::new()),
            answer: RefCell::new(None),
            immediate_error: RefCell::new(None),
            handle_fetch: RefCell::new(None),
            on_fetched_hook: RefCell::new(None),
            invalidated: RefCell::new(Vec::new()),
            fetched: RefCell::new(Vec::new()),
        }
    }

    fn add_account(&self, id: &CoreAccountId, refresh_token: &str) {
        self.accounts
            .borrow_mut()
            .insert(id.clone(), refresh_token.to_owned());
    }

    fn set_answer(&self, answer: Answer) {
        *self.answer.borrow_mut() = Some(answer);
    }
}

impl Delegate for FakeDelegate {
    fn create_access_token_fetcher(
        &self,
        account_id: &CoreAccountId,
        _url_loader_factory: UrlLoaderFactory,
        consumer: ConsumerRef,
        _token_binding_challenge: &str,
    ) -> Box<dyn OAuth2AccessTokenFetcher> {
        assert!(self.accounts.borrow().contains_key(account_id));
        if let Some(error) = self.immediate_error.borrow().clone() {
            return Box::new(OAuth2AccessTokenFetcherImmediateError::new(
                consumer,
                error,
                Rc::clone(&self.queue),
            ));
        }
        Box::new(FakeFetcher {
            base: FetcherBase::new(consumer),
            queue: Rc::clone(&self.queue),
            answer: self.answer.borrow().clone(),
        })
    }

    fn has_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        self.accounts.borrow().contains_key(account_id)
    }

    fn handle_access_token_fetch(
        &self,
        _request: &RequestImpl,
        _account_id: &CoreAccountId,
        _url_loader_factory: UrlLoaderFactory,
        _client_id: &str,
        _client_secret: &str,
        _scopes: &ScopeSet,
    ) -> bool {
        let hook = self.handle_fetch.borrow_mut().take();
        match hook {
            Some(hook) => hook(),
            None => false,
        }
    }

    fn on_access_token_invalidated(
        &self,
        account_id: &CoreAccountId,
        client_id: &str,
        scopes: &ScopeSet,
        access_token: &str,
    ) {
        self.invalidated.borrow_mut().push((
            account_id.clone(),
            client_id.to_owned(),
            scopes.clone(),
            access_token.to_owned(),
        ));
    }

    fn on_access_token_fetched(&self, account_id: &CoreAccountId, error: &GoogleServiceAuthError) {
        self.fetched
            .borrow_mut()
            .push((account_id.clone(), error.clone()));
        let hook = self.on_fetched_hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook(account_id, error);
        }
    }
}

/// `TestingOAuth2AccessTokenManagerConsumer` and `FakeOAuth2AccessTokenManagerConsumer`.
struct FakeConsumer {
    number_of_successful_tokens: Cell<i32>,
    number_of_errors: Cell<i32>,
    last_token: RefCell<String>,
    last_error: RefCell<GoogleServiceAuthError>,
}

impl FakeConsumer {
    fn new() -> Self {
        Self {
            number_of_successful_tokens: Cell::new(0),
            number_of_errors: Cell::new(0),
            last_token: RefCell::new(String::new()),
            last_error: RefCell::new(GoogleServiceAuthError::auth_error_none()),
        }
    }
}

impl AccessTokenConsumer for FakeConsumer {
    fn id(&self) -> String {
        "test".to_owned()
    }

    fn on_get_token_success(
        &self,
        _request: &dyn AccessTokenRequest,
        token_response: &TokenResponse,
    ) {
        *self.last_token.borrow_mut() = token_response.access_token.clone();
        self.number_of_successful_tokens
            .set(self.number_of_successful_tokens.get() + 1);
    }

    fn on_get_token_failure(
        &self,
        _request: &dyn AccessTokenRequest,
        error: &GoogleServiceAuthError,
    ) {
        *self.last_error.borrow_mut() = error.clone();
        self.number_of_errors.set(self.number_of_errors.get() + 1);
    }
}

/// `DiagnosticsObserverForTesting`: records every call.
#[derive(Default)]
struct FakeObserver {
    requested: RefCell<Vec<(CoreAccountId, String, ScopeSet)>>,
    completed: RefCell<Vec<CompletedCall>>,
    removed: RefCell<Vec<(CoreAccountId, ScopeSet)>>,
}

impl DiagnosticsObserver for FakeObserver {
    fn on_access_token_requested(
        &self,
        account_id: &CoreAccountId,
        consumer_id: &str,
        scopes: &ScopeSet,
    ) {
        self.requested.borrow_mut().push((
            account_id.clone(),
            consumer_id.to_owned(),
            scopes.clone(),
        ));
    }

    fn on_fetch_access_token_complete(
        &self,
        account_id: &CoreAccountId,
        consumer_id: &str,
        scopes: &ScopeSet,
        error: &GoogleServiceAuthError,
        expiration_time: Time,
    ) {
        self.completed.borrow_mut().push((
            account_id.clone(),
            consumer_id.to_owned(),
            scopes.clone(),
            error.clone(),
            expiration_time,
        ));
    }

    fn on_access_token_removed(&self, account_id: &CoreAccountId, scopes: &ScopeSet) {
        self.removed
            .borrow_mut()
            .push((account_id.clone(), scopes.clone()));
    }
}

/// The fixture of `OAuth2AccessTokenManagerTest`.
struct Fixture {
    queue: Rc<TaskQueue>,
    delegate: Rc<FakeDelegate>,
    manager: Option<OAuth2AccessTokenManager>,
    consumer: Rc<FakeConsumer>,
    account_id: CoreAccountId,
}

impl Fixture {
    fn new() -> Self {
        let queue = Rc::new(TaskQueue::default());
        let delegate = Rc::new(FakeDelegate::new(Rc::clone(&queue)));
        let account_id = account(TEST_ACCOUNT_ID);
        delegate.add_account(&account_id, "fake_refresh_token");
        let manager = OAuth2AccessTokenManager::new(
            Rc::clone(&delegate) as Rc<dyn Delegate>,
            Rc::clone(&queue),
            chrome_client(),
        );
        Self {
            queue,
            delegate,
            manager: Some(manager),
            consumer: Rc::new(FakeConsumer::new()),
            account_id,
        }
    }

    fn manager(&self) -> &OAuth2AccessTokenManager {
        self.manager.as_ref().expect("the manager was dropped")
    }

    /// Runs the posted tasks until none is left (`RunLoop::RunUntilIdle`).
    fn run(&self) {
        self.queue.run_until_idle();
    }

    fn consumer(&self) -> Rc<dyn AccessTokenConsumer> {
        Rc::clone(&self.consumer) as Rc<dyn AccessTokenConsumer>
    }

    fn start(&self, account_id: &CoreAccountId, scope_set: &ScopeSet) -> RequestImpl {
        self.manager()
            .start_request(account_id, scope_set, self.consumer())
    }

    fn now(&self) -> Time {
        self.queue.now()
    }

    fn success_answer(&self, token: &str) {
        self.delegate
            .set_answer(Ok(valid_token(token, 3600, self.now())));
    }
}

#[test]
fn start_request() {
    let fixture = Fixture::new();
    fixture.success_answer("token");
    let _request = fixture.start(&fixture.account_id, &ScopeSet::new());
    fixture.run();
    assert_eq!(1, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
}

#[test]
fn cancel_all_requests() {
    let mut fixture = Fixture::new();
    let request = fixture.start(&fixture.account_id, &ScopeSet::new());
    let account_id_2 = account("account_id_2");
    fixture.delegate.add_account(&account_id_2, "refreshToken2");
    let request2 = fixture.start(&account_id_2, &ScopeSet::new());
    assert_eq!(0, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
    // token_manager_.reset(): the last handle is dropped.
    fixture.manager = None;
    assert_eq!(0, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(2, fixture.consumer.number_of_errors.get());
    drop((request, request2));
}

#[test]
fn cancel_requests_for_account() {
    let fixture = Fixture::new();
    let scope_set_1 = scopes(&["scope1", "scope2"]);
    let scope_set_2 = scopes(&["scope1", "scope2", "scope3"]);
    let _request1 = fixture.start(&fixture.account_id, &scope_set_1);
    let _request2 = fixture.start(&fixture.account_id, &scope_set_2);
    let account_id_2 = account("account_id_2");
    fixture.delegate.add_account(&account_id_2, "refreshToken2");
    let _request3 = fixture.start(&account_id_2, &scope_set_1);
    assert_eq!(0, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
    fixture.manager().cancel_requests_for_account(
        &fixture.account_id,
        &GoogleServiceAuthError::create_request_canceled(),
    );
    assert_eq!(0, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(2, fixture.consumer.number_of_errors.get());
    fixture.manager().cancel_requests_for_account(
        &account_id_2,
        &GoogleServiceAuthError::create_request_canceled(),
    );
    assert_eq!(0, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(3, fixture.consumer.number_of_errors.get());
}

#[test]
fn clear_cache() {
    let fixture = Fixture::new();
    let scope_list = scopes(&["scope"]);
    fixture.success_answer("token");
    let _request1 = fixture.start(&fixture.account_id, &scope_list);
    fixture.run();
    assert_eq!(1, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
    assert_eq!("token", *fixture.consumer.last_token.borrow());
    assert_eq!(1, fixture.manager().token_cache().len());
    fixture
        .manager()
        .clear_cache_for_account(&fixture.account_id);
    assert_eq!(0, fixture.manager().token_cache().len());

    fixture.success_answer("another token");
    let _request2 = fixture.start(&fixture.account_id, &scope_list);
    fixture.run();
    assert_eq!(2, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
    assert_eq!("another token", *fixture.consumer.last_token.borrow());
    assert_eq!(1, fixture.manager().token_cache().len());
}

#[test]
fn clear_cache_for_account() {
    let fixture = Fixture::new();
    fixture.success_answer("token");
    let _request1 = fixture.start(&fixture.account_id, &ScopeSet::new());
    fixture.run();
    assert_eq!(1, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
    assert_eq!("token", *fixture.consumer.last_token.borrow());
    assert_eq!(1, fixture.manager().token_cache().len());

    let account_id_2 = account("account_id_2");
    fixture.delegate.add_account(&account_id_2, "refreshToken2");
    let _request2 = fixture.start(&account_id_2, &ScopeSet::new());
    fixture.run();
    assert_eq!(2, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
    assert_eq!("token", *fixture.consumer.last_token.borrow());
    assert_eq!(2, fixture.manager().token_cache().len());

    fixture
        .manager()
        .clear_cache_for_account(&fixture.account_id);
    assert_eq!(1, fixture.manager().token_cache().len());
    fixture.success_answer("another token");
    let _request3 = fixture.start(&fixture.account_id, &ScopeSet::new());
    fixture.run();
    assert_eq!(3, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
    assert_eq!("another token", *fixture.consumer.last_token.borrow());
    assert_eq!(2, fixture.manager().token_cache().len());

    fixture
        .manager()
        .clear_cache_for_account(&fixture.account_id);
    assert_eq!(1, fixture.manager().token_cache().len());
    fixture.manager().clear_cache_for_account(&account_id_2);
    assert_eq!(0, fixture.manager().token_cache().len());
}

#[test]
fn handle_access_token_fetch() {
    let fixture = Fixture::new();
    let handled = Rc::new(Cell::new(false));
    let handled_in_hook = Rc::clone(&handled);
    *fixture.delegate.handle_fetch.borrow_mut() = Some(Box::new(move || {
        handled_in_hook.set(true);
        true
    }));
    fixture.success_answer("token");
    let _request = fixture.start(&fixture.account_id, &ScopeSet::new());
    fixture.run();
    assert!(handled.get());
    assert_eq!(0, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
    assert_eq!(
        0,
        fixture.manager().get_num_pending_requests_for_testing(
            CHROME_CLIENT_ID,
            &fixture.account_id,
            &ScopeSet::new()
        )
    );
}

#[test]
fn on_access_token_invalidated() {
    let fixture = Fixture::new();
    let scope_set = scopes(&["scope"]);
    let access_token = "access_token";
    fixture
        .manager()
        .invalidate_access_token(&fixture.account_id, &scope_set, access_token);
    fixture.run();
    let invalidated = fixture.delegate.invalidated.borrow();
    assert_eq!(
        vec![(
            fixture.account_id.clone(),
            CHROME_CLIENT_ID.to_owned(),
            scope_set,
            access_token.to_owned()
        )],
        *invalidated
    );
}

#[test]
fn on_access_token_fetched_on_request_canceled() {
    let fixture = Fixture::new();
    let errors = [
        GoogleServiceAuthError::create_request_canceled(),
        GoogleServiceAuthError::create_account_not_found(),
    ];
    for error in errors {
        let _request = fixture.start(&fixture.account_id, &ScopeSet::new());
        fixture
            .manager()
            .cancel_requests_for_account(&fixture.account_id, &error);
        fixture.run();
        let fetched = fixture.delegate.fetched.borrow();
        let (account_id, fetched_error) = fetched.last().expect("on_access_token_fetched runs");
        assert_eq!(fixture.account_id, *account_id);
        assert_eq!(error, *fetched_error);
    }
}

#[test]
fn on_access_token_fetched_on_request_completed() {
    let fixture = Fixture::new();
    fixture.success_answer("token");
    let _request = fixture.start(&fixture.account_id, &ScopeSet::new());
    fixture.run();
    let fetched = fixture.delegate.fetched.borrow();
    assert_eq!(
        vec![(
            fixture.account_id.clone(),
            GoogleServiceAuthError::auth_error_none()
        )],
        *fetched
    );
}

#[test]
fn on_access_token_fetched_cancels_requests() {
    let fixture = Fixture::new();
    let manager = fixture.manager().clone();
    let account_id = fixture.account_id.clone();
    *fixture.delegate.on_fetched_hook.borrow_mut() = Some(Box::new(move |_, _| {
        manager.cancel_requests_for_account(
            &account_id,
            &GoogleServiceAuthError::create_request_canceled(),
        );
    }));
    fixture
        .delegate
        .set_answer(Err(GoogleServiceAuthError::from_service_error("")));
    let _request = fixture.start(&fixture.account_id, &ScopeSet::new());
    fixture.run();
    let fetched = fixture.delegate.fetched.borrow();
    assert_eq!(1, fetched.len());
    assert_eq!(GoogleServiceAuthError::from_service_error(""), fetched[0].1);
    assert_eq!(1, fixture.consumer.number_of_errors.get());
}

#[test]
fn on_access_token_requested() {
    let fixture = Fixture::new();
    let observer = Rc::new(FakeObserver::default());
    let observer_dyn: Rc<dyn DiagnosticsObserver> = observer.clone();
    fixture.manager().add_diagnostics_observer(&observer_dyn);
    let scope_set = scopes(&["scope"]);
    let _request = fixture.start(&fixture.account_id, &scope_set);
    fixture.run();
    assert_eq!(
        vec![(fixture.account_id.clone(), "test".to_owned(), scope_set)],
        *observer.requested.borrow()
    );
    fixture.manager().remove_diagnostics_observer(&observer_dyn);
}

#[test]
fn on_fetch_access_token_complete_on_request_completed() {
    let fixture = Fixture::new();
    let observer = Rc::new(FakeObserver::default());
    let observer_dyn: Rc<dyn DiagnosticsObserver> = observer.clone();
    fixture.manager().add_diagnostics_observer(&observer_dyn);
    let scope_set = scopes(&["scope"]);
    fixture.success_answer("token");
    let _request = fixture.start(&fixture.account_id, &scope_set);
    fixture.run();
    let completed = observer.completed.borrow();
    assert_eq!(1, completed.len());
    let (account_id, consumer_id, completed_scopes, error, expiration) = &completed[0];
    assert_eq!(fixture.account_id, *account_id);
    assert_eq!("test", consumer_id);
    assert_eq!(scope_set, *completed_scopes);
    assert_eq!(GoogleServiceAuthError::auth_error_none(), *error);
    assert!(*expiration > fixture.now());
    fixture.manager().remove_diagnostics_observer(&observer_dyn);
}

#[test]
fn on_fetch_access_token_complete_when_request_is_deleted_by_delegate() {
    let fixture = Fixture::new();
    let observer = Rc::new(FakeObserver::default());
    let observer_dyn: Rc<dyn DiagnosticsObserver> = observer.clone();
    fixture.manager().add_diagnostics_observer(&observer_dyn);
    let scope_set = scopes(&["scope"]);
    fixture.success_answer("token");
    // The request is dropped by the delegate, while the fetch completes.
    let slot: Rc<RefCell<Option<RequestImpl>>> = Rc::new(RefCell::new(None));
    let slot_in_hook = Rc::clone(&slot);
    *fixture.delegate.on_fetched_hook.borrow_mut() = Some(Box::new(move |_, _| {
        slot_in_hook.borrow_mut().take();
    }));
    *slot.borrow_mut() = Some(fixture.start(&fixture.account_id, &scope_set));
    fixture.run();
    assert!(slot.borrow().is_none());
    assert_eq!(0, fixture.consumer.number_of_successful_tokens.get());
    let completed = observer.completed.borrow();
    assert_eq!(1, completed.len());
    assert_eq!(fixture.account_id, completed[0].0);
    assert_eq!("test", completed[0].1);
    assert_eq!(GoogleServiceAuthError::auth_error_none(), completed[0].3);
    fixture.manager().remove_diagnostics_observer(&observer_dyn);
}

#[test]
fn on_fetch_access_token_complete_on_request_without_refresh_token() {
    let fixture = Fixture::new();
    let observer = Rc::new(FakeObserver::default());
    let observer_dyn: Rc<dyn DiagnosticsObserver> = observer.clone();
    fixture.manager().add_diagnostics_observer(&observer_dyn);
    let scope_set = scopes(&["scope"]);
    let account_id = account("new_account_id");
    let _request = fixture.start(&account_id, &scope_set);
    fixture.run();
    let completed = observer.completed.borrow();
    assert_eq!(1, completed.len());
    assert_eq!(account_id, completed[0].0);
    assert_eq!("test", completed[0].1);
    assert_eq!(scope_set, completed[0].2);
    assert_eq!(
        GoogleServiceAuthError::create_account_not_found(),
        completed[0].3
    );
    assert_eq!(Time::default(), completed[0].4);
    assert_eq!(1, fixture.consumer.number_of_errors.get());
    fixture.manager().remove_diagnostics_observer(&observer_dyn);
}

#[test]
fn on_access_token_removed() {
    let fixture = Fixture::new();
    let access_token = "token";
    fixture.success_answer(access_token);
    let scope_set1 = scopes(&["scope1"]);
    let _r1 = fixture.start(&fixture.account_id, &scope_set1);
    fixture.run();
    let scope_set2 = scopes(&["scope2"]);
    let account_id_2 = account("account_id_2");
    fixture.delegate.add_account(&account_id_2, "refreshToken2");
    let _r2 = fixture.start(&account_id_2, &scope_set2);
    fixture.run();
    let scope_set3 = scopes(&["scope3"]);
    let account_id_3 = account("account_id_3");
    fixture.delegate.add_account(&account_id_3, "refreshToken3");
    let _r3 = fixture.start(&account_id_3, &scope_set3);
    fixture.run();
    let scope_set4 = scopes(&["scope4"]);
    let account_id_4 = account("account_id_4");
    fixture.delegate.add_account(&account_id_4, "refreshToken4");
    let _r4 = fixture.start(&account_id_4, &scope_set4);
    fixture.run();
    assert_eq!(4, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
    assert_eq!("token", *fixture.consumer.last_token.borrow());
    assert_eq!(4, fixture.manager().token_cache().len());

    let observer = Rc::new(FakeObserver::default());
    let observer_dyn: Rc<dyn DiagnosticsObserver> = observer.clone();
    fixture.manager().add_diagnostics_observer(&observer_dyn);
    fixture
        .manager()
        .clear_cache_for_account(&fixture.account_id);
    assert_eq!(
        vec![(fixture.account_id.clone(), scope_set1)],
        *observer.removed.borrow()
    );
    assert_eq!(3, fixture.manager().token_cache().len());

    fixture
        .manager()
        .invalidate_access_token(&account_id_2, &scope_set2, access_token);
    assert_eq!(
        vec![
            (fixture.account_id.clone(), scopes(&["scope1"])),
            (account_id_2.clone(), scope_set2.clone()),
        ],
        *observer.removed.borrow()
    );
    assert_eq!(2, fixture.manager().token_cache().len());
    fixture.manager().remove_diagnostics_observer(&observer_dyn);
}

#[test]
fn cached_token_is_used_and_expired_entry_is_dropped() {
    let fixture = Fixture::new();
    fixture.success_answer("token");
    let _r1 = fixture.start(&fixture.account_id, &ScopeSet::new());
    fixture.run();
    let params = RequestParameters::new(CHROME_CLIENT_ID, &fixture.account_id, &ScopeSet::new());
    assert_eq!(
        Some("token".to_owned()),
        fixture
            .manager()
            .get_cached_token_response(&params)
            .map(|t| t.access_token)
    );
    // Time passes beyond the expiration: the entry is removed when it is read.
    fixture.queue.fast_forward_by(TimeDelta::from_secs(3601));
    assert_eq!(
        None,
        fixture
            .manager()
            .get_cached_token_response(&params)
            .map(|t| t.access_token)
    );
    assert_eq!(0, fixture.manager().token_cache().len());
}

#[test]
fn pending_requests_are_counted_and_joined() {
    let fixture = Fixture::new();
    let scope_set = scopes(&["scope"]);
    let _r1 = fixture.start(&fixture.account_id, &scope_set);
    let _r2 = fixture.start(&fixture.account_id, &scope_set);
    assert_eq!(
        2,
        fixture.manager().get_num_pending_requests_for_testing(
            CHROME_CLIENT_ID,
            &fixture.account_id,
            &scope_set
        )
    );
    fixture.success_answer("token");
    fixture.run();
    assert_eq!(0, fixture.consumer.number_of_successful_tokens.get());
    assert_eq!(0, fixture.consumer.number_of_errors.get());
}

#[test]
fn does_not_record_network_latency_for_immediate_error() {
    let fixture = Fixture::new();
    *fixture.delegate.immediate_error.borrow_mut() = Some(
        GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            google_apis_gaia_s1::google_service_auth_error::InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
        ),
    );
    let histograms = crate::histograms();
    let _request = fixture.start(&fixture.account_id, &ScopeSet::new());
    fixture.run();
    assert_eq!(1, fixture.consumer.number_of_errors.get());
    // Only the TokenService failure latency is recorded, once.
    assert_eq!(
        1,
        histograms.total("Signin.AccessTokenFetch.Latency.TokenService.Failure")
    );
    for name in [
        "Signin.AccessTokenFetch.Latency.TokenService.Success",
        "Signin.AccessTokenFetch.Latency.Network.Failure",
        "Signin.AccessTokenFetch.Latency.Network.Success",
        "Signin.AccessTokenFetch.Latency.Backoff.Failure",
        "Signin.AccessTokenFetch.Latency.Backoff.Success",
        "Signin.AccessTokenFetch.Latency.ChallengeSigning.Failure",
        "Signin.AccessTokenFetch.Latency.ChallengeSigning.Success",
    ] {
        assert_eq!(0, histograms.total(name), "{name}");
    }
}
