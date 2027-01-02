// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/language/core/browser/language_usage_metrics.{h,cc}`.
//!
//! `LanguageUsageMetrics` records the languages of the user as UMA histograms.
//! The samples go to a [`Histograms`] that the caller passes in, in place of the
//! process-wide UMA functions.

use std::collections::BTreeSet;

use chromium_base::metrics::Histograms;
use components_web_distiller_s1::url_language_histogram::UrlLanguageHistogram;

/// `UMA_HISTOGRAM_COUNTS_100` of the number of accept languages.
const ACCEPT_LANGUAGE_COUNT_HISTOGRAM: &str = "LanguageUsage.AcceptLanguage.Count";
/// The sparse histogram of the language hashes of the accept languages.
const ACCEPT_LANGUAGE_HISTOGRAM: &str = "LanguageUsage.AcceptLanguage";
/// The sparse histogram of the first accept language.
const FIRST_ACCEPT_LANGUAGE_HISTOGRAM: &str = "LanguageUsage.AcceptLanguage.FirstAcceptLanguage";
/// The sparse histogram of the most frequent page languages.
const MOST_FREQUENT_PAGE_LANGUAGES_HISTOGRAM: &str = "LanguageUsage.MostFrequentPageLanguages";
/// The smallest frequency of a page language that is recorded.
const MIN_LANGUAGE_FREQUENCY: f32 = 0.05;

/// Methods to record language usage as UMA histograms. The class has no state.
pub struct LanguageUsageMetrics;

impl LanguageUsageMetrics {
    /// Records the accept languages. `accept_languages` is a case-insensitive
    /// comma-separated list of languages or locales of the form `xx`, `xx-YY` or
    /// `xx_YY`. The country code is ignored, so `xx` and `XX-YY` are recorded as
    /// one language.
    pub fn record_accept_languages(histograms: &Histograms, accept_languages: &[u8]) {
        let languages = parse_accept_languages(accept_languages);
        let count = i64::try_from(languages.len()).unwrap_or(i64::MAX);
        histograms.record(ACCEPT_LANGUAGE_COUNT_HISTOGRAM, count);
        for &language_code in &languages {
            histograms.record(ACCEPT_LANGUAGE_HISTOGRAM, i64::from(language_code));
        }
        if let Some(&first) = languages.first() {
            histograms.record(FIRST_ACCEPT_LANGUAGE_HISTOGRAM, i64::from(first));
        }
    }

    /// Records the detected page languages. Each language is counted once, and
    /// languages with a frequency below 0.05 are ignored. Country codes are
    /// ignored.
    pub fn record_page_languages(
        histograms: &Histograms,
        language_counts: &UrlLanguageHistogram<'_>,
    ) {
        for language_info in language_counts.get_top_languages() {
            if language_info.frequency < MIN_LANGUAGE_FREQUENCY {
                continue;
            }
            let language_code = to_language_code_hash(language_info.language_code.as_bytes());
            if language_code != 0 {
                histograms.record(
                    MOST_FREQUENT_PAGE_LANGUAGES_HISTOGRAM,
                    i64::from(language_code),
                );
            }
        }
    }

    /// Maps a locale to its language hash, which is used in the enum
    /// `LanguageName`. Returns 0 for an error. The hash is the bytes of the
    /// lowercased language part, before any `-` or `_`, shifted into an `i32`.
    pub fn to_language_code_hash(locale: &[u8]) -> i32 {
        to_language_code_hash(locale)
    }
}

/// `ToLanguageCodeHash`. Characters are folded to lowercase, and only `a` to `z`
/// are accepted. Up to four characters fit in the `i32`, and a fifth one is an
/// error.
fn to_language_code_hash(locale: &[u8]) -> i32 {
    let end = locale
        .iter()
        .position(|&byte| byte == b'-' || byte == b'_')
        .unwrap_or(locale.len());
    let language_part = locale.get(..end).unwrap_or(locale);
    let mut language_code: i32 = 0;
    for (index, &byte) in language_part.iter().enumerate() {
        if index == std::mem::size_of::<i32>() {
            return 0;
        }
        let byte = byte.to_ascii_lowercase();
        if !byte.is_ascii_lowercase() {
            return 0;
        }
        language_code = language_code.wrapping_shl(8).wrapping_add(i32::from(byte));
    }
    language_code
}

/// `ParseAcceptLanguages`. Empty entries and entries that are not languages are
/// skipped, and a language that was seen before is not added again.
fn parse_accept_languages(accept_languages: &[u8]) -> Vec<i32> {
    let mut visited_languages = BTreeSet::new();
    let mut languages = Vec::new();
    for locale in accept_languages.split(|&byte| byte == b',') {
        let language_hash = to_language_code_hash(locale);
        if language_hash != 0 && visited_languages.insert(language_hash) {
            languages.push(language_hash);
        }
    }
    languages
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::pref_registry::RegisteredPrefType;
    use components_prefs_s1::writeable_pref_store::LOSSY_PREF_WRITE_FLAG;
    use components_prefs_s2::pref_service::PrefService;
    use components_web_distiller_s1::url_language_histogram::UrlLanguageHistogram;

    use super::*;

    /// The ids of the languages, as `ToLanguageCodeHash` gives them.
    const EN: (&str, i32) = ("en", 25966);
    const ES: (&str, i32) = ("es", 25971);
    const JP: (&str, i32) = ("ja", 27233);

    /// The preference that `UrlLanguageHistogram::RegisterProfilePrefs` registers.
    const URL_LANGUAGE_HISTOGRAM_COUNTERS: &str = "language_model_counters";

    /// A profile pref service with the counters of the page languages.
    fn make_prefs() -> Rc<PrefService> {
        crate::test_prefs::make_prefs(|registry| {
            registry.register_preference(
                URL_LANGUAGE_HISTOGRAM_COUNTERS,
                Value::Dict(Dict::new()),
                LOSSY_PREF_WRITE_FLAG,
                RegisteredPrefType::Other,
            );
        })
    }

    fn visit_page(histogram: &UrlLanguageHistogram<'_>, language: &str, count: usize) {
        for _ in 0..count {
            histogram.on_page_visited(language);
        }
    }

    #[test]
    fn record_page_language_counts() {
        let prefs = make_prefs();
        let url_histogram = UrlLanguageHistogram::new(&prefs);
        let histograms = Histograms::default();
        let histogram_name = MOST_FREQUENT_PAGE_LANGUAGES_HISTOGRAM;

        // Nothing is recorded with fewer than 10 page visits.
        visit_page(&url_histogram, EN.0, 8);
        visit_page(&url_histogram, ES.0, 1);
        LanguageUsageMetrics::record_page_languages(&histograms, &url_histogram);
        assert_eq!(histograms.total(histogram_name), 0);

        // Recording works at 10 page visits.
        visit_page(&url_histogram, EN.0, 1);
        LanguageUsageMetrics::record_page_languages(&histograms, &url_histogram);
        assert_eq!(histograms.total(histogram_name), 2);
        assert_eq!(histograms.count(histogram_name, i64::from(EN.1)), 1);
        assert_eq!(histograms.count(histogram_name, i64::from(ES.1)), 1);

        // Languages with a frequency below 0.05 are not recorded.
        visit_page(&url_histogram, EN.0, 28); // 37/40
        visit_page(&url_histogram, ES.0, 1); // 2/40, exactly 0.05
        visit_page(&url_histogram, JP.0, 1); // 1/40, below 0.05
        LanguageUsageMetrics::record_page_languages(&histograms, &url_histogram);
        assert_eq!(histograms.total(histogram_name), 4);
        assert_eq!(histograms.count(histogram_name, i64::from(EN.1)), 2);
        assert_eq!(histograms.count(histogram_name, i64::from(ES.1)), 2);
        assert_eq!(histograms.count(histogram_name, i64::from(JP.1)), 0);
    }

    #[test]
    fn record_accept_languages() {
        let histograms = Histograms::default();

        assert_eq!(histograms.total(ACCEPT_LANGUAGE_HISTOGRAM), 0);
        assert_eq!(histograms.total(ACCEPT_LANGUAGE_COUNT_HISTOGRAM), 0);
        assert_eq!(histograms.total(FIRST_ACCEPT_LANGUAGE_HISTOGRAM), 0);

        LanguageUsageMetrics::record_accept_languages(&histograms, b"en");
        LanguageUsageMetrics::record_accept_languages(&histograms, b"en");
        assert_eq!(histograms.total(ACCEPT_LANGUAGE_HISTOGRAM), 2);
        assert_eq!(
            histograms.count(ACCEPT_LANGUAGE_HISTOGRAM, i64::from(EN.1)),
            2
        );
        assert_eq!(histograms.total(ACCEPT_LANGUAGE_COUNT_HISTOGRAM), 2);
        assert_eq!(histograms.count(ACCEPT_LANGUAGE_COUNT_HISTOGRAM, 1), 2);
        assert_eq!(histograms.total(FIRST_ACCEPT_LANGUAGE_HISTOGRAM), 2);
        assert_eq!(
            histograms.count(FIRST_ACCEPT_LANGUAGE_HISTOGRAM, i64::from(EN.1)),
            2
        );

        LanguageUsageMetrics::record_accept_languages(&histograms, b"en,es");
        assert_eq!(histograms.total(ACCEPT_LANGUAGE_HISTOGRAM), 4);
        assert_eq!(
            histograms.count(ACCEPT_LANGUAGE_HISTOGRAM, i64::from(EN.1)),
            3
        );
        assert_eq!(
            histograms.count(ACCEPT_LANGUAGE_HISTOGRAM, i64::from(ES.1)),
            1
        );
        assert_eq!(histograms.total(ACCEPT_LANGUAGE_COUNT_HISTOGRAM), 3);
        assert_eq!(histograms.count(ACCEPT_LANGUAGE_COUNT_HISTOGRAM, 1), 2);
        assert_eq!(histograms.count(ACCEPT_LANGUAGE_COUNT_HISTOGRAM, 2), 1);
        assert_eq!(histograms.total(FIRST_ACCEPT_LANGUAGE_HISTOGRAM), 3);
        assert_eq!(
            histograms.count(FIRST_ACCEPT_LANGUAGE_HISTOGRAM, i64::from(EN.1)),
            3
        );

        LanguageUsageMetrics::record_accept_languages(&histograms, b"en,es,ja-JP");
        assert_eq!(histograms.total(ACCEPT_LANGUAGE_HISTOGRAM), 7);
        assert_eq!(
            histograms.count(ACCEPT_LANGUAGE_HISTOGRAM, i64::from(EN.1)),
            4
        );
        assert_eq!(
            histograms.count(ACCEPT_LANGUAGE_HISTOGRAM, i64::from(ES.1)),
            2
        );
        assert_eq!(
            histograms.count(ACCEPT_LANGUAGE_HISTOGRAM, i64::from(JP.1)),
            1
        );
        assert_eq!(histograms.total(ACCEPT_LANGUAGE_COUNT_HISTOGRAM), 4);
        assert_eq!(histograms.count(ACCEPT_LANGUAGE_COUNT_HISTOGRAM, 1), 2);
        assert_eq!(histograms.count(ACCEPT_LANGUAGE_COUNT_HISTOGRAM, 2), 1);
        assert_eq!(histograms.count(ACCEPT_LANGUAGE_COUNT_HISTOGRAM, 3), 1);
        assert_eq!(histograms.total(FIRST_ACCEPT_LANGUAGE_HISTOGRAM), 4);
        assert_eq!(
            histograms.count(FIRST_ACCEPT_LANGUAGE_HISTOGRAM, i64::from(EN.1)),
            4
        );
    }

    #[test]
    fn parse_accept_languages_cases() {
        const ENGLISH: i32 = 25966;
        const SPANISH: i32 = 25971;
        const JAPANESE: i32 = 27233;

        // Basic single language case.
        assert_eq!(parse_accept_languages(b"ja"), vec![JAPANESE]);
        // Empty language.
        assert!(parse_accept_languages(b"").is_empty());
        // Country code is ignored.
        assert_eq!(parse_accept_languages(b"ja-JP"), vec![JAPANESE]);
        // Case is ignored.
        assert_eq!(parse_accept_languages(b"Ja-jP"), vec![JAPANESE]);
        // Underscore as the separator.
        assert_eq!(parse_accept_languages(b"ja_JP"), vec![JAPANESE]);
        // The result contains the same language code only once.
        assert_eq!(parse_accept_languages(b"ja-JP,ja"), vec![JAPANESE]);
        // Basic two languages case.
        assert_eq!(parse_accept_languages(b"en,ja"), vec![ENGLISH, JAPANESE]);
        // Multiple languages.
        assert_eq!(
            parse_accept_languages(b"ja-JP,en,es,ja,en-US"),
            vec![JAPANESE, ENGLISH, SPANISH]
        );
        // Two empty languages.
        assert!(parse_accept_languages(b",").is_empty());
        // Trailing comma.
        assert_eq!(parse_accept_languages(b"ja,"), vec![JAPANESE]);
        // Leading comma.
        assert_eq!(parse_accept_languages(b",es"), vec![SPANISH]);
        // Combination of invalid and valid.
        assert_eq!(parse_accept_languages(b"1234,en"), vec![ENGLISH]);
    }

    #[test]
    fn to_language_code_hash_cases() {
        const SPANISH: i32 = 25971;
        const JAPANESE: i32 = 27233;

        // Basic case.
        assert_eq!(LanguageUsageMetrics::to_language_code_hash(b"ja"), JAPANESE);
        // Case is ignored.
        assert_eq!(LanguageUsageMetrics::to_language_code_hash(b"Es"), SPANISH);
        // Country code is ignored.
        assert_eq!(
            LanguageUsageMetrics::to_language_code_hash(b"ja-JP"),
            JAPANESE
        );
        // Invalid locales are considered as unknown language.
        assert_eq!(LanguageUsageMetrics::to_language_code_hash(b""), 0);
        assert_eq!(LanguageUsageMetrics::to_language_code_hash(b"1234"), 0);
        // "xx" is not acceptable because it doesn't exist in ISO 639-1 table.
        // However, LanguageUsageMetrics doesn't tell what code is valid.
        assert_eq!(LanguageUsageMetrics::to_language_code_hash(b"xx"), 30840);
    }

    #[test]
    fn to_language_code_hash_limits_the_length() {
        // Four letters fit in the integer, the fifth is an error.
        assert_eq!(
            LanguageUsageMetrics::to_language_code_hash(b"zzzz"),
            0x7a7a_7a7a
        );
        assert_eq!(LanguageUsageMetrics::to_language_code_hash(b"zzzzz"), 0);
        // Bytes that are not ASCII letters are an error. An empty language part,
        // as in "-en", is an error too.
        assert_eq!(
            LanguageUsageMetrics::to_language_code_hash("é".as_bytes()),
            0
        );
        assert_eq!(LanguageUsageMetrics::to_language_code_hash(b"-en"), 0);
    }
}
