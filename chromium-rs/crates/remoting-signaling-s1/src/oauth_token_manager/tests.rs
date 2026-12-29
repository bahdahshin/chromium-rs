// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `oauth_token_manager_unittest.cc`.
//!
//! The C++ tests use `network::TestURLLoaderFactory` and mock time. These
//! tests use [`FakeEnv`], which records the requests, answers them when told
//! to, and runs delayed tasks when the test moves the clock.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::escape::escape_url_encoded_data;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock, TimeDelta, TimeTicks};
use components_optimization_guide_s9::gaia_oauth_client::{OAuthRequest, OAuthResponse, OAuthUrls};
use google_apis_gaia_s1::google_api_keys::{ApiKeyCache, OAuth2Client};
use gpu_command_buffer_s6::oauth_token_getter_proxy::OAuthTokenGetterProxy;
use remoting_base_s1::oauth_token_getter::{OAuthTokenGetter, TokenCallback, TokenStatus};
use remoting_base_s1::oauth_token_info::OAuthTokenInfo;
use url_parse_s1::gurl;

use super::*;

const SERVICE_ACCOUNT_EMAIL: &str = "host@chromoting.gserviceaccount.com";
const USER_ACCOUNT_EMAIL: &str = "user@example.com";
const REFRESH_TOKEN: &str = "test_refresh_token";
const CORP_SCOPE: &str = "https://www.googleapis.com/auth/chromoting.me2me.host";
const SCOPE_A: &str = "https://www.googleapis.com/auth/scope.a";
const SCOPE_B: &str = "https://www.googleapis.com/auth/scope.b";
const TEST_USER_CLIENT_ID: &str = "test_remoting_user_client_id";
const TEST_HOST_CLIENT_ID: &str = "test_remoting_host_client_id";
const TOKEN_URL: &str = "https://oauth2.test/token";
const USER_INFO_URL: &str = "https://oauth2.test/userinfo";
const HTTP_OK: i32 = 200;
const HTTP_BAD_REQUEST: i32 = 400;
const HTTP_INTERNAL_SERVER_ERROR: i32 = 500;

/// The client ids and secrets of the test build.
struct TestApiKeys;

impl ApiKeyCache for TestApiKeys {
    fn has_api_key_configured(&self) -> bool {
        false
    }
    fn api_key(&self) -> &str {
        ""
    }
    fn api_key_non_stable(&self) -> &str {
        ""
    }
    fn api_key_remoting(&self) -> &str {
        ""
    }
    fn api_key_soda(&self) -> &str {
        ""
    }
    fn api_key_partial_translate(&self) -> &str {
        ""
    }
    fn api_key_sharing(&self) -> &str {
        ""
    }
    fn api_key_read_aloud(&self) -> &str {
        ""
    }
    fn api_key_fresnel(&self) -> &str {
        ""
    }
    fn api_key_boca(&self) -> &str {
        ""
    }
    fn api_key_cros_system_geo(&self) -> &str {
        ""
    }
    fn api_key_cros_chrome_geo(&self) -> &str {
        ""
    }
    fn cdm_server_certificate(&self) -> &str {
        ""
    }
    fn metrics_key(&self) -> &str {
        ""
    }
    fn has_oauth_client_configured(&self) -> bool {
        true
    }
    fn get_client_id(&self, client: OAuth2Client) -> &str {
        match client {
            OAuth2Client::ClientRemoting => TEST_USER_CLIENT_ID,
            OAuth2Client::ClientRemotingHost => TEST_HOST_CLIENT_ID,
            _ => "",
        }
    }
    fn get_client_secret(&self, client: OAuth2Client) -> &str {
        match client {
            OAuth2Client::ClientRemoting => "test_user_secret",
            OAuth2Client::ClientRemotingHost => "test_host_secret",
            _ => "",
        }
    }
    fn is_google_chrome_api_key_used(&self) -> bool {
        false
    }
    fn set_api_key(&mut self, _api_key: &str) {}
    fn set_client_id(&mut self, _client: OAuth2Client, _client_id: &str) {}
    fn set_client_secret(&mut self, _client: OAuth2Client, _client_secret: &str) {}
}

fn make_refresh_token_response(access_token: &str, expires_in_seconds: i32) -> String {
    format!("{{\"access_token\":\"{access_token}\",\"expires_in\":{expires_in_seconds}}}")
}

fn make_user_email_response(email: &str) -> String {
    format!("{{\"email\":\"{email}\"}}")
}

/// Which of several matching pending requests a simulated response answers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Oldest,
    MostRecent,
}

struct PendingRequest {
    url: String,
    body: String,
    on_complete: Box<dyn FnOnce(OAuthResponse)>,
}

struct ScheduledTask {
    due: TimeTicks,
    seq: u64,
    task: Box<dyn FnOnce()>,
}

/// The network and the task runner of the manager, with a clock that the test
/// moves. Requests stay pending until the test answers them. There is no
/// cancellation: a request of a dropped `GaiaOAuthClient` stays pending.
struct FakeEnv {
    urls: OAuthUrls,
    clock: TestClock,
    pending: RefCell<Vec<PendingRequest>>,
    canned: RefCell<Vec<(String, String, i32)>>,
    tasks: RefCell<Vec<ScheduledTask>>,
    total_requests: Cell<usize>,
    next_seq: Cell<u64>,
}

impl FakeEnv {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            urls: OAuthUrls {
                oauth2_token_url: gurl(TOKEN_URL),
                oauth_user_info_url: gurl(USER_INFO_URL),
                ..Default::default()
            },
            clock: TestClock::default(),
            pending: RefCell::new(Vec::new()),
            canned: RefCell::new(Vec::new()),
            tasks: RefCell::new(Vec::new()),
            total_requests: Cell::new(0),
            next_seq: Cell::new(0),
        })
    }

    fn schedule(&self, due: TimeTicks, task: Box<dyn FnOnce()>) {
        let seq = self.next_seq.get();
        self.next_seq.set(seq + 1);
        self.tasks
            .borrow_mut()
            .push(ScheduledTask { due, seq, task });
    }

    fn num_pending(&self) -> usize {
        self.pending.borrow().len()
    }

    fn total_requests(&self) -> usize {
        self.total_requests.get()
    }

    fn pending_body(&self, index: usize) -> String {
        self.pending.borrow()[index].body.clone()
    }

    /// `TestURLLoaderFactory::AddResponse`: every request to `url` is answered
    /// with `body` and `code`, at the next time the clock moves.
    fn add_response(&self, url: &str, body: &str, code: i32) {
        self.canned
            .borrow_mut()
            .push((url.to_string(), body.to_string(), code));
    }

    fn clear_responses(&self) {
        self.canned.borrow_mut().clear();
    }

    /// `SimulateResponseForPendingRequest`. Returns false when no pending
    /// request has `url`.
    fn simulate(&self, url: &str, body: &str, code: i32, which: Which) -> bool {
        let index = {
            let pending = self.pending.borrow();
            let matches = pending
                .iter()
                .enumerate()
                .filter(|(_, request)| request.url == url);
            match which {
                Which::Oldest => matches.map(|(index, _)| index).next(),
                Which::MostRecent => matches.map(|(index, _)| index).next_back(),
            }
        };
        let Some(index) = index else {
            return false;
        };
        // Take the request out before the callback runs, which may send more.
        let request = self.pending.borrow_mut().remove(index);
        (request.on_complete)(OAuthResponse {
            response_code: code,
            body: Some(body.as_bytes().to_vec()),
        });
        true
    }

    fn simulate_oldest(&self, url: &str, body: &str) -> bool {
        self.simulate(url, body, HTTP_OK, Which::Oldest)
    }

    /// `TaskEnvironment::FastForwardBy`: runs the due tasks in order, and
    /// leaves the clock at the target time.
    fn fast_forward_by(&self, delta: TimeDelta) {
        let target = self.clock.now_ticks() + delta;
        loop {
            let next = {
                let tasks = self.tasks.borrow();
                tasks
                    .iter()
                    .enumerate()
                    .filter(|(_, task)| task.due <= target)
                    .min_by_key(|(_, task)| (task.due, task.seq))
                    .map(|(index, _)| index)
            };
            let Some(index) = next else {
                break;
            };
            let task = self.tasks.borrow_mut().remove(index);
            let now = self.clock.now_ticks();
            if task.due > now {
                self.clock.advance(task.due - now);
            }
            (task.task)();
        }
        let now = self.clock.now_ticks();
        if target > now {
            self.clock.advance(target - now);
        }
    }
}

impl GaiaOAuthEnvironment for FakeEnv {
    fn urls(&self) -> &OAuthUrls {
        &self.urls
    }

    fn clock(&self) -> Rc<dyn Clock> {
        Rc::new(self.clock.clone())
    }

    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        let due = self.clock.now_ticks() + delay;
        self.schedule(due, task);
    }

    fn send(&self, request: OAuthRequest, on_complete: Box<dyn FnOnce(OAuthResponse)>) {
        self.total_requests.set(self.total_requests.get() + 1);
        let url = String::from_utf8(request.url.spec().to_vec()).expect("ASCII URL");
        let body = request.post_body.unwrap_or_default();
        let canned = self
            .canned
            .borrow()
            .iter()
            .find(|(canned_url, _, _)| *canned_url == url)
            .cloned();
        match canned {
            Some((_, response_body, code)) => {
                let now = self.clock.now_ticks();
                self.schedule(
                    now,
                    Box::new(move || {
                        on_complete(OAuthResponse {
                            response_code: code,
                            body: Some(response_body.into_bytes()),
                        });
                    }),
                );
            }
            None => self.pending.borrow_mut().push(PendingRequest {
                url,
                body,
                on_complete,
            }),
        }
    }
}

/// Records what a token callback receives, like `base::test::TestFuture`.
type Results = Rc<RefCell<Vec<(TokenStatus, OAuthTokenInfo)>>>;

fn capture() -> (Results, TokenCallback) {
    let results: Results = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&results);
    (
        results,
        Box::new(move |status, info| sink.borrow_mut().push((status, info.clone()))),
    )
}

fn first_result(results: &Results) -> Option<(TokenStatus, OAuthTokenInfo)> {
    results.borrow().first().cloned()
}

fn is_ready(results: &Results) -> bool {
    !results.borrow().is_empty()
}

fn new_manager(env: &Rc<FakeEnv>, login: &str, is_service_account: bool) -> OAuthTokenManager {
    OAuthTokenManager::new(
        Credentials::new(login, REFRESH_TOKEN, is_service_account),
        Rc::clone(env) as Rc<dyn GaiaOAuthEnvironment>,
        Rc::new(TestApiKeys),
    )
}

fn service_manager(env: &Rc<FakeEnv>) -> OAuthTokenManager {
    new_manager(env, SERVICE_ACCOUNT_EMAIL, true)
}

fn user_manager(env: &Rc<FakeEnv>) -> OAuthTokenManager {
    new_manager(env, USER_ACCOUNT_EMAIL, false)
}

type SharedGetter = Rc<RefCell<Box<dyn OAuthTokenGetter>>>;

fn shared(getter: Box<dyn OAuthTokenGetter>) -> SharedGetter {
    Rc::new(RefCell::new(getter))
}

fn scopes(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

#[test]
fn cache_hit_and_pre_expiry_refresh() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let mut getter = manager.create_token_getter(Vec::new());

    let (first, callback) = capture();
    getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);
    let body = env.pending_body(0);
    assert!(body.contains(TEST_HOST_CLIENT_ID));
    assert!(!body.contains(TEST_USER_CLIENT_ID));
    assert!(!body.contains("scope="));
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("token_1", 3600)));
    let (status1, info1) = first_result(&first).expect("first call");
    assert_eq!(status1, TokenStatus::Success);
    assert_eq!(info1.access_token(), "token_1");
    assert_eq!(info1.user_email(), SERVICE_ACCOUNT_EMAIL);

    // Just before the 120s pre-expiry buffer (3600 - 120 = 3480s), cache hits.
    env.fast_forward_by(TimeDelta::from_secs(3479));
    let (cached, callback) = capture();
    getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 0);
    assert_eq!(env.total_requests(), 1);
    let (status2, info2) = first_result(&cached).expect("cached call");
    assert_eq!(status2, TokenStatus::Success);
    assert_eq!(info2.access_token(), "token_1");
    assert_eq!(info2.user_email(), SERVICE_ACCOUNT_EMAIL);

    // Crossing the 120s pre-expiry boundary triggers a fresh Gaia refresh.
    env.fast_forward_by(TimeDelta::from_secs(1));
    let (refreshed, callback) = capture();
    getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("token_2", 3600)));
    let (status3, info3) = first_result(&refreshed).expect("refreshed call");
    assert_eq!(status3, TokenStatus::Success);
    assert_eq!(info3.access_token(), "token_2");
    assert_eq!(env.total_requests(), 2);
}

#[test]
fn same_scope_coalescing_and_canonicalization() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let mut getter1 = manager.create_token_getter(scopes(&[SCOPE_B, SCOPE_A]));
    let mut getter2 = manager.create_token_getter(scopes(&[SCOPE_A, SCOPE_B, SCOPE_A]));
    let (future1, callback1) = capture();
    let (future2, callback2) = capture();
    getter1.call_with_token(callback1);
    getter2.call_with_token(callback2);

    // Both getters share one canonical ScopeKey and coalesce into 1 request.
    assert_eq!(env.num_pending(), 1);
    let expected_scope = format!("scope={}", encode_scopes(&[SCOPE_A, SCOPE_B]));
    assert!(env.pending_body(0).contains(&expected_scope));
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("shared_scoped_token", 3600)
    ));
    let (status1, info1) = first_result(&future1).expect("first");
    let (status2, info2) = first_result(&future2).expect("second");
    assert_eq!(status1, TokenStatus::Success);
    assert_eq!(info1.access_token(), "shared_scoped_token");
    assert_eq!(status2, TokenStatus::Success);
    assert_eq!(info2.access_token(), "shared_scoped_token");
    assert_eq!(env.total_requests(), 1);
}

/// `base::EscapeUrlEncodedData(base::JoinString(values, " "), true)`, as the
/// C++ test and `GaiaOAuthClient` build the `scope` field.
fn encode_scopes(values: &[&str]) -> String {
    escape_url_encoded_data(values.join(" ").as_bytes(), true)
}

#[test]
fn distinct_scopes_refresh_concurrently_without_head_of_line_blocking() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let mut corp_getter = manager.create_token_getter(scopes(&[CORP_SCOPE]));
    let mut default_getter = manager.create_token_getter(Vec::new());
    let (corp_future, corp_callback) = capture();
    let (default_future, default_callback) = capture();

    // Start corp refresh first and keep it pending, then start default refresh.
    corp_getter.call_with_token(corp_callback);
    default_getter.call_with_token(default_callback);
    assert_eq!(env.num_pending(), 2);
    assert!(env
        .pending_body(0)
        .contains(&format!("scope={}", encode_scopes(&[CORP_SCOPE]))));
    assert!(!env.pending_body(1).contains("scope="));

    // Complete the second (default) request first; it must not block on corp.
    assert!(env.simulate(
        TOKEN_URL,
        &make_refresh_token_response("default_token", 3600),
        HTTP_OK,
        Which::MostRecent
    ));
    let (default_status, default_info) = first_result(&default_future).expect("default");
    assert_eq!(default_status, TokenStatus::Success);
    assert_eq!(default_info.access_token(), "default_token");
    assert!(!is_ready(&corp_future));

    // Now complete the corp request.
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("corp_token", 3600)));
    let (corp_status, corp_info) = first_result(&corp_future).expect("corp");
    assert_eq!(corp_status, TokenStatus::Success);
    assert_eq!(corp_info.access_token(), "corp_token");
}

#[test]
fn scoped_invalidate_cache_preserves_other_scopes() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let mut default_getter = manager.create_token_getter(Vec::new());
    let mut corp_getter = manager.create_token_getter(scopes(&[CORP_SCOPE]));

    // Warm both caches.
    let (default_init, callback) = capture();
    default_getter.call_with_token(callback);
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("default_v1", 3600)));
    assert_eq!(
        first_result(&default_init).expect("default").0,
        TokenStatus::Success
    );

    let (corp_init, callback) = capture();
    corp_getter.call_with_token(callback);
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("corp_v1", 3600)));
    assert_eq!(
        first_result(&corp_init).expect("corp").0,
        TokenStatus::Success
    );
    assert_eq!(env.total_requests(), 2);

    // Invalidate on an unused scope is a safe no-op, and invalidating corp
    // preserves default.
    let mut unused_getter = manager.create_token_getter(scopes(&[SCOPE_A]));
    unused_getter.invalidate_cache();
    corp_getter.invalidate_cache();

    // Default scope still hits cache.
    let (default_cached, callback) = capture();
    default_getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 0);
    assert_eq!(
        first_result(&default_cached)
            .expect("default")
            .1
            .access_token(),
        "default_v1"
    );

    // Corp scope triggers a fresh network request.
    let (corp_refreshed, callback) = capture();
    corp_getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("corp_v2", 3600)));
    let (status, info) = first_result(&corp_refreshed).expect("corp refreshed");
    assert_eq!(status, TokenStatus::Success);
    assert_eq!(info.access_token(), "corp_v2");
}

#[test]
fn invalidate_cache_during_in_flight_refresh() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let mut getter = manager.create_token_getter(scopes(&[CORP_SCOPE]));
    let (future, callback) = capture();
    getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);
    getter.invalidate_cache();
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("fresh_token", 3600)));
    let (status, info) = first_result(&future).expect("future");
    assert_eq!(status, TokenStatus::Success);
    assert_eq!(info.access_token(), "fresh_token");
}

#[test]
fn auth_error_isolated_per_scope_and_allows_reentrant_retry() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let corp_getter = shared(manager.create_token_getter(scopes(&[CORP_SCOPE])));
    let default_getter = shared(manager.create_token_getter(Vec::new()));
    let (corp_retry, corp_retry_callback) = capture();
    let corp_retry_callback = RefCell::new(Some(corp_retry_callback));
    let first_corp_status = Rc::new(Cell::new(TokenStatus::Success));
    let (default_future, default_callback) = capture();

    let first_status = Rc::clone(&first_corp_status);
    let corp_for_retry = Rc::clone(&corp_getter);
    corp_getter
        .borrow_mut()
        .call_with_token(Box::new(move |status, info| {
            first_status.set(status);
            assert!(info.access_token().is_empty());
            // Re-entrantly retry on the same scope after AUTH_ERROR; the recreated
            // GaiaOAuthClient must accept a new request cleanly.
            let callback = corp_retry_callback.borrow_mut().take().expect("callback");
            corp_for_retry.borrow_mut().call_with_token(callback);
        }));
    default_getter
        .borrow_mut()
        .call_with_token(default_callback);
    assert_eq!(env.num_pending(), 2);

    // HTTP 400 (e.g. invalid_scope) on corp must fail only corp.
    assert!(env.simulate(
        TOKEN_URL,
        "{\"error\":\"invalid_scope\"}",
        HTTP_BAD_REQUEST,
        Which::Oldest
    ));
    assert_eq!(first_corp_status.get(), TokenStatus::AuthError);

    // Default scope refresh (oldest pending) still completes cleanly.
    assert_eq!(env.num_pending(), 2);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("healthy_default_token", 3600)
    ));
    let (default_status, default_info) = first_result(&default_future).expect("default");
    assert_eq!(default_status, TokenStatus::Success);
    assert_eq!(default_info.access_token(), "healthy_default_token");

    // Complete the re-entrant corp retry.
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("recovered_corp_token", 3600)
    ));
    let (retry_status, retry_info) = first_result(&corp_retry).expect("corp retry");
    assert_eq!(retry_status, TokenStatus::Success);
    assert_eq!(retry_info.access_token(), "recovered_corp_token");
}

#[test]
fn network_error_isolated_per_scope() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let mut corp_getter = manager.create_token_getter(scopes(&[CORP_SCOPE]));
    let mut default_getter = manager.create_token_getter(Vec::new());

    // Warm default cache first.
    let (default_init, callback) = capture();
    default_getter.call_with_token(callback);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("default_token", 3600)
    ));
    assert_eq!(
        first_result(&default_init).expect("default").0,
        TokenStatus::Success
    );

    // Return HTTP 500 across GaiaOAuthClient's retries for corp. Advance less
    // than the 30s response timeout so OnNetworkError (not OnResponseTimeout)
    // must resolve the callback.
    env.add_response(TOKEN_URL, "server error", HTTP_INTERNAL_SERVER_ERROR);
    let (corp_future, callback) = capture();
    corp_getter.call_with_token(callback);
    env.fast_forward_by(TimeDelta::from_secs(10));
    assert!(is_ready(&corp_future));
    assert_eq!(
        first_result(&corp_future).expect("corp").0,
        TokenStatus::NetworkError
    );

    // Default cache remains intact.
    let (default_cached, callback) = capture();
    default_getter.call_with_token(callback);
    let (status, info) = first_result(&default_cached).expect("default cached");
    assert_eq!(status, TokenStatus::Success);
    assert_eq!(info.access_token(), "default_token");
}

#[test]
fn response_timeout_isolated() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let mut corp_getter = manager.create_token_getter(scopes(&[CORP_SCOPE]));
    let mut default_getter = manager.create_token_getter(Vec::new());

    // Start corp at t=0s.
    let (corp_future, callback) = capture();
    corp_getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);

    // Start default at t=15s so the two timers are staggered.
    env.fast_forward_by(TimeDelta::from_secs(15));
    let (default_future, callback) = capture();
    default_getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 2);

    // At t=29s, neither has timed out.
    env.fast_forward_by(TimeDelta::from_secs(14));
    assert!(!is_ready(&corp_future));
    assert!(!is_ready(&default_future));

    // At t=30s, corp times out with NETWORK_ERROR while default stays pending.
    env.fast_forward_by(TimeDelta::from_secs(1));
    assert!(is_ready(&corp_future));
    assert_eq!(
        first_result(&corp_future).expect("corp").0,
        TokenStatus::NetworkError
    );
    assert!(!is_ready(&default_future));

    // The timed-out request is not cancelled in the fake, so it is still
    // pending. Answering it has no effect on the corp callback.
    assert_eq!(env.num_pending(), 2);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("stale_corp_token", 3600)
    ));
    assert_eq!(corp_future.borrow().len(), 1);
    assert!(!is_ready(&default_future));

    // Default scope completes cleanly on its own request.
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("default_after_timeout", 3600)
    ));
    let (default_status, default_info) = first_result(&default_future).expect("default");
    assert_eq!(default_status, TokenStatus::Success);
    assert_eq!(default_info.access_token(), "default_after_timeout");

    // Corp can now issue a fresh request and recover.
    let (corp_retry, callback) = capture();
    corp_getter.call_with_token(callback);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("corp_recovered", 3600)
    ));
    let (retry_status, retry_info) = first_result(&corp_retry).expect("corp retry");
    assert_eq!(retry_status, TokenStatus::Success);
    assert_eq!(retry_info.access_token(), "corp_recovered");
}

#[test]
fn manager_destroyed_drops_pending_and_subsequent_calls() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let mut getter = manager.create_token_getter(scopes(&[CORP_SCOPE]));
    let pending_called = Rc::new(Cell::new(false));
    let flag = Rc::clone(&pending_called);
    getter.call_with_token(Box::new(move |_, _| flag.set(true)));
    assert_eq!(env.num_pending(), 1);

    // Destroying the manager cancels pending work without running callbacks.
    drop(manager);
    env.fast_forward_by(TimeDelta::from_secs(31));
    env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("late_token", 3600));
    assert!(!pending_called.get());

    // Subsequent calls on the view are safely dropped.
    let after_destroy_called = Rc::new(Cell::new(false));
    let flag = Rc::clone(&after_destroy_called);
    getter.invalidate_cache();
    getter.call_with_token(Box::new(move |_, _| flag.set(true)));
    assert!(!after_destroy_called.get());
    assert_eq!(env.total_requests(), 1);
}

#[test]
fn destroying_view_cancels_its_callbacks_without_affecting_sibling_view() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let mut doomed_getter = manager.create_token_getter(scopes(&[CORP_SCOPE]));
    let mut surviving_getter = manager.create_token_getter(scopes(&[CORP_SCOPE]));
    let doomed_called = Rc::new(Cell::new(false));
    let flag = Rc::clone(&doomed_called);
    doomed_getter.call_with_token(Box::new(move |_, _| flag.set(true)));
    let (surviving_future, callback) = capture();
    surviving_getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);

    // Destroy the first view before Gaia responds.
    drop(doomed_getter);
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("corp_token", 3600)));
    let (status, info) = first_result(&surviving_future).expect("surviving");
    assert_eq!(status, TokenStatus::Success);
    assert_eq!(info.access_token(), "corp_token");
    assert!(!doomed_called.get());
}

#[test]
fn reentrant_invalidate_and_refresh_from_callback() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let getter = shared(manager.create_token_getter(Vec::new()));
    let (second_future, second_callback) = capture();
    let second_callback = RefCell::new(Some(second_callback));
    let getter_for_callback = Rc::clone(&getter);
    getter
        .borrow_mut()
        .call_with_token(Box::new(move |status, info| {
            assert_eq!(status, TokenStatus::Success);
            assert_eq!(info.access_token(), "token_v1");
            getter_for_callback.borrow_mut().invalidate_cache();
            let callback = second_callback.borrow_mut().take().expect("callback");
            getter_for_callback.borrow_mut().call_with_token(callback);
        }));
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("token_v1", 3600)));

    // Re-entrant CallWithToken after InvalidateCache started a fresh request.
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("token_v2", 3600)));
    let (status2, info2) = first_result(&second_future).expect("second");
    assert_eq!(status2, TokenStatus::Success);
    assert_eq!(info2.access_token(), "token_v2");
}

#[test]
fn reentrant_manager_destruction_stops_remaining_batch() {
    let env = FakeEnv::new();
    let manager = Rc::new(RefCell::new(Some(service_manager(&env))));
    let getter = shared(
        manager
            .borrow()
            .as_ref()
            .expect("manager")
            .create_token_getter(Vec::new()),
    );
    let first_called = Rc::new(Cell::new(false));
    let second_called = Rc::new(Cell::new(false));
    let first_flag = Rc::clone(&first_called);
    let manager_for_callback = Rc::clone(&manager);
    getter
        .borrow_mut()
        .call_with_token(Box::new(move |status, _| {
            first_flag.set(true);
            assert_eq!(status, TokenStatus::Success);
            drop(manager_for_callback.borrow_mut().take());
        }));
    let second_flag = Rc::clone(&second_called);
    getter
        .borrow_mut()
        .call_with_token(Box::new(move |_, _| second_flag.set(true)));

    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("token_v1", 3600)));
    assert!(first_called.get());
    assert!(!second_called.get());
}

#[test]
fn user_account_verifies_email_once_and_uses_client_id() {
    let env = FakeEnv::new();
    let manager = user_manager(&env);
    let mut getter = manager.create_token_getter(Vec::new());
    let (first_future, callback) = capture();
    getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);
    let body = env.pending_body(0);
    assert!(body.contains(TEST_USER_CLIENT_ID));
    assert!(!body.contains(TEST_HOST_CLIENT_ID));
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("user_token_1", 3600)
    ));

    // Not resolved yet: waiting for GetUserEmail verification.
    assert!(!is_ready(&first_future));
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(USER_INFO_URL, &make_user_email_response(USER_ACCOUNT_EMAIL)));
    let (status1, info1) = first_result(&first_future).expect("first");
    assert_eq!(status1, TokenStatus::Success);
    assert_eq!(info1.access_token(), "user_token_1");
    assert_eq!(info1.user_email(), USER_ACCOUNT_EMAIL);

    // Subsequent refresh after expiry does not re-verify email.
    env.fast_forward_by(TimeDelta::from_secs(3600));
    let (second_future, callback) = capture();
    getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("user_token_2", 3600)
    ));
    let (status2, info2) = first_result(&second_future).expect("second");
    assert_eq!(status2, TokenStatus::Success);
    assert_eq!(info2.access_token(), "user_token_2");
    assert_eq!(env.num_pending(), 0);
}

#[test]
fn user_account_auth_error_resets_email_verification() {
    let env = FakeEnv::new();
    let manager = user_manager(&env);
    let mut getter = manager.create_token_getter(Vec::new());

    // First call verifies email.
    let (initial_future, callback) = capture();
    getter.call_with_token(callback);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("user_token_1", 3600)
    ));
    assert!(env.simulate_oldest(USER_INFO_URL, &make_user_email_response(USER_ACCOUNT_EMAIL)));
    assert_eq!(
        first_result(&initial_future).expect("initial").0,
        TokenStatus::Success
    );

    // Expire token and trigger AUTH_ERROR; email_verified_ must be cleared.
    env.fast_forward_by(TimeDelta::from_secs(3600));
    let (error_future, callback) = capture();
    getter.call_with_token(callback);
    assert!(env.simulate(
        TOKEN_URL,
        "{\"error\":\"invalid_grant\"}",
        HTTP_BAD_REQUEST,
        Which::Oldest
    ));
    assert_eq!(
        first_result(&error_future).expect("error").0,
        TokenStatus::AuthError
    );

    // Next call must re-verify email via UserInfoUrl before resolving.
    let (retry_future, callback) = capture();
    getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("user_token_2", 3600)
    ));
    assert!(!is_ready(&retry_future));
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(USER_INFO_URL, &make_user_email_response(USER_ACCOUNT_EMAIL)));
    let (status, info) = first_result(&retry_future).expect("retry");
    assert_eq!(status, TokenStatus::Success);
    assert_eq!(info.access_token(), "user_token_2");
}

#[test]
fn user_account_email_mismatch_returns_auth_error() {
    let env = FakeEnv::new();
    let manager = user_manager(&env);
    let mut getter = manager.create_token_getter(Vec::new());
    let (future, callback) = capture();
    getter.call_with_token(callback);
    assert!(env.simulate_oldest(TOKEN_URL, &make_refresh_token_response("user_token", 3600)));
    assert!(env.simulate_oldest(
        USER_INFO_URL,
        &make_user_email_response("wrong@example.com")
    ));
    let (status, info) = first_result(&future).expect("future");
    assert_eq!(status, TokenStatus::AuthError);
    assert!(info.access_token().is_empty());
}

#[test]
fn user_account_email_network_error_does_not_serve_unverified_token() {
    let env = FakeEnv::new();
    let manager = user_manager(&env);
    let mut getter = manager.create_token_getter(Vec::new());
    env.add_response(USER_INFO_URL, "server error", HTTP_INTERNAL_SERVER_ERROR);
    let (first_future, callback) = capture();
    getter.call_with_token(callback);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("unverified_token", 3600)
    ));
    env.fast_forward_by(TimeDelta::from_secs(10));
    assert!(is_ready(&first_future));
    assert_eq!(
        first_result(&first_future).expect("first").0,
        TokenStatus::NetworkError
    );

    // Next call must not serve the unverified cached token; it must re-fetch and
    // verify email.
    env.clear_responses();
    let (retry_future, callback) = capture();
    getter.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("verified_token", 3600)
    ));
    assert!(!is_ready(&retry_future));
    assert!(env.simulate_oldest(USER_INFO_URL, &make_user_email_response(USER_ACCOUNT_EMAIL)));
    let (status, info) = first_result(&retry_future).expect("retry");
    assert_eq!(status, TokenStatus::Success);
    assert_eq!(info.access_token(), "verified_token");
    assert_eq!(info.user_email(), USER_ACCOUNT_EMAIL);
}

#[test]
fn user_account_invalidate_cache_during_in_flight_get_user_email() {
    let env = FakeEnv::new();
    let manager = user_manager(&env);
    let mut getter = manager.create_token_getter(Vec::new());
    let (future, callback) = capture();
    getter.call_with_token(callback);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("user_token_1", 3600)
    ));
    assert!(!is_ready(&future));
    assert_eq!(env.num_pending(), 1);

    // Invalidating the cache while GetUserEmail is in flight must not wipe the
    // pending token before email verification completes.
    getter.invalidate_cache();
    assert!(env.simulate_oldest(USER_INFO_URL, &make_user_email_response(USER_ACCOUNT_EMAIL)));
    let (status, info) = first_result(&future).expect("future");
    assert_eq!(status, TokenStatus::Success);
    assert_eq!(info.access_token(), "user_token_1");
    assert_eq!(info.user_email(), USER_ACCOUNT_EMAIL);
}

/// The C++ test runs the proxy on a second sequence. The port runs on one
/// thread, as `OAuthTokenGetterProxy` does, so the call is made directly and
/// the sequence check is left out.
#[test]
fn scoped_getter_works_with_oauth_token_getter_proxy() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let getter = manager.create_shared_token_getter(scopes(&[CORP_SCOPE]));
    let mut proxy = OAuthTokenGetterProxy::new(Rc::downgrade(&getter), TaskQueue::default());

    let (future, callback) = capture();
    proxy.call_with_token(callback);
    assert_eq!(env.num_pending(), 1);
    assert!(env.simulate_oldest(
        TOKEN_URL,
        &make_refresh_token_response("proxied_corp_token", 3600)
    ));
    let (status, info) = first_result(&future).expect("proxied");
    assert_eq!(status, TokenStatus::Success);
    assert_eq!(info.access_token(), "proxied_corp_token");
}

#[test]
#[should_panic]
fn user_account_rejects_non_empty_scopes() {
    let env = FakeEnv::new();
    let manager = user_manager(&env);
    let _ = manager.create_token_getter(scopes(&[CORP_SCOPE]));
}

#[test]
#[should_panic]
fn rejects_empty_scope_string() {
    let env = FakeEnv::new();
    let manager = service_manager(&env);
    let _ = manager.create_token_getter(scopes(&[""]));
}
