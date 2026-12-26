// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/url_prefix.h` and `.cc`.
//!
//! The C++ lower-cases with `base::i18n::ToLower`, which is ICU. Here the
//! caller supplies `TextServices::to_lower`.

use std::sync::LazyLock;

use third_party_api::icu::TextServices;

/// `URLPrefix`: a prefix that a URL may start with, and how many components
/// of the URL it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlPrefix {
    /// Lower-case prefix, as UTF-16.
    pub prefix: Vec<u16>,
    pub num_components: usize,
}

impl UrlPrefix {
    /// The C++ constructor `URLPrefix(lower_prefix, num_components)`.
    pub fn new(lower_prefix: &[u16], num_components: usize) -> Self {
        Self {
            prefix: lower_prefix.to_vec(),
            num_components,
        }
    }
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `URLPrefixes`, in the order of `URLPrefix::GetURLPrefixes`.
static URL_PREFIXES: LazyLock<Vec<UrlPrefix>> = LazyLock::new(|| {
    vec![
        UrlPrefix::new(&utf16("http://www."), 2),
        UrlPrefix::new(&utf16("https://www."), 2),
        UrlPrefix::new(&utf16("ftp://www."), 2),
        UrlPrefix::new(&utf16("http://"), 1),
        UrlPrefix::new(&utf16("https://"), 1),
        UrlPrefix::new(&utf16("ftp://"), 1),
        UrlPrefix::new(&[], 0),
    ]
});

/// The `www_prefix` of `BestURLPrefixWithWWWCase`.
static WWW_PREFIX: LazyLock<UrlPrefix> = LazyLock::new(|| UrlPrefix::new(&utf16("www."), 1));

/// `URLPrefix::GetURLPrefixes`.
pub fn get_url_prefixes() -> &'static [UrlPrefix] {
    &URL_PREFIXES
}

/// `BestURLPrefixInternal`: the first prefix of `get_url_prefixes()` that
/// `lower_text` starts with, after `lower_prefix_suffix`.
fn best_url_prefix_internal(
    lower_text: &[u16],
    lower_prefix_suffix: &[u16],
) -> Option<&'static UrlPrefix> {
    get_url_prefixes()
        .iter()
        .find(|prefix| starts_with_suffixed(lower_text, &prefix.prefix, lower_prefix_suffix))
}

/// Whether `text` starts with `prefix` followed by `suffix`, as
/// `base::StartsWith(text, prefix + suffix)` does.
fn starts_with_suffixed(text: &[u16], prefix: &[u16], suffix: &[u16]) -> bool {
    text.strip_prefix(prefix)
        .is_some_and(|rest| rest.starts_with(suffix))
}

/// `BestURLPrefixWithWWWCase`: as [`best_url_prefix_internal`], but a `www.`
/// prefix that covers fewer components than the best prefix wins.
fn best_url_prefix_with_www_case(
    lower_text: &[u16],
    lower_prefix_suffix: &[u16],
) -> Option<&'static UrlPrefix> {
    let mut best_prefix = best_url_prefix_internal(lower_text, lower_prefix_suffix);
    if best_prefix.is_none_or(|best| best.num_components < WWW_PREFIX.num_components)
        && starts_with_suffixed(lower_text, &WWW_PREFIX.prefix, lower_prefix_suffix)
    {
        best_prefix = Some(&WWW_PREFIX);
    }
    best_prefix
}

/// `URLPrefix::BestURLPrefix`: the best prefix of `text` for `prefix_suffix`,
/// or `None`.
pub fn best_url_prefix(
    icu: &dyn TextServices,
    text: &[u16],
    prefix_suffix: &[u16],
) -> Option<&'static UrlPrefix> {
    best_url_prefix_internal(&icu.to_lower(text), &icu.to_lower(prefix_suffix))
}

/// `URLPrefix::GetInlineAutocompleteOffset`: the offset in `text` where the
/// input ends after the prefix, or `None` (the C++ `std::u16string::npos`).
pub fn get_inline_autocomplete_offset(
    icu: &dyn TextServices,
    input: &[u16],
    fixed_up_input: &[u16],
    allow_www_prefix_without_scheme: bool,
    text: &[u16],
) -> Option<usize> {
    let lower_text = icu.to_lower(text);
    let lower_input = icu.to_lower(input);
    let best_for = |lower_suffix: &[u16]| {
        if allow_www_prefix_without_scheme {
            best_url_prefix_with_www_case(&lower_text, lower_suffix)
        } else {
            best_url_prefix_internal(&lower_text, lower_suffix)
        }
    };
    let mut best_prefix = best_for(&lower_input);
    let mut matching_string = input;
    if best_prefix.is_none() && !fixed_up_input.is_empty() && fixed_up_input != input {
        let lower_fixed_up_input = icu.to_lower(fixed_up_input);
        best_prefix = best_for(&lower_fixed_up_input);
        matching_string = fixed_up_input;
    }
    best_prefix.map(|prefix| prefix.prefix.len() + matching_string.len())
}

#[cfg(test)]
mod tests {
    use third_party_api::icu::{TextServices, WordSegment};

    use super::*;

    /// Lower-cases with the Unicode mapping of the standard library. The other
    /// ICU calls are not used by these functions.
    struct LowerOnlyServices;

    impl TextServices for LowerOnlyServices {
        fn word_segments(&self, _text: &[u16]) -> Option<Vec<WordSegment>> {
            None
        }

        fn to_lower(&self, text: &[u16]) -> Vec<u16> {
            String::from_utf16_lossy(text)
                .to_lowercase()
                .encode_utf16()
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

    #[test]
    fn best_url_prefix_test() {
        let icu = LowerOnlyServices;
        let cases: [(&str, &str, &str); 11] = [
            ("https://www.yandex.ru", "", "https://www."),
            ("http://www.yandex.ru", "", "http://www."),
            ("ftp://www.yandex.ru", "", "ftp://www."),
            ("https://yandex.ru", "", "https://"),
            ("http://yandex.ru", "", "http://"),
            ("ftp://yandex.ru", "", "ftp://"),
            ("HTTPS://www.yandex.ru", "", "https://www."),
            ("http://WWW.yandex.ru", "", "http://www."),
            ("http://www.yandex.ru", "yan", "http://www."),
            ("https://www.yandex.ru", "YaN", "https://www."),
            ("https://www.yandex.ru", "index", ""),
        ];
        for (text, prefix_suffix, expected_prefix) in cases {
            let prefix = best_url_prefix(&icu, &utf16(text), &utf16(prefix_suffix));
            if expected_prefix.is_empty() {
                assert!(prefix.is_none(), "{text} {prefix_suffix}");
            } else {
                let prefix = prefix.map(|p| p.prefix.clone());
                assert_eq!(
                    prefix,
                    Some(utf16(expected_prefix)),
                    "{text} {prefix_suffix}"
                );
            }
        }
    }
}
