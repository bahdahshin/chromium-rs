// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/common/translate_metrics.h` and
//! `translate_metrics.cc`.
//!
//! The reports are written to the [`Histograms`] given to each call, with the
//! names of the C++ `metrics_internal` constants.
//!
//! ## Differences from the C++
//!
//! - `DEPRECATED_UMA_HISTOGRAM_MEDIUM_TIMES` records the time in milliseconds,
//!   which is the whole number of the microseconds divided by 1000.
//! - A Rust `f64` to `i64` cast saturates. The C++ `static_cast` of a value out of
//!   range is not defined.

use chromium_base::metrics::Histograms;

/// `translate::metrics_internal`: the histogram names.
pub mod metrics_internal {
    /// `kTranslateLanguageDetectionLanguageVerification`.
    pub const TRANSLATE_LANGUAGE_DETECTION_LANGUAGE_VERIFICATION: &str =
        "Translate.LanguageDetection.LanguageVerification";
    /// `kTranslateTimeToBeReady`.
    pub const TRANSLATE_TIME_TO_BE_READY: &str = "Translate.Translation.TimeToBeReady";
    /// `kTranslateTimeToLoad`.
    pub const TRANSLATE_TIME_TO_LOAD: &str = "Translate.Translation.TimeToLoad";
    /// `kTranslateTimeToTranslate`.
    pub const TRANSLATE_TIME_TO_TRANSLATE: &str = "Translate.Translation.TimeToTranslate";
    /// `kTranslatedLanguageDetectionContentLength`.
    pub const TRANSLATED_LANGUAGE_DETECTION_CONTENT_LENGTH: &str =
        "Translate.Translation.LanguageDetection.ContentLength";
    /// `kTranslateCompactInfobarEvent`.
    pub const TRANSLATE_COMPACT_INFOBAR_EVENT: &str = "Translate.CompactInfobar.Event";
}

/// `translate::LanguageVerificationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum LanguageVerificationType {
    // 0 was the obsolete `kModelDisabled`.
    /// The model only.
    ModelOnly = 1,
    /// The model does not know the language.
    ModelUnknown = 2,
    /// The model agrees.
    ModelAgrees = 3,
    /// The model disagrees.
    ModelDisagrees = 4,
    /// The model overrides the result.
    ModelOverrides = 5,
    /// The model complements the country.
    ModelComplementsCountry = 6,
    /// There is no page content.
    NoPageContent = 7,
    /// The model is not available.
    ModelNotAvailable = 8,
}

impl LanguageVerificationType {
    /// `kMaxValue`.
    pub const MAX_VALUE: LanguageVerificationType = LanguageVerificationType::ModelNotAvailable;
}

/// `translate::InfobarEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum InfobarEvent {
    /// `INFOBAR_IMPRESSION`.
    Impression = 0,
    /// `INFOBAR_TARGET_TAB_TRANSLATE`.
    TargetTabTranslate = 1,
    /// `INFOBAR_DECLINE`.
    Decline = 2,
    /// `INFOBAR_OPTIONS`.
    Options = 3,
    /// `INFOBAR_MORE_LANGUAGES`.
    MoreLanguages = 4,
    /// `INFOBAR_MORE_LANGUAGES_TRANSLATE`.
    MoreLanguagesTranslate = 5,
    /// `INFOBAR_PAGE_NOT_IN`.
    PageNotIn = 6,
    /// `INFOBAR_ALWAYS_TRANSLATE`.
    AlwaysTranslate = 7,
    /// `INFOBAR_NEVER_TRANSLATE`.
    NeverTranslate = 8,
    /// `INFOBAR_NEVER_TRANSLATE_SITE`.
    NeverTranslateSite = 9,
    /// `INFOBAR_SCROLL_HIDE`.
    ScrollHide = 10,
    /// `INFOBAR_SCROLL_SHOW`.
    ScrollShow = 11,
    /// `INFOBAR_REVERT`.
    Revert = 12,
    /// `INFOBAR_SNACKBAR_ALWAYS_TRANSLATE_IMPRESSION`.
    SnackbarAlwaysTranslateImpression = 13,
    /// `INFOBAR_SNACKBAR_NEVER_TRANSLATE_IMPRESSION`.
    SnackbarNeverTranslateImpression = 14,
    /// `INFOBAR_SNACKBAR_NEVER_TRANSLATE_SITE_IMPRESSION`.
    SnackbarNeverTranslateSiteImpression = 15,
    /// `INFOBAR_SNACKBAR_CANCEL_ALWAYS`.
    SnackbarCancelAlways = 16,
    /// `INFOBAR_SNACKBAR_CANCEL_NEVER_SITE`.
    SnackbarCancelNeverSite = 17,
    /// `INFOBAR_SNACKBAR_CANCEL_NEVER`.
    SnackbarCancelNever = 18,
    /// `INFOBAR_ALWAYS_TRANSLATE_UNDO`.
    AlwaysTranslateUndo = 19,
    /// `INFOBAR_CLOSE_DEPRECATED`.
    CloseDeprecated = 20,
    /// `INFOBAR_SNACKBAR_AUTO_ALWAYS_IMPRESSION`.
    SnackbarAutoAlwaysImpression = 21,
    /// `INFOBAR_SNACKBAR_AUTO_NEVER_IMPRESSION`.
    SnackbarAutoNeverImpression = 22,
    /// `INFOBAR_SNACKBAR_CANCEL_AUTO_ALWAYS`.
    SnackbarCancelAutoAlways = 23,
    /// `INFOBAR_SNACKBAR_CANCEL_AUTO_NEVER`.
    SnackbarCancelAutoNever = 24,
    // 25 was a duplicate code, and is deprecated.
    /// `INFOBAR_NEVER_TRANSLATE_UNDO`.
    NeverTranslateUndo = 26,
    /// `INFOBAR_NEVER_TRANSLATE_SITE_UNDO`.
    NeverTranslateSiteUndo = 27,
    /// `INFOBAR_HISTOGRAM_BOUNDARY`.
    HistogramBoundary = 28,
}

impl InfobarEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: InfobarEvent = InfobarEvent::HistogramBoundary;
}

/// `ReportLanguageVerification(type)`.
pub fn report_language_verification(histograms: &Histograms, kind: LanguageVerificationType) {
    histograms.record(
        metrics_internal::TRANSLATE_LANGUAGE_DETECTION_LANGUAGE_VERIFICATION,
        kind as i64,
    );
}

/// Converts a time in milliseconds to the whole milliseconds of the
/// `base::Microseconds(time_in_msec * 1000)` that the C++ records.
fn whole_milliseconds(time_in_msec: f64) -> i64 {
    let micros = (time_in_msec * 1000.0) as i64;
    micros / 1000
}

/// `ReportTimeToBeReady(time_in_msec)`.
pub fn report_time_to_be_ready(histograms: &Histograms, time_in_msec: f64) {
    histograms.record(
        metrics_internal::TRANSLATE_TIME_TO_BE_READY,
        whole_milliseconds(time_in_msec),
    );
}

/// `ReportTimeToLoad(time_in_msec)`.
pub fn report_time_to_load(histograms: &Histograms, time_in_msec: f64) {
    histograms.record(
        metrics_internal::TRANSLATE_TIME_TO_LOAD,
        whole_milliseconds(time_in_msec),
    );
}

/// `ReportTimeToTranslate(time_in_msec)`.
pub fn report_time_to_translate(histograms: &Histograms, time_in_msec: f64) {
    histograms.record(
        metrics_internal::TRANSLATE_TIME_TO_TRANSLATE,
        whole_milliseconds(time_in_msec),
    );
}

/// `ReportTranslatedLanguageDetectionContentLength(content_length)`.
pub fn report_translated_language_detection_content_length(
    histograms: &Histograms,
    content_length: usize,
) {
    histograms.record(
        metrics_internal::TRANSLATED_LANGUAGE_DETECTION_CONTENT_LENGTH,
        content_length as i64,
    );
}

/// `ReportCompactInfobarEvent(event)`.
pub fn report_compact_infobar_event(histograms: &Histograms, event: InfobarEvent) {
    histograms.record(
        metrics_internal::TRANSLATE_COMPACT_INFOBAR_EVENT,
        event as i64,
    );
}

#[cfg(test)]
#[path = "translate_metrics_unittest.rs"]
mod unittest;
