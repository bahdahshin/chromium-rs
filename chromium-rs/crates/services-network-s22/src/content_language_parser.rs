// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/content_language_parser.{h,cc}`.

use net_http_s1::structured_headers::{parse_list, BareItem, ParameterizedMember};

/// `ParseContentLanguages`: the tokens of a `Content-Language` header, in
/// order and lower-cased. Returns `None` when the header is not a list of
/// tokens, or when a member is a nested list.
pub fn parse_content_languages(header: &[u8]) -> Option<Vec<String>> {
    // Content-Language is a sh-dictionary of tokens to header; see:
    // https://httpwg.org/specs/rfc7231.html#rfc.section.3.1.3.2.
    let lowered = header.to_ascii_lowercase();
    let list = parse_list(&lowered)?;
    let mut result = Vec::with_capacity(list.len());
    for member in list {
        let ParameterizedMember::Item(item) = member else {
            return None;
        };
        match item.item {
            BareItem::Token(token) => result.push(token),
            _ => return None,
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Option<Vec<String>> {
        Some(values.iter().map(|v| v.to_string()).collect())
    }

    #[test]
    fn parses_content_languages() {
        // Empty is OK.
        assert_eq!(parse_content_languages(b" "), Some(vec![]));
        // Normal case.
        assert_eq!(parse_content_languages(b"en, zh "), strings(&["en", "zh"]));
        // Must be a list of tokens, not other things.
        assert_eq!(parse_content_languages(b"\"en\", \"zh\""), None);
        // Must not be a single-element inner list of tokens either.
        assert_eq!(parse_content_languages(b"(en)"), None);
        // Parameters to the tokens are ignored.
        assert_eq!(
            parse_content_languages(b"en;q=1.0, zh"),
            strings(&["en", "zh"])
        );
        // Matching is case-insensitive.
        assert_eq!(
            parse_content_languages(b"de-DE, en-CA "),
            strings(&["de-de", "en-ca"])
        );
        assert_eq!(
            parse_content_languages(b"en, fr (This is a dictionary)"),
            None
        );
    }
}
