// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_challenge_tokenizer.h` and `.cc`.
//!
//! A challenge is split into the auth scheme and the parameters, as RFC 2617
//! section 1.2 describes: `challenge = auth-scheme 1*SP 1#auth-param`. The
//! text is bytes, as in the C++ `std::string_view`.

use http_util::{trim_lws, NameValuePairsIterator};

/// `HttpUtil::HTTP_LWS`: the space and horizontal tab.
const HTTP_LWS: &[u8] = b" \t";

/// `HttpAuthChallengeTokenizer`: breaks a challenge into its scheme and its
/// parameters.
#[derive(Clone, Debug)]
pub struct HttpAuthChallengeTokenizer<'a> {
    challenge: &'a [u8],
    params: &'a [u8],
    // The scheme in lower case ASCII. Empty when the challenge has no scheme.
    lower_case_scheme: Vec<u8>,
}

impl<'a> HttpAuthChallengeTokenizer<'a> {
    /// `HttpAuthChallengeTokenizer(challenge)`.
    pub fn new(challenge: &'a [u8]) -> Self {
        let mut tokenizer = Self {
            challenge,
            params: &[],
            lower_case_scheme: Vec::new(),
        };
        tokenizer.init(challenge);
        tokenizer
    }

    /// `challenge_text()`: the original text.
    pub fn challenge_text(&self) -> &'a [u8] {
        self.challenge
    }

    /// `auth_scheme()`: the scheme, in lower case. Empty if there is none.
    pub fn auth_scheme(&self) -> &[u8] {
        &self.lower_case_scheme
    }

    /// `params()`: the text after the scheme, with leading and trailing LWS
    /// removed.
    pub fn params(&self) -> &'a [u8] {
        self.params
    }

    /// `param_pairs()`: an iterator over the comma-separated `name=value`
    /// parameters.
    pub fn param_pairs(&self) -> NameValuePairsIterator<'a> {
        NameValuePairsIterator::new(self.params, b',')
    }

    /// `base64_param()`: the parameters as base64, with the padding removed.
    /// The base64 decoder needs a length that is a multiple of 4.
    pub fn base64_param(&self) -> &'a [u8] {
        // (See https://bugzilla.mozilla.org/show_bug.cgi?id=230351.)
        let mut encoded_length = self.params.len();
        while encoded_length > 0
            && !encoded_length.is_multiple_of(4)
            && self.params.get(encoded_length - 1) == Some(&b'=')
        {
            encoded_length -= 1;
        }
        self.params.get(..encoded_length).unwrap_or(&[])
    }

    /// `Init`: the first space-separated token is the scheme. This is more
    /// permissive than RFC 2617, which says `1*SP`.
    fn init(&mut self, challenge: &'a [u8]) {
        // `base::StringViewTokenizer` with the LWS delimiters: skip the
        // delimiters, then take the next token.
        let Some(start) = challenge.iter().position(|c| !HTTP_LWS.contains(c)) else {
            // The default scheme and parameters are empty.
            return;
        };
        let end = challenge[start..]
            .iter()
            .position(|c| HTTP_LWS.contains(c))
            .map_or(challenge.len(), |offset| start + offset);
        self.lower_case_scheme = challenge[start..end].to_ascii_lowercase();
        self.params = trim_lws(challenge.get(end..).unwrap_or(&[]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic() {
        let challenge = HttpAuthChallengeTokenizer::new(b"Basic realm=\"foobar\"");
        let mut parameters = challenge.param_pairs();
        assert!(parameters.valid());
        assert_eq!(challenge.auth_scheme(), b"basic");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"realm");
        assert_eq!(parameters.value(), b"foobar");
        assert!(!parameters.get_next());
    }

    #[test]
    fn no_quotes() {
        let challenge = HttpAuthChallengeTokenizer::new(b"Basic realm=foobar@baz.com");
        let mut parameters = challenge.param_pairs();
        assert!(parameters.valid());
        assert_eq!(challenge.auth_scheme(), b"basic");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"realm");
        assert_eq!(parameters.value(), b"foobar@baz.com");
        assert!(!parameters.get_next());
    }

    #[test]
    fn mismatched_quotes() {
        let challenge = HttpAuthChallengeTokenizer::new(b"Basic realm=\"foobar@baz.com");
        let mut parameters = challenge.param_pairs();
        assert!(parameters.valid());
        assert_eq!(challenge.auth_scheme(), b"basic");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"realm");
        assert_eq!(parameters.value(), b"foobar@baz.com");
        assert!(!parameters.get_next());
    }

    #[test]
    fn mismatched_quotes_no_value() {
        let challenge = HttpAuthChallengeTokenizer::new(b"Basic realm=\"");
        let mut parameters = challenge.param_pairs();
        assert!(parameters.valid());
        assert_eq!(challenge.auth_scheme(), b"basic");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"realm");
        assert_eq!(parameters.value(), b"");
        assert!(!parameters.get_next());
    }

    #[test]
    fn mismatched_quotes_spaces() {
        let challenge = HttpAuthChallengeTokenizer::new(b"Basic realm=\"foo bar");
        let mut parameters = challenge.param_pairs();
        assert!(parameters.valid());
        assert_eq!(challenge.auth_scheme(), b"basic");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"realm");
        assert_eq!(parameters.value(), b"foo bar");
        assert!(!parameters.get_next());
    }

    #[test]
    fn mismatched_quotes_multiple() {
        let challenge =
            HttpAuthChallengeTokenizer::new(b"Digest qop=auth-int, algorithm=md5, realm=\"foo");
        let mut parameters = challenge.param_pairs();
        assert!(parameters.valid());
        assert_eq!(challenge.auth_scheme(), b"digest");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"qop");
        assert_eq!(parameters.value(), b"auth-int");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"algorithm");
        assert_eq!(parameters.value(), b"md5");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"realm");
        assert_eq!(parameters.value(), b"foo");
        assert!(!parameters.get_next());
    }

    #[test]
    fn no_value() {
        let challenge = HttpAuthChallengeTokenizer::new(b"Digest qop=");
        let mut parameters = challenge.param_pairs();
        assert!(parameters.valid());
        assert_eq!(challenge.auth_scheme(), b"digest");
        assert!(!parameters.get_next());
        assert!(!parameters.valid());
    }

    #[test]
    fn multiple() {
        let challenge = HttpAuthChallengeTokenizer::new(
            b"Digest algorithm=md5, realm=\"Oblivion\", qop=auth-int",
        );
        let mut parameters = challenge.param_pairs();
        assert!(parameters.valid());
        assert_eq!(challenge.auth_scheme(), b"digest");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"algorithm");
        assert_eq!(parameters.value(), b"md5");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"realm");
        assert_eq!(parameters.value(), b"Oblivion");
        assert!(parameters.get_next());
        assert!(parameters.valid());
        assert_eq!(parameters.name(), b"qop");
        assert_eq!(parameters.value(), b"auth-int");
        assert!(!parameters.get_next());
        assert!(parameters.valid());
    }

    #[test]
    fn no_property() {
        let challenge = HttpAuthChallengeTokenizer::new(b"NTLM");
        let mut parameters = challenge.param_pairs();
        assert!(parameters.valid());
        assert_eq!(challenge.auth_scheme(), b"ntlm");
        assert!(!parameters.get_next());
    }

    #[test]
    fn base64() {
        let challenge = HttpAuthChallengeTokenizer::new(b"NTLM  SGVsbG8sIFdvcmxkCg===");
        assert_eq!(challenge.auth_scheme(), b"ntlm");
        // The padding is removed, so the two results are the same.
        assert_eq!(challenge.base64_param(), b"SGVsbG8sIFdvcmxkCg==");
    }

    #[test]
    fn empty_and_blank_challenges_have_no_scheme() {
        for text in [&b""[..], b"   \t ", b"\t"] {
            let challenge = HttpAuthChallengeTokenizer::new(text);
            assert!(challenge.auth_scheme().is_empty());
            assert!(challenge.params().is_empty());
            assert_eq!(challenge.challenge_text(), text);
        }
    }

    #[test]
    fn scheme_is_lower_cased_and_params_trimmed() {
        let challenge = HttpAuthChallengeTokenizer::new(b"\tNeGoTiate \t  abc  ");
        assert_eq!(challenge.auth_scheme(), b"negotiate");
        assert_eq!(challenge.params(), b"abc");
    }
}
