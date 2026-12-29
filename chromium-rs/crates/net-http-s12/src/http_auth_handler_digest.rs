// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_handler_digest.h` and
//! `net/http/http_auth_handler_digest.cc`: HTTP Digest authentication (RFC 7616).
//!
//! The hashes are not computed here. [`DigestPrimitives`] gives the MD5 and
//! SHA-256 hash states, which the caller supplies. The
//! random client nonce is taken from a [`SecureRandom`].
//!
//! The C++ `HttpAuthHandlerDigest::Factory` reads the global default for the
//! nonce generator. Here the factory takes the primitives and the random source
//! when it is made.

use std::rc::Rc;

use crypto_s1::primitives::HashState;
use crypto_s1::random::rand_bytes_as_array;
use net_base_s1::url_util::get_host_and_port;
use net_base_s2::net_error_list::{ERR_INVALID_AUTH_CREDENTIALS, ERR_INVALID_RESPONSE, OK};
use net_base_s4::auth::AuthCredentials;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::host_resolver::HostResolver;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s4::http_request_info::HttpRequestInfo;
use net_http_s7::http_auth::auth::{AuthorizationResult, Scheme, Target};
use net_http_s7::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;
use net_http_s7::http_auth_handler::{HttpAuthHandler, HttpAuthHandlerState, ENCRYPTS_IDENTITY};
use net_http_s7::http_auth_handler_factory::{CreateReason, CreateResult, HttpAuthHandlerFactory};
use net_http_s7::http_auth_preferences::HttpAuthPreferences;
use net_http_s7::http_auth_scheme::DIGEST_AUTH_SCHEME;
use net_ssl_s1::ssl_info::SSLInfo;
use third_party_api::crypto::SecureRandom;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

use http_util::http_util::quote;
use http_util::iterators::{NameValuePairsIterator, ValuesIterator};

/// `net::kCharsetLatin1`'s conversion of the realm. Every byte of ISO-8859-1 is
/// one code point, and none of them changes under Unicode normalization, so the
/// C++ `ConvertToUtf8AndNormalize` call always succeeds for it.
fn latin1_to_utf8(text: &[u8]) -> String {
    text.iter().map(|&b| char::from(b)).collect()
}

/// `base::UTF16ToUTF8` of a credential: an unpaired surrogate becomes U+FFFD.
fn utf16_to_utf8(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

/// `base::HexEncodeLower`.
fn hex_encode_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The hashes that digest authentication needs: MD5 and SHA-256. BoringSSL is
/// not ported, so the caller supplies them.
pub trait DigestPrimitives {
    /// A new MD5 hash state, which gives 16 bytes.
    fn md5_start(&self) -> Box<dyn HashState>;

    /// A new SHA-256 hash state, which gives 32 bytes.
    fn sha256_start(&self) -> Box<dyn HashState>;
}

/// A client nonce generator. Tests can use [`FixedNonceGenerator`] for
/// reproducible results.
pub trait NonceGenerator {
    /// Generates a client nonce.
    fn generate_nonce(&self) -> Vec<u8>;
}

/// `DynamicNonceGenerator`: a random 16-character lowercase hex string.
pub struct DynamicNonceGenerator {
    rng: Rc<dyn SecureRandom>,
}

impl DynamicNonceGenerator {
    /// Makes a generator that draws its bytes from `rng`.
    pub fn new(rng: Rc<dyn SecureRandom>) -> Self {
        Self { rng }
    }
}

impl NonceGenerator for DynamicNonceGenerator {
    fn generate_nonce(&self) -> Vec<u8> {
        // This is how mozilla generates their cnonce -- a 16 digit hex string.
        let rand_bytes: [u8; 8] = rand_bytes_as_array(&*self.rng);
        hex_encode_lower(&rand_bytes).into_bytes()
    }
}

/// `FixedNonceGenerator`: always returns the nonce given at construction.
pub struct FixedNonceGenerator {
    nonce: Vec<u8>,
}

impl FixedNonceGenerator {
    /// Makes a generator that always returns `nonce`.
    pub fn new(nonce: impl Into<Vec<u8>>) -> Self {
        Self {
            nonce: nonce.into(),
        }
    }
}

impl NonceGenerator for FixedNonceGenerator {
    fn generate_nonce(&self) -> Vec<u8> {
        self.nonce.clone()
    }
}

/// `HttpAuthHandlerDigest::Algorithm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Algorithm {
    /// No algorithm was specified. According to RFC 2617 this means MD5.
    Unspecified,
    /// Hashes are run for every request.
    Md5,
    /// Hash is run only once during the first WWW-Authenticate handshake.
    Md5Sess,
    /// SHA-256 variants of the above.
    Sha256,
    Sha256Sess,
}

/// `HttpAuthHandlerDigest::QualityOfProtection`. `auth-int` is not supported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QualityOfProtection {
    Unspecified,
    Auth,
}

/// `HttpAuthHandlerDigest::Factory`.
pub struct Factory {
    http_auth_preferences: Option<Rc<HttpAuthPreferences>>,
    nonce_generator: Rc<dyn NonceGenerator>,
    primitives: Rc<dyn DigestPrimitives>,
}

impl Factory {
    /// The C++ `Factory()`, which uses a [`DynamicNonceGenerator`] on `rng`.
    pub fn new(primitives: Rc<dyn DigestPrimitives>, rng: Rc<dyn SecureRandom>) -> Self {
        Self {
            http_auth_preferences: None,
            nonce_generator: Rc::new(DynamicNonceGenerator::new(rng)),
            primitives,
        }
    }

    /// `set_nonce_generator`. The factory keeps the generator, and the handlers
    /// it makes share it.
    pub fn set_nonce_generator(&mut self, nonce_generator: Rc<dyn NonceGenerator>) {
        self.nonce_generator = nonce_generator;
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

    fn create_auth_handler(
        &self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
        target: Target,
        ssl_info: &SSLInfo,
        network_anonymization_key: &NetworkAnonymizationKey,
        scheme_host_port: &SchemeHostPort,
        _create_reason: CreateReason,
        digest_nonce_count: i32,
        net_log: &NetLogWithSource<'a>,
        _host_resolver: Option<&dyn HostResolver>,
    ) -> CreateResult<'a> {
        // The C++ notes that parsing could move into the factory method, so that the
        // handler is only constructed when the challenge is valid.
        let mut tmp_handler: Box<HttpAuthHandlerDigest<'a>> = Box::new(HttpAuthHandlerDigest::new(
            digest_nonce_count,
            self.nonce_generator.clone(),
            self.primitives.clone(),
        ));
        if !tmp_handler.init_from_challenge(
            challenge,
            target,
            ssl_info,
            network_anonymization_key,
            scheme_host_port,
            net_log,
        ) {
            return Err(ERR_INVALID_RESPONSE);
        }
        Ok(Some(tmp_handler as Box<dyn HttpAuthHandler<'a> + 'a>))
    }
}

/// The state of a digest challenge, and the code that answers it.
pub struct HttpAuthHandlerDigest<'a> {
    state: HttpAuthHandlerState<'a>,
    /// `nonce_`: the server nonce, as sent (raw bytes).
    nonce: Vec<u8>,
    /// `domain_`.
    domain: Vec<u8>,
    /// `opaque_`.
    opaque: Vec<u8>,
    /// `stale_`.
    stale: bool,
    algorithm: Algorithm,
    qop: QualityOfProtection,
    /// `userhash_`.
    userhash: bool,
    /// `original_realm_`: the realm as sent over the wire. It is used in the
    /// challenge text, rather than the UTF-8 `realm`.
    original_realm: Vec<u8>,
    nonce_count: i32,
    nonce_generator: Rc<dyn NonceGenerator>,
    primitives: Rc<dyn DigestPrimitives>,
}

/// `HttpAuthHandlerDigest::DigestContext`: a hash that is cut to the length of
/// the algorithm. MD5 gives 16 bytes, and SHA-256 gives 32.
struct DigestContext {
    state: Box<dyn HashState>,
    out_len: usize,
}

impl DigestContext {
    fn new(primitives: &dyn DigestPrimitives, algo: Algorithm) -> Self {
        match algo {
            Algorithm::Md5 | Algorithm::Md5Sess | Algorithm::Unspecified => Self {
                state: primitives.md5_start(),
                out_len: 16,
            },
            Algorithm::Sha256 | Algorithm::Sha256Sess => Self {
                state: primitives.sha256_start(),
                out_len: 32,
            },
        }
    }

    fn update(&mut self, parts: &[&[u8]]) {
        for part in parts {
            self.state.update(part);
        }
    }

    fn hex_digest(mut self) -> String {
        let digest = self.state.finish();
        hex_encode_lower(&digest[..self.out_len.min(digest.len())])
    }
}

impl<'a> HttpAuthHandlerDigest<'a> {
    /// `HttpAuthHandlerDigest(nonce_count, nonce_generator)`.
    fn new(
        nonce_count: i32,
        nonce_generator: Rc<dyn NonceGenerator>,
        primitives: Rc<dyn DigestPrimitives>,
    ) -> Self {
        Self {
            state: HttpAuthHandlerState::default(),
            nonce: Vec::new(),
            domain: Vec::new(),
            opaque: Vec::new(),
            stale: false,
            algorithm: Algorithm::Unspecified,
            qop: QualityOfProtection::Unspecified,
            userhash: false,
            original_realm: Vec::new(),
            nonce_count,
            nonce_generator,
            primitives,
        }
    }

    /// `ParseChallenge`. Returns true on success.
    fn parse_challenge(&mut self, challenge: &HttpAuthChallengeTokenizer<'_>) -> bool {
        self.state.auth_scheme = Some(Scheme::Digest);
        self.state.score = 2;
        self.state.properties = ENCRYPTS_IDENTITY;

        // Initialize to defaults.
        self.stale = false;
        self.algorithm = Algorithm::Unspecified;
        self.qop = QualityOfProtection::Unspecified;
        self.state.realm.clear();
        self.original_realm.clear();
        self.nonce.clear();
        self.domain.clear();
        self.opaque.clear();

        // FAIL -- Couldn't match auth-scheme.
        if challenge.auth_scheme() != DIGEST_AUTH_SCHEME.as_bytes() {
            return false;
        }

        let mut parameters: NameValuePairsIterator<'_> = challenge.param_pairs();

        // Loop through all the properties.
        while parameters.get_next() {
            // FAIL -- couldn't parse a property.
            let (name, value) = (parameters.name(), parameters.value());
            if !self.parse_challenge_property(name, value) {
                return false;
            }
        }

        // Check if tokenizer failed.
        if !parameters.valid() {
            return false;
        }

        // Check that a minimum set of properties were provided.
        if self.nonce.is_empty() {
            return false;
        }

        true
    }

    /// `ParseChallengeProperty`. Returns true on success.
    fn parse_challenge_property(&mut self, name: &[u8], value: &[u8]) -> bool {
        if name.eq_ignore_ascii_case(b"realm") {
            self.state.realm = latin1_to_utf8(value);
            self.original_realm = value.to_vec();
        } else if name.eq_ignore_ascii_case(b"nonce") {
            self.nonce = value.to_vec();
        } else if name.eq_ignore_ascii_case(b"domain") {
            self.domain = value.to_vec();
        } else if name.eq_ignore_ascii_case(b"opaque") {
            self.opaque = value.to_vec();
        } else if name.eq_ignore_ascii_case(b"stale") {
            // Parse the stale boolean.
            self.stale = value.eq_ignore_ascii_case(b"true");
        } else if name.eq_ignore_ascii_case(b"algorithm") {
            // Parse the algorithm.
            if value.eq_ignore_ascii_case(b"md5") {
                self.algorithm = Algorithm::Md5;
            } else if value.eq_ignore_ascii_case(b"md5-sess") {
                self.algorithm = Algorithm::Md5Sess;
            } else if value.eq_ignore_ascii_case(b"sha-256") {
                self.algorithm = Algorithm::Sha256;
            } else if value.eq_ignore_ascii_case(b"sha-256-sess") {
                self.algorithm = Algorithm::Sha256Sess;
            } else {
                // FAIL -- unsupported value of algorithm.
                return false;
            }
        } else if name.eq_ignore_ascii_case(b"userhash") {
            self.userhash = value.eq_ignore_ascii_case(b"true");
        } else if name.eq_ignore_ascii_case(b"qop") {
            // Parse the comma separated list of qops.
            // auth is the only supported qop, and all other values are ignored.
            self.qop = QualityOfProtection::Unspecified;
            for qop_value in ValuesIterator::new(value, b',', true) {
                if qop_value.eq_ignore_ascii_case(b"auth") {
                    self.qop = QualityOfProtection::Auth;
                    break;
                }
            }
        }
        // Other properties are skipped. The C++ could fail on them instead.
        true
    }

    /// `QopToString`.
    fn qop_to_string(qop: QualityOfProtection) -> &'static str {
        match qop {
            QualityOfProtection::Unspecified => "",
            QualityOfProtection::Auth => "auth",
        }
    }

    /// `AlgorithmToString`.
    fn algorithm_to_string(algorithm: Algorithm) -> &'static str {
        match algorithm {
            Algorithm::Unspecified => "",
            Algorithm::Md5 => "MD5",
            Algorithm::Md5Sess => "MD5-sess",
            Algorithm::Sha256 => "SHA-256",
            Algorithm::Sha256Sess => "SHA-256-sess",
        }
    }

    /// `GetRequestMethodAndPath`: the method and the path of the `A2` production.
    /// For a proxy and an https or ws(s) URL, the method is CONNECT and the path
    /// is the host and port.
    fn get_request_method_and_path(&self, request: &HttpRequestInfo) -> (Vec<u8>, Vec<u8>) {
        let url: &GURL = &request.url;
        if self.state.target == Target::Proxy
            && (url.scheme_is(b"https") || url.scheme_is_ws_or_wss())
        {
            (
                b"CONNECT".to_vec(),
                get_host_and_port(&Url::default(), url).into_bytes(),
            )
        } else {
            (request.method.clone().into_bytes(), url.path_for_request())
        }
    }

    /// `AssembleResponseDigest`: the `response` production.
    fn assemble_response_digest(
        &self,
        method: &[u8],
        path: &[u8],
        credentials: &AuthCredentials,
        cnonce: &[u8],
        nc: &[u8],
    ) -> String {
        let username = utf16_to_utf8(credentials.username());
        let password = utf16_to_utf8(credentials.password());

        // ha1 = H(A1)
        let mut ha1_ctx = DigestContext::new(&*self.primitives, self.algorithm);
        ha1_ctx.update(&[
            username.as_bytes(),
            b":",
            &self.original_realm,
            b":",
            password.as_bytes(),
        ]);
        let mut ha1 = ha1_ctx.hex_digest();

        if self.algorithm == Algorithm::Md5Sess || self.algorithm == Algorithm::Sha256Sess {
            let mut sess_ctx = DigestContext::new(&*self.primitives, self.algorithm);
            sess_ctx.update(&[ha1.as_bytes(), b":", &self.nonce, b":", cnonce]);
            ha1 = sess_ctx.hex_digest();
        }

        // ha2 = H(A2)
        // H(req-entity-body) for qop=auth-int is not supported by the C++ either.
        let mut ha2_ctx = DigestContext::new(&*self.primitives, self.algorithm);
        ha2_ctx.update(&[method, b":", path]);
        let ha2 = ha2_ctx.hex_digest();

        let mut resp_ctx = DigestContext::new(&*self.primitives, self.algorithm);
        resp_ctx.update(&[ha1.as_bytes(), b":", &self.nonce, b":"]);

        if self.qop != QualityOfProtection::Unspecified {
            resp_ctx.update(&[
                nc,
                b":",
                cnonce,
                b":",
                Self::qop_to_string(self.qop).as_bytes(),
                b":",
            ]);
        }

        resp_ctx.update(&[ha2.as_bytes()]);
        resp_ctx.hex_digest()
    }

    /// `AssembleCredentials`: the value of `Authorization` or `Proxy-Authorization`.
    fn assemble_credentials(
        &self,
        method: &[u8],
        path: &[u8],
        credentials: &AuthCredentials,
        cnonce: &[u8],
        nonce_count: i32,
    ) -> Vec<u8> {
        // the nonce-count is an 8 digit hex string.
        let nc = format!("{nonce_count:08x}");

        // The C++ leaves open whether this is the right encoding.
        let mut username = utf16_to_utf8(credentials.username());
        if self.userhash {
            // https://www.rfc-editor.org/rfc/rfc7616#section-3.4.4
            let mut uh_ctx = DigestContext::new(&*self.primitives, self.algorithm);
            uh_ctx.update(&[username.as_bytes(), b":", self.state.realm.as_bytes()]);
            username = uh_ctx.hex_digest();
        }

        let mut authorization: Vec<u8> = Vec::new();
        authorization.extend_from_slice(b"Digest username=");
        authorization.extend_from_slice(&quote(username.as_bytes()));
        authorization.extend_from_slice(b", realm=");
        authorization.extend_from_slice(&quote(&self.original_realm));
        authorization.extend_from_slice(b", nonce=");
        authorization.extend_from_slice(&quote(&self.nonce));
        authorization.extend_from_slice(b", uri=");
        authorization.extend_from_slice(&quote(path));

        if self.algorithm != Algorithm::Unspecified {
            authorization.extend_from_slice(b", algorithm=");
            authorization.extend_from_slice(Self::algorithm_to_string(self.algorithm).as_bytes());
        }
        let response =
            self.assemble_response_digest(method, path, credentials, cnonce, nc.as_bytes());
        // No need to call quote() as the response digest cannot contain any
        // characters needing to be escaped.
        authorization.extend_from_slice(b", response=\"");
        authorization.extend_from_slice(response.as_bytes());
        authorization.extend_from_slice(b"\"");

        if !self.opaque.is_empty() {
            authorization.extend_from_slice(b", opaque=");
            authorization.extend_from_slice(&quote(&self.opaque));
        }
        if self.qop != QualityOfProtection::Unspecified {
            // The C++ notes that IIS servers require quotes around qop.
            authorization.extend_from_slice(b", qop=");
            authorization.extend_from_slice(Self::qop_to_string(self.qop).as_bytes());
            authorization.extend_from_slice(b", nc=");
            authorization.extend_from_slice(nc.as_bytes());
            authorization.extend_from_slice(b", cnonce=");
            authorization.extend_from_slice(&quote(cnonce));
        }
        if self.userhash {
            authorization.extend_from_slice(b", userhash=true");
        }

        authorization
    }
}

impl<'a> HttpAuthHandler<'a> for HttpAuthHandlerDigest<'a> {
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
        _network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        self.parse_challenge(challenge)
    }

    fn generate_auth_token_impl(
        &mut self,
        credentials: Option<&AuthCredentials>,
        request: &HttpRequestInfo,
        auth_token: &mut String,
    ) -> i32 {
        // Digest does not allow the default credentials, so the caller always
        // gives credentials. Without them the call fails.
        let Some(credentials) = credentials else {
            return ERR_INVALID_AUTH_CREDENTIALS;
        };

        // Generate a random client nonce.
        let cnonce = self.nonce_generator.generate_nonce();

        // Extract the request method and path -- the meaning of 'path' is
        // overloaded in certain cases, to be a hostname.
        let (method, path) = self.get_request_method_and_path(request);

        let token =
            self.assemble_credentials(&method, &path, credentials, &cnonce, self.nonce_count);
        // The token is a String in the handler trait. A realm, nonce or opaque
        // value that is not UTF-8 cannot be sent, so it is an error.
        match String::from_utf8(token) {
            Ok(token) => {
                *auth_token = token;
                OK
            }
            Err(_) => ERR_INVALID_RESPONSE,
        }
    }

    fn handle_another_challenge_impl(
        &mut self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
    ) -> AuthorizationResult {
        // Even though Digest is not connection based, a "second round" is parsed
        // to differentiate between stale and rejected responses.
        // Note that the state of the current handler is not mutated - this way if
        // there is a rejection the realm hasn't changed.
        if challenge.auth_scheme() != DIGEST_AUTH_SCHEME.as_bytes() {
            return AuthorizationResult::Invalid;
        }

        let mut parameters = challenge.param_pairs();

        // Try to find the "stale" value, and also keep track of the realm
        // for the new challenge.
        let mut original_realm: Vec<u8> = Vec::new();
        while parameters.get_next() {
            let (name, value) = (parameters.name(), parameters.value());
            if name.eq_ignore_ascii_case(b"stale") {
                if value.eq_ignore_ascii_case(b"true") {
                    return AuthorizationResult::Stale;
                }
            } else if name.eq_ignore_ascii_case(b"realm") {
                original_realm = value.to_vec();
            }
        }
        if self.original_realm != original_realm {
            AuthorizationResult::DifferentRealm
        } else {
            AuthorizationResult::Reject
        }
    }
}

#[cfg(test)]
#[path = "http_auth_handler_digest_tests.rs"]
mod tests;
