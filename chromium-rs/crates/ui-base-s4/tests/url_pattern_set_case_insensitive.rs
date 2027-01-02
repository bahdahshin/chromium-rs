// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `URLPatternSet::MatchesURL` with case-insensitive matching, and the
//! `chrome-extension` scheme.
//!
//! This is a test of its own process: the scheme registry is process-wide, and
//! `chrome-extension` must be registered before anything else uses it.

use extensions_common_s3::url_pattern::{CaseCanonicalizer, UrlPattern};
use ui_base_s4::url_pattern_set::UrlPatternSet;
use url_4::scheme_registry::{add_standard_scheme, SchemeType};
use url_parse_s1::gurl;

/// Stands in for ICU's case folding, with the simple Unicode lowercase of each
/// character. Normalization is the identity.
struct TestCaseCanonicalizer;

impl CaseCanonicalizer for TestCaseCanonicalizer {
    fn normalize_nfd(&self, text: &str) -> String {
        text.to_string()
    }
    fn fold_case(&self, text: &str) -> String {
        text.chars().flat_map(char::to_lowercase).collect()
    }
    fn normalize_nfc(&self, text: &str) -> String {
        text.to_string()
    }
}

fn add_pattern(set: &mut UrlPatternSet, pattern: &str) {
    set.add_pattern(&UrlPattern::with_pattern(UrlPattern::SCHEME_ALL, pattern));
}

#[test]
fn case_insensitive_matches_url() {
    // Registered first, before the registry is used by anything else.
    add_standard_scheme("chrome-extension", SchemeType::WithHost)
        .expect("the scheme is not registered yet");
    let mut set = UrlPatternSet::new();
    add_pattern(&mut set, "chrome-extension://*/path.html");
    let lowercase_url = gurl("chrome-extension://abcdefghijklmnoabcdefghijklmno/path.html");
    let uppercase_url = gurl("chrome-extension://abcdefghijklmnoabcdefghijklmno/Path.html");
    let icu = TestCaseCanonicalizer;
    assert!(set.matches_url(&lowercase_url));
    assert!(!set.matches_url(&uppercase_url));
    assert!(set.matches_url_with_case(&lowercase_url, false, &icu));
    assert!(set.matches_url_with_case(&uppercase_url, false, &icu));

    let mut utf_set = UrlPatternSet::new();
    add_pattern(&mut utf_set, "chrome-extension://*/caf%C3%A9.html");
    let lowercase_utf_url =
        gurl("chrome-extension://abcdefghijklmnoabcdefghijklmno/caf%C3%A9.html");
    let uppercase_utf_url =
        gurl("chrome-extension://abcdefghijklmnoabcdefghijklmno/CAF%C3%89.html");
    assert!(utf_set.matches_url(&lowercase_utf_url));
    assert!(!utf_set.matches_url(&uppercase_utf_url));
    assert!(utf_set.matches_url_with_case(&lowercase_utf_url, false, &icu));
    assert!(utf_set.matches_url_with_case(&uppercase_utf_url, false, &icu));
}
