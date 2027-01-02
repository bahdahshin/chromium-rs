// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/url_pattern/url_pattern_util.{h,cc}`.
//!
//! Each `*EncodeCallback` checks one component of a URL pattern and returns
//! its canonical form. The canonicalizers are the ones of the `url` component:
//! `url_s1` (scheme, user info, port, query, path URL, ref), `url_s3` (host)
//! and `ui_gfx_s5` (partial path).
//!
//! `absl::Status` is replaced by [`InvalidArgumentError`], which holds the
//! message. Every error in this file is `absl::InvalidArgumentError`.
//!
//! `url::CanonicalizeHost` uses the global ICU IDNA service in C++. Here the
//! caller gives it as `idna`, an implementation of `third_party_api::icu::Idna`.

use third_party_api::icu::Idna;
use ui_gfx_s5::url_canon_path::canonicalize_partial_path;
use url_4::component::Component;
use url_s1::parsed::PORT_UNSPECIFIED;
use url_s1::url_canon::CanonOutput;
use url_s1::url_canon_etc::{
    canonicalize_port, canonicalize_ref, canonicalize_scheme, canonicalize_user_info,
};
use url_s1::url_canon_pathurl::canonicalize_path_url_path;
use url_s1::url_canon_query::canonicalize_query;
use url_s3::url_canon_host::canonicalize_host;

/// `absl::InvalidArgumentError`: a status with the message of the error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidArgumentError {
    pub message: String,
}

impl InvalidArgumentError {
    fn new(message: String) -> Self {
        Self { message }
    }
}

/// Converts canonical output to a `String`. Canonical output is ASCII: the
/// canonicalizers escape every other byte.
fn string_from_canon_output(output: &CanonOutput, component: &Component) -> String {
    let bytes = component.as_view_on(output.view()).unwrap_or(&[]);
    String::from_utf8_lossy(bytes).into_owned()
}

/// `ContainsForbiddenHostnameCodePoint(input, allow_ipv6_delimiters)`.
///
/// Only the code points that the Chromium URL parser wrongly allows are
/// checked. The full list is in the WHATWG URL standard.
pub fn contains_forbidden_hostname_code_point(input: &str, allow_ipv6_delimiters: bool) -> bool {
    if !allow_ipv6_delimiters {
        input.bytes().any(|c| {
            matches!(
                c,
                b' ' | b'#' | b':' | b'<' | b'>' | b'@' | b'[' | b']' | b'|'
            )
        })
    } else {
        input
            .bytes()
            .any(|c| matches!(c, b' ' | b'#' | b'<' | b'>' | b'@' | b'|'))
    }
}

/// `ProtocolEncodeCallback`.
pub fn protocol_encode_callback(input: &str) -> Result<String, InvalidArgumentError> {
    if input.is_empty() {
        return Ok(String::new());
    }
    let mut canon_output = CanonOutput::new();
    let mut component = Component::default();
    let result = canonicalize_scheme(Some(input.as_bytes()), &mut canon_output, &mut component);
    if !result {
        return Err(InvalidArgumentError::new(format!(
            "Invalid protocol '{input}'."
        )));
    }
    Ok(string_from_canon_output(&canon_output, &component))
}

/// `UsernameEncodeCallback`.
pub fn username_encode_callback(input: &str) -> Result<String, InvalidArgumentError> {
    if input.is_empty() {
        return Ok(String::new());
    }
    let mut canon_output = CanonOutput::new();
    let mut username_component = Component::default();
    let mut password_component = Component::default();
    let result = canonicalize_user_info(
        Some(input.as_bytes()),
        None,
        &mut canon_output,
        &mut username_component,
        &mut password_component,
    );
    if !result {
        return Err(InvalidArgumentError::new(format!(
            "Invalid username pattern '{input}'."
        )));
    }
    Ok(string_from_canon_output(&canon_output, &username_component))
}

/// `PasswordEncodeCallback`.
pub fn password_encode_callback(input: &str) -> Result<String, InvalidArgumentError> {
    if input.is_empty() {
        return Ok(String::new());
    }
    let mut canon_output = CanonOutput::new();
    let mut username_component = Component::default();
    let mut password_component = Component::default();
    let result = canonicalize_user_info(
        None,
        Some(input.as_bytes()),
        &mut canon_output,
        &mut username_component,
        &mut password_component,
    );
    if !result {
        return Err(InvalidArgumentError::new(format!(
            "Invalid password pattern '{input}'."
        )));
    }
    Ok(string_from_canon_output(&canon_output, &password_component))
}

/// `IPv6HostnameEncodeCallback`: checks the characters and lowercases the hex
/// digits. Pattern syntax inside the brackets is allowed, so the full host
/// parser is not used.
pub fn ipv6_hostname_encode_callback(input: &str) -> Result<String, InvalidArgumentError> {
    let mut result = String::with_capacity(input.len());
    for &c in input.as_bytes() {
        if !c.is_ascii_hexdigit() && c != b'[' && c != b']' && c != b':' {
            // A byte of a multi-byte character is shown as U+FFFD.
            let bad = String::from_utf8_lossy(&[c]).into_owned();
            return Err(InvalidArgumentError::new(format!(
                "Invalid IPv6 hostname character '{bad}' in '{input}'."
            )));
        }
        result.push(char::from(c.to_ascii_lowercase()));
    }
    Ok(result)
}

/// `HostnameEncodeCallback`.
pub fn hostname_encode_callback(
    idna: &dyn Idna,
    input: &str,
) -> Result<String, InvalidArgumentError> {
    if input.is_empty() {
        return Ok(String::new());
    }
    // The host canonicalizer permits and may encode some illegal code points,
    // so these are refused first.
    if contains_forbidden_hostname_code_point(input, false) {
        return Err(InvalidArgumentError::new(format!(
            "Invalid hostname pattern '{input}'."
        )));
    }
    let mut canon_output = CanonOutput::new();
    let mut component = Component::default();
    let Ok(length) = i32::try_from(input.len()) else {
        return Err(InvalidArgumentError::new(format!(
            "Invalid hostname pattern '{input}'."
        )));
    };
    let result = canonicalize_host(
        idna,
        input.as_bytes(),
        &Component::new(0, length),
        &mut canon_output,
        &mut component,
    );
    if !result {
        return Err(InvalidArgumentError::new(format!(
            "Invalid hostname pattern '{input}'."
        )));
    }
    Ok(string_from_canon_output(&canon_output, &component))
}

/// `PortEncodeCallback`.
pub fn port_encode_callback(input: &str) -> Result<String, InvalidArgumentError> {
    if input.is_empty() {
        return Ok(String::new());
    }
    let mut canon_output = CanonOutput::new();
    let mut component = Component::default();
    let result = canonicalize_port(
        Some(input.as_bytes()),
        PORT_UNSPECIFIED,
        &mut canon_output,
        &mut component,
    );
    if !result {
        return Err(InvalidArgumentError::new(format!(
            "Invalid port pattern '{input}'."
        )));
    }
    Ok(string_from_canon_output(&canon_output, &component))
}

/// `StandardURLPathnameEncodeCallback`.
pub fn standard_url_pathname_encode_callback(input: &str) -> Result<String, InvalidArgumentError> {
    if input.is_empty() {
        return Ok(String::new());
    }
    let mut canon_output = CanonOutput::new();
    let mut component = Component::default();
    let result =
        canonicalize_partial_path(Some(input.as_bytes()), &mut canon_output, &mut component);
    if !result {
        return Err(InvalidArgumentError::new(format!(
            "Invalid pathname pattern '{input}'."
        )));
    }
    Ok(string_from_canon_output(&canon_output, &component))
}

/// `PathURLPathnameEncodeCallback`.
pub fn path_url_pathname_encode_callback(input: &str) -> Result<String, InvalidArgumentError> {
    if input.is_empty() {
        return Ok(String::new());
    }
    let mut canon_output = CanonOutput::new();
    let mut component = Component::default();
    canonicalize_path_url_path(Some(input.as_bytes()), &mut canon_output, &mut component);
    Ok(string_from_canon_output(&canon_output, &component))
}

/// `SearchEncodeCallback`. The query has no charset converter.
pub fn search_encode_callback(input: &str) -> Result<String, InvalidArgumentError> {
    if input.is_empty() {
        return Ok(String::new());
    }
    let mut canon_output = CanonOutput::new();
    let mut component = Component::default();
    canonicalize_query(
        Some(input.as_bytes()),
        None,
        &mut canon_output,
        &mut component,
    );
    Ok(string_from_canon_output(&canon_output, &component))
}

/// `HashEncodeCallback`.
pub fn hash_encode_callback(input: &str) -> Result<String, InvalidArgumentError> {
    if input.is_empty() {
        return Ok(String::new());
    }
    let mut canon_output = CanonOutput::new();
    let mut component = Component::default();
    canonicalize_ref(Some(input.as_bytes()), &mut canon_output, &mut component);
    Ok(string_from_canon_output(&canon_output, &component))
}

/// `TreatAsIPv6Hostname(pattern_utf8)`: the pattern starts with `[`, or with
/// an escape or a group followed by `[`.
pub fn treat_as_ipv6_hostname(pattern_utf8: &str) -> bool {
    let bytes = pattern_utf8.as_bytes();
    // The `[` string cannot be a valid IPv6 hostname. Two characters are
    // needed to represent `[*`.
    let [first, second, ..] = bytes else {
        return false;
    };
    if *first == b'[' {
        return true;
    }
    // Brackets behind an escape or within a grouping.
    (*first == b'\\' || *first == b'{') && *second == b'['
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An IDNA that accepts ASCII names, for tests that do not need ICU.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    #[test]
    fn forbidden_code_points_depend_on_ipv6_delimiters() {
        assert!(contains_forbidden_hostname_code_point("a:b", false));
        assert!(!contains_forbidden_hostname_code_point("a:b", true));
        assert!(contains_forbidden_hostname_code_point("a b", true));
        assert!(!contains_forbidden_hostname_code_point(
            "example.com",
            false
        ));
    }

    #[test]
    fn empty_inputs_encode_to_empty_strings() {
        assert_eq!(protocol_encode_callback(""), Ok(String::new()));
        assert_eq!(username_encode_callback(""), Ok(String::new()));
        assert_eq!(password_encode_callback(""), Ok(String::new()));
        assert_eq!(port_encode_callback(""), Ok(String::new()));
        assert_eq!(hash_encode_callback(""), Ok(String::new()));
        assert_eq!(search_encode_callback(""), Ok(String::new()));
        assert_eq!(ipv6_hostname_encode_callback(""), Ok(String::new()));
    }

    #[test]
    fn ipv6_lowercases_hex_and_allows_pattern_brackets() {
        assert_eq!(
            ipv6_hostname_encode_callback("[2001:DB8::1]"),
            Ok("[2001:db8::1]".to_owned())
        );
    }

    #[test]
    fn ipv6_refuses_other_characters_with_the_message() {
        let error = ipv6_hostname_encode_callback("[::g]").err();
        assert_eq!(
            error.map(|e| e.message),
            Some("Invalid IPv6 hostname character 'g' in '[::g]'.".to_owned())
        );
    }

    #[test]
    fn hostname_refuses_forbidden_code_points() {
        let idna = AsciiIdna;
        let error = hostname_encode_callback(&idna, "a b.com").err();
        assert_eq!(
            error.map(|e| e.message),
            Some("Invalid hostname pattern 'a b.com'.".to_owned())
        );
    }

    #[test]
    fn treat_as_ipv6_hostname_rules() {
        assert!(treat_as_ipv6_hostname("[::1]"));
        assert!(treat_as_ipv6_hostname("\\[x"));
        assert!(treat_as_ipv6_hostname("{[x"));
        assert!(!treat_as_ipv6_hostname("["));
        assert!(!treat_as_ipv6_hostname("example.com"));
        assert!(!treat_as_ipv6_hostname(""));
    }
}
