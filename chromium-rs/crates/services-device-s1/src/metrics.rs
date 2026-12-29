// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/screen_ai/public/cpp/metrics.h` and `.cc`.
//!
//! The C++ maps a language to a histogram value with two library calls that
//! no crate has: `base::i18n::LanguageTagConverter` (canonical BCP 47 tags) and
//! `base::HashMetricName()` (a digest of the name). Both are traits here, which
//! the caller supplies.

use std::collections::BTreeMap;

use chromium_proto::services::screen_ai::proto::chrome_screen_ai::VisualAnnotation;

/// `base::i18n::LanguageTagConverter::GetInstance().FromString()`.
pub trait LanguageTagConverter {
    /// Returns the canonical tag string for `tag`, or `None` when `tag` is not
    /// a language tag that the converter knows.
    fn canonical_tag(&self, tag: &str) -> Option<String>;
}

/// `base::HashMetricName()`: the value of a histogram enum label.
pub trait MetricNameHasher {
    /// Returns the hash of `name`.
    fn hash_metric_name(&self, name: &str) -> u64;
}

/// `screen_ai::GetMostDetectedLanguageInOcrData()`.
///
/// Counts the language of each word, and returns the hash of the most
/// detected language. On a tie, the language that sorts first wins. The
/// language is written as its base language when the base and the locale are
/// the same (for example `ru-RU` becomes `ru`), because the histogram does not
/// have the other form.
pub fn get_most_detected_language_in_ocr_data(
    ocr_data: &VisualAnnotation,
    tags: &dyn LanguageTagConverter,
    hasher: &dyn MetricNameHasher,
) -> Option<u64> {
    if ocr_data.lines.is_empty() {
        return None;
    }

    // Count each detected language.
    let mut detected_language_count_map: BTreeMap<&str, usize> = BTreeMap::new();
    for line in &ocr_data.lines {
        for word in &line.words {
            if !word.language.is_empty() {
                *detected_language_count_map
                    .entry(word.language.as_str())
                    .or_insert(0) += 1;
            }
        }
    }

    // Get the most detected language.
    let mut most_detected_language = "";
    let mut most_detected_language_count = 0_usize;
    for (language, count) in &detected_language_count_map {
        if *count > most_detected_language_count {
            most_detected_language = language;
            most_detected_language_count = *count;
        }
    }

    if most_detected_language_count == 0 {
        return None;
    }

    // See tools/metrics/histograms/enums.xml, enum LocaleCodeBCP47.
    let mut language_to_log = most_detected_language.to_owned();
    let lowered = language_to_log.to_ascii_lowercase();
    let parts: Vec<&str> = lowered.split('-').filter(|part| !part.is_empty()).collect();
    if let [base, locale] = parts.as_slice() {
        if base == locale {
            language_to_log = (*base).to_owned();
        }
    }

    if let Some(canonical) = tags.canonical_tag(&language_to_log) {
        language_to_log = canonical;
    }

    Some(hasher.hash_metric_name(&language_to_log))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::services::screen_ai::proto::chrome_screen_ai::{LineBox, WordBox};

    /// Returns each tag unchanged. The C++ converter gives these tags back in
    /// their canonical form, which is the same for the tags used here.
    struct IdentityTags;

    impl LanguageTagConverter for IdentityTags {
        fn canonical_tag(&self, tag: &str) -> Option<String> {
            Some(tag.to_owned())
        }
    }

    /// FNV-1a, as a test stand-in for `base::HashMetricName()`. The tests check
    /// which name is hashed, not the digest itself.
    struct FnvHasher;

    impl MetricNameHasher for FnvHasher {
        fn hash_metric_name(&self, name: &str) -> u64 {
            name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            })
        }
    }

    fn word(language: &str) -> WordBox {
        WordBox {
            language: language.to_owned(),
            ..Default::default()
        }
    }

    fn line_with_words(languages: &[&str]) -> LineBox {
        LineBox {
            words: languages.iter().map(|language| word(language)).collect(),
            ..Default::default()
        }
    }

    fn annotation_with_lines(lines: Vec<LineBox>) -> VisualAnnotation {
        VisualAnnotation {
            lines,
            ..Default::default()
        }
    }

    fn most_detected(annotation: &VisualAnnotation) -> Option<u64> {
        get_most_detected_language_in_ocr_data(annotation, &IdentityTags, &FnvHasher)
    }

    #[test]
    fn no_languages() {
        // A line with no words.
        let annotation = annotation_with_lines(vec![LineBox::default()]);

        assert_eq!(most_detected(&annotation), None);
    }

    #[test]
    fn base_and_locale_are_different() {
        let annotation = annotation_with_lines(vec![line_with_words(&["en-US"])]);

        assert_eq!(
            most_detected(&annotation),
            Some(FnvHasher.hash_metric_name("en-US"))
        );
    }

    #[test]
    fn base_and_locale_are_same() {
        let annotation = annotation_with_lines(vec![line_with_words(&["ru-RU"])]);

        // The base language is logged, since the histogram has no `ru-RU`.
        assert_eq!(
            most_detected(&annotation),
            Some(FnvHasher.hash_metric_name("ru"))
        );
    }

    #[test]
    fn record_only_most_detected_language() {
        let annotation = annotation_with_lines(vec![line_with_words(&["en-US", "es-US", "fr-CA"])]);

        // Each language is seen once, so the first in order wins the tie.
        assert_eq!(
            most_detected(&annotation),
            Some(FnvHasher.hash_metric_name("en-US"))
        );
    }
}
