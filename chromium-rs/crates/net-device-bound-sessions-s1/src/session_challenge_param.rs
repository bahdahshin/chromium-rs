// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_challenge_param.h` and
//! `session_challenge_param.cc`.

use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::structured_headers::{parse_list, BareItem, ParameterizedMember};
use url_s2::gurl::GURL;

/// The `Secure-Session-Challenge` header.
const SESSION_CHALLENGE_HEADER_NAME: &[u8] = b"Secure-Session-Challenge";
/// The parameter that holds the session id.
const SESSION_ID_KEY: &str = "id";

/// `SessionChallengeParam`: one challenge from a `Secure-Session-Challenge`
/// header. See <https://github.com/WICG/dbsc/blob/main/README.md>.
///
/// The header is an RFC 8941 list. Example:
/// `Secure-Session-Challenge: "challenge";id="session_id"`. The `id` can be
/// left out during registration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionChallengeParam {
    session_id: Option<String>,
    challenge: String,
}

impl SessionChallengeParam {
    fn new(session_id: Option<String>, challenge: String) -> Self {
        Self {
            session_id,
            challenge,
        }
    }

    /// `CreateIfValid`: the valid challenges in the `Secure-Session-Challenge`
    /// headers of `headers`. `request_url` is the request that returned the
    /// headers. It is only checked to be valid.
    pub fn create_if_valid(
        request_url: &GURL,
        headers: Option<&HttpResponseHeaders>,
    ) -> Vec<SessionChallengeParam> {
        let mut params = Vec::new();
        if !request_url.is_valid() {
            return params;
        }
        let Some(headers) = headers else {
            return params;
        };
        let Some(header_value) = headers.get_normalized_header(SESSION_CHALLENGE_HEADER_NAME)
        else {
            return params;
        };
        let Some(list) = parse_list(&header_value) else {
            return params;
        };
        for session_challenge in &list {
            if let Some(param) = Self::parse_item(session_challenge) {
                params.push(param);
            }
        }
        params
    }

    /// `ParseItem`: one list member, if it is a valid challenge.
    fn parse_item(session_challenge: &ParameterizedMember) -> Option<SessionChallengeParam> {
        let item = session_challenge.get_if_item()?;
        let BareItem::String(challenge) = &item.item else {
            return None;
        };
        if challenge.is_empty() {
            return None;
        }
        let mut session_id = None;
        // The first `id` parameter counts, as with `std::ranges::find`.
        if let Some((_, value)) = item.params.iter().find(|(key, _)| key == SESSION_ID_KEY) {
            let BareItem::String(id) = value else {
                return None;
            };
            if !id.is_empty() {
                session_id = Some(id.clone());
            }
        }
        Some(Self::new(session_id, challenge.clone()))
    }

    /// The session id, if the challenge names one.
    pub fn session_id(&self) -> &Option<String> {
        &self.session_id
    }

    /// The challenge.
    pub fn challenge(&self) -> &str {
        &self.challenge
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_http_s1::http_response_headers::Builder;
    use net_http_s1::http_version::HttpVersion;
    use std::sync::Arc;
    use url_parse_s1::gurl;

    const TEST_URL: &str = "https://www.example.com/refresh";
    const SAMPLE_SESSION_ID: &str = "session_id";
    const SAMPLE_CHALLENGE: &str = "challenge";

    /// `CreateHeaderStringForTest`: `"challenge";id="session_id"`, or the bare
    /// `"challenge"` when there is no session id.
    fn header_string(session_id: Option<&str>, challenge: &str) -> String {
        match session_id {
            Some(session_id) => format!(r#""{challenge}";id="{session_id}""#),
            None => format!(r#""{challenge}""#),
        }
    }

    /// `HttpResponseHeaders::Builder({1, 1}, "200 OK")` with one
    /// `Secure-Session-Challenge` header for each of `values`.
    fn headers_with(values: &[String]) -> Arc<HttpResponseHeaders> {
        let mut builder = Builder::new(HttpVersion::new(1, 1), b"200 OK");
        for value in values {
            builder.add_header(SESSION_CHALLENGE_HEADER_NAME, value.as_bytes());
        }
        builder.build()
    }

    fn parse(url: &str, values: &[String]) -> Vec<SessionChallengeParam> {
        let headers = headers_with(values);
        SessionChallengeParam::create_if_valid(&gurl(url), Some(&headers))
    }

    fn one(session_id: Option<&str>, challenge: &str) -> Vec<String> {
        vec![header_string(session_id, challenge)]
    }

    #[test]
    fn valid_bare_challenge() {
        let params = parse(TEST_URL, &one(None, SAMPLE_CHALLENGE));
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].session_id(), &None);
        assert_eq!(params[0].challenge(), SAMPLE_CHALLENGE);
    }

    #[test]
    fn valid_session_and_challenge() {
        let params = parse(TEST_URL, &one(Some(SAMPLE_SESSION_ID), SAMPLE_CHALLENGE));
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].session_id(), &Some(SAMPLE_SESSION_ID.to_owned()));
        assert_eq!(params[0].challenge(), SAMPLE_CHALLENGE);
    }

    #[test]
    fn invalid_url() {
        let params = parse(
            "invalid.url",
            &one(Some(SAMPLE_SESSION_ID), SAMPLE_CHALLENGE),
        );
        assert!(params.is_empty());
    }

    #[test]
    fn no_header() {
        let params = parse(TEST_URL, &[]);
        assert!(params.is_empty());
    }

    #[test]
    fn empty_header() {
        let params = parse(TEST_URL, &[String::new()]);
        assert!(params.is_empty());
    }

    #[test]
    fn empty_session_id() {
        let params = parse(TEST_URL, &one(Some(""), SAMPLE_CHALLENGE));
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].session_id(), &None);
        assert_eq!(params[0].challenge(), SAMPLE_CHALLENGE);
    }

    #[test]
    fn empty_challenge() {
        let params = parse(TEST_URL, &one(Some(SAMPLE_SESSION_ID), ""));
        assert!(params.is_empty());
    }

    #[test]
    fn no_quotes() {
        let params = parse(
            TEST_URL,
            &[format!("{SAMPLE_CHALLENGE};id=\"{SAMPLE_SESSION_ID}\"")],
        );
        assert!(params.is_empty());
    }

    #[test]
    fn invalid_nonsense_characters() {
        let params = parse(
            TEST_URL,
            &[format!(
                r#""{SAMPLE_CHALLENGE}"; id="{SAMPLE_SESSION_ID}";;=;OTHER"#
            )],
        );
        assert!(params.is_empty());
    }

    #[test]
    fn extra_symbol() {
        let params = parse(
            TEST_URL,
            &[format!(
                r#""{SAMPLE_CHALLENGE}"; id="{SAMPLE_SESSION_ID}";cache"#
            )],
        );
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].session_id(), &Some(SAMPLE_SESSION_ID.to_owned()));
        assert_eq!(params[0].challenge(), SAMPLE_CHALLENGE);
    }

    #[test]
    fn extra_parameters() {
        let params = parse(
            TEST_URL,
            &[format!(
                r#""{SAMPLE_CHALLENGE}"; id="{SAMPLE_SESSION_ID}";cache;key=value;k=v"#
            )],
        );
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].session_id(), &Some(SAMPLE_SESSION_ID.to_owned()));
        assert_eq!(params[0].challenge(), SAMPLE_CHALLENGE);
    }

    #[test]
    fn inner_list_parameter() {
        let params = parse(
            TEST_URL,
            &[r#"("challenge";id="id"), ("challenge1" "id1")"#.to_owned()],
        );
        assert!(params.is_empty());
    }

    #[test]
    fn session_challenge_as_byte_sequence() {
        let params = parse(
            TEST_URL,
            &[format!(r#""{SAMPLE_CHALLENGE}"; id=:Y29kZWQ=:"#)],
        );
        assert!(params.is_empty());
    }

    #[test]
    fn bare_challenge_as_byte_sequence() {
        let params = parse(TEST_URL, &[":Y29kZWQ=:".to_owned()]);
        assert!(params.is_empty());
    }

    #[test]
    fn valid_two_session_challenges() {
        let params = parse(
            TEST_URL,
            &[
                header_string(Some(SAMPLE_SESSION_ID), SAMPLE_CHALLENGE),
                header_string(Some("session_id2"), "nonce2"),
            ],
        );
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].session_id(), &Some(SAMPLE_SESSION_ID.to_owned()));
        assert_eq!(params[0].challenge(), SAMPLE_CHALLENGE);
        assert_eq!(params[1].session_id(), &Some("session_id2".to_owned()));
        assert_eq!(params[1].challenge(), "nonce2");
    }

    #[test]
    fn valid_two_bare_challenges() {
        let params = parse(
            TEST_URL,
            &[
                header_string(None, SAMPLE_CHALLENGE),
                header_string(None, "nonce2"),
            ],
        );
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].session_id(), &None);
        assert_eq!(params[0].challenge(), SAMPLE_CHALLENGE);
        assert_eq!(params[1].session_id(), &None);
        assert_eq!(params[1].challenge(), "nonce2");
    }

    #[test]
    fn valid_mixed_challenges() {
        let params = parse(
            TEST_URL,
            &[
                header_string(None, "new"),
                header_string(Some(SAMPLE_SESSION_ID), SAMPLE_CHALLENGE),
            ],
        );
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].session_id(), &None);
        assert_eq!(params[0].challenge(), "new");
        assert_eq!(params[1].session_id(), &Some(SAMPLE_SESSION_ID.to_owned()));
        assert_eq!(params[1].challenge(), SAMPLE_CHALLENGE);
    }

    #[test]
    fn mixed_header_parameter_first() {
        let params = parse(
            TEST_URL,
            &[
                header_string(Some(SAMPLE_SESSION_ID), SAMPLE_CHALLENGE),
                header_string(None, "new"),
            ],
        );
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].session_id(), &Some(SAMPLE_SESSION_ID.to_owned()));
        assert_eq!(params[0].challenge(), SAMPLE_CHALLENGE);
        assert_eq!(params[1].session_id(), &None);
        assert_eq!(params[1].challenge(), "new");
    }

    #[test]
    fn two_challenges_in_one_header() {
        let params = parse(
            TEST_URL,
            &[format!(
                "{},{}",
                header_string(Some(SAMPLE_SESSION_ID), SAMPLE_CHALLENGE),
                header_string(Some("session_id2"), "nonce2")
            )],
        );
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].session_id(), &Some(SAMPLE_SESSION_ID.to_owned()));
        assert_eq!(params[0].challenge(), SAMPLE_CHALLENGE);
        assert_eq!(params[1].session_id(), &Some("session_id2".to_owned()));
        assert_eq!(params[1].challenge(), "nonce2");
    }

    #[test]
    fn valid_invalid() {
        let params = parse(
            TEST_URL,
            &[
                header_string(Some(SAMPLE_SESSION_ID), SAMPLE_CHALLENGE),
                ";;OTHER".to_owned(),
            ],
        );
        assert!(params.is_empty());
    }

    #[test]
    fn empty_header_valid_header() {
        let params = parse(
            TEST_URL,
            &[
                String::new(),
                header_string(Some(SAMPLE_SESSION_ID), SAMPLE_CHALLENGE),
            ],
        );
        assert!(params.is_empty());
    }

    #[test]
    fn three_challenges_in_two_headers() {
        let params = parse(
            TEST_URL,
            &[
                format!(
                    "{}, {}",
                    header_string(Some(SAMPLE_SESSION_ID), SAMPLE_CHALLENGE),
                    header_string(Some("session_id2"), "nonce2")
                ),
                header_string(Some("session_id3"), "nonce3"),
            ],
        );
        assert_eq!(params.len(), 3);
        assert_eq!(params[0].session_id(), &Some(SAMPLE_SESSION_ID.to_owned()));
        assert_eq!(params[0].challenge(), SAMPLE_CHALLENGE);
        assert_eq!(params[1].session_id(), &Some("session_id2".to_owned()));
        assert_eq!(params[1].challenge(), "nonce2");
        assert_eq!(params[2].session_id(), &Some("session_id3".to_owned()));
        assert_eq!(params[2].challenge(), "nonce3");
    }
}
