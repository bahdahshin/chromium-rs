// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `gaia_oauth_client`, ported from `gaia_oauth_client_unittest.cc`.
//!
//! The C++ tests use `TestURLLoaderFactory` and a mock-time task environment.
//! [`FakeEnvironment`] does the same job: it answers requests when they are
//! finished, and runs the delayed tasks in order of time when the test calls
//! `flush`. `flush` is `FastForwardUntilNoTasksRemain`. The C++ response
//! injector is the set of `set_*` and `finish` methods of the environment.

use super::*;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use chromium_base::time::{TestClock, TimeDelta, TimeTicks};
use url_parse_s1::gurl;

const TEST_ACCESS_TOKEN: &str = "1/fFAGRNJru1FTz70BzhT3Zg";
const TEST_REFRESH_TOKEN: &str = "1/6BMfW9j53gdGImsixUH6kU5RsR4zwI9lUVX-tqf8JXQ";
const TEST_USER_EMAIL: &str = "a_user@gmail.com";
const TEST_USER_ID: &str = "8675309";
const TEST_EXPIRES_IN: i32 = 3920;

fn dummy_get_tokens_result() -> String {
    format!(
        "{{\"access_token\":\"{TEST_ACCESS_TOKEN}\",\"expires_in\":{TEST_EXPIRES_IN},\"refresh_token\":\"{TEST_REFRESH_TOKEN}\"}}"
    )
}

fn dummy_refresh_token_result() -> String {
    format!("{{\"access_token\":\"{TEST_ACCESS_TOKEN}\",\"expires_in\":{TEST_EXPIRES_IN}}}")
}

fn dummy_user_info_result() -> String {
    format!("{{\"email\":\"{TEST_USER_EMAIL}\"}}")
}

fn dummy_user_id_result() -> String {
    format!("{{\"id\":\"{TEST_USER_ID}\"}}")
}

const DUMMY_FULL_USER_INFO_RESULT: &str = "{\
\"family_name\": \"Bar\", \
\"name\": \"Foo Bar\", \
\"picture\": \"https://lh4.googleusercontent.com/hash/photo.jpg\", \
\"locale\": \"en\", \
\"gender\": \"male\", \
\"link\": \"https://plus.google.com/+FooBar\", \
\"given_name\": \"Foo\", \
\"id\": \"12345678901234567890\"\
}";

fn dummy_token_info_result() -> String {
    format!(
        "{{\"issued_to\": \"1234567890.apps.googleusercontent.com\",\
\"audience\": \"1234567890.apps.googleusercontent.com\",\
\"scope\": \"https://googleapis.com/oauth2/v2/tokeninfo\",\
\"expires_in\":{TEST_EXPIRES_IN}}}"
    )
}

fn dummy_token_handle_info_result() -> String {
    format!(
        "{{\"audience\": \"1234567890.apps.googleusercontent.com\",\
\"expires_in\":{TEST_EXPIRES_IN}}}"
    )
}

const DUMMY_ACCOUNT_CAPABILITIES_RESULT: &str = "{\"accountCapabilities\": [\
{\"name\": \"accountcapabilities/111\", \"booleanValue\": false},\
{\"name\": \"accountcapabilities/222\", \"booleanValue\": true}\
]}";

/// Parses a JSON object. The tests use it for the expected values.
fn parse_dict(json: &str) -> Dict {
    match Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS) {
        Some(Value::Dict(dict)) => dict,
        _ => panic!("the expected value is a JSON object"),
    }
}

/// A call of the delegate, as the gmock expectations of the C++ tests record.
#[derive(Debug, PartialEq)]
enum Call {
    GetTokens(String, String, i32),
    RefreshToken(String, i32),
    UserEmail(String),
    UserId(String),
    UserInfo(Dict),
    TokenInfo(Dict),
    AccountCapabilities(Dict),
    OAuthError,
    NetworkError(i32),
}

/// `MockGaiaOAuthClientDelegate`. It records the calls in order.
#[derive(Default)]
struct MockDelegate {
    calls: RefCell<Vec<Call>>,
}

impl MockDelegate {
    fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut *self.calls.borrow_mut())
    }
}

impl Delegate for MockDelegate {
    fn on_get_tokens_response(
        &self,
        refresh_token: &str,
        access_token: &str,
        expires_in_seconds: i32,
    ) {
        self.calls.borrow_mut().push(Call::GetTokens(
            refresh_token.to_owned(),
            access_token.to_owned(),
            expires_in_seconds,
        ));
    }

    fn on_refresh_token_response(&self, access_token: &str, expires_in_seconds: i32) {
        self.calls.borrow_mut().push(Call::RefreshToken(
            access_token.to_owned(),
            expires_in_seconds,
        ));
    }

    fn on_get_user_email_response(&self, user_email: &str) {
        self.calls
            .borrow_mut()
            .push(Call::UserEmail(user_email.to_owned()));
    }

    fn on_get_user_id_response(&self, user_id: &str) {
        self.calls
            .borrow_mut()
            .push(Call::UserId(user_id.to_owned()));
    }

    fn on_get_user_info_response(&self, user_info: &Dict) {
        self.calls
            .borrow_mut()
            .push(Call::UserInfo(user_info.clone()));
    }

    fn on_get_token_info_response(&self, token_info: &Dict) {
        self.calls
            .borrow_mut()
            .push(Call::TokenInfo(token_info.clone()));
    }

    fn on_get_account_capabilities_response(&self, account_capabilities: &Dict) {
        self.calls
            .borrow_mut()
            .push(Call::AccountCapabilities(account_capabilities.clone()));
    }

    fn on_oauth_error(&self) {
        self.calls.borrow_mut().push(Call::OAuthError);
    }

    fn on_network_error(&self, response_code: i32) {
        self.calls
            .borrow_mut()
            .push(Call::NetworkError(response_code));
    }
}

/// A request that is answered later, by `finish`.
struct WaitingRequest {
    request: OAuthRequest,
    complete: Box<dyn FnOnce(OAuthResponse)>,
}

/// An answer that is ready to be delivered, with the callback that gets it.
type ReadyResponse = (Box<dyn FnOnce(OAuthResponse)>, OAuthResponse);

/// A delayed task of the fake environment.
struct DelayedTask {
    due: TimeTicks,
    sequence: u64,
    run: Box<dyn FnOnce()>,
}

/// `ResponseInjector`: the answers of the fake server.
struct Injector {
    response_code: i32,
    complete_immediately: bool,
    current_failure_count: i32,
    max_failure_count: i32,
    results: String,
}

/// The fake network, the fake scheduler and the fake clock of the tests.
struct FakeEnvironment {
    urls: OAuthUrls,
    clock: TestClock,
    tasks: RefCell<Vec<DelayedTask>>,
    next_sequence: Cell<u64>,
    waiting: RefCell<VecDeque<WaitingRequest>>,
    ready: RefCell<VecDeque<ReadyResponse>>,
    injector: RefCell<Injector>,
}

impl FakeEnvironment {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            urls: OAuthUrls {
                oauth2_token_url: gurl("https://oauth2.example.test/token"),
                oauth_user_info_url: gurl("https://openidconnect.example.test/userinfo"),
                oauth2_token_info_url: gurl("https://oauth2.example.test/tokeninfo"),
                account_capabilities_batch_get_url: gurl(
                    "https://accountcapabilities.example.test/batchGet",
                ),
            },
            clock: TestClock::default(),
            tasks: RefCell::new(Vec::new()),
            next_sequence: Cell::new(0),
            waiting: RefCell::new(VecDeque::new()),
            ready: RefCell::new(VecDeque::new()),
            injector: RefCell::new(Injector {
                response_code: 200,
                complete_immediately: true,
                current_failure_count: 0,
                max_failure_count: 0,
                results: String::new(),
            }),
        })
    }

    fn set_response_code(&self, response_code: i32) {
        self.injector.borrow_mut().response_code = response_code;
    }

    fn set_max_failure_count(&self, count: i32) {
        self.injector.borrow_mut().max_failure_count = count;
    }

    fn set_results(&self, results: &str) {
        self.injector.borrow_mut().results = results.to_owned();
    }

    fn set_complete_immediately(&self, complete_immediately: bool) {
        self.injector.borrow_mut().complete_immediately = complete_immediately;
    }

    /// `ResponseInjector::Finish`: answers the request that is waiting.
    fn finish(&self) {
        let Some(waiting) = self.waiting.borrow_mut().pop_front() else {
            return;
        };
        let (response_code, body) = {
            let mut injector = self.injector.borrow_mut();
            let mut response_code = injector.response_code;
            if response_code != 200
                && injector.max_failure_count != -1
                && injector.current_failure_count == injector.max_failure_count
            {
                response_code = 200;
            }
            if response_code != 200 {
                injector.current_failure_count += 1;
            }
            (response_code, injector.results.as_bytes().to_vec())
        };
        self.ready.borrow_mut().push_back((
            waiting.complete,
            OAuthResponse {
                response_code,
                body: Some(body),
            },
        ));
    }

    /// `ResponseInjector::GetUploadData`: the body of the one request waiting.
    fn upload_data(&self) -> String {
        let waiting = self.waiting.borrow();
        if waiting.len() != 1 {
            panic!("Unexpected state in GetUploadData");
        }
        waiting[0].request.post_body.clone().unwrap_or_default()
    }

    /// `ResponseInjector::GetRequestHeaders`: the headers of the one request waiting.
    fn request_headers(&self) -> Vec<(&'static str, String)> {
        let waiting = self.waiting.borrow();
        if waiting.len() != 1 {
            panic!("Unexpected state in GetRequestHeaders");
        }
        waiting[0].request.headers.clone()
    }

    /// `FlushNetwork`: answers every request that is ready, and runs the
    /// delayed tasks in order of time, until none remains.
    fn flush(&self) {
        loop {
            let ready = self.ready.borrow_mut().pop_front();
            if let Some((complete, response)) = ready {
                complete(response);
                continue;
            }
            let next = {
                let mut tasks = self.tasks.borrow_mut();
                let index = tasks
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, task)| (task.due, task.sequence))
                    .map(|(index, _)| index);
                index.map(|index| tasks.remove(index))
            };
            let Some(task) = next else {
                break;
            };
            let now = self.clock.now_ticks();
            if task.due > now {
                self.clock.advance(task.due - now);
            }
            (task.run)();
        }
    }
}

impl GaiaOAuthEnvironment for FakeEnvironment {
    fn urls(&self) -> &OAuthUrls {
        &self.urls
    }

    fn clock(&self) -> Rc<dyn Clock> {
        Rc::new(self.clock.clone())
    }

    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        let sequence = self.next_sequence.get();
        self.next_sequence.set(sequence + 1);
        self.tasks.borrow_mut().push(DelayedTask {
            due: self.clock.now_ticks() + delay,
            sequence,
            run: task,
        });
    }

    /// The interceptor of `ResponseInjector`. The request waits for `finish`,
    /// unless the injector completes it at once.
    fn send(&self, request: OAuthRequest, on_complete: Box<dyn FnOnce(OAuthResponse)>) {
        self.waiting.borrow_mut().push_back(WaitingRequest {
            request,
            complete: on_complete,
        });
        if self.injector.borrow().complete_immediately {
            self.finish();
        }
    }
}

fn client_info() -> OAuthClientInfo {
    OAuthClientInfo {
        client_id: "test_client_id".to_owned(),
        client_secret: "test_client_secret".to_owned(),
        redirect_uri: "test_redirect_uri".to_owned(),
    }
}

fn weak_delegate(delegate: &Rc<MockDelegate>) -> Weak<dyn Delegate> {
    let weak: Weak<MockDelegate> = Rc::downgrade(delegate);
    let weak_dyn: Weak<dyn Delegate> = weak;
    weak_dyn
}

fn new_client(env: &Rc<FakeEnvironment>) -> GaiaOAuthClient {
    GaiaOAuthClient::new(env.clone())
}

#[test]
fn network_failure() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    let response_code = 500;
    env.set_response_code(response_code);
    env.set_max_failure_count(4);
    let auth = new_client(&env);

    auth.get_tokens_from_auth_code(&client_info(), "auth_code", 2, weak_delegate(&delegate));
    env.flush();

    assert_eq!(delegate.calls(), vec![Call::NetworkError(response_code)]);
}

#[test]
fn network_failure_recover() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_response_code(500);
    env.set_max_failure_count(4);
    env.set_results(&dummy_get_tokens_result());
    let auth = new_client(&env);

    auth.get_tokens_from_auth_code(&client_info(), "auth_code", -1, weak_delegate(&delegate));
    env.flush();

    assert_eq!(
        delegate.calls(),
        vec![Call::GetTokens(
            TEST_REFRESH_TOKEN.to_owned(),
            TEST_ACCESS_TOKEN.to_owned(),
            TEST_EXPIRES_IN
        )]
    );
}

#[test]
fn network_failure_recover_backoff() {
    // Make sure long backoffs are exponential.
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_response_code(500);
    env.set_max_failure_count(21);
    env.set_results(&dummy_get_tokens_result());
    let start = env.clock.now_ticks();
    let auth = new_client(&env);

    auth.get_tokens_from_auth_code(&client_info(), "auth_code", -1, weak_delegate(&delegate));
    env.flush();

    // Default params are: 40% jitter, 700ms initial, 1.4 exponent, ignore first
    // 2 failures. So after 19 retries, delay is at least:
    //    0.6 * 700ms * 1.4^(19-2) ~ 128s
    // After 20:
    //    0.6 * 700ms * 1.4^(20-2) ~ 179s
    //
    // ... so the whole thing should take at least 307s
    assert_eq!(
        delegate.calls(),
        vec![Call::GetTokens(
            TEST_REFRESH_TOKEN.to_owned(),
            TEST_ACCESS_TOKEN.to_owned(),
            TEST_EXPIRES_IN
        )]
    );
    assert!(env.clock.now_ticks() - start >= TimeDelta::from_secs(307));
}

#[test]
fn oauth_failure() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_response_code(400);
    env.set_max_failure_count(-1);
    env.set_results(&dummy_get_tokens_result());
    let auth = new_client(&env);

    auth.get_tokens_from_auth_code(&client_info(), "auth_code", -1, weak_delegate(&delegate));
    env.flush();

    assert_eq!(delegate.calls(), vec![Call::OAuthError]);
}

#[test]
fn get_tokens_success() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_results(&dummy_get_tokens_result());
    let auth = new_client(&env);

    auth.get_tokens_from_auth_code(&client_info(), "auth_code", -1, weak_delegate(&delegate));
    env.flush();

    assert_eq!(
        delegate.calls(),
        vec![Call::GetTokens(
            TEST_REFRESH_TOKEN.to_owned(),
            TEST_ACCESS_TOKEN.to_owned(),
            TEST_EXPIRES_IN
        )]
    );
}

#[test]
fn get_tokens_after_network_failure() {
    let env = FakeEnvironment::new();
    let failure_delegate = Rc::new(MockDelegate::default());
    let success_delegate = Rc::new(MockDelegate::default());
    env.set_response_code(500);
    env.set_max_failure_count(4);
    env.set_results(&dummy_get_tokens_result());
    let auth = new_client(&env);

    auth.get_tokens_from_auth_code(
        &client_info(),
        "auth_code",
        2,
        weak_delegate(&failure_delegate),
    );
    env.flush();
    auth.get_tokens_from_auth_code(
        &client_info(),
        "auth_code",
        -1,
        weak_delegate(&success_delegate),
    );
    env.flush();

    assert_eq!(failure_delegate.calls(), vec![Call::NetworkError(500)]);
    assert_eq!(
        success_delegate.calls(),
        vec![Call::GetTokens(
            TEST_REFRESH_TOKEN.to_owned(),
            TEST_ACCESS_TOKEN.to_owned(),
            TEST_EXPIRES_IN
        )]
    );
}

#[test]
fn refresh_token_success() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_results(&dummy_refresh_token_result());
    env.set_complete_immediately(false);
    let auth = new_client(&env);

    auth.refresh_token(
        &client_info(),
        "refresh_token",
        &[],
        -1,
        weak_delegate(&delegate),
    );
    assert!(!env.upload_data().contains("scope"));
    env.finish();
    env.flush();

    assert_eq!(
        delegate.calls(),
        vec![Call::RefreshToken(
            TEST_ACCESS_TOKEN.to_owned(),
            TEST_EXPIRES_IN
        )]
    );
}

#[test]
fn refresh_token_downscoping_success() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_results(&dummy_refresh_token_result());
    env.set_complete_immediately(false);
    let auth = new_client(&env);

    auth.refresh_token(
        &client_info(),
        "refresh_token",
        &["scope4test".to_owned()],
        -1,
        weak_delegate(&delegate),
    );
    assert!(env.upload_data().contains("&scope=scope4test"));
    env.finish();
    env.flush();

    assert_eq!(
        delegate.calls(),
        vec![Call::RefreshToken(
            TEST_ACCESS_TOKEN.to_owned(),
            TEST_EXPIRES_IN
        )]
    );
}

#[test]
fn get_user_email() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_results(&dummy_user_info_result());
    let auth = new_client(&env);

    auth.get_user_email("access_token", 1, weak_delegate(&delegate));
    env.flush();

    assert_eq!(
        delegate.calls(),
        vec![Call::UserEmail(TEST_USER_EMAIL.to_owned())]
    );
}

#[test]
fn get_user_id() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_results(&dummy_user_id_result());
    let auth = new_client(&env);

    auth.get_user_id("access_token", 1, weak_delegate(&delegate));
    env.flush();

    assert_eq!(
        delegate.calls(),
        vec![Call::UserId(TEST_USER_ID.to_owned())]
    );
}

#[test]
fn get_user_info() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_results(DUMMY_FULL_USER_INFO_RESULT);
    let auth = new_client(&env);

    auth.get_user_info("access_token", 1, weak_delegate(&delegate));
    env.flush();

    assert_eq!(
        delegate.calls(),
        vec![Call::UserInfo(parse_dict(DUMMY_FULL_USER_INFO_RESULT))]
    );
}

#[test]
fn get_token_info() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    let token_info = dummy_token_info_result();
    env.set_results(&token_info);
    let auth = new_client(&env);

    auth.get_token_info("some_token", 1, weak_delegate(&delegate));
    env.flush();

    let calls = delegate.calls();
    assert_eq!(calls, vec![Call::TokenInfo(parse_dict(&token_info))]);
    let Call::TokenInfo(captured) = &calls[0] else {
        panic!("OnGetTokenInfoResponse is called");
    };
    assert_eq!(
        captured.get("issued_to").and_then(Value::as_str),
        Some("1234567890.apps.googleusercontent.com")
    );
}

#[test]
fn get_token_handle_info() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    let token_info = dummy_token_handle_info_result();
    env.set_results(&token_info);
    let auth = new_client(&env);

    auth.get_token_handle_info("some_handle", 1, weak_delegate(&delegate));
    env.flush();

    let calls = delegate.calls();
    assert_eq!(calls, vec![Call::TokenInfo(parse_dict(&token_info))]);
    let Call::TokenInfo(captured) = &calls[0] else {
        panic!("OnGetTokenInfoResponse is called");
    };
    assert_eq!(
        captured.get("audience").and_then(Value::as_str),
        Some("1234567890.apps.googleusercontent.com")
    );
}

#[test]
fn get_account_capabilities() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_results(DUMMY_ACCOUNT_CAPABILITIES_RESULT);
    env.set_complete_immediately(false);
    let auth = new_client(&env);

    auth.get_account_capabilities(
        "some_token",
        &["capability1", "capability2", "capability3"],
        1,
        weak_delegate(&delegate),
    );
    let url = env
        .waiting
        .borrow()
        .front()
        .map(|waiting| waiting.request.url.spec().to_vec());
    assert_eq!(
        url.as_deref(),
        Some(env.urls.account_capabilities_batch_get_url.spec())
    );
    let headers = env.request_headers();
    assert!(headers.contains(&("Authorization", "Bearer some_token".to_owned())));
    assert!(headers.contains(&("X-HTTP-Method-Override", "GET".to_owned())));
    assert_eq!(
        env.upload_data(),
        "names=capability1&names=capability2&names=capability3"
    );
    env.finish();
    env.flush();

    let calls = delegate.calls();
    assert_eq!(
        calls,
        vec![Call::AccountCapabilities(parse_dict(
            DUMMY_ACCOUNT_CAPABILITIES_RESULT
        ))]
    );
    let Call::AccountCapabilities(captured) = &calls[0] else {
        panic!("OnGetAccountCapabilitiesResponse is called");
    };
    let capabilities = captured
        .get("accountCapabilities")
        .and_then(Value::as_list)
        .expect("the capabilities are a list");
    assert_eq!(capabilities.len(), 2);
    let first = capabilities[0].as_dict().expect("a capability is a dict");
    assert_eq!(
        first.get("name").and_then(Value::as_str),
        Some("accountcapabilities/111")
    );
    assert_eq!(first.get("booleanValue"), Some(&Value::Bool(false)));
    let second = capabilities[1].as_dict().expect("a capability is a dict");
    assert_eq!(
        second.get("name").and_then(Value::as_str),
        Some("accountcapabilities/222")
    );
    assert_eq!(second.get("booleanValue"), Some(&Value::Bool(true)));
}

#[test]
fn get_account_capabilities_upload_data_one_capability_name() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_complete_immediately(false);
    let auth = new_client(&env);

    auth.get_account_capabilities("some_token", &["capability"], 1, weak_delegate(&delegate));

    assert_eq!(env.upload_data(), "names=capability");
}

#[test]
fn get_account_capabilities_upload_data_multiple_capability_names() {
    let env = FakeEnvironment::new();
    let delegate = Rc::new(MockDelegate::default());
    env.set_complete_immediately(false);
    let auth = new_client(&env);

    auth.get_account_capabilities(
        "some_token",
        &["capability1", "capability2", "capability3"],
        1,
        weak_delegate(&delegate),
    );

    assert_eq!(
        env.upload_data(),
        "names=capability1&names=capability2&names=capability3"
    );
}
