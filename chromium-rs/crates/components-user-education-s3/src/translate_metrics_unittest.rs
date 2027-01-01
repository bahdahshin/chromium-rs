// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/common/translate_metrics_unittest.cc`.
//!
//! The C++ reads the global `StatisticsRecorder`, and takes a snapshot before
//! it checks the counts. Here each test has its own [`Histograms`], so the
//! counts start at zero and no snapshot is needed. The C++ bucket check of
//! `CheckValueInLogs` is the exact recorded sample, because the samples are kept
//! exactly.

use chromium_base::metrics::Histograms;

use super::metrics_internal;
use super::{
    report_compact_infobar_event, report_language_verification, report_time_to_be_ready,
    report_time_to_load, report_time_to_translate,
    report_translated_language_detection_content_length, InfobarEvent, LanguageVerificationType,
};

/// `MetricsRecorder::CheckLanguageVerification`: the counts of each type.
fn check_language_verification(histograms: &Histograms, expected: [usize; 8]) {
    let name = metrics_internal::TRANSLATE_LANGUAGE_DETECTION_LANGUAGE_VERIFICATION;
    let kinds = [
        LanguageVerificationType::ModelOnly,
        LanguageVerificationType::ModelUnknown,
        LanguageVerificationType::ModelAgrees,
        LanguageVerificationType::ModelDisagrees,
        LanguageVerificationType::ModelOverrides,
        LanguageVerificationType::ModelComplementsCountry,
        LanguageVerificationType::NoPageContent,
        LanguageVerificationType::ModelNotAvailable,
    ];
    for (kind, count) in kinds.into_iter().zip(expected) {
        assert_eq!(count, histograms.count(name, kind as i64), "{kind:?}");
    }
}

#[test]
fn report_language_verification_counts_each_type() {
    let histograms = Histograms::default();
    check_language_verification(&histograms, [0, 0, 0, 0, 0, 0, 0, 0]);
    report_language_verification(&histograms, LanguageVerificationType::ModelOnly);
    check_language_verification(&histograms, [1, 0, 0, 0, 0, 0, 0, 0]);
    report_language_verification(&histograms, LanguageVerificationType::ModelUnknown);
    check_language_verification(&histograms, [1, 1, 0, 0, 0, 0, 0, 0]);
    report_language_verification(&histograms, LanguageVerificationType::ModelAgrees);
    check_language_verification(&histograms, [1, 1, 1, 0, 0, 0, 0, 0]);
    report_language_verification(&histograms, LanguageVerificationType::ModelDisagrees);
    check_language_verification(&histograms, [1, 1, 1, 1, 0, 0, 0, 0]);
    report_language_verification(&histograms, LanguageVerificationType::ModelOverrides);
    check_language_verification(&histograms, [1, 1, 1, 1, 1, 0, 0, 0]);
    report_language_verification(
        &histograms,
        LanguageVerificationType::ModelComplementsCountry,
    );
    check_language_verification(&histograms, [1, 1, 1, 1, 1, 1, 0, 0]);
    report_language_verification(&histograms, LanguageVerificationType::NoPageContent);
    check_language_verification(&histograms, [1, 1, 1, 1, 1, 1, 1, 0]);
    report_language_verification(&histograms, LanguageVerificationType::ModelNotAvailable);
    check_language_verification(&histograms, [1, 1, 1, 1, 1, 1, 1, 1]);
}

#[test]
fn report_time_to_be_ready_records_the_milliseconds() {
    let name = metrics_internal::TRANSLATE_TIME_TO_BE_READY;
    let histograms = Histograms::default();
    assert_eq!(0, histograms.total(name));
    report_time_to_be_ready(&histograms, 3.25);
    assert_eq!(vec![3], histograms.samples(name));
    assert_eq!(1, histograms.total(name));
}

#[test]
fn report_time_to_load_records_the_milliseconds() {
    let name = metrics_internal::TRANSLATE_TIME_TO_LOAD;
    let histograms = Histograms::default();
    assert_eq!(0, histograms.total(name));
    report_time_to_load(&histograms, 573.0);
    assert_eq!(vec![573], histograms.samples(name));
    assert_eq!(1, histograms.total(name));
}

#[test]
fn report_time_to_translate_records_the_milliseconds() {
    let name = metrics_internal::TRANSLATE_TIME_TO_TRANSLATE;
    let histograms = Histograms::default();
    assert_eq!(0, histograms.total(name));
    report_time_to_translate(&histograms, 4649.0);
    assert_eq!(vec![4649], histograms.samples(name));
    assert_eq!(1, histograms.total(name));
}

#[test]
fn report_translated_language_detection_content_length_records_the_length() {
    let name = metrics_internal::TRANSLATED_LANGUAGE_DETECTION_CONTENT_LENGTH;
    let histograms = Histograms::default();
    assert_eq!(0, histograms.total(name));
    report_translated_language_detection_content_length(&histograms, 12345);
    assert_eq!(vec![12345], histograms.samples(name));
    assert_eq!(1, histograms.total(name));
}

#[test]
fn report_compact_infobar_event_counts_each_event() {
    let name = metrics_internal::TRANSLATE_COMPACT_INFOBAR_EVENT;
    let histograms = Histograms::default();
    assert_eq!(0, histograms.total(name));
    report_compact_infobar_event(&histograms, InfobarEvent::Impression);
    report_compact_infobar_event(&histograms, InfobarEvent::Impression);
    report_compact_infobar_event(&histograms, InfobarEvent::Impression);
    report_compact_infobar_event(&histograms, InfobarEvent::Revert);
    report_compact_infobar_event(&histograms, InfobarEvent::Revert);
    report_compact_infobar_event(&histograms, InfobarEvent::SnackbarAutoAlwaysImpression);
    assert_eq!(6, histograms.total(name));
    assert_eq!(3, histograms.count(name, InfobarEvent::Impression as i64));
    assert_eq!(2, histograms.count(name, InfobarEvent::Revert as i64));
    assert_eq!(
        1,
        histograms.count(name, InfobarEvent::SnackbarAutoAlwaysImpression as i64)
    );
}
