// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/proto_stream/oauth_stream_connection_delegate_unittest.cc`.
//!
//! The C++ inner delegate is a `StrictMock` of `MockStreamConnectionDelegate`.
//! Here [`ScriptedInner`] plays the same role: each call must match the next
//! expectation of its [`Script`], and a call without one fails the test.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_stream_transport_s1::stream_connection_delegate::{
    DefaultStreamConnectionDelegate, PrepareRequestCallback, StreamConnectionDelegate,
    StreamUploadBody,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s6::resource_request::ResourceRequest;

use crate::oauth_stream_connection_delegate::{
    OAuthStreamConnectionDelegate, DEFAULT_TOKEN_FETCH_LATENCY_HISTOGRAM,
};
use crate::test_support::FakeIdentity;

const TEST_CONSUMER_ID: OAuthConsumerId = OAuthConsumerId::FeedNetwork;
const INNER_HEADER: &[u8] = b"X-Inner-Decorated";
const LATENCY_HISTOGRAM: &str = "StreamTransport.OAuth.TokenFetchLatency";

/// One call that the inner delegate expects, with what it does.
enum Expect {
    OnMessageDispatched(Vec<u8>),
    OnConnectionEstablished,
    PrepareRequest(Box<dyn FnOnce(Box<ResourceRequest>, PrepareRequestCallback)>),
    ShouldRetryOnHttpFailure(i32, bool),
    GetConnectionRequestBody(Option<StreamUploadBody>),
}

/// The expectations of an inner delegate, in order.
#[derive(Clone, Default)]
struct Script(Rc<RefCell<VecDeque<Expect>>>);

impl Script {
    fn expect(&self, expectation: Expect) {
        self.0.borrow_mut().push_back(expectation);
    }

    /// Takes the next expectation. A call with none is a failure.
    fn next(&self, call: &str) -> Expect {
        match self.0.borrow_mut().pop_front() {
            Some(expectation) => expectation,
            None => panic!("unexpected call to the inner delegate: {call}"),
        }
    }

    /// Checks that every expectation was met.
    fn verify(&self) {
        assert!(self.0.borrow().is_empty(), "expected calls were not made");
    }
}

/// The inner delegate of the tests: a `StrictMock` that follows its script.
struct ScriptedInner(Script);

impl StreamConnectionDelegate for ScriptedInner {
    fn on_message_dispatched(&mut self, message: &[u8]) {
        match self.0.next("OnMessageDispatched") {
            Expect::OnMessageDispatched(expected) => assert_eq!(expected, message),
            _ => panic!("OnMessageDispatched was not expected"),
        }
    }

    fn on_connection_established(&mut self) {
        match self.0.next("OnConnectionEstablished") {
            Expect::OnConnectionEstablished => {}
            _ => panic!("OnConnectionEstablished was not expected"),
        }
    }

    fn prepare_request(&mut self, request: Box<ResourceRequest>, callback: PrepareRequestCallback) {
        match self.0.next("PrepareRequest") {
            Expect::PrepareRequest(action) => action(request, callback),
            _ => panic!("PrepareRequest was not expected"),
        }
    }

    fn should_retry_on_http_failure(&self, response_code: i32) -> bool {
        match self.0.next("ShouldRetryOnHttpFailure") {
            Expect::ShouldRetryOnHttpFailure(expected, answer) => {
                assert_eq!(expected, response_code);
                answer
            }
            _ => panic!("ShouldRetryOnHttpFailure was not expected"),
        }
    }

    fn get_connection_request_body(&self) -> Option<StreamUploadBody> {
        match self.0.next("GetConnectionRequestBody") {
            Expect::GetConnectionRequestBody(body) => body,
            _ => panic!("GetConnectionRequestBody was not expected"),
        }
    }
}

/// The callback of one `PrepareRequest()`, and the request that it received.
#[derive(Clone, Default)]
struct RequestSlot(Rc<RefCell<Option<Option<Box<ResourceRequest>>>>>);

impl RequestSlot {
    fn callback(&self) -> PrepareRequestCallback {
        let slot = self.clone();
        Box::new(move |request| *slot.0.borrow_mut() = Some(request))
    }

    /// The prepared request, or `None` when the attempt was aborted.
    fn take(&self) -> Option<Box<ResourceRequest>> {
        self.0.borrow_mut().take().flatten()
    }
}

struct Fixture {
    task_queue: Rc<TaskQueue>,
    histograms: Histograms,
    identity: Rc<FakeIdentity>,
}

impl Fixture {
    /// The identity of the tests does not issue tokens by itself: each test
    /// answers the token request, as `WaitForAccessTokenRequest...` does in C++.
    fn new() -> Self {
        let task_queue = Rc::new(TaskQueue::default());
        let identity = Rc::new(FakeIdentity::new(Rc::clone(&task_queue)));
        Self {
            task_queue,
            histograms: Histograms::default(),
            identity,
        }
    }

    fn delegate(
        &self,
        inner: Box<dyn StreamConnectionDelegate>,
    ) -> OAuthStreamConnectionDelegate<FakeIdentity> {
        OAuthStreamConnectionDelegate::new(
            inner,
            Rc::clone(&self.identity),
            TEST_CONSUMER_ID,
            DEFAULT_TOKEN_FETCH_LATENCY_HISTOGRAM.to_owned(),
            self.histograms.clone(),
            Rc::clone(&self.task_queue) as Rc<dyn Clock>,
        )
    }

    fn scripted_delegate(&self, script: &Script) -> OAuthStreamConnectionDelegate<FakeIdentity> {
        self.delegate(Box::new(ScriptedInner(script.clone())))
    }

    fn default_delegate(&self) -> OAuthStreamConnectionDelegate<FakeIdentity> {
        self.delegate(Box::new(DefaultStreamConnectionDelegate))
    }

    fn sign_in(&self, email: &str) -> CoreAccountId {
        self.identity.make_primary_account_available(email)
    }

    fn removed_token_count(&self) -> usize {
        self.identity.removed_token_accounts().len()
    }
}

/// Prepares one request, and returns its slot.
fn prepare(delegate: &mut OAuthStreamConnectionDelegate<FakeIdentity>) -> RequestSlot {
    let slot = RequestSlot::default();
    delegate.prepare_request(Box::new(ResourceRequest::default()), slot.callback());
    slot
}

fn authorization(request: &ResourceRequest) -> Option<Vec<u8>> {
    request.headers.get_header(b"Authorization")
}

#[test]
fn attaches_bearer_token_and_forwards_inner() {
    let f = Fixture::new();
    f.sign_in("user@gmail.com");
    let script = Script::default();
    script.expect(Expect::OnMessageDispatched(b"message-payload".to_vec()));
    script.expect(Expect::PrepareRequest(Box::new(|mut request, callback| {
        assert!(request.headers.has_header(b"Authorization"));
        request.headers.set_header(INNER_HEADER, b"inner-was-here");
        callback(Some(request));
    })));
    let mut delegate = f.scripted_delegate(&script);

    // Dispatched messages reach the inner delegate through the decorator.
    delegate.on_message_dispatched(b"message-payload");

    // The inner delegate gets the request after the bearer token is attached,
    // and may decorate it.
    let slot = prepare(&mut delegate);
    f.identity.respond_with_token("access-token");

    let request = slot.take().expect("the request is prepared");
    assert_eq!(
        authorization(&request).as_deref(),
        Some(&b"Bearer access-token"[..])
    );
    assert_eq!(
        request.headers.get_header(INNER_HEADER).as_deref(),
        Some(&b"inner-was-here"[..])
    );
    script.verify();
}

#[test]
fn aborts_without_primary_account() {
    let f = Fixture::new();
    // The script is empty: an aborted attempt never reaches the inner delegate.
    let script = Script::default();
    let mut delegate = f.scripted_delegate(&script);

    // Immediate mode: with no signed-in account the attempt aborts at once.
    let slot = prepare(&mut delegate);
    assert!(slot.take().is_none());
    script.verify();
}

#[test]
fn aborts_on_token_error() {
    let f = Fixture::new();
    f.sign_in("user@gmail.com");
    let script = Script::default();
    let mut delegate = f.scripted_delegate(&script);

    let slot = prepare(&mut delegate);
    f.identity
        .respond_with_error(GoogleServiceAuthError::from_service_error(""));

    assert!(slot.take().is_none());
    script.verify();
}

#[test]
fn records_token_fetch_latency_on_success() {
    let f = Fixture::new();
    f.sign_in("user@gmail.com");
    let mut delegate = f.default_delegate();

    let slot = prepare(&mut delegate);
    // Time passes while the identity manager fetches the token.
    f.task_queue.fast_forward_by(TimeDelta::from_millis(250));
    f.identity.respond_with_token("access-token");

    assert!(slot.take().is_some());
    assert_eq!(f.histograms.samples(LATENCY_HISTOGRAM), vec![250]);
}

#[test]
fn does_not_record_token_fetch_latency_without_primary_account() {
    let f = Fixture::new();
    let mut delegate = f.default_delegate();

    let slot = prepare(&mut delegate);

    assert!(slot.take().is_none());
    assert_eq!(f.histograms.total(LATENCY_HISTOGRAM), 0);
}

#[test]
fn does_not_record_token_fetch_latency_on_token_error() {
    let f = Fixture::new();
    f.sign_in("user@gmail.com");
    let mut delegate = f.default_delegate();

    let slot = prepare(&mut delegate);
    f.identity
        .respond_with_error(GoogleServiceAuthError::from_service_error(""));

    assert!(slot.take().is_none());
    assert_eq!(f.histograms.total(LATENCY_HISTOGRAM), 0);
}

#[test]
fn retries_once_on_401_then_fails() {
    let f = Fixture::new();
    f.sign_in("user@gmail.com");
    let mut delegate = f.default_delegate();

    let slot = prepare(&mut delegate);
    f.identity.respond_with_token("stale-token");
    assert!(slot.take().is_some());

    // The first 401 invalidates the stale token, and a retry is requested.
    assert!(delegate.should_retry_on_http_failure(HttpStatusCode::HTTP_UNAUTHORIZED.0));
    // A second 401 in a row means the identity is really rejected.
    assert!(!delegate.should_retry_on_http_failure(HttpStatusCode::HTTP_UNAUTHORIZED.0));
}

#[test]
fn give_up_does_not_poison_next_session() {
    let f = Fixture::new();
    f.sign_in("user@gmail.com");
    let delegate = f.default_delegate();
    let unauthorized = HttpStatusCode::HTTP_UNAUTHORIZED.0;

    // The first session uses its budget: one retry, then a permanent failure.
    assert!(delegate.should_retry_on_http_failure(unauthorized));
    assert!(!delegate.should_retry_on_http_failure(unauthorized));

    // A new session starts over, and gets its retry again.
    assert!(delegate.should_retry_on_http_failure(unauthorized));
    assert!(!delegate.should_retry_on_http_failure(unauthorized));
}

#[test]
fn established_connection_resets_auth_retry() {
    let f = Fixture::new();
    f.sign_in("user@gmail.com");
    let script = Script::default();
    script.expect(Expect::OnConnectionEstablished);
    let mut delegate = f.scripted_delegate(&script);
    let unauthorized = HttpStatusCode::HTTP_UNAUTHORIZED.0;

    assert!(delegate.should_retry_on_http_failure(unauthorized));
    // The notification resets the streak, and reaches the inner delegate.
    delegate.on_connection_established();
    // So a later 401 gets a fresh retry.
    assert!(delegate.should_retry_on_http_failure(unauthorized));
    script.verify();
}

#[test]
fn forwards_non_401_failures_to_inner() {
    let f = Fixture::new();
    f.sign_in("user@gmail.com");
    let script = Script::default();
    script.expect(Expect::ShouldRetryOnHttpFailure(
        HttpStatusCode::HTTP_NOT_FOUND.0,
        true,
    ));
    script.expect(Expect::ShouldRetryOnHttpFailure(
        HttpStatusCode::HTTP_OK.0,
        false,
    ));
    let delegate = f.scripted_delegate(&script);

    // Non-401 failures are the inner delegate's decision, in both directions.
    assert!(delegate.should_retry_on_http_failure(HttpStatusCode::HTTP_NOT_FOUND.0));
    assert!(!delegate.should_retry_on_http_failure(HttpStatusCode::HTTP_OK.0));

    // A 401 is decided here: the script is empty, so the inner delegate is not
    // consulted.
    assert!(delegate.should_retry_on_http_failure(HttpStatusCode::HTTP_UNAUTHORIZED.0));
    script.verify();
}

#[test]
fn mints_fresh_token_after_401() {
    let f = Fixture::new();
    f.sign_in("user@gmail.com");
    let mut delegate = f.default_delegate();
    let unauthorized = HttpStatusCode::HTTP_UNAUTHORIZED.0;

    let first = prepare(&mut delegate);
    f.identity.respond_with_token("stale-token");
    assert!(first.take().is_some());
    assert!(delegate.should_retry_on_http_failure(unauthorized));

    // The rejected token was dropped from the cache.
    assert_eq!(f.removed_token_count(), 1);

    let second = prepare(&mut delegate);
    f.identity.respond_with_token("fresh-token");
    let request = second.take().expect("the retry is prepared");
    assert_eq!(
        authorization(&request).as_deref(),
        Some(&b"Bearer fresh-token"[..])
    );

    // The budget is one retry per session, even across the fresh token. A 401
    // against the fresh token is the permanent failure, and that token is
    // dropped from the cache too.
    assert!(!delegate.should_retry_on_http_failure(unauthorized));
    assert_eq!(f.removed_token_count(), 2);
}

#[test]
fn forwards_inner_connection_request_body() {
    let f = Fixture::new();
    let script = Script::default();
    script.expect(Expect::GetConnectionRequestBody(Some(StreamUploadBody {
        content: b"inner-watch-body".to_vec(),
        content_type: "application/x-protobuf".to_owned(),
    })));
    let delegate = f.scripted_delegate(&script);

    let body = delegate
        .get_connection_request_body()
        .expect("the inner body is forwarded");
    assert_eq!(body.content, b"inner-watch-body");
    assert_eq!(body.content_type, "application/x-protobuf");
    script.verify();
}

#[test]
fn invalidates_token_under_minting_account_after_primary_account_switch() {
    let f = Fixture::new();
    let first_account = f.sign_in("first@gmail.com");
    let mut delegate = f.default_delegate();

    let first = prepare(&mut delegate);
    f.identity.respond_with_token("first-account-token");
    assert!(first.take().is_some());

    // Switch the primary account before the 401 arrives for the first request.
    f.identity.clear_primary_account();
    let second_account = f.sign_in("second@gmail.com");
    assert_ne!(first_account, second_account);

    assert!(delegate.should_retry_on_http_failure(HttpStatusCode::HTTP_UNAUTHORIZED.0));
    assert_eq!(f.identity.removed_token_accounts(), vec![first_account]);
}
