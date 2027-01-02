// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/language/core/browser/ulp_metrics_logger.h` and `.cc`.
//!
//! `base::i18n::LanguageTag` is in no crate. The logger needs only its base
//! language and whether it is undefined, and equality. Those are the
//! [`LanguageTag`] trait here. The string overloads take the parser as an
//! argument, in place of `base::i18n::GetLanguageTagFromString`.
//!
//! The UMA macros record into a [`Histograms`] that the logger holds. The
//! `UmaHistogramSparse` of a metric name records the hash of the name, cut to
//! 32 bits as the C++ `int` sample does.

use chromium_base::metrics::Histograms;
use chromium_base::metrics_hashes::hash_metric_name;

pub const INITIATION_LANGUAGE_COUNT_HISTOGRAM: &str = "LanguageUsage.ULP.Initiation.Count";
pub const INITIATION_UI_LANGUAGE_IN_ULP_HISTOGRAM: &str =
    "LanguageUsage.ULP.Initiation.ChromeUILanguageInULP";
pub const INITIATION_TRANSLATE_TARGET_IN_ULP_HISTOGRAM: &str =
    "LanguageUsage.ULP.Initiation.TranslateTargetInULP";
pub const INITIATION_TOP_ACCEPT_LANGUAGE_IN_ULP_HISTOGRAM: &str =
    "LanguageUsage.ULP.Initiation.TopAcceptLanguageInULP";
pub const INITIATION_ACCEPT_LANGUAGES_ULP_OVERLAP_HISTOGRAM: &str =
    "LanguageUsage.ULP.Initiation.AcceptLanguagesULPOverlap.Base";
pub const INITIATION_NEVER_LANGUAGES_MISSING_FROM_ULP: &str =
    "LanguageUsage.ULP.Initiation.NeverLanguagesMissingFromULP";
pub const INITIATION_NEVER_LANGUAGES_MISSING_FROM_ULP_COUNT: &str =
    "LanguageUsage.ULP.Initiation.NeverLanguagesMissingFromULP.Count";
pub const INITIATION_ACCEPT_LANGUAGES_PAGE_LANGUAGE_OVERLAP_HISTOGRAM: &str =
    "LanguagesUsage.ULP.Initiation.AcceptLanguagesPageLanguageOverlap.Base";
pub const INITIATION_PAGE_LANGUAGES_MISSING_FROM_ULP_HISTOGRAM: &str =
    "LanguagesUsage.ULP.Initiation.PageLanguagesMissingFromULP";
pub const INITIATION_PAGE_LANGUAGES_MISSING_FROM_ULP_COUNT_HISTOGRAM: &str =
    "LanguagesUsage.ULP.Initiation.PageLanguagesMissingFromULP.Count";

/// `language::ULPLanguageStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ULPLanguageStatus {
    TopULPLanguageExactMatch = 0,
    NonTopULPLanguageExactMatch = 1,
    LanguageNotInULP = 2,
    TopULPLanguageBaseMatch = 3,
    NonTopULPLanguageBaseMatch = 4,
    LanguageEmpty = 5,
}

impl ULPLanguageStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: ULPLanguageStatus = ULPLanguageStatus::LanguageEmpty;
}

/// What the logger needs from `base::i18n::LanguageTag`.
pub trait LanguageTag: Clone + PartialEq {
    /// `language_subtag()`: the base language, such as `pt` for `pt-BR`.
    fn language_subtag(&self) -> &str;

    /// `IsUndefined()`: the tag `und`.
    fn is_undefined(&self) -> bool;
}

/// `language::ULPMetricsLogger`.
#[derive(Clone, Debug, Default)]
pub struct ULPMetricsLogger {
    histograms: Histograms,
}

/// `UmaHistogramSparse` of a metric name: the sample is `HashMetricName(name)`
/// converted to the C++ `int`.
fn sparse_sample_for_name(name: &str) -> i64 {
    i64::from(hash_metric_name(name) as u32 as i32)
}

/// `HasBaseLanguageMatch`: whether a tag of `compare_languages` has the same
/// base language.
fn has_base_language_match<T: LanguageTag>(language: &T, compare_languages: &[T]) -> bool {
    let base_language = language.language_subtag();
    compare_languages
        .iter()
        .any(|compare| base_language == compare.language_subtag())
}

impl ULPMetricsLogger {
    /// Creates a logger that records into `histograms`. The clones of
    /// `histograms` share the same samples.
    pub fn new(histograms: Histograms) -> Self {
        Self { histograms }
    }

    /// The histograms that the logger records into.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// `RecordInitiationLanguageCount`: `UMA_HISTOGRAM_COUNTS_100`.
    pub fn record_initiation_language_count(&self, count: i32) {
        self.histograms
            .record(INITIATION_LANGUAGE_COUNT_HISTOGRAM, i64::from(count));
    }

    /// `RecordInitiationUILanguageInULP`: `UMA_HISTOGRAM_ENUMERATION`.
    pub fn record_initiation_ui_language_in_ulp(&self, status: ULPLanguageStatus) {
        self.histograms
            .record(INITIATION_UI_LANGUAGE_IN_ULP_HISTOGRAM, status as i64);
    }

    /// `RecordInitiationTranslateTargetInULP`: `UMA_HISTOGRAM_ENUMERATION`.
    pub fn record_initiation_translate_target_in_ulp(&self, status: ULPLanguageStatus) {
        self.histograms
            .record(INITIATION_TRANSLATE_TARGET_IN_ULP_HISTOGRAM, status as i64);
    }

    /// `RecordInitiationTopAcceptLanguageInULP`: `UMA_HISTOGRAM_ENUMERATION`.
    pub fn record_initiation_top_accept_language_in_ulp(&self, status: ULPLanguageStatus) {
        self.histograms.record(
            INITIATION_TOP_ACCEPT_LANGUAGE_IN_ULP_HISTOGRAM,
            status as i64,
        );
    }

    /// `RecordInitiationAcceptLanguagesULPOverlap`: `UMA_HISTOGRAM_PERCENTAGE`.
    pub fn record_initiation_accept_languages_ulp_overlap(&self, overlap_ratio_percent: i32) {
        self.histograms.record(
            INITIATION_ACCEPT_LANGUAGES_ULP_OVERLAP_HISTOGRAM,
            i64::from(overlap_ratio_percent),
        );
    }

    /// `RecordInitiationNeverLanguagesMissingFromULP`: one sparse sample per
    /// language, the hash of its name.
    pub fn record_initiation_never_languages_missing_from_ulp(&self, never_languages: &[String]) {
        for language in never_languages {
            self.histograms.record(
                INITIATION_NEVER_LANGUAGES_MISSING_FROM_ULP,
                sparse_sample_for_name(language),
            );
        }
    }

    /// `RecordInitiationNeverLanguagesMissingFromULPCount`:
    /// `UMA_HISTOGRAM_COUNTS_100`.
    pub fn record_initiation_never_languages_missing_from_ulp_count(&self, count: i32) {
        self.histograms.record(
            INITIATION_NEVER_LANGUAGES_MISSING_FROM_ULP_COUNT,
            i64::from(count),
        );
    }

    /// `RecordInitiationAcceptLanguagesPageLanguageOverlap`:
    /// `UMA_HISTOGRAM_PERCENTAGE`.
    pub fn record_initiation_accept_languages_page_language_overlap(&self, overlap_ratio: i32) {
        self.histograms.record(
            INITIATION_ACCEPT_LANGUAGES_PAGE_LANGUAGE_OVERLAP_HISTOGRAM,
            i64::from(overlap_ratio),
        );
    }

    /// `RecordInitiationPageLanguagesMissingFromULP`: one sparse sample per
    /// language, the hash of its name.
    pub fn record_initiation_page_languages_missing_from_ulp(&self, page_languages: &[String]) {
        for language in page_languages {
            self.histograms.record(
                INITIATION_PAGE_LANGUAGES_MISSING_FROM_ULP_HISTOGRAM,
                sparse_sample_for_name(language),
            );
        }
    }

    /// `RecordInitiationPageLanguagesMissingFromULPCount`:
    /// `UMA_HISTOGRAM_COUNTS_100`.
    pub fn record_initiation_page_languages_missing_from_ulp_count(&self, count: i32) {
        self.histograms.record(
            INITIATION_PAGE_LANGUAGES_MISSING_FROM_ULP_COUNT_HISTOGRAM,
            i64::from(count),
        );
    }

    /// `DetermineLanguageStatus` of a tag: whether `language` is in
    /// `ulp_languages`, and whether it is the first entry. An exact match is
    /// preferred to a base match.
    pub fn determine_language_status<T: LanguageTag>(
        language: &T,
        ulp_languages: &[T],
    ) -> ULPLanguageStatus {
        if language.is_undefined() {
            return ULPLanguageStatus::LanguageEmpty;
        }
        // Search for exact match of language in ulp_languages (e.g. pt-BR != pt-MZ).
        if let Some(index) = ulp_languages.iter().position(|ulp| ulp == language) {
            return if index == 0 {
                ULPLanguageStatus::TopULPLanguageExactMatch
            } else {
                ULPLanguageStatus::NonTopULPLanguageExactMatch
            };
        }
        // Now search for a base language match (e.g pt-BR == pt-MZ).
        let base_language = language.language_subtag();
        if let Some(index) = ulp_languages
            .iter()
            .position(|ulp| base_language == ulp.language_subtag())
        {
            return if index == 0 {
                ULPLanguageStatus::TopULPLanguageBaseMatch
            } else {
                ULPLanguageStatus::NonTopULPLanguageBaseMatch
            };
        }
        ULPLanguageStatus::LanguageNotInULP
    }

    /// `DetermineLanguageStatus` of a string. `parse` stands in for
    /// `base::i18n::GetLanguageTagFromString`: `None` is an invalid tag.
    pub fn determine_language_status_for_str<T: LanguageTag>(
        language: &str,
        ulp_languages: &[T],
        parse: impl Fn(&str) -> Option<T>,
    ) -> ULPLanguageStatus {
        if language.is_empty() {
            return ULPLanguageStatus::LanguageEmpty;
        }
        match parse(language) {
            None => ULPLanguageStatus::LanguageNotInULP,
            Some(language_tag) => Self::determine_language_status(&language_tag, ulp_languages),
        }
    }

    /// `LanguagesOverlapRatio` of tags: the percentage of `accept_languages`
    /// with a base match in `ulp_languages`, rounded down. Zero when there are
    /// no accept languages.
    pub fn languages_overlap_ratio<T: LanguageTag>(
        accept_languages: &[T],
        ulp_languages: &[T],
    ) -> i32 {
        if accept_languages.is_empty() {
            return 0;
        }
        let num_overlap_languages = accept_languages
            .iter()
            .filter(|language| has_base_language_match(*language, ulp_languages))
            .count();
        ((100 * num_overlap_languages) / accept_languages.len()) as i32
    }

    /// `LanguagesOverlapRatio` of strings. A string that does not parse is not
    /// a match, but it still counts in the total.
    pub fn languages_overlap_ratio_for_strings<T: LanguageTag>(
        languages: &[String],
        compare_languages: &[T],
        parse: impl Fn(&str) -> Option<T>,
    ) -> i32 {
        if languages.is_empty() {
            return 0;
        }
        let num_overlap_languages = languages
            .iter()
            .filter_map(|language| parse(language))
            .filter(|lang_tag| has_base_language_match(lang_tag, compare_languages))
            .count();
        ((100 * num_overlap_languages) / languages.len()) as i32
    }

    /// `RemoveULPLanguages`: the languages without a base match in
    /// `ulp_languages`. A string that does not parse is kept.
    pub fn remove_ulp_languages<T: LanguageTag>(
        languages: &[String],
        ulp_languages: &[T],
        parse: impl Fn(&str) -> Option<T>,
    ) -> Vec<String> {
        languages
            .iter()
            .filter(|language| match parse(language) {
                None => true,
                Some(lang_tag) => !has_base_language_match(&lang_tag, ulp_languages),
            })
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A language tag for the tests: the base language is the text before the
    /// first `-`, in lower case. `und` is undefined.
    #[derive(Clone, Debug, PartialEq)]
    struct TestLanguageTag {
        text: String,
    }

    impl LanguageTag for TestLanguageTag {
        fn language_subtag(&self) -> &str {
            self.text.split('-').next().unwrap_or("")
        }

        fn is_undefined(&self) -> bool {
            self.text == "und"
        }
    }

    /// `base::i18n::GetKnownLanguageTag`: the tags of the tests are known.
    fn known(text: &str) -> TestLanguageTag {
        TestLanguageTag {
            text: text.to_ascii_lowercase(),
        }
    }

    /// The parser of the tests: every non-empty text is a tag.
    fn parse(text: &str) -> Option<TestLanguageTag> {
        (!text.is_empty()).then(|| known(text))
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn language_count() {
        let logger = ULPMetricsLogger::default();
        logger.record_initiation_language_count(2);
        assert_eq!(
            vec![2],
            logger
                .histograms()
                .samples(INITIATION_LANGUAGE_COUNT_HISTOGRAM)
        );
    }

    #[test]
    fn ui_language_status() {
        let logger = ULPMetricsLogger::default();
        logger.record_initiation_ui_language_in_ulp(ULPLanguageStatus::TopULPLanguageExactMatch);
        assert_eq!(
            vec![ULPLanguageStatus::TopULPLanguageExactMatch as i64],
            logger
                .histograms()
                .samples(INITIATION_UI_LANGUAGE_IN_ULP_HISTOGRAM)
        );
    }

    #[test]
    fn translate_target_status() {
        let logger = ULPMetricsLogger::default();
        logger.record_initiation_translate_target_in_ulp(
            ULPLanguageStatus::NonTopULPLanguageExactMatch,
        );
        assert_eq!(
            vec![ULPLanguageStatus::NonTopULPLanguageExactMatch as i64],
            logger
                .histograms()
                .samples(INITIATION_TRANSLATE_TARGET_IN_ULP_HISTOGRAM)
        );
    }

    #[test]
    fn top_accept_language_status() {
        let logger = ULPMetricsLogger::default();
        logger.record_initiation_top_accept_language_in_ulp(ULPLanguageStatus::LanguageNotInULP);
        assert_eq!(
            vec![ULPLanguageStatus::LanguageNotInULP as i64],
            logger
                .histograms()
                .samples(INITIATION_TOP_ACCEPT_LANGUAGE_IN_ULP_HISTOGRAM)
        );
    }

    #[test]
    fn accept_languages_ulp_overlap() {
        let logger = ULPMetricsLogger::default();
        logger.record_initiation_accept_languages_ulp_overlap(21);
        assert_eq!(
            vec![21],
            logger
                .histograms()
                .samples(INITIATION_ACCEPT_LANGUAGES_ULP_OVERLAP_HISTOGRAM)
        );
    }

    #[test]
    fn never_languages_missing_from_ulp() {
        let logger = ULPMetricsLogger::default();
        logger.record_initiation_never_languages_missing_from_ulp(&strings(&["en-US", "de"]));
        assert_eq!(
            1,
            logger.histograms().count(
                INITIATION_NEVER_LANGUAGES_MISSING_FROM_ULP,
                sparse_sample_for_name("en-US")
            )
        );
        assert_eq!(
            1,
            logger.histograms().count(
                INITIATION_NEVER_LANGUAGES_MISSING_FROM_ULP,
                sparse_sample_for_name("de")
            )
        );
    }

    #[test]
    fn never_languages_missing_from_ulp_count() {
        let logger = ULPMetricsLogger::default();
        logger.record_initiation_never_languages_missing_from_ulp_count(3);
        assert_eq!(
            vec![3],
            logger
                .histograms()
                .samples(INITIATION_NEVER_LANGUAGES_MISSING_FROM_ULP_COUNT)
        );
    }

    #[test]
    fn accept_languages_page_language_overlap() {
        let logger = ULPMetricsLogger::default();
        logger.record_initiation_accept_languages_page_language_overlap(30);
        assert_eq!(
            vec![30],
            logger
                .histograms()
                .samples(INITIATION_ACCEPT_LANGUAGES_PAGE_LANGUAGE_OVERLAP_HISTOGRAM)
        );
    }

    #[test]
    fn page_languages_missing_from_ulp() {
        let logger = ULPMetricsLogger::default();
        logger.record_initiation_page_languages_missing_from_ulp(&strings(&["en-GB", "sw"]));
        assert_eq!(
            1,
            logger.histograms().count(
                INITIATION_PAGE_LANGUAGES_MISSING_FROM_ULP_HISTOGRAM,
                sparse_sample_for_name("en-GB")
            )
        );
        assert_eq!(
            1,
            logger.histograms().count(
                INITIATION_PAGE_LANGUAGES_MISSING_FROM_ULP_HISTOGRAM,
                sparse_sample_for_name("sw")
            )
        );
    }

    #[test]
    fn page_languages_missing_from_ulp_count() {
        let logger = ULPMetricsLogger::default();
        logger.record_initiation_page_languages_missing_from_ulp_count(2);
        assert_eq!(
            vec![2],
            logger
                .histograms()
                .samples(INITIATION_PAGE_LANGUAGES_MISSING_FROM_ULP_COUNT_HISTOGRAM)
        );
    }

    #[test]
    fn determine_language_status() {
        let ulp_languages = vec![
            known("en-US"),
            known("es-419"),
            known("pt-BR"),
            known("de"),
            known("fr-CA"),
        ];
        let status = |text: &str| {
            ULPMetricsLogger::determine_language_status_for_str(text, &ulp_languages, parse)
        };
        assert_eq!(ULPLanguageStatus::TopULPLanguageExactMatch, status("en-US"));
        assert_eq!(ULPLanguageStatus::NonTopULPLanguageExactMatch, status("de"));
        assert_eq!(ULPLanguageStatus::TopULPLanguageBaseMatch, status("en-GB"));
        assert_eq!(ULPLanguageStatus::NonTopULPLanguageBaseMatch, status("pt"));
        assert_eq!(ULPLanguageStatus::LanguageNotInULP, status("zu"));
        assert_eq!(ULPLanguageStatus::LanguageEmpty, status(""));
        assert_eq!(ULPLanguageStatus::LanguageEmpty, status("und"));
        assert_eq!(
            ULPLanguageStatus::TopULPLanguageExactMatch,
            ULPMetricsLogger::determine_language_status(&known("en-US"), &ulp_languages)
        );
        assert_eq!(
            ULPLanguageStatus::TopULPLanguageBaseMatch,
            ULPMetricsLogger::determine_language_status(&known("en-GB"), &ulp_languages)
        );
        assert_eq!(
            ULPLanguageStatus::LanguageEmpty,
            ULPMetricsLogger::determine_language_status(&known("und"), &ulp_languages)
        );
        assert_eq!(
            ULPLanguageStatus::LanguageNotInULP,
            ULPMetricsLogger::determine_language_status(&known("en-US"), &[])
        );
    }

    #[test]
    fn languages_overlap_ratio() {
        let languages = strings(&["en-US", "es", "pt-BR", "de", "fr-CA"]);
        let ratio = |compare: &[&str]| {
            let compare: Vec<TestLanguageTag> = compare.iter().map(|text| known(text)).collect();
            ULPMetricsLogger::languages_overlap_ratio_for_strings(&languages, &compare, parse)
        };
        assert_eq!(0, ratio(&["fi-FI", "af", "zu"]));
        assert_eq!(20, ratio(&["en-GB", "af", "zu"]));
        assert_eq!(20, ratio(&["en", "af", "zu"]));
        assert_eq!(40, ratio(&["en-US", "af", "zu", "es"]));
        assert_eq!(60, ratio(&["en-US", "af", "pt-BR", "es"]));
        assert_eq!(60, ratio(&["en", "af", "pt", "es"]));
        assert_eq!(60, ratio(&["en", "af", "pt-PT", "es"]));
        assert_eq!(80, ratio(&["en-US", "af", "pt-BR", "es", "de"]));
        assert_eq!(100, ratio(&["en-US", "af", "pt-BR", "es", "de", "fr-CA"]));

        let language_tags = vec![
            known("en-US"),
            known("es"),
            known("pt-BR"),
            known("de"),
            known("fr-CA"),
        ];
        let compare = vec![known("en-US"), known("af"), known("zu"), known("es")];
        assert_eq!(
            40,
            ULPMetricsLogger::languages_overlap_ratio(&language_tags, &compare)
        );
    }

    #[test]
    fn languages_overlap_ratio_of_nothing_is_zero() {
        let compare = vec![known("en-US")];
        assert_eq!(
            0,
            ULPMetricsLogger::languages_overlap_ratio_for_strings(&[], &compare, parse)
        );
        assert_eq!(
            0,
            ULPMetricsLogger::languages_overlap_ratio::<TestLanguageTag>(&[], &compare)
        );
    }

    #[test]
    fn remove_ulp_languages() {
        let ulp_languages = vec![known("en-US"), known("es"), known("pt-BR"), known("de")];
        assert_eq!(
            strings(&["af", "am", "as"]),
            ULPMetricsLogger::remove_ulp_languages(
                &strings(&["af", "en", "am", "as"]),
                &ulp_languages,
                parse
            )
        );
        assert_eq!(
            strings(&["af", "am", "as"]),
            ULPMetricsLogger::remove_ulp_languages(
                &strings(&["en-GB", "af", "en-AU", "am", "pt", "as"]),
                &ulp_languages,
                parse
            )
        );
        assert!(ULPMetricsLogger::remove_ulp_languages(
            &strings(&["en", "pt-BR", "es-MX"]),
            &ulp_languages,
            parse
        )
        .is_empty());
    }

    #[test]
    fn unparsable_languages_are_kept_and_not_matched() {
        // A string that the parser rejects is never a match. It is kept by
        // `remove_ulp_languages`, and it counts in the total of the ratio.
        let reject_empty = |text: &str| parse(text).filter(|_| !text.is_empty());
        let ulp_languages = vec![known("en-US")];
        assert_eq!(
            strings(&["af", ""]),
            ULPMetricsLogger::remove_ulp_languages(
                &strings(&["af", ""]),
                &ulp_languages,
                reject_empty
            )
        );
        let compare = vec![known("en")];
        assert_eq!(
            50,
            ULPMetricsLogger::languages_overlap_ratio_for_strings(
                &strings(&["en", ""]),
                &compare,
                reject_empty
            )
        );
    }

    #[test]
    fn status_values_and_max() {
        assert_eq!(5, ULPLanguageStatus::MAX_VALUE as i32);
        assert_eq!(3, ULPLanguageStatus::TopULPLanguageBaseMatch as i32);
    }
}
