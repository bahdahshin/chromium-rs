// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_relationship_verification/response_header_verifier.h`
//! and `.cc`.
//!
//! The header value and the package name are bytes, as the C++ keeps them in
//! `std::string`, so the comparison never changes them.

/// `kEmbedderAncestorHeader`: the name of the response header.
pub const EMBEDDER_ANCESTOR_HEADER: &str = "X-Embedder-Ancestors";

/// `kNormalizedHeaderDelimiter`.
const NORMALIZED_HEADER_DELIMITER: u8 = b',';

/// `content_relationship_verification::ResponseHeaderVerificationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseHeaderVerificationResult {
    /// `'*'`, or the package name is listed.
    Allow = 0,
    /// `'none'`, or the package name is not in the listed package names.
    Disallow = 1,
    /// The header is missing.
    Missing = 2,
}

/// `ResponseHeaderVerifier::Verify`: whether `package_name` is verified by the
/// embedder ancestors header value.
pub fn verify(
    package_name: &[u8],
    embedder_ancestors_header_value: &[u8],
) -> ResponseHeaderVerificationResult {
    // No embedder-ancestor-header defaults to verified.
    if embedder_ancestors_header_value.is_empty() {
        // crbug.com/40243409: Set to false if undecided content should be
        // treated like explicitly unconsenting content.
        return ResponseHeaderVerificationResult::Missing;
    }
    if embedder_ancestors_header_value == b"*" {
        return ResponseHeaderVerificationResult::Allow;
    }
    if embedder_ancestors_header_value == b"none" {
        return ResponseHeaderVerificationResult::Disallow;
    }
    // base::SplitString(value, ",", TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY).
    let allowed = embedder_ancestors_header_value
        .split(|&b| b == NORMALIZED_HEADER_DELIMITER)
        .map(trim_ascii_whitespace_bytes)
        .filter(|piece| !piece.is_empty());
    if allowed.into_iter().any(|piece| piece == package_name) {
        return ResponseHeaderVerificationResult::Allow;
    }
    ResponseHeaderVerificationResult::Disallow
}

/// `base::TRIM_WHITESPACE` on `std::string`: trims the six ASCII whitespace
/// characters (space, tab, newline, vertical tab, form feed, carriage return).
fn trim_ascii_whitespace_bytes(bytes: &[u8]) -> &[u8] {
    let is_space = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    let start = bytes
        .iter()
        .position(|b| !is_space(b))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |i| i + 1);
    &bytes[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ResponseHeaderVerificationResult::{Allow, Disallow, Missing};

    #[test]
    fn verify_empty_header() {
        assert_eq!(verify(b"any.package.name", b""), Missing);
    }

    #[test]
    fn verify_star() {
        assert_eq!(verify(b"any.package.name", b"*"), Allow);
    }

    #[test]
    fn verify_none() {
        assert_eq!(verify(b"any.package.name", b"none"), Disallow);
    }

    #[test]
    fn verify_list_of_package_names() {
        assert_eq!(
            verify(b"one.package", b"one.package, two.package, three.package"),
            Allow
        );
        assert_eq!(
            verify(b"two.package", b"one.package, two.package, three.package"),
            Allow
        );
        assert_eq!(
            verify(b"three.package", b"one.package, two.package, three.package"),
            Allow
        );
        assert_eq!(
            verify(
                b"unknown.package",
                b"one.package, two.package, three.package"
            ),
            Disallow
        );
        assert_eq!(verify(b"any.package", b"any.package.name"), Disallow);
        // 'none' and '*' get ignored if package names are listed.
        assert_eq!(verify(b"a.package", b"none, a.package"), Allow);
        assert_eq!(verify(b"another.package", b"*, a.package"), Disallow);
    }

    #[test]
    fn list_entries_with_whitespace_and_empty_entries() {
        let header = b" com.a.app ,, com.example.app\t,";
        assert_eq!(verify(b"com.example.app", header), Allow);
        assert_eq!(verify(b"com.other.app", header), Disallow);
    }

    #[test]
    fn package_name_must_match_whole_entry() {
        assert_eq!(verify(b"com.example", b"com.example.app"), Disallow);
    }

    #[test]
    fn non_utf8_header_bytes_are_compared_as_bytes() {
        let header = b"\xff\xfe.app, com.x";
        assert_eq!(verify(b"\xff\xfe.app", header), Allow);
    }
}
