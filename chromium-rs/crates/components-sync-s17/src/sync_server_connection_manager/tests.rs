// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `sync_server_connection_manager_unittest.cc`.

use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_s1::base::features::SYNC_USE_PROPAGATED_ACCESS_TOKEN;
use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s4::clock::SystemClock;
use components_sync_s4::engine::net::http_post_provider::HttpPostProvider;
use components_sync_s7::engine::net::server_connection_manager::{
    HttpResponse, ServerConnectionCode,
};
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_TIMED_OUT};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use url_s2::gurl::GURL;

use super::{AbortHandle, PostProviderFactory, SyncServerConnectionManager};

/// `TestTimeouts::action_max_timeout()`. A blocking post that is not aborted
/// fails after this, as the C++ `TimedWait` does.
const ACTION_MAX_TIMEOUT: Duration = Duration::from_secs(30);

/// A delay before the abort in the tests, which the C++ calls `tiny_timeout`.
const TINY_TIMEOUT: Duration = Duration::from_millis(10);

/// A manual reset event: the `base::WaitableEvent` of the tests. It is also the
/// abort handle of the blocking provider, so it is `Send + Sync`.
#[derive(Default)]
struct Event {
    signalled: Mutex<bool>,
    changed: Condvar,
}

impl Event {
    fn signal(&self) {
        *self
            .signalled
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = true;
        self.changed.notify_all();
    }

    /// `TimedWait`: returns true if the event was signalled before `timeout`.
    fn timed_wait(&self, timeout: Duration) -> bool {
        let signalled = self
            .signalled
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (signalled, _) = self
            .changed
            .wait_timeout_while(signalled, timeout, |signalled| !*signalled)
            .unwrap_or_else(PoisonError::into_inner);
        *signalled
    }
}

impl AbortHandle for Event {
    fn abort(&self) {
        self.signal();
    }
}

/// `BlockingHttpPost`: waits until it is aborted, then fails with
/// `ERR_ABORTED`.
struct BlockingHttpPost {
    wait_for_abort: Arc<Event>,
}

impl HttpPostProvider for BlockingHttpPost {
    fn set_extra_request_headers(&mut self, _headers: &HttpRequestHeaders) {}

    fn set_url(&mut self, _url: &GURL) {}

    fn set_post_payload(&mut self, _content_type: &str, _content: &[u8]) {}

    fn make_synchronous_post(
        &mut self,
        net_error_code: &mut i32,
        _http_status_code: &mut i32,
    ) -> bool {
        self.wait_for_abort.timed_wait(ACTION_MAX_TIMEOUT);
        *net_error_code = ERR_ABORTED;
        false
    }

    fn get_response_content_length(&self) -> usize {
        0
    }

    fn get_response_content(&self) -> &[u8] {
        &[]
    }

    fn get_response_header_value(&self, _name: &str) -> String {
        String::new()
    }

    fn abort(&self) {
        self.wait_for_abort.signal();
    }
}

struct BlockingHttpPostFactory;

impl PostProviderFactory for BlockingHttpPostFactory {
    type Provider = BlockingHttpPost;

    fn create(&self) -> (BlockingHttpPost, Arc<dyn AbortHandle>) {
        let wait_for_abort = Arc::new(Event::default());
        let handle: Arc<dyn AbortHandle> = Arc::clone(&wait_for_abort) as _;
        (BlockingHttpPost { wait_for_abort }, handle)
    }
}

/// `FailingHttpPost`: fails at once with the given network error. It cannot be
/// aborted, so the abort handle does nothing.
struct FailingHttpPost {
    net_error_code: i32,
}

impl HttpPostProvider for FailingHttpPost {
    fn set_extra_request_headers(&mut self, _headers: &HttpRequestHeaders) {}

    fn set_url(&mut self, _url: &GURL) {}

    fn set_post_payload(&mut self, _content_type: &str, _content: &[u8]) {}

    fn make_synchronous_post(
        &mut self,
        net_error_code: &mut i32,
        _http_status_code: &mut i32,
    ) -> bool {
        *net_error_code = self.net_error_code;
        false
    }

    fn get_response_content_length(&self) -> usize {
        0
    }

    fn get_response_content(&self) -> &[u8] {
        &[]
    }

    fn get_response_header_value(&self, _name: &str) -> String {
        String::new()
    }

    fn abort(&self) {}
}

struct NoAbort;

impl AbortHandle for NoAbort {
    fn abort(&self) {}
}

struct FailingHttpPostFactory {
    net_error_code: i32,
}

impl PostProviderFactory for FailingHttpPostFactory {
    type Provider = FailingHttpPost;

    fn create(&self) -> (FailingHttpPost, Arc<dyn AbortHandle>) {
        (
            FailingHttpPost {
                net_error_code: self.net_error_code,
            },
            Arc::new(NoAbort),
        )
    }
}

/// `CreateValidAccessTokenInfo()`: a token that expires in an hour.
fn create_valid_access_token_info() -> AccessTokenInfo {
    AccessTokenInfo {
        token: "access_token".to_string(),
        expiration_time: SystemClock.now() + TimeDelta::from_hours(1),
        ..Default::default()
    }
}

/// `CreateExpiredAccessTokenInfo()`: a token that expired an hour ago.
fn create_expired_access_token_info() -> AccessTokenInfo {
    AccessTokenInfo {
        token: "access_token".to_string(),
        expiration_time: SystemClock.now() - TimeDelta::from_hours(1),
        ..Default::default()
    }
}

/// The fixture: the server with the feature of the test. `propagated` is the
/// `SyncServerConnectionManagerWithPropagatedTokenTest` fixture.
fn make_server<F: PostProviderFactory>(
    signal: &CancelationSignal,
    factory: F,
    propagated: bool,
) -> SyncServerConnectionManager<'_, F> {
    let mut features = FeatureList::default();
    features.set_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN, propagated);
    SyncServerConnectionManager::new_with_environment(
        url_parse_s1::gurl("https://server"),
        factory,
        signal,
        features,
        Rc::new(SystemClock),
        Histograms::default(),
    )
}

// The tests of `SyncServerConnectionManagerTest`: the cached access token.

#[test]
fn very_early_abort_post() {
    let signal = CancelationSignal::new();
    signal.signal();
    let mut server = make_server(&signal, BlockingHttpPostFactory, false);
    server.set_access_token_info(create_valid_access_token_info());

    let mut buffer_out = Vec::new();
    let http_response = server.post_buffer_with_cached_auth(b"", &mut buffer_out);
    assert_eq!(
        http_response.server_status,
        ServerConnectionCode::ConnectionUnavailable
    );
}

#[test]
fn early_abort_post() {
    let signal = CancelationSignal::new();
    let mut server = make_server(&signal, BlockingHttpPostFactory, false);
    server.set_access_token_info(create_valid_access_token_info());
    signal.signal();

    let mut buffer_out = Vec::new();
    let http_response = server.post_buffer_with_cached_auth(b"", &mut buffer_out);
    assert_eq!(
        http_response.server_status,
        ServerConnectionCode::ConnectionUnavailable
    );
}

#[test]
fn abort_post() {
    let signal = CancelationSignal::new();
    let mut server = make_server(&signal, BlockingHttpPostFactory, false);
    server.set_access_token_info(create_valid_access_token_info());

    let http_response = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(TINY_TIMEOUT);
            signal.signal();
        });
        let mut buffer_out = Vec::new();
        server.post_buffer_with_cached_auth(b"", &mut buffer_out)
    });
    assert_eq!(
        http_response.server_status,
        ServerConnectionCode::ConnectionUnavailable
    );
}

#[test]
fn fail_post_with_expired_credentials() {
    let signal = CancelationSignal::new();
    let mut server = make_server(&signal, BlockingHttpPostFactory, false);
    server.set_access_token_info(create_expired_access_token_info());

    let mut buffer_out = Vec::new();
    let http_response = server.post_buffer_with_cached_auth(b"", &mut buffer_out);
    assert_eq!(
        http_response.server_status,
        ServerConnectionCode::SyncAuthError
    );
}

#[test]
fn fail_post_with_timed_out() {
    let signal = CancelationSignal::new();
    let mut server = make_server(
        &signal,
        FailingHttpPostFactory {
            net_error_code: ERR_TIMED_OUT,
        },
        false,
    );
    server.set_access_token_info(create_valid_access_token_info());

    let mut buffer_out = Vec::new();
    let http_response = server.post_buffer_with_cached_auth(b"", &mut buffer_out);
    assert_eq!(
        http_response.server_status,
        ServerConnectionCode::ConnectionUnavailable
    );
}

// The tests of `SyncServerConnectionManagerWithPropagatedTokenTest`: the token
// is passed with each request.

#[test]
fn propagated_very_early_abort_post() {
    let signal = CancelationSignal::new();
    signal.signal();
    let mut server = make_server(&signal, BlockingHttpPostFactory, true);

    let mut buffer_out = Vec::new();
    let http_response = server.post_buffer_with_access_token(
        b"",
        &mut buffer_out,
        &create_valid_access_token_info(),
    );
    assert_eq!(
        http_response.server_status,
        ServerConnectionCode::ConnectionUnavailable
    );
}

#[test]
fn propagated_early_abort_post() {
    let signal = CancelationSignal::new();
    let mut server = make_server(&signal, BlockingHttpPostFactory, true);
    signal.signal();

    let mut buffer_out = Vec::new();
    let http_response = server.post_buffer_with_access_token(
        b"",
        &mut buffer_out,
        &create_valid_access_token_info(),
    );
    assert_eq!(
        http_response.server_status,
        ServerConnectionCode::ConnectionUnavailable
    );
}

#[test]
fn propagated_abort_post() {
    let signal = CancelationSignal::new();
    let mut server = make_server(&signal, BlockingHttpPostFactory, true);

    let http_response: HttpResponse = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(TINY_TIMEOUT);
            signal.signal();
        });
        let mut buffer_out = Vec::new();
        server.post_buffer_with_access_token(
            b"",
            &mut buffer_out,
            &create_valid_access_token_info(),
        )
    });
    assert_eq!(
        http_response.server_status,
        ServerConnectionCode::ConnectionUnavailable
    );
}

#[test]
fn propagated_fail_post_with_timed_out() {
    let signal = CancelationSignal::new();
    let mut server = make_server(
        &signal,
        FailingHttpPostFactory {
            net_error_code: ERR_TIMED_OUT,
        },
        true,
    );

    let mut buffer_out = Vec::new();
    let http_response = server.post_buffer_with_access_token(
        b"",
        &mut buffer_out,
        &create_valid_access_token_info(),
    );
    assert_eq!(
        http_response.server_status,
        ServerConnectionCode::ConnectionUnavailable
    );
}

#[test]
fn propagated_fail_post_with_expired_credentials() {
    let signal = CancelationSignal::new();
    let mut server = make_server(
        &signal,
        FailingHttpPostFactory {
            net_error_code: ERR_TIMED_OUT,
        },
        true,
    );

    let mut buffer_out = Vec::new();
    let http_response = server.post_buffer_with_access_token(
        b"",
        &mut buffer_out,
        &create_expired_access_token_info(),
    );
    assert_eq!(
        http_response.server_status,
        ServerConnectionCode::SyncAuthError
    );
}

// `set_access_token_info` keeps the base class's copy of the token in step with
// the copy that the posts use.

#[test]
fn set_access_token_info_stores_the_token_in_the_base_class() {
    let signal = CancelationSignal::new();
    let mut server = make_server(&signal, BlockingHttpPostFactory, false);
    assert!(server.set_access_token_info(create_valid_access_token_info()));
    assert!(std::ops::Deref::deref(&server).has_cached_access_token());
    assert!(server.has_cached_access_token());

    assert!(!server.set_access_token_info(create_expired_access_token_info()));
    assert!(!std::ops::Deref::deref(&server).has_cached_access_token());
    assert!(!server.has_cached_access_token());
}
