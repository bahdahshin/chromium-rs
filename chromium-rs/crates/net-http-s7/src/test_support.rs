// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers of the tests: `HttpAuthHandlerMock` from
//! `net/http/http_auth_handler_mock.h`, response headers, and a NetLog observer.

use std::sync::{Arc, Mutex};

use chromium_base::time::Time;
use http_util::http_util::assemble_raw_headers;
use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
use net_base_s4::auth::AuthCredentials;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_http_s4::http_request_info::HttpRequestInfo;
use net_log_s1::net_log::ThreadSafeObserver;
use net_log_s1::net_log_entry::NetLogEntry;
use net_ssl_s1::ssl_info::SSLInfo;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::http_auth::auth::{AuthorizationResult, Scheme};
use crate::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;
use crate::http_auth_handler::{HttpAuthHandler, HttpAuthHandlerState, IS_CONNECTION_BASED};

/// The auth code reads no dates and no MIME types.
struct NoDeps;

impl ResponseHeadersDeps for NoDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }
    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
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
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// `HeadersFromResponseText`.
pub fn headers_from_response_text(response: &str) -> HttpResponseHeaders {
    HttpResponseHeaders::new(&NoDeps, &assemble_raw_headers(response.as_bytes()))
}

pub fn scheme_host_port(url: &str) -> SchemeHostPort {
    SchemeHostPort::from_gurl(&url_parse_s1::Url::default(), &url_parse_s1::gurl(url))
}

/// `RecordingNetLogObserver`.
#[derive(Default)]
pub struct RecordingObserver {
    pub entries: Vec<NetLogEntry>,
}

impl RecordingObserver {
    pub fn shared() -> Arc<Mutex<Self>> {
        Arc::default()
    }
}

impl ThreadSafeObserver for RecordingObserver {
    fn on_add_entry(&mut self, entry: &NetLogEntry) {
        self.entries.push(entry.clone());
    }
}

/// `HttpAuthHandlerMock::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MockState {
    WaitForInit,
    WaitForChallenge,
    WaitForGenerateAuthToken,
    TokenPending,
    Done,
}

/// `HttpAuthHandlerMock`.
pub struct HttpAuthHandlerMock<'a> {
    pub state: MockState,
    pub connection_based: bool,
    pub generate_async: bool,
    pub generate_rv: i32,
    base: HttpAuthHandlerState<'a>,
}

impl HttpAuthHandlerMock<'_> {
    pub fn new(connection_based: bool) -> Self {
        Self {
            state: MockState::WaitForInit,
            connection_based,
            generate_async: false,
            generate_rv: OK,
            base: HttpAuthHandlerState::default(),
        }
    }

    fn token_generated(&mut self, auth_token: &mut String) {
        if self.generate_rv != OK {
            self.state = MockState::Done;
            return;
        }
        *auth_token = "auth_token".to_owned();
        self.state = if self.is_connection_based() {
            MockState::WaitForChallenge
        } else {
            MockState::WaitForGenerateAuthToken
        };
    }

    /// `OnGenerateAuthToken`, which the C++ posts as a task.
    pub fn on_generate_auth_token(&mut self, auth_token: &mut String) {
        assert!(self.generate_async);
        assert_eq!(self.state, MockState::TokenPending);
        self.token_generated(auth_token);
        self.on_generate_auth_token_complete(self.generate_rv);
    }
}

impl<'a> HttpAuthHandler<'a> for HttpAuthHandlerMock<'a> {
    fn state(&self) -> &HttpAuthHandlerState<'a> {
        &self.base
    }

    fn state_mut(&mut self) -> &mut HttpAuthHandlerState<'a> {
        &mut self.base
    }

    fn init(
        &mut self,
        _challenge: &mut HttpAuthChallengeTokenizer<'_>,
        _ssl_info: &SSLInfo,
        _network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        assert_eq!(self.state, MockState::WaitForInit);
        self.state = MockState::WaitForGenerateAuthToken;
        self.base.auth_scheme = Some(Scheme::Mock);
        self.base.score = 1;
        self.base.properties = if self.connection_based {
            IS_CONNECTION_BASED
        } else {
            0
        };
        true
    }

    fn generate_auth_token_impl(
        &mut self,
        _credentials: Option<&AuthCredentials>,
        _request: &HttpRequestInfo,
        auth_token: &mut String,
    ) -> i32 {
        assert_eq!(self.state, MockState::WaitForGenerateAuthToken);
        if self.generate_async {
            self.state = MockState::TokenPending;
            return ERR_IO_PENDING;
        }
        self.token_generated(auth_token);
        self.generate_rv
    }

    fn handle_another_challenge_impl(
        &mut self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
    ) -> AuthorizationResult {
        assert!(matches!(
            self.state,
            MockState::WaitForChallenge | MockState::WaitForGenerateAuthToken
        ));
        if !self.is_connection_based() || challenge.base64_param().is_empty() {
            self.state = MockState::Done;
            return AuthorizationResult::Reject;
        }
        if challenge.auth_scheme() != b"mock" {
            self.state = MockState::Done;
            return AuthorizationResult::Invalid;
        }
        self.state = MockState::WaitForGenerateAuthToken;
        AuthorizationResult::Accept
    }
}
