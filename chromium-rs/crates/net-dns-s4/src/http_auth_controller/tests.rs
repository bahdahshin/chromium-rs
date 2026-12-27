// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `net/http/http_auth_controller_unittest.cc`, with the mock handler
//! and mock factory of `net/http/http_auth_handler_mock.{h,cc}`.
//!
//! All eight C++ tests are ported. The two certificates that four of them load
//! are in `certs.rs`.

mod certs;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use chromium_base::metrics::Histograms;
use chromium_base::value::Value;
use net_base_s2::net_error_list::{
    ERR_INVALID_AUTH_CREDENTIALS, ERR_INVALID_RESPONSE, ERR_IO_PENDING,
    ERR_MISSING_AUTH_CREDENTIALS, ERR_UNEXPECTED, ERR_UNEXPECTED_SECURITY_LIBRARY_STATUS, OK,
};
use net_base_s4::auth::AuthCredentials;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::host_resolver::HostResolver;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s1::http_request_headers::{HttpRequestHeaders, AUTHORIZATION};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s4::http_request_info::HttpRequestInfo;
use net_http_s7::http_auth::auth::{AuthorizationResult, Scheme, Target};
use net_http_s7::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;
use net_http_s7::http_auth_handler::{HttpAuthHandler, HttpAuthHandlerState, IS_CONNECTION_BASED};
use net_http_s7::http_auth_handler_factory::{CreateReason, CreateResult, HttpAuthHandlerFactory};
use net_http_s7::http_auth_preferences::HttpAuthPreferences;
use net_http_s8::http_auth_cache::HttpAuthCache;
use net_log_s1::net_log::{NetLog, SharedObserver, ThreadSafeObserver};
use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
use net_log_s1::net_log_entry::NetLogEntry;
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_ssl_s1::ssl_info::SSLInfo;
use url_parse_s1::Url;
use url_s3::scheme_host_port::SchemeHostPort;

use super::HttpAuthController;

/// `HandlerRunMode`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HandlerRunMode {
    Sync,
    Async,
}

/// `SchemeState`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SchemeState {
    Disabled,
    Enabled,
}

/// The settings of one mock handler, `HttpAuthHandlerMock` and its subclass in
/// the NoExplicitCredentialsAllowed test.
#[derive(Clone)]
struct MockSpec {
    connection_based: bool,
    allows_default_credentials: bool,
    allows_explicit_credentials: bool,
    generate_async: bool,
    generate_rv: i32,
    /// The subclass of the NoExplicitCredentialsAllowed test: its `Init` sets the
    /// credential flags, and its token check runs.
    subclass: Option<SubclassSpec>,
}

#[derive(Clone, Copy)]
struct SubclassSpec {
    expected_scheme: Scheme,
}

impl MockSpec {
    fn new(generate_async: bool, generate_rv: i32) -> Self {
        Self {
            connection_based: false,
            allows_default_credentials: false,
            allows_explicit_credentials: true,
            generate_async,
            generate_rv,
            subclass: None,
        }
    }
}

/// `HttpAuthHandlerMock`. The C++ state machine is kept only where the tests
/// check it.
struct MockHandler<'a> {
    base: HttpAuthHandlerState<'a>,
    spec: MockSpec,
    first_round: bool,
}

impl<'a> HttpAuthHandler<'a> for MockHandler<'a> {
    fn state(&self) -> &HttpAuthHandlerState<'a> {
        &self.base
    }

    fn state_mut(&mut self) -> &mut HttpAuthHandlerState<'a> {
        &mut self.base
    }

    fn init(
        &mut self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
        _ssl_info: &SSLInfo,
        _network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        self.base.auth_scheme = Some(Scheme::Mock);
        self.base.score = 1;
        self.base.properties = if self.spec.connection_based {
            IS_CONNECTION_BASED
        } else {
            0
        };
        // The subclass changes the flags after the base `Init`, as its
        // `set_connection_based(true)` does.
        if let Some(subclass) = self.spec.subclass {
            self.spec.allows_default_credentials = true;
            self.spec.allows_explicit_credentials = false;
            self.spec.connection_based = true;
            self.base.properties |= IS_CONNECTION_BASED;
            if challenge.auth_scheme() == b"basic" {
                self.base.auth_scheme = Some(Scheme::Basic);
                // Reduce the score, so that the scheme ranks below Mock.
                self.base.score -= 1;
                self.spec.allows_explicit_credentials = true;
            }
            assert_eq!(Some(subclass.expected_scheme), self.base.auth_scheme);
        }
        true
    }

    fn generate_auth_token_impl(
        &mut self,
        credentials: Option<&AuthCredentials>,
        _request: &HttpRequestInfo,
        auth_token: &mut String,
    ) -> i32 {
        self.first_round = false;
        let rv = if self.spec.generate_async {
            // The token is set now; the caller reads it after the completion.
            if self.spec.generate_rv == OK {
                *auth_token = "auth_token".to_owned();
            }
            ERR_IO_PENDING
        } else {
            if self.spec.generate_rv == OK {
                *auth_token = "auth_token".to_owned();
            }
            self.spec.generate_rv
        };
        if self.spec.subclass.is_some() {
            // EXPECT_TRUE(result != OK || !AllowsExplicitCredentials() ||
            //             !credentials->Empty())
            assert!(
                rv != OK
                    || !self.spec.allows_explicit_credentials
                    || credentials.is_some_and(|c| !c.is_empty())
            );
        }
        rv
    }

    fn handle_another_challenge_impl(
        &mut self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
    ) -> AuthorizationResult {
        if !self.is_connection_based() || challenge.base64_param().is_empty() {
            return AuthorizationResult::Reject;
        }
        if challenge.auth_scheme() != b"mock" {
            return AuthorizationResult::Invalid;
        }
        AuthorizationResult::Accept
    }

    fn needs_identity(&self) -> bool {
        self.first_round
    }

    fn allows_default_credentials(&self) -> bool {
        self.spec.allows_default_credentials
    }

    fn allows_explicit_credentials(&self) -> bool {
        self.spec.allows_explicit_credentials
    }
}

/// `HttpAuthHandlerMock::Factory`: one queue of handlers for each target.
struct MockFactory {
    handlers: RefCell<Vec<(Target, MockSpec)>>,
    do_init_from_challenge: bool,
}

impl MockFactory {
    fn new() -> Self {
        Self {
            handlers: RefCell::new(Vec::new()),
            do_init_from_challenge: false,
        }
    }

    fn add_mock_handler(&self, spec: MockSpec, target: Target) {
        self.handlers.borrow_mut().push((target, spec));
    }
}

impl<'a> HttpAuthHandlerFactory<'a> for MockFactory {
    fn http_auth_preferences(&self) -> Option<&Rc<HttpAuthPreferences>> {
        None
    }

    fn set_http_auth_preferences(
        &mut self,
        _http_auth_preferences: Option<Rc<HttpAuthPreferences>>,
    ) {
    }

    fn create_auth_handler(
        &self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
        target: Target,
        ssl_info: &SSLInfo,
        network_anonymization_key: &NetworkAnonymizationKey,
        scheme_host_port: &SchemeHostPort,
        _create_reason: CreateReason,
        _digest_nonce_count: i32,
        net_log: &NetLogWithSource<'a>,
        _host_resolver: Option<&dyn HostResolver>,
    ) -> CreateResult<'a> {
        // The first handler of the target is used, as in C++.
        let spec = {
            let mut handlers = self.handlers.borrow_mut();
            let Some(index) = handlers.iter().position(|(t, _)| *t == target) else {
                return Err(ERR_UNEXPECTED);
            };
            handlers.remove(index).1
        };
        let mut handler: Box<dyn HttpAuthHandler<'a> + 'a> = Box::new(MockHandler {
            base: HttpAuthHandlerState::default(),
            spec,
            first_round: true,
        });
        if self.do_init_from_challenge
            && !handler.init_from_challenge(
                challenge,
                target,
                ssl_info,
                network_anonymization_key,
                scheme_host_port,
                net_log,
            )
        {
            return Err(ERR_INVALID_RESPONSE);
        }
        Ok(Some(handler))
    }
}

/// `HeadersFromString`.
fn headers_from_string(text: &str) -> HttpResponseHeaders {
    headers::from_text(text)
}

mod headers {
    use http_util::http_util::assemble_raw_headers;
    use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};

    /// The auth code reads no dates and no MIME types.
    struct NoDeps;

    impl ResponseHeadersDeps for NoDeps {
        fn time_from_utc_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
            None
        }
        fn time_from_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
            None
        }
        fn parse_content_type(
            &self,
            _value: &[u8],
            _mime_type: &mut Vec<u8>,
            _charset: &mut Vec<u8>,
            _had_charset: &mut bool,
        ) {
        }
        fn cache_control_immutable_enabled(&self) -> bool {
            false
        }
        fn record_enumeration(
            &self,
            _histogram: &str,
            _sample: net_http_s1::http_status_code::HttpStatusCode,
            _boundary: net_http_s1::http_status_code::HttpStatusCode,
        ) {
        }
    }

    /// `HeadersFromString`: the headers of a raw response text.
    pub fn from_text(text: &str) -> HttpResponseHeaders {
        HttpResponseHeaders::new(&NoDeps, &assemble_raw_headers(text.as_bytes()))
    }
}

/// The URL functions, for GURL and the SchemeHostPort of the tests.
fn deps() -> Url<'static> {
    Url::default()
}

/// A recorder of NetLog entries, `RecordingNetLogObserver`.
#[derive(Default)]
struct RecordingObserver {
    entries: Vec<NetLogEntry>,
}

impl ThreadSafeObserver for RecordingObserver {
    fn on_add_entry(&mut self, entry: &NetLogEntry) {
        self.entries.push(entry.clone());
    }
}

/// `RunSingleRoundAuthTest`. Runs a controller with one mock handler, whose
/// token generation returns `handler_rv`. The controller returns
/// `expected_controller_rv`, once the handler is done if it runs asynchronously.
fn run_single_round_auth_test(
    run_mode: HandlerRunMode,
    handler_rv: i32,
    expected_controller_rv: i32,
    scheme_state: SchemeState,
    net_log: &NetLogWithSource<'_>,
) {
    let deps = deps();
    let mut cache = HttpAuthCache::new(false);
    let request = HttpRequestInfo {
        method: "GET".to_owned(),
        url: url_parse_s1::gurl("http://example.com"),
        ..HttpRequestInfo::default()
    };
    let headers = headers_from_string(
        "HTTP/1.1 407\r\n\
         Proxy-Authenticate: MOCK foo\r\n\
         \r\n",
    );
    let mut factory = MockFactory::new();
    factory.do_init_from_challenge = true;
    factory.add_mock_handler(
        MockSpec::new(run_mode == HandlerRunMode::Async, handler_rv),
        Target::Proxy,
    );
    let histograms = Histograms::default();
    let mut controller = HttpAuthController::new(
        &deps,
        Target::Proxy,
        url_parse_s1::gurl("http://example.com"),
        NetworkAnonymizationKey::default(),
        &factory,
        None,
        histograms,
    );
    let ssl_info = SSLInfo::default();
    assert_eq!(
        OK,
        controller.handle_auth_challenge(&mut cache, &headers, &ssl_info, false, false, net_log)
    );
    assert!(controller.have_auth_handler());
    controller.reset_auth(&mut cache, &AuthCredentials::new());
    assert!(controller.have_auth());

    let result = Rc::new(Cell::new(None));
    let callback_result = Rc::clone(&result);
    let callback = Box::new(move |rv| callback_result.set(Some(rv)));
    assert_eq!(
        if run_mode == HandlerRunMode::Async {
            ERR_IO_PENDING
        } else {
            expected_controller_rv
        },
        controller.maybe_generate_auth_token(
            &mut cache,
            &request,
            &ssl_info,
            Some(callback),
            net_log
        )
    );
    if run_mode == HandlerRunMode::Async {
        // The mock finishes the token, and the controller runs the callback.
        controller
            .handler
            .as_mut()
            .expect("the handler is there")
            .on_generate_auth_token_complete(handler_rv);
        assert!(controller.complete_generate_auth_token(&mut cache));
        assert_eq!(Some(expected_controller_rv), result.get());
    }
    assert_eq!(
        scheme_state == SchemeState::Disabled,
        controller.is_auth_scheme_disabled(Scheme::Mock)
    );
}

/// `HttpAuthControllerTest.PermanentErrors`.
#[test]
fn permanent_errors() {
    // A synchronous handler that returns a permanent error: the scheme is
    // disabled, and the controller reports OK, so the request is retried.
    run_single_round_auth_test(
        HandlerRunMode::Sync,
        ERR_UNEXPECTED_SECURITY_LIBRARY_STATUS,
        OK,
        SchemeState::Disabled,
        &NetLogWithSource::default(),
    );

    // An asynchronous handler that returns ERR_MISSING_AUTH_CREDENTIALS. The
    // scheme stays enabled, since the handler accepts explicit credentials.
    run_single_round_auth_test(
        HandlerRunMode::Async,
        ERR_MISSING_AUTH_CREDENTIALS,
        OK,
        SchemeState::Enabled,
        &NetLogWithSource::default(),
    );

    // A non-permanent error is reported unchanged.
    run_single_round_auth_test(
        HandlerRunMode::Async,
        ERR_UNEXPECTED,
        ERR_UNEXPECTED,
        SchemeState::Enabled,
        &NetLogWithSource::default(),
    );

    // ERR_INVALID_AUTH_CREDENTIALS is not propagated, and the scheme stays
    // enabled, so that other credentials can be tried.
    run_single_round_auth_test(
        HandlerRunMode::Async,
        ERR_INVALID_AUTH_CREDENTIALS,
        OK,
        SchemeState::Enabled,
        &NetLogWithSource::default(),
    );
}

/// `HttpAuthControllerTest.Logging`. The C++ test observes the global NetLog.
/// This one observes a NetLog of its own, so that other tests do not add
/// entries.
#[test]
fn logging() {
    let net_log = NetLog::new();
    let observer = Arc::new(Mutex::new(RecordingObserver::default()));
    let shared: SharedObserver = observer.clone();
    net_log.add_observer(shared, NetLogCaptureMode::Default);
    let caller = NetLogWithSource::make(Some(&net_log), NetLogSourceType::None);

    run_single_round_auth_test(HandlerRunMode::Sync, OK, OK, SchemeState::Enabled, &caller);

    let observer = observer.lock().expect("the observer is not poisoned");
    let entries = &observer.entries;
    assert!(entries.len() >= 2);
    let begin = entries.iter().position(|entry| {
        entry.r#type == NetLogEventType::AuthController
            && entry.phase == NetLogEventPhase::Begin
            && string_param(entry, "target").as_deref() == Some("proxy")
            && string_param(entry, "url").as_deref() == Some("http://example.com/")
    });
    let Some(begin) = begin else {
        panic!("no begin event of the controller with the target and the URL");
    };
    assert!(entries[begin + 1..].iter().any(|entry| {
        entry.r#type == NetLogEventType::AuthController && entry.phase == NetLogEventPhase::End
    }));
}

/// `HttpAuthControllerTest.NoExplicitCredentialsAllowed`.
#[test]
fn no_explicit_credentials_allowed() {
    let deps = deps();
    let net_log = NetLogWithSource::default();
    let mut cache = HttpAuthCache::new(false);
    let request = HttpRequestInfo {
        method: "GET".to_owned(),
        url: url_parse_s1::gurl("http://example.com"),
        ..HttpRequestInfo::default()
    };
    let mut request_headers = HttpRequestHeaders::new();
    let headers = headers_from_string(
        "HTTP/1.1 401\r\n\
         WWW-Authenticate: Mock\r\n\
         WWW-Authenticate: Basic\r\n\
         \r\n",
    );

    let mock = |expected_scheme: Scheme, generate_rv: i32| MockSpec {
        subclass: Some(SubclassSpec { expected_scheme }),
        ..MockSpec::new(false, generate_rv)
    };
    let mut factory = MockFactory::new();
    factory.add_mock_handler(mock(Scheme::Mock, OK), Target::Server);
    factory.add_mock_handler(mock(Scheme::Basic, ERR_UNEXPECTED), Target::Server);
    factory.add_mock_handler(mock(Scheme::Mock, ERR_UNEXPECTED), Target::Server);
    factory.add_mock_handler(mock(Scheme::Basic, ERR_UNEXPECTED), Target::Server);
    factory.add_mock_handler(mock(Scheme::Mock, ERR_UNEXPECTED), Target::Server);
    factory.add_mock_handler(mock(Scheme::Basic, OK), Target::Server);
    factory.do_init_from_challenge = true;

    let mut controller = HttpAuthController::new(
        &deps,
        Target::Server,
        url_parse_s1::gurl("http://example.com"),
        NetworkAnonymizationKey::default(),
        &factory,
        None,
        Histograms::default(),
    );
    let ssl_info = SSLInfo::default();
    assert_eq!(
        OK,
        controller.handle_auth_challenge(&mut cache, &headers, &ssl_info, false, false, &net_log)
    );
    assert!(controller.have_auth_handler());
    controller.reset_auth(&mut cache, &AuthCredentials::new());
    assert!(controller.have_auth());
    assert_eq!(
        OK,
        controller.maybe_generate_auth_token(&mut cache, &request, &ssl_info, None, &net_log)
    );
    controller.add_authorization_header(&mut request_headers);
    assert_eq!(
        OK,
        controller.handle_auth_challenge(&mut cache, &headers, &ssl_info, false, false, &net_log)
    );
    assert!(controller.have_auth_handler());
    controller.reset_auth(
        &mut cache,
        &AuthCredentials::from_parts(&utf16("Hello"), &[]),
    );
    assert!(controller.have_auth());
    assert!(controller.is_auth_scheme_disabled(Scheme::Mock));
    assert!(!controller.is_auth_scheme_disabled(Scheme::Basic));
    assert_eq!(
        OK,
        controller.maybe_generate_auth_token(&mut cache, &request, &ssl_info, None, &net_log)
    );
}

/// What the certificate tests have in common: the request, the headers of the
/// first and of a later round, the two certificates and the factory.
struct CertTest {
    net_log: NetLogWithSource<'static>,
    cache: HttpAuthCache,
    request: HttpRequestInfo,
    initial_headers: HttpResponseHeaders,
    ssl_info1: SSLInfo,
    ssl_info2: SSLInfo,
    factory: MockFactory,
}

impl CertTest {
    /// `handlers` mock handlers wait in the factory.
    fn new(handlers: usize, connection_based: bool) -> Self {
        let ssl_info = |der| SSLInfo {
            cert: Some(certs::import_cert(der)),
            ..SSLInfo::default()
        };
        let mut factory = MockFactory::new();
        factory.do_init_from_challenge = true;
        for _ in 0..handlers {
            let spec = MockSpec {
                connection_based,
                ..MockSpec::new(false, OK)
            };
            factory.add_mock_handler(spec, Target::Server);
        }
        Self {
            net_log: NetLogWithSource::default(),
            cache: HttpAuthCache::new(false),
            request: HttpRequestInfo {
                method: "GET".to_owned(),
                url: url_parse_s1::gurl("https://example.com"),
                ..HttpRequestInfo::default()
            },
            initial_headers: headers_from_string(
                "HTTP/1.1 401\r\n\
                 WWW-Authenticate: Mock\r\n\
                 \r\n",
            ),
            ssl_info1: ssl_info(certs::OK_CERT),
            ssl_info2: ssl_info(certs::WILDCARD),
            factory,
        }
    }

    /// Makes the controller, handles the first challenge over a connection with
    /// the first certificate, and sets the credentials.
    fn start<'a>(
        deps: &'a Url<'static>,
        factory: &'a MockFactory,
        cache: &mut HttpAuthCache,
        headers: &HttpResponseHeaders,
        ssl_info: &SSLInfo,
        net_log: &NetLogWithSource<'a>,
    ) -> HttpAuthController<'a, Url<'static>> {
        let mut controller = HttpAuthController::new(
            deps,
            Target::Server,
            url_parse_s1::gurl("https://example.com"),
            NetworkAnonymizationKey::default(),
            factory,
            None,
            Histograms::default(),
        );
        assert_eq!(
            OK,
            controller.handle_auth_challenge(cache, headers, ssl_info, false, false, net_log)
        );
        assert!(controller.have_auth_handler());
        controller.reset_auth(
            cache,
            &AuthCredentials::from_parts(&utf16("user"), &utf16("pass")),
        );
        assert!(controller.have_auth());
        controller
    }
}

/// A later round over a connection with the first or the second certificate.
/// Returns how many handlers still wait in the factory. A waiting handler is one
/// in the C++ state `WAIT_FOR_INIT`.
fn handlers_left_after_second_round(change_certificate: bool) -> usize {
    let deps = deps();
    let mut test = CertTest::new(2, true);
    // A later-round challenge with a token, as a scheme with several rounds
    // sends after the first token of the client.
    let continuation_headers = headers_from_string(
        "HTTP/1.1 401\r\n\
         WWW-Authenticate: Mock token\r\n\
         \r\n",
    );
    let mut controller = CertTest::start(
        &deps,
        &test.factory,
        &mut test.cache,
        &test.initial_headers,
        &test.ssl_info1,
        &test.net_log,
    );
    assert_eq!(
        OK,
        controller.maybe_generate_auth_token(
            &mut test.cache,
            &test.request,
            &test.ssl_info1,
            None,
            &test.net_log
        )
    );
    let ssl_info = if change_certificate {
        &test.ssl_info2
    } else {
        &test.ssl_info1
    };
    assert_eq!(
        OK,
        controller.handle_auth_challenge(
            &mut test.cache,
            &continuation_headers,
            ssl_info,
            false,
            false,
            &test.net_log
        )
    );
    assert!(controller.have_auth_handler());
    let left = test.factory.handlers.borrow().len();
    left
}

/// The two certificates differ, which the C++ tests assert first.
#[test]
fn the_certificates_differ() {
    let ok = certs::import_cert(certs::OK_CERT);
    let wildcard = certs::import_cert(certs::WILDCARD);
    assert!(!ok.equals_excluding_chain(wildcard.as_ref()));
}

/// `HttpAuthControllerTest.ConnectionBasedHandlerReusedWhenCertificateUnchanged`.
#[test]
fn connection_based_handler_reused_when_certificate_unchanged() {
    // The first handler goes on, and the second one is never used.
    assert_eq!(1, handlers_left_after_second_round(false));
}

/// `HttpAuthControllerTest.ConnectionBasedHandlerDroppedOnCertificateChange`.
#[test]
fn connection_based_handler_dropped_on_certificate_change() {
    // The first handler was dropped, and the second one took its place.
    assert_eq!(0, handlers_left_after_second_round(true));
}

/// `HttpAuthControllerTest.`
/// `ConnectionBasedHandlerDroppedOnCertificateChangeBeforeGenerate`.
#[test]
fn connection_based_handler_dropped_on_certificate_change_before_generate() {
    let deps = deps();
    let mut test = CertTest::new(1, true);
    let mut controller = CertTest::start(
        &deps,
        &test.factory,
        &mut test.cache,
        &test.initial_headers,
        &test.ssl_info1,
        &test.net_log,
    );
    // The new connection has another certificate, so the handler of the first
    // connection makes no token.
    assert_eq!(
        OK,
        controller.maybe_generate_auth_token(
            &mut test.cache,
            &test.request,
            &test.ssl_info2,
            None,
            &test.net_log
        )
    );
    assert!(!controller.have_auth_handler());
    assert!(!controller.have_auth());
}

/// `HttpAuthControllerTest.`
/// `NonConnectionBasedHandlerKeptOnCertificateChangeBeforeGenerate`.
#[test]
fn non_connection_based_handler_kept_on_certificate_change_before_generate() {
    let deps = deps();
    let mut test = CertTest::new(1, false);
    let mut controller = CertTest::start(
        &deps,
        &test.factory,
        &mut test.cache,
        &test.initial_headers,
        &test.ssl_info1,
        &test.net_log,
    );
    assert_eq!(
        OK,
        controller.maybe_generate_auth_token(
            &mut test.cache,
            &test.request,
            &test.ssl_info2,
            None,
            &test.net_log
        )
    );
    assert!(controller.have_auth_handler());
    assert!(controller.have_auth());
    let mut request_headers = HttpRequestHeaders::new();
    controller.add_authorization_header(&mut request_headers);
    assert!(request_headers.has_header(AUTHORIZATION));
}

/// `MatchesSchemeHostPort`: the controller matches the scheme, host and port of
/// its URL only.
#[test]
fn matches_scheme_host_port() {
    let deps = deps();
    let factory = MockFactory::new();
    let controller = HttpAuthController::new(
        &deps,
        Target::Proxy,
        url_parse_s1::gurl("http://proxy.example.com:8080/"),
        NetworkAnonymizationKey::default(),
        &factory,
        None,
        Histograms::default(),
    );
    let shp = |url: &str| SchemeHostPort::from_gurl(&deps, &url_parse_s1::gurl(url));

    // Exact match.
    assert!(controller.matches_scheme_host_port(&shp("http://proxy.example.com:8080")));
    // Different port.
    assert!(!controller.matches_scheme_host_port(&shp("http://proxy.example.com:80")));
    // Different host.
    assert!(!controller.matches_scheme_host_port(&shp("http://other.example.com:8080")));
    // Different scheme.
    assert!(!controller.matches_scheme_host_port(&shp("https://proxy.example.com:8080")));
}

/// A UTF-16 string, as the credentials take it.
fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// The string parameter `key` of `entry`, if it has one.
fn string_param(entry: &NetLogEntry, key: &str) -> Option<String> {
    match entry.params.get(key) {
        Some(Value::String(text)) => Some(text.clone()),
        _ => None,
    }
}
