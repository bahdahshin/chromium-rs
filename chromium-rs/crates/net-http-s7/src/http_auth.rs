// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth.h` and `net/http/http_auth.cc`.
//!
//! The header names are the constants of `HttpRequestHeaders` and
//! `HttpResponseHeaders`. The `HttpResponseHeaders` reads are taken through
//! [`ResponseHeaders`], which the caller implements.

use std::collections::BTreeSet;

use chromium_base::value::Dict;
use net_base_s4::auth::AuthCredentials;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::host_resolver::HostResolver;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_log_s1::net_log_values::net_log_params_with_string;
use net_ssl_s1::ssl_info::SSLInfo;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;
use crate::http_auth_handler::HttpAuthHandler;
use crate::http_auth_handler_factory::HttpAuthHandlerFactory;
use crate::http_auth_scheme::{
    BASIC_AUTH_SCHEME, DIGEST_AUTH_SCHEME, MOCK_AUTH_SCHEME, NEGOTIATE_AUTH_SCHEME,
    NTLM_AUTH_SCHEME, SPDY_PROXY_AUTH_SCHEME,
};

/// `HttpRequestHeaders::kAuthorization`.
pub const AUTHORIZATION: &str = "Authorization";
/// `HttpRequestHeaders::kProxyAuthorization`.
pub const PROXY_AUTHORIZATION: &str = "Proxy-Authorization";

/// `HttpAuth`: the static helpers of HTTP authentication. In C++ this is a
/// class with only static members, so it is a module here.
pub mod auth {
    use super::*;

    /// `HttpAuth::Target`. Authentication can be done to the proxy server, the
    /// origin server, or both.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum Target {
        /// `AUTH_NONE`.
        #[default]
        None = -1,
        /// `AUTH_PROXY`.
        Proxy = 0,
        /// `AUTH_SERVER`.
        Server = 1,
    }

    /// `AUTH_NUM_TARGETS`: the number of valid targets.
    pub const AUTH_NUM_TARGETS: usize = 2;

    impl Target {
        /// The index of a valid target, as the C++ uses `Target` as an array
        /// index. `None` for `AUTH_NONE`.
        pub fn index(self) -> Option<usize> {
            match self {
                Target::None => None,
                Target::Proxy => Some(0),
                Target::Server => Some(1),
            }
        }
    }

    /// `HttpAuth::AuthorizationResult`: what the 401 or 407 response says
    /// about the previous authorization attempt.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum AuthorizationResult {
        /// `AUTHORIZATION_RESULT_ACCEPT`: the attempt was accepted, although
        /// there may be more rounds of challenges.
        Accept,
        /// `AUTHORIZATION_RESULT_REJECT`: the attempt was rejected.
        Reject,
        /// `AUTHORIZATION_RESULT_STALE`: (Digest) the nonce is stale, but the
        /// attempt was otherwise valid.
        Stale,
        /// `AUTHORIZATION_RESULT_INVALID`: the challenge headers are poorly
        /// formed.
        Invalid,
        /// `AUTHORIZATION_RESULT_DIFFERENT_REALM`: rejected, and the realm of
        /// the new challenge is different.
        DifferentRealm,
    }

    /// `HttpAuth::IdentitySource`: where the identity came from.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub enum IdentitySource {
        /// `IDENT_SRC_NONE`: not initialized.
        #[default]
        None,
        /// `IDENT_SRC_PATH_LOOKUP`: from the auth cache, by a path lookup.
        PathLookup,
        /// `IDENT_SRC_URL`: from `http://<username>:<password>@host:port`.
        Url,
        /// `IDENT_SRC_REALM_LOOKUP`: from the auth cache, by a realm lookup.
        RealmLookup,
        /// `IDENT_SRC_EXTERNAL`: given by `RestartWithAuth`.
        External,
        /// `IDENT_SRC_DEFAULT_CREDENTIALS`: the default credentials of the
        /// computer.
        DefaultCredentials,
    }

    /// `HttpAuth::Scheme`. The values are used for UMA buckets, so add but do
    /// not remove or reuse them.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum Scheme {
        /// `AUTH_SCHEME_BASIC`.
        Basic = 0,
        /// `AUTH_SCHEME_DIGEST`.
        Digest,
        /// `AUTH_SCHEME_NTLM`.
        Ntlm,
        /// `AUTH_SCHEME_NEGOTIATE`.
        Negotiate,
        /// `AUTH_SCHEME_SPDYPROXY`. No longer used.
        SpdyProxy,
        /// `AUTH_SCHEME_MOCK`.
        Mock,
    }

    /// `AUTH_SCHEME_MAX`: the number of schemes.
    pub const AUTH_SCHEME_MAX: usize = 6;

    /// `HttpAuth::DelegationType`: whether Kerberos credentials may be delegated.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub enum DelegationType {
        /// `kNone`: no delegation.
        #[default]
        None,
        /// `kByKdcPolicy`: delegate if the KDC policy approves.
        ByKdcPolicy,
        /// `kUnconstrained`: unconstrained delegation.
        Unconstrained,
    }

    /// `HttpAuth::Identity`: the identity in use for authorization.
    #[derive(Clone, Debug)]
    pub struct Identity {
        pub source: IdentitySource,
        pub invalid: bool,
        pub credentials: AuthCredentials,
    }

    impl Default for Identity {
        /// `Identity::Identity()`: not initialized, and invalid.
        fn default() -> Self {
            Self {
                source: IdentitySource::None,
                invalid: true,
                credentials: AuthCredentials::new(),
            }
        }
    }

    /// `HttpAuth::GetChallengeHeaderName`: `Proxy-Authenticate` or
    /// `WWW-Authenticate`. `None` for `AUTH_NONE`, which is `NOTREACHED` in C++.
    pub fn get_challenge_header_name(target: Target) -> Option<&'static str> {
        match target {
            Target::Proxy => Some("Proxy-Authenticate"),
            Target::Server => Some("WWW-Authenticate"),
            Target::None => None,
        }
    }

    /// `HttpAuth::GetAuthorizationHeaderName`: `Proxy-Authorization` or
    /// `Authorization`. `None` for `AUTH_NONE`.
    pub fn get_authorization_header_name(target: Target) -> Option<&'static str> {
        match target {
            Target::Proxy => Some(PROXY_AUTHORIZATION),
            Target::Server => Some(AUTHORIZATION),
            Target::None => None,
        }
    }

    /// `HttpAuth::GetAuthTargetString`: `proxy` or `server`. `None` for `AUTH_NONE`.
    pub fn get_auth_target_string(target: Target) -> Option<&'static str> {
        match target {
            Target::Proxy => Some("proxy"),
            Target::Server => Some("server"),
            Target::None => None,
        }
    }

    /// `HttpAuth::SchemeToString`. The names are in the order of `Scheme`.
    pub fn scheme_to_string(scheme: Scheme) -> &'static str {
        match scheme {
            Scheme::Basic => BASIC_AUTH_SCHEME,
            Scheme::Digest => DIGEST_AUTH_SCHEME,
            Scheme::Ntlm => NTLM_AUTH_SCHEME,
            Scheme::Negotiate => NEGOTIATE_AUTH_SCHEME,
            Scheme::SpdyProxy => SPDY_PROXY_AUTH_SCHEME,
            Scheme::Mock => MOCK_AUTH_SCHEME,
        }
    }

    /// `HttpAuth::StringToScheme`. `None` for a name that is not a scheme,
    /// which the C++ `NOTREACHED`s.
    pub fn string_to_scheme(text: &str) -> Option<Scheme> {
        [
            Scheme::Basic,
            Scheme::Digest,
            Scheme::Ntlm,
            Scheme::Negotiate,
            Scheme::SpdyProxy,
            Scheme::Mock,
        ]
        .into_iter()
        .find(|scheme| scheme_to_string(*scheme) == text)
    }

    /// `HttpAuth::AuthorizationResultToString`.
    pub fn authorization_result_to_string(result: AuthorizationResult) -> &'static str {
        match result {
            AuthorizationResult::Accept => "accept",
            AuthorizationResult::Reject => "reject",
            AuthorizationResult::Stale => "stale",
            AuthorizationResult::Invalid => "invalid",
            AuthorizationResult::DifferentRealm => "different_realm",
        }
    }

    /// `HttpAuth::NetLogAuthorizationResultParams`.
    pub fn net_log_authorization_result_params(name: &str, result: AuthorizationResult) -> Dict {
        net_log_params_with_string(name, authorization_result_to_string(result))
    }

    /// `HttpAuth::ChooseBestChallenge`. Creates a handler for each challenge
    /// in `response_headers` and keeps the one with the highest score, which is
    /// the first of equal scores. Handlers of the `disabled_schemes` are left
    /// out. Returns `None` when no supported challenge is found.
    #[allow(clippy::too_many_arguments)]
    pub fn choose_best_challenge<'a>(
        http_auth_handler_factory: &dyn HttpAuthHandlerFactory<'a>,
        response_headers: &HttpResponseHeaders,
        ssl_info: &SSLInfo,
        network_anonymization_key: &NetworkAnonymizationKey,
        target: Target,
        scheme_host_port: &SchemeHostPort,
        disabled_schemes: &BTreeSet<Scheme>,
        net_log: &NetLogWithSource<'a>,
        host_resolver: Option<&dyn HostResolver>,
    ) -> Option<Box<dyn HttpAuthHandler<'a> + 'a>> {
        // Choose the challenge whose authentication handler gives the maximum score.
        let mut best: Option<Box<dyn HttpAuthHandler<'a> + 'a>> = None;
        let header_name = get_challenge_header_name(target)?;
        let mut iter = 0;
        while let Some(challenge) =
            response_headers.enumerate_header(Some(&mut iter), header_name.as_bytes())
        {
            // An error is the C++ `VLOG(1)`, which is not written, and the
            // challenge is skipped.
            let Ok(Some(cur)) = http_auth_handler_factory.create_auth_handler_from_string(
                challenge,
                target,
                ssl_info,
                network_anonymization_key,
                scheme_host_port,
                net_log,
                host_resolver,
            ) else {
                continue;
            };
            let better = best
                .as_ref()
                .is_none_or(|current| current.score() < cur.score());
            let disabled = cur
                .auth_scheme()
                .is_some_and(|scheme| disabled_schemes.contains(&scheme));
            if better && !disabled {
                best = Some(cur);
            }
        }
        best
    }

    /// `HttpAuth::HandleChallengeResponse`. Passes each challenge of the
    /// scheme of `handler` to the handler, and returns the first result that is
    /// not `Invalid`. The challenge that gave it is returned in `challenge_used`.
    /// Finding no challenge is a rejection.
    pub fn handle_challenge_response(
        handler: &mut dyn HttpAuthHandler<'_>,
        response_headers: &HttpResponseHeaders,
        target: Target,
        disabled_schemes: &BTreeSet<Scheme>,
        challenge_used: &mut Vec<u8>,
    ) -> AuthorizationResult {
        challenge_used.clear();
        // An uninitialized handler has no scheme, which is rejected.
        let Some(current_scheme) = handler.auth_scheme() else {
            return AuthorizationResult::Reject;
        };
        if disabled_schemes.contains(&current_scheme) {
            return AuthorizationResult::Reject;
        }
        let current_scheme_name = scheme_to_string(current_scheme);
        let Some(header_name) = get_challenge_header_name(target) else {
            return AuthorizationResult::Reject;
        };
        let mut iter = 0;
        while let Some(challenge) =
            response_headers.enumerate_header(Some(&mut iter), header_name.as_bytes())
        {
            let mut challenge_tokens = HttpAuthChallengeTokenizer::new(challenge);
            if challenge_tokens.auth_scheme() != current_scheme_name.as_bytes() {
                continue;
            }
            let authorization_result = handler.handle_another_challenge(&mut challenge_tokens);
            if authorization_result != AuthorizationResult::Invalid {
                *challenge_used = challenge.to_vec();
                return authorization_result;
            }
        }
        // Finding no matches is equivalent to rejection.
        AuthorizationResult::Reject
    }
}

#[cfg(test)]
mod tests {
    use net_base_s4::auth::AuthCredentials;
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_http_s4::http_request_info::HttpRequestInfo;
    use net_ssl_s1::ssl_info::SSLInfo;
    use url_s3::scheme_host_port::SchemeHostPort;

    use super::auth::*;
    use super::*;
    use crate::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;
    use crate::http_auth_handler::{HttpAuthHandler, HttpAuthHandlerState};
    use crate::http_auth_handler_factory::{CreateReason, CreateResult, HttpAuthHandlerFactory};
    use crate::http_auth_preferences::HttpAuthPreferences;
    use crate::test_support::{headers_from_response_text, HttpAuthHandlerMock};

    /// A handler whose score is the length of the scheme name, and whose
    /// `handle_another_challenge` returns `outcome`.
    struct FakeHandler<'a> {
        state: HttpAuthHandlerState<'a>,
        outcome: AuthorizationResult,
    }

    impl<'a> HttpAuthHandler<'a> for FakeHandler<'a> {
        fn state(&self) -> &HttpAuthHandlerState<'a> {
            &self.state
        }

        fn state_mut(&mut self) -> &mut HttpAuthHandlerState<'a> {
            &mut self.state
        }

        fn init(
            &mut self,
            challenge: &mut HttpAuthChallengeTokenizer<'_>,
            _ssl_info: &SSLInfo,
            _network_anonymization_key: &net_base_s4::network_anonymization_key::NetworkAnonymizationKey,
        ) -> bool {
            let scheme = challenge.auth_scheme();
            let Some(scheme_enum) = string_to_scheme(&String::from_utf8_lossy(scheme)) else {
                return false;
            };
            self.state.auth_scheme = Some(scheme_enum);
            self.state.score = scheme.len() as i32;
            self.state.properties = 0;
            true
        }

        fn generate_auth_token_impl(
            &mut self,
            _credentials: Option<&AuthCredentials>,
            _request: &HttpRequestInfo,
            auth_token: &mut String,
        ) -> i32 {
            auth_token.push_str("token");
            net_base_s2::net_error_list::OK
        }

        fn handle_another_challenge_impl(
            &mut self,
            _challenge: &mut HttpAuthChallengeTokenizer<'_>,
        ) -> AuthorizationResult {
            self.outcome
        }
    }

    /// Makes a `FakeHandler` for any challenge, through `init_from_challenge`.
    struct FakeFactory {
        outcome: AuthorizationResult,
        preferences: Option<std::rc::Rc<HttpAuthPreferences>>,
    }

    impl<'a> HttpAuthHandlerFactory<'a> for FakeFactory {
        fn http_auth_preferences(&self) -> Option<&std::rc::Rc<HttpAuthPreferences>> {
            self.preferences.as_ref()
        }

        fn set_http_auth_preferences(
            &mut self,
            http_auth_preferences: Option<std::rc::Rc<HttpAuthPreferences>>,
        ) {
            self.preferences = http_auth_preferences;
        }

        fn create_auth_handler(
            &self,
            challenge: &mut HttpAuthChallengeTokenizer<'_>,
            target: Target,
            ssl_info: &SSLInfo,
            network_anonymization_key: &net_base_s4::network_anonymization_key::NetworkAnonymizationKey,
            scheme_host_port: &SchemeHostPort,
            _create_reason: CreateReason,
            _digest_nonce_count: i32,
            net_log: &NetLogWithSource<'a>,
            _host_resolver: Option<&dyn HostResolver>,
        ) -> CreateResult<'a> {
            let mut handler = FakeHandler {
                state: HttpAuthHandlerState::default(),
                outcome: self.outcome,
            };
            if !handler.init_from_challenge(
                challenge,
                target,
                ssl_info,
                network_anonymization_key,
                scheme_host_port,
                net_log,
            ) {
                return Ok(None);
            }
            Ok(Some(Box::new(handler)))
        }
    }

    fn scheme_host_port() -> SchemeHostPort {
        let deps = url_parse_s1::Url::default();
        SchemeHostPort::from_gurl(&deps, &url_parse_s1::gurl("http://example.com/"))
    }

    #[test]
    fn scheme_names_round_trip() {
        for scheme in [
            Scheme::Basic,
            Scheme::Digest,
            Scheme::Ntlm,
            Scheme::Negotiate,
            Scheme::SpdyProxy,
            Scheme::Mock,
        ] {
            assert_eq!(string_to_scheme(scheme_to_string(scheme)), Some(scheme));
        }
        assert_eq!(scheme_to_string(Scheme::Basic), "basic");
        assert_eq!(string_to_scheme("bogus"), None);
    }

    #[test]
    fn target_names() {
        assert_eq!(
            get_challenge_header_name(Target::Proxy),
            Some("Proxy-Authenticate")
        );
        assert_eq!(
            get_challenge_header_name(Target::Server),
            Some("WWW-Authenticate")
        );
        assert_eq!(
            get_authorization_header_name(Target::Proxy),
            Some("Proxy-Authorization")
        );
        assert_eq!(
            get_authorization_header_name(Target::Server),
            Some("Authorization")
        );
        assert_eq!(get_auth_target_string(Target::Proxy), Some("proxy"));
        assert_eq!(get_auth_target_string(Target::Server), Some("server"));
        assert_eq!(get_challenge_header_name(Target::None), None);
        assert_eq!(get_auth_target_string(Target::None), None);
    }

    #[test]
    fn authorization_result_names() {
        assert_eq!(
            authorization_result_to_string(AuthorizationResult::DifferentRealm),
            "different_realm"
        );
        assert_eq!(
            authorization_result_to_string(AuthorizationResult::Accept),
            "accept"
        );
    }

    #[test]
    fn choose_best_challenge_takes_the_highest_score() {
        let headers = headers_from_response_text(concat!(
            "HTTP/1.1 401 Unauthorized\n",
            "WWW-Authenticate: Basic realm=\"a\"\n",
            "WWW-Authenticate: Digest realm=\"b\"\n"
        ));
        let factory = FakeFactory {
            outcome: AuthorizationResult::Accept,
            preferences: None,
        };
        let net_log = NetLogWithSource::default();
        let ssl_info = SSLInfo::default();
        let nak = net_base_s4::network_anonymization_key::NetworkAnonymizationKey::default();
        let best = choose_best_challenge(
            &factory,
            &headers,
            &ssl_info,
            &nak,
            Target::Server,
            &scheme_host_port(),
            &BTreeSet::new(),
            &net_log,
            None,
        );
        let best = best.expect("a challenge is supported");
        assert_eq!(best.auth_scheme(), Some(Scheme::Digest));
        assert_eq!(best.state().auth_challenge, b"Digest realm=\"b\"".to_vec());
    }

    #[test]
    fn choose_best_challenge_skips_disabled_schemes() {
        let headers = headers_from_response_text(concat!(
            "HTTP/1.1 401 Unauthorized\n",
            "WWW-Authenticate: Basic realm=\"a\"\n",
            "WWW-Authenticate: Digest realm=\"b\"\n"
        ));
        let factory = FakeFactory {
            outcome: AuthorizationResult::Accept,
            preferences: None,
        };
        let net_log = NetLogWithSource::default();
        let ssl_info = SSLInfo::default();
        let nak = net_base_s4::network_anonymization_key::NetworkAnonymizationKey::default();
        let disabled = BTreeSet::from([Scheme::Digest]);
        let best = choose_best_challenge(
            &factory,
            &headers,
            &ssl_info,
            &nak,
            Target::Server,
            &scheme_host_port(),
            &disabled,
            &net_log,
            None,
        );
        let best = best.expect("basic is still allowed");
        assert_eq!(best.auth_scheme(), Some(Scheme::Basic));
    }

    #[test]
    fn choose_best_challenge_without_supported_schemes_is_none() {
        let headers = headers_from_response_text(concat!(
            "HTTP/1.1 401 Unauthorized\n",
            "WWW-Authenticate: Bogus x=1\n"
        ));
        let factory = FakeFactory {
            outcome: AuthorizationResult::Accept,
            preferences: None,
        };
        let net_log = NetLogWithSource::default();
        let ssl_info = SSLInfo::default();
        let nak = net_base_s4::network_anonymization_key::NetworkAnonymizationKey::default();
        let best = choose_best_challenge(
            &factory,
            &headers,
            &ssl_info,
            &nak,
            Target::Server,
            &scheme_host_port(),
            &BTreeSet::new(),
            &net_log,
            None,
        );
        assert!(best.is_none());
    }

    #[test]
    fn handle_challenge_response_returns_the_first_accepted_challenge() {
        let headers = headers_from_response_text(concat!(
            "HTTP/1.1 401 Unauthorized\n",
            "WWW-Authenticate: Basic realm=\"a\"\n"
        ));
        let mut handler = FakeHandler {
            state: HttpAuthHandlerState {
                auth_scheme: Some(Scheme::Basic),
                ..HttpAuthHandlerState::default()
            },
            outcome: AuthorizationResult::Accept,
        };
        let mut used = Vec::new();
        let result = handle_challenge_response(
            &mut handler,
            &headers,
            Target::Server,
            &BTreeSet::new(),
            &mut used,
        );
        assert_eq!(result, AuthorizationResult::Accept);
        assert_eq!(used, b"Basic realm=\"a\"".to_vec());
    }

    #[test]
    fn handle_challenge_response_rejects_a_disabled_scheme() {
        let headers = headers_from_response_text(concat!(
            "HTTP/1.1 401 Unauthorized\n",
            "WWW-Authenticate: Basic realm=\"a\"\n"
        ));
        let mut handler = FakeHandler {
            state: HttpAuthHandlerState {
                auth_scheme: Some(Scheme::Basic),
                ..HttpAuthHandlerState::default()
            },
            outcome: AuthorizationResult::Accept,
        };
        let mut used = vec![1, 2, 3];
        let disabled = BTreeSet::from([Scheme::Basic]);
        let result =
            handle_challenge_response(&mut handler, &headers, Target::Server, &disabled, &mut used);
        assert_eq!(result, AuthorizationResult::Reject);
        assert!(used.is_empty());
    }

    #[test]
    fn handle_challenge_response_without_a_matching_challenge_rejects() {
        let headers = headers_from_response_text(concat!(
            "HTTP/1.1 401 Unauthorized\n",
            "WWW-Authenticate: Digest realm=\"a\"\n"
        ));
        let mut handler = FakeHandler {
            state: HttpAuthHandlerState {
                auth_scheme: Some(Scheme::Basic),
                ..HttpAuthHandlerState::default()
            },
            outcome: AuthorizationResult::Accept,
        };
        let mut used = Vec::new();
        let result = handle_challenge_response(
            &mut handler,
            &headers,
            Target::Server,
            &BTreeSet::new(),
            &mut used,
        );
        assert_eq!(result, AuthorizationResult::Reject);
    }

    /// The cases of `HttpAuthTest.ChooseBestChallenge` with simple handlers.
    #[test]
    fn choose_best_challenge_cases() {
        let tests = [
            (
                concat!(
                    "Y: Digest realm=\"X\", nonce=\"aaaaaaaaaa\"\n",
                    "www-authenticate: Basic realm=\"BasicRealm\"\n"
                ),
                Some(Scheme::Basic),
            ),
            (
                concat!(
                    "Y: Digest realm=\"FooBar\", nonce=\"aaaaaaaaaa\"\n",
                    "www-authenticate: Fake realm=\"FooBar\"\n"
                ),
                None,
            ),
            (
                concat!(
                    "www-authenticate: Basic realm=\"FooBar\"\n",
                    "www-authenticate: Fake realm=\"FooBar\"\n",
                    "www-authenticate: nonce=\"aaaaaaaaaa\"\n",
                    "www-authenticate: Digest realm=\"DigestRealm\", nonce=\"aaaaaaaaaa\"\n"
                ),
                Some(Scheme::Digest),
            ),
            (
                concat!(
                    "Y: Digest realm=\"X\", nonce=\"aaaaaaaaaa\"\n",
                    "www-authenticate:\n"
                ),
                None,
            ),
            (
                "WWW-Authenticate: Negotiate\nWWW-Authenticate: NTLM\n",
                Some(Scheme::Negotiate),
            ),
        ];
        let factory = FakeFactory {
            outcome: AuthorizationResult::Accept,
            preferences: None,
        };
        for (lines, expected) in tests {
            let best = choose_best_challenge(
                &factory,
                &headers_from_response_text(&format!("HTTP/1.1 401 Unauthorized\n{lines}")),
                &SSLInfo::default(),
                &Default::default(),
                Target::Server,
                &scheme_host_port(),
                &BTreeSet::new(),
                &NetLogWithSource::default(),
                None,
            );
            assert_eq!(best.and_then(|handler| handler.auth_scheme()), expected);
        }
    }

    /// `HttpAuthTest.HandleChallengeResponse`.
    #[test]
    fn handle_challenge_response_cases() {
        const MOCK: &str = "WWW-Authenticate: Mock token_here\n";
        const BASIC: &str = "WWW-Authenticate: Basic realm=\"happy\"\n";
        const EMPTY: &str = "WWW-Authenticate: \n";
        const TWO_MOCK: &str = "WWW-Authenticate: Mock token_a\nWWW-Authenticate: Mock token_b\n";
        let basic_and_mock = format!("{BASIC}{MOCK}");
        // The headers, whether they have a challenge of the scheme, and the
        // challenge used. A request based scheme rejects all of them.
        let cases = [
            (MOCK, true, "Mock token_here"),
            (BASIC, false, ""),
            ("", false, ""),
            (EMPTY, false, ""),
            (&basic_and_mock, true, "Mock token_here"),
            (TWO_MOCK, true, "Mock token_a"),
        ];
        for connection_based in [false, true] {
            for (lines, has_challenge, expected_used) in cases {
                let mut handler = HttpAuthHandlerMock::new(connection_based);
                assert!(handler.init_from_challenge(
                    &mut HttpAuthChallengeTokenizer::new(b"Basic"),
                    Target::Server,
                    &SSLInfo::default(),
                    &Default::default(),
                    &scheme_host_port(),
                    &NetLogWithSource::default(),
                ));
                let mut used = Vec::new();
                let result = handle_challenge_response(
                    &mut handler,
                    &headers_from_response_text(&format!("HTTP/1.1 401 Unauthorized\n{lines}")),
                    Target::Server,
                    &BTreeSet::new(),
                    &mut used,
                );
                let expected = if connection_based && has_challenge {
                    AuthorizationResult::Accept
                } else {
                    AuthorizationResult::Reject
                };
                assert_eq!(result, expected, "{connection_based} {lines}");
                assert_eq!(used, expected_used.as_bytes(), "{lines}");
            }
        }
    }
}
