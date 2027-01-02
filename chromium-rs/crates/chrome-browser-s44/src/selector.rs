// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/startup/focus/selector.h` and `.cc`.

use std::fmt;

use chromium_base::strings::trim_ascii_whitespace;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `focus::SelectorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectorType {
    /// Matches exactly one URL.
    UrlExact,
    /// Matches the URLs that start with the URL. Written with a trailing `*`.
    UrlPrefix,
}

/// `focus::Selector`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selector {
    pub r#type: SelectorType,
    pub url: GURL,
}

impl Selector {
    /// `Selector(type, url)`.
    pub fn new(r#type: SelectorType, url: GURL) -> Self {
        Self { r#type, url }
    }

    /// `IsValid()`: whether the URL is valid.
    pub fn is_valid(&self) -> bool {
        self.url.is_valid()
    }
}

/// `ToString()`: the URL, with a trailing `*` for a prefix selector.
impl fmt::Display for Selector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // A canonical URL is ASCII, so the conversion loses nothing.
        let spec = String::from_utf8_lossy(self.url.spec());
        if self.r#type == SelectorType::UrlPrefix {
            write!(f, "{spec}*")
        } else {
            f.write_str(&spec)
        }
    }
}

/// `ParseSelectors(input)`: the valid selectors of the comma-separated `input`.
///
/// Each item is trimmed of ASCII whitespace, and empty items are skipped. An
/// item that ends with `*` is a prefix selector. Items that are not valid URLs
/// with a host or a path are skipped.
pub fn parse_selectors(input: &str) -> Vec<Selector> {
    let mut selectors = Vec::new();
    if input.is_empty() {
        return selectors;
    }
    for item in input.split(',') {
        let item = trim_ascii_whitespace(item);
        if item.is_empty() {
            continue;
        }
        let (url_part, selector_type) = match item.strip_suffix('*') {
            Some(prefix) => (prefix, SelectorType::UrlPrefix),
            None => (item, SelectorType::UrlExact),
        };
        let url = gurl(url_part);
        if url.is_valid() && (url.has_host() || url.has_path()) {
            selectors.push(Selector::new(selector_type, url));
        }
    }
    selectors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_selectors_basic() {
        let selectors = parse_selectors("https://example.com");
        assert_eq!(1, selectors.len());
        assert_eq!(SelectorType::UrlExact, selectors[0].r#type);
        assert_eq!(b"https://example.com/", selectors[0].url.spec());
    }

    #[test]
    fn parse_selectors_wildcard() {
        let selectors = parse_selectors("https://example.com/*");
        assert_eq!(1, selectors.len());
        assert_eq!(SelectorType::UrlPrefix, selectors[0].r#type);
        assert_eq!(b"https://example.com/", selectors[0].url.spec());
    }

    #[test]
    fn parse_selectors_multiple() {
        let selectors = parse_selectors("https://example.com,https://test.com/*");
        assert_eq!(2, selectors.len());
        assert_eq!(SelectorType::UrlExact, selectors[0].r#type);
        assert_eq!(b"https://example.com/", selectors[0].url.spec());
        assert_eq!(SelectorType::UrlPrefix, selectors[1].r#type);
        assert_eq!(b"https://test.com/", selectors[1].url.spec());
    }

    #[test]
    fn parse_selectors_invalid() {
        // Empty string.
        assert!(parse_selectors("").is_empty());
        // Invalid URL.
        assert!(parse_selectors("not-a-url").is_empty());
    }

    #[test]
    fn parse_selectors_whitespace_only() {
        // Whitespace-only input.
        assert!(parse_selectors("   ").is_empty());
        assert!(parse_selectors("\t\t").is_empty());
        assert!(parse_selectors(" \t \n ").is_empty());
        // Comma separated whitespace.
        assert!(parse_selectors(" , , ").is_empty());
        assert!(parse_selectors("\t,\t,\t").is_empty());
    }

    #[test]
    fn parse_selectors_mixed_valid_invalid() {
        // Valid URL mixed with invalid.
        let selectors = parse_selectors("https://example.com,not-a-url,https://valid.com");
        assert_eq!(2, selectors.len());
        assert_eq!(SelectorType::UrlExact, selectors[0].r#type);
        assert_eq!(b"https://example.com/", selectors[0].url.spec());
        assert_eq!(SelectorType::UrlExact, selectors[1].r#type);
        assert_eq!(b"https://valid.com/", selectors[1].url.spec());

        // Invalid URL mixed with valid URL.
        let selectors = parse_selectors("invalid-url,https://test.com/*,also-invalid");
        assert_eq!(1, selectors.len());
        assert_eq!(SelectorType::UrlPrefix, selectors[0].r#type);
        assert_eq!(b"https://test.com/", selectors[0].url.spec());
    }

    #[test]
    fn selector_to_string() {
        let url_selector = Selector::new(SelectorType::UrlExact, gurl("https://example.com"));
        assert_eq!("https://example.com/", url_selector.to_string());

        let prefix_selector = Selector::new(SelectorType::UrlPrefix, gurl("https://example.com"));
        assert_eq!("https://example.com/*", prefix_selector.to_string());
    }

    #[test]
    fn selector_is_valid() {
        let valid_url = Selector::new(SelectorType::UrlExact, gurl("https://example.com"));
        assert!(valid_url.is_valid());

        let invalid_url = Selector::new(SelectorType::UrlExact, gurl("not-a-url"));
        assert!(!invalid_url.is_valid());
    }
}
