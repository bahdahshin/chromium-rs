// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `net/http/http_auth_handler_basic.h` and
//! `net/http/http_auth_handler_basic.cc`: HTTP Basic authentication.
//!
//! The charset conversion of the realm (`ConvertToUtf8AndNormalize`, in
//! Latin-1) is the [`NetStringUtil`] trait. The factory gets it in
//! [`Factory::new`], and gives it to each handler it creates.

use std::rc::Rc;

use chromium_base::strings::base64_encode;
use net_base_s2::net_error_list::{ERR_INVALID_RESPONSE, ERR_UNSUPPORTED_AUTH_SCHEME, OK};

use net_base_s4::auth::AuthCredentials;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s6::net_string_util::{NetStringUtil, CHARSET_LATIN1};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s4::http_request_info::HttpRequestInfo;
use net_http_s7::http_auth::auth::{AuthorizationResult, Scheme, Target};
use net_http_s7::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;
use net_http_s7::http_auth_handler::{HttpAuthHandler, HttpAuthHandlerState};
use net_http_s7::http_auth_handler_factory::{CreateReason, CreateResult, HttpAuthHandlerFactory};
use net_http_s7::http_auth_preferences::HttpAuthPreferences;
use net_http_s7::http_auth_scheme::BASIC_AUTH_SCHEME;
use net_ssl_s1::ssl_info::SSLInfo;
use url_4::url_constants::HTTP_SCHEME;
use url_s3::scheme_host_port::SchemeHostPort;

/// `ParseRealm`: the realm of the challenge, in UTF-8. A missing realm is the
/// empty string, so `Basic realm=""` and `Basic` are the same. Returns false if
/// the realm cannot be converted, or if the parameters are invalid.
///
/// The over-the-wire realm is Latin-1. This is more generous than RFC 2617,
/// which requires a realm, for compatibility with embedded web servers that do
/// not send one.
fn parse_realm(
    string_util: &dyn NetStringUtil,
    tokenizer: &HttpAuthChallengeTokenizer<'_>,
    realm: &mut String,
) -> bool {
    realm.clear();
    let mut parameters = tokenizer.param_pairs();
    while parameters.get_next() {
        if !parameters.name().eq_ignore_ascii_case(b"realm") {
            continue;
        }
        if !string_util.convert_to_utf8_and_normalize(parameters.value(), CHARSET_LATIN1, realm) {
            return false;
        }
    }
    parameters.valid()
}

/// `net::HttpAuthHandlerBasic`.
pub struct HttpAuthHandlerBasic<'a> {
    state: HttpAuthHandlerState<'a>,
    string_util: Rc<dyn NetStringUtil>,
}

impl<'a> HttpAuthHandlerBasic<'a> {
    /// `HttpAuthHandlerBasic()`. The handler is initialized by
    /// [`HttpAuthHandler::init_from_challenge`].
    pub fn new(string_util: Rc<dyn NetStringUtil>) -> Self {
        Self {
            state: HttpAuthHandlerState::default(),
            string_util,
        }
    }

    /// `HttpAuthHandlerBasic::ParseChallenge`: false if the scheme is not Basic
    /// or the realm is invalid. The realm is then stored in the state.
    fn parse_challenge(&mut self, challenge: &HttpAuthChallengeTokenizer<'_>) -> bool {
        if challenge.auth_scheme() != BASIC_AUTH_SCHEME.as_bytes() {
            return false;
        }
        let mut realm = String::new();
        if !parse_realm(&*self.string_util, challenge, &mut realm) {
            return false;
        }
        self.state.realm = realm;
        true
    }
}

impl<'a> HttpAuthHandler<'a> for HttpAuthHandlerBasic<'a> {
    fn state(&self) -> &HttpAuthHandlerState<'a> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut HttpAuthHandlerState<'a> {
        &mut self.state
    }

    /// `HttpAuthHandlerBasic::Init`.
    fn init(
        &mut self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
        _ssl_info: &SSLInfo,
        _network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        self.state.auth_scheme = Some(Scheme::Basic);
        self.state.score = 1;
        self.state.properties = 0;
        self.parse_challenge(challenge)
    }

    /// `HttpAuthHandlerBasic::GenerateAuthTokenImpl`. The token is
    /// `Basic ` followed by the Base64 of `username:password` in UTF-8.
    ///
    /// # Panics
    ///
    /// If `credentials` is `None`. The C++ `DCHECK` also fails.
    fn generate_auth_token_impl(
        &mut self,
        credentials: Option<&AuthCredentials>,
        _request: &HttpRequestInfo,
        auth_token: &mut String,
    ) -> i32 {
        let credentials = credentials.expect("Basic auth needs credentials");
        // Firefox, Safari and Chromium all use UTF-8 encoding; IE uses
        // iso-8859-1. RFC7617 does not specify a default encoding, but UTF-8 is
        // the only allowed value for the optional charset parameter.
        let user_pass = format!(
            "{}:{}",
            String::from_utf16_lossy(credentials.username()),
            String::from_utf16_lossy(credentials.password())
        );
        *auth_token = format!("Basic {}", base64_encode(user_pass.as_bytes()));
        OK
    }

    /// `HttpAuthHandlerBasic::HandleAnotherChallengeImpl`. Basic is a single
    /// round, so a response is a rejection. A challenge for another realm is a
    /// realm change.
    fn handle_another_challenge_impl(
        &mut self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
    ) -> AuthorizationResult {
        let mut realm = String::new();
        if !parse_realm(&*self.string_util, challenge, &mut realm) {
            return AuthorizationResult::Invalid;
        }
        if self.state.realm != realm {
            AuthorizationResult::DifferentRealm
        } else {
            AuthorizationResult::Reject
        }
    }
}

/// `HttpAuthHandlerBasic::Factory`.
pub struct Factory {
    http_auth_preferences: Option<Rc<HttpAuthPreferences>>,
    string_util: Rc<dyn NetStringUtil>,
}

impl Factory {
    /// `Factory::Factory()`, with the string conversions that the handlers use.
    pub fn new(string_util: Rc<dyn NetStringUtil>) -> Self {
        Self {
            http_auth_preferences: None,
            string_util,
        }
    }
}

impl<'a> HttpAuthHandlerFactory<'a> for Factory {
    fn http_auth_preferences(&self) -> Option<&Rc<HttpAuthPreferences>> {
        self.http_auth_preferences.as_ref()
    }

    fn set_http_auth_preferences(
        &mut self,
        http_auth_preferences: Option<Rc<HttpAuthPreferences>>,
    ) {
        self.http_auth_preferences = http_auth_preferences;
    }

    /// `Factory::CreateAuthHandler`. Basic over plain HTTP is refused when the
    /// preferences disable it. A challenge that does not initialize the handler
    /// is `ERR_INVALID_RESPONSE`.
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
        _host_resolver: Option<&dyn net_dns_s1::host_resolver::HostResolver>,
    ) -> CreateResult<'a> {
        if let Some(preferences) = self.http_auth_preferences() {
            if !preferences.basic_over_http_enabled()
                && scheme_host_port.scheme() == HTTP_SCHEME.as_bytes()
            {
                return Err(ERR_UNSUPPORTED_AUTH_SCHEME);
            }
        }

        let mut handler = HttpAuthHandlerBasic::new(Rc::clone(&self.string_util));
        if !handler.init_from_challenge(
            challenge,
            target,
            ssl_info,
            network_anonymization_key,
            scheme_host_port,
            net_log,
        ) {
            return Err(ERR_INVALID_RESPONSE);
        }
        Ok(Some(Box::new(handler)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::ERR_UNSUPPORTED_AUTH_SCHEME;
    use net_base_s4::auth::AuthCredentials;
    use net_http_s7::http_auth::auth::AuthorizationResult;
    use third_party_api::icu::Idna;

    /// IDNA without any mapping: the host names of these tests are ASCII.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    /// Latin-1 to UTF-8. The NFC normalization that the C++ also does is the
    /// identity on Latin-1 text, so this is the whole conversion here.
    struct Latin1StringUtil;

    impl NetStringUtil for Latin1StringUtil {
        fn convert_to_utf8(&self, _text: &[u8], _charset: &str, _output: &mut String) -> bool {
            panic!("the Basic handler only converts the realm")
        }

        fn convert_to_utf8_and_normalize(
            &self,
            text: &[u8],
            charset: &str,
            output: &mut String,
        ) -> bool {
            assert_eq!(CHARSET_LATIN1, charset);
            output.clear();
            output.extend(text.iter().map(|byte| char::from(*byte)));
            true
        }

        fn convert_to_utf16(&self, _text: &[u8], _charset: &str, _output: &mut Vec<u16>) -> bool {
            panic!("the Basic handler does not convert to UTF-16")
        }

        fn convert_to_utf16_with_substitutions(
            &self,
            _text: &[u8],
            _charset: &str,
            _output: &mut Vec<u16>,
        ) -> bool {
            panic!("the Basic handler does not convert to UTF-16")
        }

        fn to_upper_using_locale(&self, _input: &[u16], _output: &mut Vec<u16>) -> bool {
            panic!("the Basic handler does not change case")
        }
    }

    fn factory() -> Factory {
        Factory::new(Rc::new(Latin1StringUtil))
    }

    fn scheme_host_port(url: &str) -> SchemeHostPort {
        let (scheme, rest) = url.split_once("://").expect("a URL with a scheme");
        let (host, port) = match rest.split_once(':') {
            Some((host, port)) => (host, port.parse().expect("a port")),
            None => (rest, if scheme == "https" { 443 } else { 80 }),
        };
        SchemeHostPort::new(&AsciiIdna, scheme.as_bytes(), host.as_bytes(), port)
    }

    /// `CreateAuthHandlerFromString` for a server challenge with no
    /// certificate.
    fn create<'a>(
        factory: &'a Factory,
        challenge: &[u8],
        scheme_host_port: &SchemeHostPort,
    ) -> CreateResult<'a> {
        factory.create_auth_handler_from_string(
            challenge,
            Target::Server,
            &SSLInfo::default(),
            &NetworkAnonymizationKey::default(),
            scheme_host_port,
            &NetLogWithSource::default(),
            None,
        )
    }

    fn handler_for<'a>(
        factory: &'a Factory,
        challenge: &[u8],
    ) -> Box<dyn HttpAuthHandler<'a> + 'a> {
        create(
            factory,
            challenge,
            &scheme_host_port("http://www.example.com"),
        )
        .expect("the challenge is accepted")
        .expect("a handler is made")
    }

    #[test]
    fn generate_auth_token() {
        // (username, password, expected credentials).
        let tests = [
            ("foo", "bar", "Basic Zm9vOmJhcg=="),
            // Empty username.
            ("", "foobar", "Basic OmZvb2Jhcg=="),
            // Empty password.
            ("anon", "", "Basic YW5vbjo="),
            // Empty username and empty password.
            ("", "", "Basic Og=="),
        ];
        let factory = factory();
        let mut basic = handler_for(&factory, b"Basic realm=\"Atlantis\"");
        for (username, password, expected_credentials) in tests {
            let username: Vec<u16> = username.encode_utf16().collect();
            let password: Vec<u16> = password.encode_utf16().collect();
            let credentials = AuthCredentials::from_parts(&username, &password);
            let mut auth_token = String::new();
            let rv = basic.generate_auth_token(
                Some(&credentials),
                &HttpRequestInfo::default(),
                Box::new(|_rv| {}),
                &mut auth_token,
            );
            assert_eq!(OK, rv);
            assert_eq!(expected_credentials, auth_token);
        }
    }

    #[test]
    fn handle_another_challenge() {
        let factory = factory();
        // The handler is initialized with this challenge. The first challenge
        // of the same realm is a rejection.
        let mut basic = handler_for(&factory, b"Basic realm=\"First\"");
        let tests: [(&[u8], AuthorizationResult); 4] = [
            // The same realm: a rejection.
            (b"Basic realm=\"First\"", AuthorizationResult::Reject),
            // A different realm.
            (
                b"Basic realm=\"Second\"",
                AuthorizationResult::DifferentRealm,
            ),
            // With more than one realm directive, the last one counts, so this
            // is the realm "First".
            (
                b"Basic realm=\"Second\",realm=\"First\"",
                AuthorizationResult::Reject,
            ),
            // This one is the realm "Second".
            (
                b"basic realm=\"First\",realm=\"Second\"",
                AuthorizationResult::DifferentRealm,
            ),
        ];
        for (challenge, expected) in tests {
            let mut tokenizer = HttpAuthChallengeTokenizer::new(challenge);
            assert_eq!(expected, basic.handle_another_challenge(&mut tokenizer));
        }
    }

    #[test]
    fn init_from_challenge() {
        // (challenge, expected result, expected realm). The realm is only
        // checked when the result is `Ok`.
        let tests: [(&[u8], Result<&str, i32>); 9] = [
            // No realm. RFC 2617 requires one, but this is allowed.
            (b"Basic", Ok("")),
            // Realm is the empty string.
            (b"Basic realm=\"\"", Ok("")),
            // Realm is valid.
            (b"Basic realm=\"test_realm\"", Ok("test_realm")),
            // The parser ignores tokens which are not known.
            (
                b"Basic realm=\"test_realm\",unknown_token=foobar",
                Ok("test_realm"),
            ),
            // The parser skips over tokens which are not known.
            (
                b"Basic unknown_token=foobar,realm=\"test_realm\"",
                Ok("test_realm"),
            ),
            // The parser fails when the first token is not "Basic".
            (b"Negotiate", Err(ERR_INVALID_RESPONSE)),
            // With more than one realm directive, the last one counts.
            (b"Basic realm=\"foo\",realm=\"bar\"", Ok("bar")),
            // An ISO-8859-1 character in the realm, which is converted to UTF-8.
            (b"Basic realm=\"foo-\xE5\"", Ok("foo-\u{e5}")),
            // A scheme that is not Basic. Not a case of the C++ test.
            (b"Digest realm=\"x\"", Err(ERR_INVALID_RESPONSE)),
        ];
        let factory = factory();
        let url = scheme_host_port("http://www.example.com");
        for (challenge, expected) in tests {
            match (create(&factory, challenge, &url), expected) {
                (Ok(Some(basic)), Ok(realm)) => assert_eq!(realm, basic.state().realm),
                (Err(rv), Err(expected_rv)) => assert_eq!(expected_rv, rv),
                (result, expected) => panic!(
                    "{challenge:?}: got {:?}, expected {expected:?}",
                    result.map(|handler| handler.is_some())
                ),
            }
        }
    }

    /// When Basic is set to forbid HTTP, a Basic handler for an HTTP origin is
    /// refused.
    #[test]
    fn basic_auth_requires_https() {
        let mut factory = factory();
        let mut preferences = HttpAuthPreferences::new();
        preferences.set_basic_over_http_enabled(false);
        factory.set_http_auth_preferences(Some(Rc::new(preferences)));
        let challenge = b"Basic realm=\"Atlantis\"";

        // HTTP is disallowed.
        let http = scheme_host_port("http://www.example.com");
        assert_eq!(
            Err(ERR_UNSUPPORTED_AUTH_SCHEME),
            create(&factory, challenge, &http).map(|handler| handler.is_some())
        );

        // HTTPS is allowed.
        let https = scheme_host_port("https://www.example.com");
        assert!(matches!(create(&factory, challenge, &https), Ok(Some(_))));
    }
}
