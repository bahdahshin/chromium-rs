// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/browser/translate_browser_metrics.h` and
//! `.cc`.
//!
//! The `UmaHistogram*` calls are recorded in a [`Histograms`] that the caller
//! passes in. Tests use a fresh one, so they see counts that start at zero.
//!
//! `ReportTranslateSourceLanguage` and `ReportTranslateTargetLanguage` are
//! declared in the header, but no definition of them is in the source tree, so
//! they are not ported.

use chromium_base::metrics::Histograms;
use chromium_base::metrics_hashes::hash_metric_name;

const TRANSLATE_LANGUAGE_DETECTION_CONTENT_LENGTH: &str =
    "Translate.LanguageDetection.ContentLength";
const TRANSLATE_HREF_HINT_STATUS: &str = "Translate.HrefHint.Status";
const TRANSLATE_MENU_TRANSLATION_UNAVAILABLE_REASONS: &str =
    "Translate.MenuTranslation.UnavailableReasons";
const TRANSLATE_PDF_SOURCE_LANGUAGE: &str = "Translate.PDF.SourceLanguage";
const TRANSLATE_PDF_TARGET_LANGUAGE: &str = "Translate.PDF.TargetLanguage";

/// `TranslateBrowserMetrics::HrefTranslateStatus`. Keep in sync with
/// `HrefTranslateStatus` in `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HrefTranslateStatus {
    AutoTranslated = 0,
    AutoTranslatedDifferentTargetLanguage = 1,
    /// Deprecated, use the below values instead.
    DeprecatedNotAutoTranslated = 2,
    UiShownNotAutoTranslated = 3,
    NoUiShownNotAutoTranslated = 4,
}

/// `TranslateBrowserMetrics::TargetLanguageOrigin`. Keep in sync with
/// `TranslateTargetLanguageOrigin` in `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetLanguageOrigin {
    RecentTarget = 0,
    LanguageModel = 1,
    ApplicationUi = 2,
    AcceptLanguages = 3,
    DefaultEnglish = 4,
    ChangedByUser = 5,
    Uninitialized = 6,
    AutoTranslate = 7,
    ForcedTranslateLanguage = 8,
}

/// `TranslateBrowserMetrics::MenuTranslationUnavailableReason`. Keep in sync
/// with `MenuTranslationUnavailableReason` in `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuTranslationUnavailableReason {
    TranslateDisabled = 0,
    NetworkOffline = 1,
    ApiKeysMissing = 2,
    MimeTypeUnsupported = 3,
    UrlNotTranslatable = 4,
    TargetLangUnknown = 5,
    NotAllowedByPolicy = 6,
    SourceLangUnknown = 7,
}

/// `ReportMenuTranslationUnavailableReason`: `UmaHistogramEnumeration`.
pub fn report_menu_translation_unavailable_reason(
    histograms: &Histograms,
    reason: MenuTranslationUnavailableReason,
) {
    histograms.record(
        TRANSLATE_MENU_TRANSLATION_UNAVAILABLE_REASONS,
        reason as i64,
    );
}

/// `ReportLanguageDetectionContentLength`: `UmaHistogramCounts100000`. The
/// C++ takes an `int`, so the length is converted as C++ converts it.
pub fn report_language_detection_content_length(histograms: &Histograms, length: usize) {
    histograms.record(
        TRANSLATE_LANGUAGE_DETECTION_CONTENT_LENGTH,
        i64::from(length as i32),
    );
}

/// `ReportTranslateHrefHintStatus`: `UmaHistogramEnumeration`.
pub fn report_translate_href_hint_status(histograms: &Histograms, status: HrefTranslateStatus) {
    histograms.record(TRANSLATE_HREF_HINT_STATUS, status as i64);
}

/// `ReportPdfSourceLanguage`: `UmaHistogramSparse` of the hash of the
/// language. The C++ hash is `uint64_t`, and the sparse sample is an `int`, so
/// the low 32 bits are recorded.
pub fn report_pdf_source_language(histograms: &Histograms, language: &str) {
    histograms.record(TRANSLATE_PDF_SOURCE_LANGUAGE, sparse_sample(language));
}

/// `ReportPdfTargetLanguage`.
pub fn report_pdf_target_language(histograms: &Histograms, language: &str) {
    histograms.record(TRANSLATE_PDF_TARGET_LANGUAGE, sparse_sample(language));
}

/// The `int` sample of `base::HashMetricName(language)`.
fn sparse_sample(language: &str) -> i64 {
    i64::from(hash_metric_name(language) as u32 as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_menu_translation_unavailable_reason(histograms: &Histograms, expected: [usize; 8]) {
        let reasons = [
            MenuTranslationUnavailableReason::TranslateDisabled,
            MenuTranslationUnavailableReason::NetworkOffline,
            MenuTranslationUnavailableReason::ApiKeysMissing,
            MenuTranslationUnavailableReason::MimeTypeUnsupported,
            MenuTranslationUnavailableReason::UrlNotTranslatable,
            MenuTranslationUnavailableReason::TargetLangUnknown,
            MenuTranslationUnavailableReason::NotAllowedByPolicy,
            MenuTranslationUnavailableReason::SourceLangUnknown,
        ];
        for (reason, count) in reasons.into_iter().zip(expected) {
            assert_eq!(
                count,
                histograms.count(
                    TRANSLATE_MENU_TRANSLATION_UNAVAILABLE_REASONS,
                    reason as i64
                )
            );
        }
    }

    fn check_translate_href_hint_status(histograms: &Histograms, expected: [usize; 4]) {
        let statuses = [
            HrefTranslateStatus::AutoTranslated,
            HrefTranslateStatus::AutoTranslatedDifferentTargetLanguage,
            HrefTranslateStatus::UiShownNotAutoTranslated,
            HrefTranslateStatus::NoUiShownNotAutoTranslated,
        ];
        for (status, count) in statuses.into_iter().zip(expected) {
            assert_eq!(
                count,
                histograms.count(TRANSLATE_HREF_HINT_STATUS, status as i64)
            );
        }
    }

    #[test]
    fn enum_values_match_cpp() {
        assert_eq!(HrefTranslateStatus::NoUiShownNotAutoTranslated as i32, 4);
        assert_eq!(TargetLanguageOrigin::ForcedTranslateLanguage as i32, 8);
        assert_eq!(
            MenuTranslationUnavailableReason::SourceLangUnknown as i32,
            7
        );
    }

    #[test]
    fn report_menu_translation_unavailable_reason_counts_each_reason() {
        let histograms = Histograms::default();
        check_menu_translation_unavailable_reason(&histograms, [0; 8]);
        let reasons = [
            MenuTranslationUnavailableReason::TranslateDisabled,
            MenuTranslationUnavailableReason::NetworkOffline,
            MenuTranslationUnavailableReason::ApiKeysMissing,
            MenuTranslationUnavailableReason::MimeTypeUnsupported,
            MenuTranslationUnavailableReason::UrlNotTranslatable,
            MenuTranslationUnavailableReason::TargetLangUnknown,
            MenuTranslationUnavailableReason::NotAllowedByPolicy,
            MenuTranslationUnavailableReason::SourceLangUnknown,
        ];
        for (index, reason) in reasons.into_iter().enumerate() {
            report_menu_translation_unavailable_reason(&histograms, reason);
            let mut expected = [0; 8];
            for slot in expected.iter_mut().take(index + 1) {
                *slot = 1;
            }
            check_menu_translation_unavailable_reason(&histograms, expected);
        }
    }

    #[test]
    fn report_translate_href_hint_status_counts_each_status() {
        let histograms = Histograms::default();
        check_translate_href_hint_status(&histograms, [0, 0, 0, 0]);
        report_translate_href_hint_status(&histograms, HrefTranslateStatus::AutoTranslated);
        check_translate_href_hint_status(&histograms, [1, 0, 0, 0]);
        report_translate_href_hint_status(
            &histograms,
            HrefTranslateStatus::AutoTranslatedDifferentTargetLanguage,
        );
        check_translate_href_hint_status(&histograms, [1, 1, 0, 0]);
        report_translate_href_hint_status(
            &histograms,
            HrefTranslateStatus::UiShownNotAutoTranslated,
        );
        check_translate_href_hint_status(&histograms, [1, 1, 1, 0]);
        report_translate_href_hint_status(
            &histograms,
            HrefTranslateStatus::NoUiShownNotAutoTranslated,
        );
        check_translate_href_hint_status(&histograms, [1, 1, 1, 1]);
    }

    #[test]
    fn report_pdf_languages_record_the_hash() {
        let histograms = Histograms::default();
        report_pdf_source_language(&histograms, "en");
        report_pdf_target_language(&histograms, "es");
        assert_eq!(1, histograms.total(TRANSLATE_PDF_SOURCE_LANGUAGE));
        assert_eq!(
            1,
            histograms.count(TRANSLATE_PDF_SOURCE_LANGUAGE, sparse_sample("en"))
        );
        assert_eq!(1, histograms.total(TRANSLATE_PDF_TARGET_LANGUAGE));
        assert_eq!(
            1,
            histograms.count(TRANSLATE_PDF_TARGET_LANGUAGE, sparse_sample("es"))
        );
    }

    #[test]
    fn content_length_is_recorded_as_given() {
        let histograms = Histograms::default();
        report_language_detection_content_length(&histograms, 1234);
        assert_eq!(
            1,
            histograms.count(TRANSLATE_LANGUAGE_DETECTION_CONTENT_LENGTH, 1234)
        );
    }
}
