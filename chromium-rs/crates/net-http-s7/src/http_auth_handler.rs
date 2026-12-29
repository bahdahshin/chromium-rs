// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_handler.h` and `net/http/http_auth_handler.cc`.
//!
//! [`HttpAuthHandler`] is the interface of the schemes (Basic, Digest, NTLM and
//! Negotiate). Those schemes are not ported here. The state that the C++ base
//! class keeps is [`HttpAuthHandlerState`], which the implementations hold.
//! The template methods of the C++ class are the default methods of the trait.
//!
//! The handler keeps the [`NetLogWithSource`] of the request, so it has the
//! lifetime `'a` of that log.

use chromium_base::value::{Dict, Value};
use net_base_s2::net_error_list::ERR_IO_PENDING;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::auth::AuthCredentials;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s4::http_request_info::HttpRequestInfo;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_ssl_s1::ssl_info::SSLInfo;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::http_auth::auth::{self, AuthorizationResult, Scheme, Target};
use crate::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;

/// `HttpAuthHandler::ENCRYPTS_IDENTITY`: the scheme does not send the user name
/// and password in the clear.
pub const ENCRYPTS_IDENTITY: i32 = 1 << 0;
/// `HttpAuthHandler::IS_CONNECTION_BASED`: the scheme uses one handler for the
/// whole transaction, and does not support preemptive authentication.
pub const IS_CONNECTION_BASED: i32 = 1 << 1;

/// The state of an `HttpAuthHandler`: the protected members of the C++ base
/// class, and its NetLog.
pub struct HttpAuthHandlerState<'a> {
    /// `auth_scheme_`: the scheme. `None` (`AUTH_SCHEME_MAX` in C++) until the
    /// handler is initialized.
    pub auth_scheme: Option<Scheme>,
    /// `realm_`: the realm, encoded as UTF-8. Used by Basic and Digest.
    pub realm: String,
    /// `auth_challenge_`: the challenge that created the handler.
    pub auth_challenge: Vec<u8>,
    /// `scheme_host_port_`: the proxy or origin that issued the challenge.
    pub scheme_host_port: SchemeHostPort,
    /// `score_`: the rank of the challenge. Higher is better, and -1 is unset.
    pub score: i32,
    /// `target_`: whether the challenge is from a proxy or a server.
    pub target: Target,
    /// `properties_`: a bitmask of `ENCRYPTS_IDENTITY` and `IS_CONNECTION_BASED`.
    /// -1 until set.
    pub properties: i32,
    /// `net_log_`: the NetLog of the handler.
    pub net_log: NetLogWithSource<'a>,
    /// `callback_`: called when the token that is being generated is ready.
    pub(crate) callback: Option<CompletionOnceCallback>,
}

impl Default for HttpAuthHandlerState<'_> {
    /// The C++ default constructor of `HttpAuthHandler`.
    fn default() -> Self {
        Self {
            auth_scheme: None,
            realm: String::new(),
            auth_challenge: Vec::new(),
            scheme_host_port: SchemeHostPort::default(),
            score: -1,
            target: Target::None,
            properties: -1,
            net_log: NetLogWithSource::default(),
            callback: None,
        }
    }
}

/// `HttpAuthHandler`: the interface of the auth schemes. The borrowed getters
/// `realm()`, `challenge()` and `scheme_host_port()` are read through
/// [`HttpAuthHandler::state`], since a default method cannot prove that the
/// handler's lifetime outlives the borrow of `self`.
///
/// The implementations set the scheme in `init`.
pub trait HttpAuthHandler<'a> {
    /// The state of the handler.
    fn state(&self) -> &HttpAuthHandlerState<'a>;

    /// The state of the handler, for changing it.
    fn state_mut(&mut self) -> &mut HttpAuthHandlerState<'a>;

    /// `Init`: initializes the scheme-specific handler from the challenge. The
    /// implementation sets the scheme, realm, score and properties in the state.
    fn init(
        &mut self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
        ssl_info: &SSLInfo,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool;

    /// `GenerateAuthTokenImpl`: the scheme-specific token. `credentials` is
    /// `None` for the default credentials. The C++ gives it a callback that is
    /// bound to `OnGenerateAuthTokenComplete`. Here an implementation that
    /// returns `ERR_IO_PENDING` calls
    /// [`HttpAuthHandler::on_generate_auth_token_complete`] when it is done.
    fn generate_auth_token_impl(
        &mut self,
        credentials: Option<&AuthCredentials>,
        request: &HttpRequestInfo,
        auth_token: &mut String,
    ) -> i32;

    /// `HandleAnotherChallengeImpl`: the scheme-specific handling of a challenge.
    fn handle_another_challenge_impl(
        &mut self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
    ) -> AuthorizationResult;

    /// `InitFromChallenge`: initializes the handler. Returns whether it worked.
    fn init_from_challenge(
        &mut self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
        target: Target,
        ssl_info: &SSLInfo,
        network_anonymization_key: &NetworkAnonymizationKey,
        scheme_host_port: &SchemeHostPort,
        net_log: &NetLogWithSource<'a>,
    ) -> bool {
        {
            let state = self.state_mut();
            state.scheme_host_port = scheme_host_port.clone();
            state.target = target;
            state.score = -1;
            state.properties = -1;
            state.net_log = *net_log;
            state.auth_challenge = challenge.challenge_text().to_vec();
        }
        let log = self.state().net_log;
        log.begin_event(NetLogEventType::AuthHandlerInit);
        let ok = self.init(challenge, ssl_info, network_anonymization_key);
        log.end_event_with_params(NetLogEventType::AuthHandlerInit, || {
            let mut params = Dict::new();
            params.insert("succeeded".to_owned(), Value::Bool(ok));
            params.insert(
                "allows_default_credentials".to_owned(),
                Value::Bool(self.allows_default_credentials()),
            );
            params
        });
        // Init() is expected to set the scheme, realm, score, and properties.
        // The C++ DCHECKs on that are not ported.
        ok
    }

    /// `GenerateAuthToken`: generates the next token. If the result is
    /// `ERR_IO_PENDING`, `callback` is called with the final result later.
    /// Otherwise it is dropped, and the result is final.
    fn generate_auth_token(
        &mut self,
        credentials: Option<&AuthCredentials>,
        request: &HttpRequestInfo,
        callback: CompletionOnceCallback,
        auth_token: &mut String,
    ) -> i32 {
        self.state_mut().callback = Some(callback);
        let log = self.state().net_log;
        log.begin_event(NetLogEventType::AuthGenerateToken);
        let rv = self.generate_auth_token_impl(credentials, request, auth_token);
        if rv != ERR_IO_PENDING {
            self.finish_generate_auth_token(rv);
        }
        rv
    }

    /// `OnGenerateAuthTokenComplete`: an asynchronous token is ready, or failed.
    /// The end event is logged before the callback is called.
    fn on_generate_auth_token_complete(&mut self, rv: i32) {
        let callback = self.state_mut().callback.take();
        self.finish_generate_auth_token(rv);
        if let Some(callback) = callback {
            callback(rv);
        }
    }

    /// `FinishGenerateAuthToken`.
    fn finish_generate_auth_token(&mut self, rv: i32) {
        let state = self.state_mut();
        state
            .net_log
            .end_event_with_net_error_code(NetLogEventType::AuthGenerateToken, rv);
        state.callback = None;
    }

    /// `HandleAnotherChallenge`: handles a challenge after a 401 or 407. The
    /// result is logged.
    fn handle_another_challenge(
        &mut self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
    ) -> AuthorizationResult {
        let authorization_result = self.handle_another_challenge_impl(challenge);
        self.state()
            .net_log
            .add_event_with_params(NetLogEventType::AuthHandleChallenge, || {
                auth::net_log_authorization_result_params(
                    "authorization_result",
                    authorization_result,
                )
            });
        authorization_result
    }

    /// `NeedsIdentity`: true if the identity must be given to `generate_auth_token`.
    fn needs_identity(&self) -> bool {
        true
    }

    /// `AllowsDefaultCredentials`: true if the default credentials may be used
    /// for the origin of `init_from_challenge`. This is a single sign-on risk.
    fn allows_default_credentials(&self) -> bool {
        false
    }

    /// `AllowsExplicitCredentials`: true if credentials from the user can be used.
    fn allows_explicit_credentials(&self) -> bool {
        true
    }

    /// `auth_scheme()`. `None` if the handler is not initialized.
    fn auth_scheme(&self) -> Option<Scheme> {
        self.state().auth_scheme
    }

    /// `score()`: the rank of the challenge, for `choose_best_challenge`.
    fn score(&self) -> i32 {
        self.state().score
    }

    /// `target()`.
    fn target(&self) -> Target {
        self.state().target
    }

    /// `encrypts_identity()`.
    fn encrypts_identity(&self) -> bool {
        self.state().properties & ENCRYPTS_IDENTITY != 0
    }

    /// `is_connection_based()`.
    fn is_connection_based(&self) -> bool {
        self.state().properties & IS_CONNECTION_BASED != 0
    }

    /// `net_log()`: the NetLog of the handler.
    fn net_log(&self) -> NetLogWithSource<'a> {
        self.state().net_log
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
    use net_log_s1::net_log::NetLog;
    use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
    use net_log_s1::net_log_event_type::NetLogEventPhase;
    use net_log_s1::net_log_source_type::NetLogSourceType;

    use super::*;
    use crate::test_support::{scheme_host_port, HttpAuthHandlerMock, RecordingObserver};

    /// `HttpAuthHandlerTest.NetLog`.
    #[test]
    fn net_log() {
        for is_async in [true, false] {
            for target in [Target::Proxy, Target::Server] {
                let net_log = NetLog::new();
                let observer = RecordingObserver::shared();
                net_log.add_observer(observer.clone(), NetLogCaptureMode::Default);
                let mut tokenizer = HttpAuthChallengeTokenizer::new(b"Mock asdf");
                let mut handler = HttpAuthHandlerMock::new(true);
                assert!(handler.init_from_challenge(
                    &mut tokenizer,
                    target,
                    &SSLInfo::default(),
                    &NetworkAnonymizationKey::default(),
                    &scheme_host_port("http://www.example.com"),
                    &NetLogWithSource::make(Some(&net_log), NetLogSourceType::None),
                ));
                handler.generate_async = is_async;
                let called_with = Rc::new(Cell::new(None));
                let result = called_with.clone();
                let mut token = String::new();
                let rv = handler.generate_auth_token(
                    None,
                    &HttpRequestInfo::default(),
                    Box::new(move |rv| result.set(Some(rv))),
                    &mut token,
                );
                assert_eq!(rv, if is_async { ERR_IO_PENDING } else { OK });
                assert_eq!(called_with.get(), None);
                if is_async {
                    assert_eq!(token, "");
                    handler.on_generate_auth_token(&mut token);
                    assert_eq!(called_with.get(), Some(OK));
                }
                assert_eq!(token, "auth_token");
                handler.handle_another_challenge(&mut tokenizer);

                let entries: Vec<_> = observer
                    .lock()
                    .expect("no panic")
                    .entries
                    .iter()
                    .map(|entry| (entry.r#type, entry.phase))
                    .collect();
                assert_eq!(
                    entries,
                    [
                        (NetLogEventType::AuthHandlerInit, NetLogEventPhase::Begin),
                        (NetLogEventType::AuthHandlerInit, NetLogEventPhase::End),
                        (NetLogEventType::AuthGenerateToken, NetLogEventPhase::Begin),
                        (NetLogEventType::AuthGenerateToken, NetLogEventPhase::End),
                        (NetLogEventType::AuthHandleChallenge, NetLogEventPhase::None),
                    ]
                );
            }
        }
    }
}
