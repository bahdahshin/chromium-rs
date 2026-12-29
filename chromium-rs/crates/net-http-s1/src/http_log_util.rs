// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_log_util.{h,cc}`: helpers that add HTTP headers to
//! NetLog events, with sensitive values removed unless the capture mode allows
//! them.
//!
//! The C++ code uses `HttpAuthChallengeTokenizer` (net/http/
//! http_auth_challenge_tokenizer.h), which is in the `net-http-s7` crate. That
//! crate depends on this one, so the tokenizer cannot be used here. Instead,
//! every function that needs it takes a `SplitAuthChallenge` function, which
//! must do what the tokenizer does for the fields used here. See
//! `AuthChallengeParts`.

use std::ops::Range;

use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_capture_mode::{net_log_capture_includes_sensitive, NetLogCaptureMode};
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};

use crate::http_request_headers::HttpRequestHeaders;
use crate::http_response_headers::HttpResponseHeaders;

/// The `basic` scheme name, from `net/http/http_auth_scheme.h`.
const BASIC_AUTH_SCHEME: &[u8] = b"basic";
/// The `digest` scheme name, from `net/http/http_auth_scheme.h`.
const DIGEST_AUTH_SCHEME: &[u8] = b"digest";

/// The parts of an authentication challenge that the NetLog code uses. This is
/// the subset of `HttpAuthChallengeTokenizer` that `ElideHeaderValueForNetLog()`
/// needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthChallengeParts {
    /// True if the challenge text contains a `,`. Such a challenge may be a
    /// list of schemes, so it is not redacted.
    pub challenge_text_has_comma: bool,
    /// The auth scheme, such as `Negotiate`. Empty when the input is invalid.
    pub auth_scheme: Vec<u8>,
    /// The parameters, as a byte range of the challenge that was split. The
    /// range is empty when there are no parameters.
    pub params: Range<usize>,
}

/// Splits one `WWW-Authenticate` or `Proxy-Authenticate` value, as
/// `HttpAuthChallengeTokenizer` does.
pub type SplitAuthChallenge = fn(challenge: &[u8]) -> AuthChallengeParts;

/// Returns true if the challenge's parameters should be hidden in the log.
/// Basic and Digest challenges are public, and so are invalid ones.
fn should_redact_challenge(challenge: &AuthChallengeParts) -> bool {
    // Ignore lines with commas, as they may contain lists of schemes, and the
    // information to hide is Base64 encoded, so it has no commas.
    if challenge.challenge_text_has_comma {
        return false;
    }
    let scheme = challenge.auth_scheme.as_slice();
    // Invalid input.
    if scheme.is_empty() {
        return false;
    }
    // Basic and Digest challenges contain public information.
    !(scheme == BASIC_AUTH_SCHEME || scheme == DIGEST_AUTH_SCHEME)
}

/// Returns `value`, with the part that must not be logged replaced by
/// `[N bytes were stripped]`. `header` is compared case-insensitively.
/// Same as the C++ `ElideHeaderValueForNetLog()`.
pub fn elide_header_value_for_net_log(
    capture_mode: NetLogCaptureMode,
    header: &[u8],
    value: &[u8],
    split_challenge: SplitAuthChallenge,
) -> Vec<u8> {
    let mut redact: Range<usize> = 0..0;
    if !net_log_capture_includes_sensitive(capture_mode) {
        if header.eq_ignore_ascii_case(b"set-cookie")
            || header.eq_ignore_ascii_case(b"set-cookie2")
            || header.eq_ignore_ascii_case(b"cookie")
            || header.eq_ignore_ascii_case(b"authorization")
            || header.eq_ignore_ascii_case(b"proxy-authorization")
        {
            redact = 0..value.len();
        } else if header.eq_ignore_ascii_case(b"www-authenticate")
            || header.eq_ignore_ascii_case(b"proxy-authenticate")
        {
            // Look for authentication information from data received from the
            // server in multi-round Negotiate authentication.
            let challenge = split_challenge(value);
            if should_redact_challenge(&challenge) {
                redact = challenge.params.clone();
            }
        }
    }

    // The parameters range is always inside `value`, but check it anyway.
    if redact.is_empty() || redact.end > value.len() || redact.start > redact.end {
        return value.to_vec();
    }
    let mut result = Vec::with_capacity(value.len());
    result.extend_from_slice(&value[..redact.start]);
    result.extend_from_slice(format!("[{} bytes were stripped]", redact.len()).as_bytes());
    result.extend_from_slice(&value[redact.end..]);
    result
}

/// Adds the response headers to a NetLog event of `event_type`. Same as the C++
/// `NetLogResponseHeaders()`.
pub fn net_log_response_headers(
    net_log: &NetLogWithSource,
    event_type: NetLogEventType,
    headers: &HttpResponseHeaders,
    split_challenge: SplitAuthChallenge,
) {
    net_log.add_entry_with_capture_mode(event_type, NetLogEventPhase::None, |capture_mode| {
        headers.net_log_params(capture_mode, split_challenge)
    });
}

/// Adds the request headers to a NetLog event of `event_type`. Same as the C++
/// `NetLogRequestHeaders()`.
pub fn net_log_request_headers(
    net_log: &NetLogWithSource,
    event_type: NetLogEventType,
    request_line: &[u8],
    headers: &HttpRequestHeaders,
    split_challenge: SplitAuthChallenge,
) {
    net_log.add_entry_with_capture_mode(event_type, NetLogEventPhase::None, |capture_mode| {
        headers.net_log_params(request_line, capture_mode, split_challenge)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_log_s1::net_log_capture_mode::NetLogCaptureMode::{Default as Def, IncludeSensitive};

    /// A test double for `HttpAuthChallengeTokenizer`, with the behaviour the
    /// tests need: the scheme is the first token, and the parameters are the
    /// rest, without surrounding whitespace.
    fn split_for_test(challenge: &[u8]) -> AuthChallengeParts {
        let text = trim_ws(challenge);
        let start = text.as_ptr() as usize - challenge.as_ptr() as usize;
        let scheme_len = text
            .iter()
            .position(|&c| c == b' ' || c == b'\t')
            .unwrap_or(text.len());
        let scheme = text[..scheme_len].to_ascii_lowercase();
        let rest_start = scheme_len
            + text[scheme_len..]
                .iter()
                .take_while(|&&c| c == b' ' || c == b'\t')
                .count();
        let rest_end = text.len();
        let params = if rest_start < rest_end {
            start + rest_start..start + rest_end
        } else {
            0..0
        };
        AuthChallengeParts {
            challenge_text_has_comma: challenge.contains(&b','),
            auth_scheme: scheme,
            params,
        }
    }

    fn trim_ws(input: &[u8]) -> &[u8] {
        let start = input
            .iter()
            .position(|&c| c != b' ' && c != b'\t')
            .unwrap_or(input.len());
        let end = input
            .iter()
            .rposition(|&c| c != b' ' && c != b'\t')
            .map_or(start, |i| i + 1);
        &input[start..end.max(start)]
    }

    fn elide(mode: NetLogCaptureMode, header: &str, value: &str) -> String {
        String::from_utf8(elide_header_value_for_net_log(
            mode,
            header.as_bytes(),
            value.as_bytes(),
            split_for_test,
        ))
        .expect("test values are ASCII")
    }

    #[test]
    fn elide_header_value_cases() {
        // Only elide for the appropriate log level.
        assert_eq!(
            elide(Def, "Cookie", "name=value"),
            "[10 bytes were stripped]"
        );
        assert_eq!(
            elide(IncludeSensitive, "Cookie", "name=value"),
            "name=value"
        );
        // Headers are compared case insensitively.
        assert_eq!(
            elide(Def, "cOoKiE", "name=value"),
            "[10 bytes were stripped]"
        );
        // These headers are completely elided.
        assert_eq!(
            elide(Def, "Set-Cookie", "name=value"),
            "[10 bytes were stripped]"
        );
        assert_eq!(
            elide(Def, "Set-Cookie2", "name=value"),
            "[10 bytes were stripped]"
        );
        assert_eq!(
            elide(Def, "Authorization", "Basic 1234"),
            "[10 bytes were stripped]"
        );
        assert_eq!(
            elide(Def, "Proxy-Authorization", "Basic 1234"),
            "[10 bytes were stripped]"
        );
        // Unknown headers pass through.
        assert_eq!(elide(Def, "Boring", "value"), "value");
        // Basic and Digest auth challenges are public.
        assert_eq!(
            elide(Def, "WWW-Authenticate", "Basic realm=test"),
            "Basic realm=test"
        );
        assert_eq!(
            elide(Def, "WWW-Authenticate", "Digest realm=test"),
            "Digest realm=test"
        );
        assert_eq!(
            elide(Def, "Proxy-Authenticate", "Basic realm=test"),
            "Basic realm=test"
        );
        assert_eq!(
            elide(Def, "Proxy-Authenticate", "Digest realm=test"),
            "Digest realm=test"
        );
        // Multi-round mechanisms are partly elided.
        assert_eq!(
            elide(Def, "WWW-Authenticate", "NTLM 1234"),
            "NTLM [4 bytes were stripped]"
        );
        assert_eq!(
            elide(Def, "Proxy-Authenticate", "NTLM 1234"),
            "NTLM [4 bytes were stripped]"
        );
        // Whitespace is left intact.
        assert_eq!(
            elide(Def, "WWW-Authenticate", "NTLM  1234 "),
            "NTLM  [4 bytes were stripped] "
        );
    }

    #[test]
    fn challenge_with_comma_is_not_redacted() {
        assert_eq!(
            elide(Def, "WWW-Authenticate", "NTLM 1234, Negotiate 5"),
            "NTLM 1234, Negotiate 5"
        );
    }

    #[test]
    fn empty_params_is_not_redacted() {
        assert_eq!(elide(Def, "WWW-Authenticate", "NTLM"), "NTLM");
    }
}
