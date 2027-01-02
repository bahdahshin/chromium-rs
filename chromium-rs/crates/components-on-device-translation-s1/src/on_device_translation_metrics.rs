// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/on_device_translation/metrics.{h,cc}`.
//!
//! The histograms are recorded in a [`Histograms`] that the caller passes in.

use chromium_base::metrics::Histograms;
use components_compose_s1::supported_languages::{to_supported_language, SupportedLanguage};

/// The offset that multiplies the source language in a language pair sample.
const LANGUAGE_PAIR_OFFSET: i64 = 1000;
/// The product name of the Translator API metrics.
const TRANSLATOR_API_NAME: &str = "TranslatorApi";
/// The product name of the on-device translation metrics.
const ON_DEVICE_TRANSLATION_NAME: &str = "OnDeviceTranslation";

// The language pair sample must fit into one offset.
const _: () = assert!(
    (SupportedLanguage::MAX_VALUE as i64) < LANGUAGE_PAIR_OFFSET,
    "the language pair offset must be larger than every language"
);

fn get_source_uma_name_for_api(product_name: &str, action_name: &str) -> String {
    format!("Translate.{product_name}.{action_name}.SourceLanguage")
}

fn get_target_uma_name_for_api(product_name: &str, action_name: &str) -> String {
    format!("Translate.{product_name}.{action_name}.TargetLanguage")
}

fn get_pair_uma_name_for_api(product_name: &str, action_name: &str) -> String {
    format!("Translate.{product_name}.{action_name}.LanguagePair")
}

fn get_translation_length_uma_for_source_language(product_name: &str, source_lang: &str) -> String {
    format!("Translate.{product_name}.SourceLanguage.{source_lang}.TranslationLength")
}

fn get_translation_length_uma_for_target_language(product_name: &str, target_lang: &str) -> String {
    format!("Translate.{product_name}.TargetLanguage.{target_lang}.TranslationLength")
}

/// `RecordLanguageUma`: records a language code for a histogram. A code that is
/// not recognized records nothing.
pub fn record_language_uma(histograms: &Histograms, uma_name: &str, language_code: &str) {
    if let Some(code) = to_supported_language(language_code) {
        histograms.record(uma_name, code as i64);
    }
}

/// `RecordLanguagePairUma`: records the source and target language codes as one
/// sample, `source * 1000 + target`. Nothing is recorded if either code is not
/// recognized.
pub fn record_language_pair_uma(
    histograms: &Histograms,
    uma_name: &str,
    source_lang: &str,
    target_lang: &str,
) {
    if let (Some(source_code), Some(target_code)) = (
        to_supported_language(source_lang),
        to_supported_language(target_lang),
    ) {
        histograms.record(
            uma_name,
            source_code as i64 * LANGUAGE_PAIR_OFFSET + target_code as i64,
        );
    }
}

/// `RecordCallForLanguagePair`: records the source, target and pair of one
/// call. A call with an unrecognized code records nothing.
fn record_call_for_language_pair(
    histograms: &Histograms,
    product_name: &str,
    action_name: &str,
    source_lang: &str,
    target_lang: &str,
) {
    if to_supported_language(source_lang).is_none() || to_supported_language(target_lang).is_none()
    {
        return;
    }
    record_language_uma(
        histograms,
        &get_source_uma_name_for_api(product_name, action_name),
        source_lang,
    );
    record_language_uma(
        histograms,
        &get_target_uma_name_for_api(product_name, action_name),
        target_lang,
    );
    record_language_pair_uma(
        histograms,
        &get_pair_uma_name_for_api(product_name, action_name),
        source_lang,
        target_lang,
    );
}

/// `RecordTranslationLength`: records the character count of a translation.
///
/// # Panics
///
/// Panics if either language is not supported: the translate call requires
/// supported languages (`CHECK`).
fn record_translation_length(
    histograms: &Histograms,
    product_name: &str,
    source_lang: &str,
    target_lang: &str,
    length: usize,
) {
    assert!(
        to_supported_language(source_lang).is_some(),
        "the source language must be supported"
    );
    assert!(
        to_supported_language(target_lang).is_some(),
        "the target language must be supported"
    );
    // A count that does not fit into i64 goes to the largest bucket.
    let sample = i64::try_from(length).unwrap_or(i64::MAX);
    histograms.record(
        &format!("Translate.{product_name}.TranslationLength"),
        sample,
    );
    histograms.record(
        &get_translation_length_uma_for_source_language(product_name, source_lang),
        sample,
    );
    histograms.record(
        &get_translation_length_uma_for_target_language(product_name, target_lang),
        sample,
    );
}

/// `RecordOnDeviceTranslationCallForLanguagePair`: records a call of the
/// on-device translation API, as `Translate.OnDeviceTranslation.<action>.*`.
pub fn record_on_device_translation_call_for_language_pair(
    histograms: &Histograms,
    action_name: &str,
    source_lang: &str,
    target_lang: &str,
) {
    record_call_for_language_pair(
        histograms,
        ON_DEVICE_TRANSLATION_NAME,
        action_name,
        source_lang,
        target_lang,
    );
}

/// `RecordTranslatorApiCallForLanguagePair`: records a call of the Translator
/// API, as `Translate.TranslatorApi.<action>.*`.
pub fn record_translator_api_call_for_language_pair(
    histograms: &Histograms,
    action_name: &str,
    source_lang: &str,
    target_lang: &str,
) {
    record_call_for_language_pair(
        histograms,
        TRANSLATOR_API_NAME,
        action_name,
        source_lang,
        target_lang,
    );
}

/// `RecordTranslatorApiTranslationLength`.
///
/// # Panics
///
/// Panics if a language is not supported.
pub fn record_translator_api_translation_length(
    histograms: &Histograms,
    source_lang: &str,
    target_lang: &str,
    length: usize,
) {
    record_translation_length(
        histograms,
        TRANSLATOR_API_NAME,
        source_lang,
        target_lang,
        length,
    );
}

/// `RecordOnDeviceTranslationLength`.
///
/// # Panics
///
/// Panics if a language is not supported.
pub fn record_on_device_translation_length(
    histograms: &Histograms,
    source_lang: &str,
    target_lang: &str,
    length: usize,
) {
    record_translation_length(
        histograms,
        ON_DEVICE_TRANSLATION_NAME,
        source_lang,
        target_lang,
        length,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGUAGE_CODE_EN: i64 = SupportedLanguage::En as i64;
    const LANGUAGE_CODE_ES: i64 = SupportedLanguage::Es as i64;

    #[test]
    fn record_language_uma_records_known_codes_only() {
        let name = "Translate.OnDeviceTranslation.Create.SourceLanguage";
        let histograms = Histograms::default();
        record_language_uma(&histograms, name, "en");
        assert_eq!(histograms.samples(name), vec![LANGUAGE_CODE_EN]);
        assert_eq!(histograms.total(name), 1);

        // An unknown language code records nothing.
        let histograms = Histograms::default();
        record_language_uma(&histograms, name, "xxxxx");
        assert_eq!(histograms.total(name), 0);
    }

    #[test]
    fn record_language_pair_uma_records_the_pair_sample() {
        let name = "Translate.OnDeviceTranslation.Create.LangaugePair";
        let histograms = Histograms::default();
        record_language_pair_uma(&histograms, name, "en", "es");
        assert_eq!(
            histograms.count(name, LANGUAGE_CODE_EN * 1000 + LANGUAGE_CODE_ES),
            1
        );
        assert_eq!(histograms.total(name), 1);

        // An unknown code as source, as target, or as both records nothing.
        for (source, target) in [("xxxxx", "en"), ("en", "xxxxx"), ("xxxxx", "xxxxx")] {
            let histograms = Histograms::default();
            record_language_pair_uma(&histograms, name, source, target);
            assert_eq!(histograms.total(name), 0);
        }
    }

    #[test]
    fn on_device_translation_call_records_source_target_and_pair() {
        let source_name = "Translate.OnDeviceTranslation.Create.SourceLanguage";
        let target_name = "Translate.OnDeviceTranslation.Create.TargetLanguage";
        let pair_name = "Translate.OnDeviceTranslation.Create.LanguagePair";
        let histograms = Histograms::default();
        record_on_device_translation_call_for_language_pair(&histograms, "Create", "en", "es");
        assert_eq!(histograms.samples(source_name), vec![LANGUAGE_CODE_EN]);
        assert_eq!(histograms.samples(target_name), vec![LANGUAGE_CODE_ES]);
        assert_eq!(
            histograms.samples(pair_name),
            vec![LANGUAGE_CODE_EN * 1000 + LANGUAGE_CODE_ES]
        );

        // An unknown code as source, as target, or as both records nothing.
        for (source, target) in [("xxxxx", "es"), ("en", "xxxxx"), ("xxxx", "xxxxx")] {
            let histograms = Histograms::default();
            record_on_device_translation_call_for_language_pair(
                &histograms,
                "Create",
                source,
                target,
            );
            assert_eq!(histograms.total(source_name), 0);
            assert_eq!(histograms.total(target_name), 0);
            assert_eq!(histograms.total(pair_name), 0);
        }
    }

    #[test]
    fn translator_api_call_records_source_target_and_pair() {
        let source_name = "Translate.TranslatorApi.Create.SourceLanguage";
        let target_name = "Translate.TranslatorApi.Create.TargetLanguage";
        let pair_name = "Translate.TranslatorApi.Create.LanguagePair";
        let histograms = Histograms::default();
        record_translator_api_call_for_language_pair(&histograms, "Create", "en", "es");
        assert_eq!(histograms.samples(source_name), vec![LANGUAGE_CODE_EN]);
        assert_eq!(histograms.samples(target_name), vec![LANGUAGE_CODE_ES]);
        assert_eq!(
            histograms.samples(pair_name),
            vec![LANGUAGE_CODE_EN * 1000 + LANGUAGE_CODE_ES]
        );

        for (source, target) in [("xxxxx", "es"), ("en", "xxxxx"), ("xxxx", "xxxxx")] {
            let histograms = Histograms::default();
            record_translator_api_call_for_language_pair(&histograms, "Create", source, target);
            assert_eq!(histograms.total(source_name), 0);
            assert_eq!(histograms.total(target_name), 0);
            assert_eq!(histograms.total(pair_name), 0);
        }
    }

    #[test]
    fn translator_api_translation_length_records_three_histograms() {
        let histograms = Histograms::default();
        record_translator_api_translation_length(&histograms, "en", "es", 100);
        assert_eq!(
            histograms.samples("Translate.TranslatorApi.TranslationLength"),
            vec![100]
        );
        assert_eq!(
            histograms.samples("Translate.TranslatorApi.SourceLanguage.en.TranslationLength"),
            vec![100]
        );
        assert_eq!(
            histograms.samples("Translate.TranslatorApi.TargetLanguage.es.TranslationLength"),
            vec![100]
        );
    }

    #[test]
    fn on_device_translation_length_records_three_histograms() {
        let histograms = Histograms::default();
        record_on_device_translation_length(&histograms, "en", "es", 100);
        assert_eq!(
            histograms.samples("Translate.OnDeviceTranslation.TranslationLength"),
            vec![100]
        );
        assert_eq!(
            histograms.samples("Translate.OnDeviceTranslation.SourceLanguage.en.TranslationLength"),
            vec![100]
        );
        assert_eq!(
            histograms.samples("Translate.OnDeviceTranslation.TargetLanguage.es.TranslationLength"),
            vec![100]
        );
    }

    #[test]
    #[should_panic(expected = "source language must be supported")]
    fn translation_length_requires_a_supported_source_language() {
        let histograms = Histograms::default();
        record_translator_api_translation_length(&histograms, "xxxxx", "es", 100);
    }
}
