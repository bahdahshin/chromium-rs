// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_multi_round_parse.h` and
//! `net/http/http_auth_multi_round_parse.cc`.

use net_http_s7::http_auth::auth::{scheme_to_string, AuthorizationResult, Scheme};
use net_http_s7::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;

/// `SchemeIsValid`: the scheme in the challenge matches the expected scheme.
fn scheme_is_valid(scheme: Scheme, challenge: &HttpAuthChallengeTokenizer) -> bool {
    challenge.auth_scheme() == scheme_to_string(scheme).as_bytes()
}

/// `ParseFirstRoundChallenge`: the first round is an unadorned header with the
/// scheme name and no token.
pub fn parse_first_round_challenge(
    scheme: Scheme,
    challenge: &HttpAuthChallengeTokenizer,
) -> AuthorizationResult {
    if !scheme_is_valid(scheme, challenge) {
        return AuthorizationResult::Invalid;
    }
    if !challenge.base64_param().is_empty() {
        return AuthorizationResult::Invalid;
    }
    AuthorizationResult::Accept
}

/// `ParseLaterRoundChallenge`: later rounds carry a base64 encoded token. The
/// encoded token and its decoded bytes are written to `encoded_token` and
/// `decoded_token`.
pub fn parse_later_round_challenge(
    scheme: Scheme,
    challenge: &HttpAuthChallengeTokenizer,
    encoded_token: &mut Vec<u8>,
    decoded_token: &mut Vec<u8>,
) -> AuthorizationResult {
    if !scheme_is_valid(scheme, challenge) {
        return AuthorizationResult::Invalid;
    }
    *encoded_token = challenge.base64_param().to_vec();
    if encoded_token.is_empty() {
        return AuthorizationResult::Reject;
    }
    // base64 is ASCII only, so text that is not UTF-8 cannot be valid base64.
    let decoded = std::str::from_utf8(encoded_token)
        .ok()
        .and_then(chromium_base::strings::base64_decode);
    match decoded {
        Some(bytes) => {
            *decoded_token = bytes;
            AuthorizationResult::Accept
        }
        None => AuthorizationResult::Invalid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_http_s7::http_auth_scheme::{
        BASIC_AUTH_SCHEME, DIGEST_AUTH_SCHEME, MOCK_AUTH_SCHEME, NEGOTIATE_AUTH_SCHEME,
        NTLM_AUTH_SCHEME,
    };

    #[test]
    fn parse_first_round_challenge_test() {
        // The first round should just consist of an unadorned header with the
        // scheme name.
        let challenge = HttpAuthChallengeTokenizer::new(b"Negotiate");
        assert_eq!(
            AuthorizationResult::Accept,
            parse_first_round_challenge(Scheme::Negotiate, &challenge)
        );
    }

    #[test]
    fn parse_first_negotiate_challenge_unexpected_token() {
        // If the first round challenge has an additional authentication token,
        // it should be treated as an invalid challenge from the server.
        let challenge = HttpAuthChallengeTokenizer::new(b"Negotiate Zm9vYmFy");
        assert_eq!(
            AuthorizationResult::Invalid,
            parse_first_round_challenge(Scheme::Negotiate, &challenge)
        );
    }

    #[test]
    fn parse_first_negotiate_challenge_bad_scheme() {
        let challenge = HttpAuthChallengeTokenizer::new(b"DummyScheme");
        assert_eq!(
            AuthorizationResult::Invalid,
            parse_first_round_challenge(Scheme::Negotiate, &challenge)
        );
    }

    #[test]
    fn parse_later_round_challenge_test() {
        // Later rounds should always have a Base64 encoded token.
        let challenge = HttpAuthChallengeTokenizer::new(b"Negotiate Zm9vYmFy");
        let mut encoded_token = Vec::new();
        let mut decoded_token = Vec::new();
        assert_eq!(
            AuthorizationResult::Accept,
            parse_later_round_challenge(
                Scheme::Negotiate,
                &challenge,
                &mut encoded_token,
                &mut decoded_token
            )
        );
        assert_eq!(b"Zm9vYmFy".as_slice(), encoded_token.as_slice());
        assert_eq!(b"foobar".as_slice(), decoded_token.as_slice());
    }

    #[test]
    fn parse_another_negotiate_challenge_missing_token() {
        let challenge = HttpAuthChallengeTokenizer::new(b"Negotiate");
        let mut encoded_token = Vec::new();
        let mut decoded_token = Vec::new();
        assert_eq!(
            AuthorizationResult::Reject,
            parse_later_round_challenge(
                Scheme::Negotiate,
                &challenge,
                &mut encoded_token,
                &mut decoded_token
            )
        );
    }

    #[test]
    fn parse_another_negotiate_challenge_invalid_token() {
        let challenge = HttpAuthChallengeTokenizer::new(b"Negotiate ***");
        let mut encoded_token = Vec::new();
        let mut decoded_token = Vec::new();
        assert_eq!(
            AuthorizationResult::Invalid,
            parse_later_round_challenge(
                Scheme::Negotiate,
                &challenge,
                &mut encoded_token,
                &mut decoded_token
            )
        );
    }

    // The parser assumes that all authentication scheme names are lowercase.
    #[test]
    fn all_schemes_are_canonical() {
        assert_eq!(BASIC_AUTH_SCHEME, BASIC_AUTH_SCHEME.to_ascii_lowercase());
        assert_eq!(DIGEST_AUTH_SCHEME, DIGEST_AUTH_SCHEME.to_ascii_lowercase());
        assert_eq!(NTLM_AUTH_SCHEME, NTLM_AUTH_SCHEME.to_ascii_lowercase());
        assert_eq!(
            NEGOTIATE_AUTH_SCHEME,
            NEGOTIATE_AUTH_SCHEME.to_ascii_lowercase()
        );
        assert_eq!(MOCK_AUTH_SCHEME, MOCK_AUTH_SCHEME.to_ascii_lowercase());
    }
}
