// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/common/string_cleaning.{h,cc}`.
//!
//! The C++ functions read the URL parser, the IDN tables and ICU from global
//! state. Here they take a [`FormatterEnv`] for the formatter, and a
//! [`TextServices`] for `base::i18n::ToLower`.

use chromium_base::escape::unescape_rule;
use components_url_formatter_s2::offset_adjuster::Adjustments;
use components_url_formatter_s2::url_formatter::{
    format_url_with_adjustments, FormatterEnv, FORMAT_URL_OMIT_USERNAME_PASSWORD,
};
use third_party_api::icu::TextServices;
use url_s2::gurl::GURL;

/// `kCleanedUpUrlMaxLength`.
const CLEANED_UP_URL_MAX_LENGTH: usize = 1024;
/// `kCleanedUpTitleMaxLength`.
const CLEANED_UP_TITLE_MAX_LENGTH: usize = 1024;

/// `TruncateUrl`: the spec, cut to `CLEANED_UP_URL_MAX_LENGTH` bytes. The cut
/// is moved before a percent escape that would be split.
fn truncate_url(url: &[u8]) -> &[u8] {
    if url.len() <= CLEANED_UP_URL_MAX_LENGTH {
        return url;
    }
    // If we're in the middle of an escape sequence, truncate just before it.
    if url.get(CLEANED_UP_URL_MAX_LENGTH - 1) == Some(&b'%') {
        return url.get(..CLEANED_UP_URL_MAX_LENGTH - 1).unwrap_or(url);
    }
    if url.get(CLEANED_UP_URL_MAX_LENGTH - 2) == Some(&b'%') {
        return url.get(..CLEANED_UP_URL_MAX_LENGTH - 2).unwrap_or(url);
    }
    url.get(..CLEANED_UP_URL_MAX_LENGTH).unwrap_or(url)
}

/// `omnibox::CleanUpUrlForMatching`: the lower-case display form of `gurl`,
/// without the username and password, for matching. A URL longer than
/// 1024 bytes is cut first. `adjustments`, when given, gets the changes made
/// to `gurl`.
///
/// # Panics
///
/// In debug builds, panics if `gurl` is not valid (the `DCHECK`).
pub fn clean_up_url_for_matching(
    env: &FormatterEnv<'_>,
    text: &dyn TextServices,
    gurl: &GURL,
    adjustments: Option<&mut Adjustments>,
) -> Vec<u16> {
    debug_assert!(gurl.is_valid());

    // Avoid re-parsing the URL when no truncation is needed (the common case).
    let spec = gurl.spec();
    let truncated_url =
        (spec.len() > CLEANED_UP_URL_MAX_LENGTH).then(|| env.url.gurl(truncate_url(spec)));
    let url_to_format = truncated_url.as_ref().unwrap_or(gurl);

    let mut tmp_adjustments = Adjustments::new();
    let adjustments = adjustments.unwrap_or(&mut tmp_adjustments);
    let formatted = format_url_with_adjustments(
        env,
        url_to_format,
        FORMAT_URL_OMIT_USERNAME_PASSWORD,
        unescape_rule::SPACES
            | unescape_rule::PATH_SEPARATORS
            | unescape_rule::URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS,
        None,
        None,
        adjustments,
    );
    text.to_lower(&formatted)
}

/// `omnibox::CleanUpTitleForMatching`: the lower-case title, cut to 1024
/// characters.
pub fn clean_up_title_for_matching(text: &dyn TextServices, title: &[u16]) -> Vec<u16> {
    let title = title.get(..CLEANED_UP_TITLE_MAX_LENGTH).unwrap_or(title);
    text.to_lower(title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    use components_regional_capabilities_s1::url_env::UrlEnv;
    use components_sync_s3::idn_spoof_checker_types::{
        IdnSpoofCheckerResult, SkeletonType, TopDomainEntry,
    };
    use components_url_formatter_s2::url_formatter::{IdnSpoofChecker, Skeletons, Uidna};
    use net_base_s1::registry_controlled_domain::RuleList;
    use third_party_api::icu::{Idna, WordSegment};

    /// ASCII host names only: the stand-in for `url::IDNToASCII`.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            host.iter().all(|&c| c < 0x80).then(|| host.to_vec())
        }
    }

    /// The IDN checks, which never find a spoof.
    struct NoIdnSpoofChecker;

    impl IdnSpoofChecker for NoIdnSpoofChecker {
        fn safe_to_display_as_unicode(
            &self,
            _label: &[u16],
            _top_level_domain: &[u8],
            _top_level_domain_unicode: &[u16],
        ) -> IdnSpoofCheckerResult {
            IdnSpoofCheckerResult::None
        }

        fn get_similar_top_domain(&self, _host: &[u16]) -> TopDomainEntry {
            TopDomainEntry::default()
        }

        fn get_skeletons(&self, _host: &[u16]) -> Skeletons {
            BTreeSet::new()
        }

        fn is_top_domain(&self, _url: &GURL) -> bool {
            false
        }

        fn is_domain_and_registry_a_top_domain(&self, _domain_and_registry: &str) -> bool {
            false
        }

        fn lookup_skeleton_in_top_domains(
            &self,
            _skeleton: &str,
            _skeleton_type: SkeletonType,
        ) -> TopDomainEntry {
            TopDomainEntry::default()
        }

        fn maybe_remove_diacritics(&self, host: &[u16]) -> Vec<u16> {
            host.to_vec()
        }
    }

    /// ICU's UIDNA, which is not ported. It never converts a label.
    struct NoUidna;

    impl Uidna for NoUidna {
        fn label_to_unicode(&self, _label: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    /// The ICU calls of the tests. Only `to_lower` is used here: it maps ASCII
    /// letters, as the test strings are ASCII.
    struct AsciiIcu;

    impl TextServices for AsciiIcu {
        fn word_segments(&self, _text: &[u16]) -> Option<Vec<WordSegment>> {
            None
        }

        fn to_lower(&self, text: &[u16]) -> Vec<u16> {
            text.iter()
                .map(|&c| match u8::try_from(c) {
                    Ok(byte) => u16::from(byte.to_ascii_lowercase()),
                    Err(_) => c,
                })
                .collect()
        }

        fn string_search_ignoring_case_and_accents(
            &self,
            _find_this: &[u16],
            _in_this: &[u16],
        ) -> Option<(usize, usize)> {
            None
        }
    }

    fn suffixes() -> RuleList {
        RuleList::new(&["com", "org", "uk", "co.uk"], &["appspot.com"])
    }

    /// Runs `f` with a formatter environment for the tests.
    fn with_env<R>(f: impl FnOnce(&FormatterEnv<'_>) -> R) -> R {
        let idna = AsciiIdna;
        let rules = suffixes();
        let idn = NoIdnSpoofChecker;
        let uidna = NoUidna;
        f(&FormatterEnv {
            url: UrlEnv::new(&idna, &rules),
            idn: &idn,
            uidna: &uidna,
        })
    }

    /// `CleanUpUrlForMatching(GURL(spec), nullptr)`.
    fn clean(env: &FormatterEnv<'_>, spec: &str) -> Vec<u16> {
        let gurl = env.url.gurl(spec.as_bytes());
        clean_up_url_for_matching(env, &AsciiIcu, &gurl, None)
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn cleans_up_url_for_matching() {
        with_env(|env| {
            assert_eq!(clean(env, "http://foo.com"), utf16("http://foo.com/"));
            assert_eq!(clean(env, "http://Foo.com"), utf16("http://foo.com/"));
        });
    }

    #[test]
    fn clean_up_url_for_matching_short_url_skips_truncation() {
        with_env(|env| {
            let result = clean(env, "http://www.example.com/path?q=hello#frag");
            assert!(!result.is_empty());
            assert_eq!(result, utf16("http://www.example.com/path?q=hello#frag"));
        });
    }

    #[test]
    fn clean_up_url_for_matching_long_url_truncates() {
        with_env(|env| {
            let long_path = "a".repeat(1100);
            let long_url = format!("http://www.example.com/{long_path}");
            let gurl = env.url.gurl(long_url.as_bytes());
            assert!(gurl.is_valid());
            let result = clean_up_url_for_matching(env, &AsciiIcu, &gurl, None);
            // Shorter than the original, with room for the formatting.
            assert!(result.len() <= 1024 + 20);
            assert!(!result.is_empty());
        });
    }

    #[test]
    fn clean_up_url_for_matching_with_credentials() {
        with_env(|env| {
            let result = clean(env, "http://user:pass@www.example.com/");
            let text = String::from_utf16_lossy(&result);
            assert!(!text.contains("user"));
            assert!(!text.contains("pass"));
            assert!(text.contains("www.example.com"));
        });
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn clean_up_empty_url_for_matching() {
        with_env(|env| {
            // The DCHECK of the C++ test: an empty URL is not valid.
            let _ = clean(env, "");
        });
    }

    #[test]
    fn cleans_up_title_for_matching() {
        assert_eq!(
            clean_up_title_for_matching(&AsciiIcu, &utf16("Example Title")),
            utf16("example title")
        );

        // A long title is cut to 1024 characters.
        let long_title = vec![u16::from(b'A'); 2000];
        assert_eq!(
            clean_up_title_for_matching(&AsciiIcu, &long_title).len(),
            1024
        );

        assert!(clean_up_title_for_matching(&AsciiIcu, &[]).is_empty());
    }

    #[test]
    fn truncate_url_moves_the_cut_before_an_escape() {
        // A '%' at index 1023 is cut off with the byte after the cut.
        let mut url = vec![b'a'; 1100];
        url[1023] = b'%';
        assert_eq!(truncate_url(&url).len(), 1023);

        // A '%' at index 1022 is cut off too.
        let mut url = vec![b'a'; 1100];
        url[1022] = b'%';
        assert_eq!(truncate_url(&url).len(), 1022);

        // Otherwise the cut is at 1024 bytes.
        let url = vec![b'a'; 1100];
        assert_eq!(truncate_url(&url).len(), 1024);

        // A URL of 1024 bytes or less is not cut.
        let url = vec![b'a'; 1024];
        assert_eq!(truncate_url(&url).len(), 1024);
    }
}
