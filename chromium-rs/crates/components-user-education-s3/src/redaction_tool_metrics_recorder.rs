// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feedback/redaction_tool/redaction_tool_metrics_recorder.h`,
//! and of the in-process implementation that its `Create()` and
//! `GetTimeSpentRedactingHistogramNameForTesting()` use, from
//! `inprocess_metrics_recorder.cc`.
//!
//! The recorder is a trait. [`InprocessMetricsRecorder`] records into a
//! [`Histograms`] sink that the caller gives, where the C++ records to the
//! process-wide UMA system. [`create_recorder`] is `Create()`.
//!
//! ## Differences from the C++
//!
//! - The C++ `UMA_HISTOGRAM_ENUMERATION` and `DEPRECATED_UMA_HISTOGRAM_MEDIUM_TIMES`
//!   calls record the values as integers, in milliseconds for the time. The
//!   sink takes an `i64` for each of them.

use std::time::Duration;

use chromium_base::metrics::Histograms;

use crate::pii_types::PIIType;

/// `redaction::CreditCardDetection`: how far a number got when it was checked
/// against the credit card rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CreditCardDetection {
    /// The number matched the regular expression.
    RegexMatch = 1,
    /// The number looked like a timestamp.
    Timestamp = 2,
    /// The number was made of repeated characters.
    RepeatedChars = 3,
    /// The number did not validate.
    DoesntValidate = 4,
    /// The number validated.
    Validated = 5,
}

impl CreditCardDetection {
    /// `kMaxValue`.
    pub const MAX_VALUE: CreditCardDetection = CreditCardDetection::Validated;
}

/// `redaction::RedactionToolCaller`: who called the redaction tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum RedactionToolCaller {
    /// The syslog uploader.
    SysLogUploader = 1,
    /// The syslog fetcher.
    SysLogFetcher = 2,
    /// The support tool.
    SupportTool = 3,
    /// Error reporting.
    ErrorReporting = 4,
    // 5 and 6 were the feedback tool and browser system logs, which are deprecated.
    /// The unit tests.
    UnitTest = 7,
    /// The caller is not known yet.
    Undetermined = 8,
    /// The caller is unknown.
    Unknown = 9,
    /// The crash tool.
    CrashTool = 10,
    /// The crash tool, for JavaScript errors.
    CrashToolJsErrors = 11,
    /// The feedback tool, for the hot rod.
    FeedbackToolHotRod = 12,
    /// The feedback tool, for the user descriptions.
    FeedbackToolUserDescriptions = 13,
    /// The feedback tool, for the logs.
    FeedbackToolLogs = 14,
}

impl RedactionToolCaller {
    /// `kMaxValue`.
    pub const MAX_VALUE: RedactionToolCaller = RedactionToolCaller::FeedbackToolLogs;
}

/// `kPIIRedactedHistogram`.
pub const PII_REDACTED_HISTOGRAM: &str = "Feedback.RedactionTool";
/// `kCreditCardRedactionHistogram`.
pub const CREDIT_CARD_REDACTION_HISTOGRAM: &str = "Feedback.RedactionTool.CreditCardMatch";
/// `kRedactionToolCallerHistogram`.
pub const REDACTION_TOOL_CALLER_HISTOGRAM: &str = "Feedback.RedactionTool.Caller";
/// The histogram of the time spent redacting, in `inprocess_metrics_recorder.cc`.
const TIME_SPENT_REDACTING_HISTOGRAM: &str = "Feedback.RedactionTool.TimeSpentRedacting";

/// `redaction::RedactionToolMetricsRecorder`: records the metrics of the
/// redaction tool.
pub trait RedactionToolMetricsRecorder {
    /// Records when a bit of PII of the type `pii_type` was redacted.
    fn record_pii_redacted_histogram(&self, pii_type: PIIType);

    /// Records the `step` that was reached when validating a series of numbers
    /// against the credit card checks.
    fn record_credit_card_redaction_histogram(&self, step: CreditCardDetection);

    /// Records the caller who started the redaction tool.
    fn record_redaction_tool_caller_histogram(&self, step: RedactionToolCaller);

    /// Records the `time_spent` in milliseconds for redacting an input text.
    fn record_time_spent_redacting_histogram(&self, time_spent: Duration);
}

/// `InprocessMetricsRecorder`: records the metrics of the redaction tool into a
/// [`Histograms`] sink.
pub struct InprocessMetricsRecorder {
    histograms: Histograms,
}

impl InprocessMetricsRecorder {
    /// Creates a recorder that records into `histograms`.
    pub fn new(histograms: Histograms) -> Self {
        Self { histograms }
    }
}

impl RedactionToolMetricsRecorder for InprocessMetricsRecorder {
    fn record_pii_redacted_histogram(&self, pii_type: PIIType) {
        self.histograms
            .record(PII_REDACTED_HISTOGRAM, pii_type as i64);
    }

    fn record_credit_card_redaction_histogram(&self, step: CreditCardDetection) {
        self.histograms
            .record(CREDIT_CARD_REDACTION_HISTOGRAM, step as i64);
    }

    fn record_redaction_tool_caller_histogram(&self, step: RedactionToolCaller) {
        self.histograms
            .record(REDACTION_TOOL_CALLER_HISTOGRAM, step as i64);
    }

    fn record_time_spent_redacting_histogram(&self, time_spent: Duration) {
        self.histograms.record(
            TIME_SPENT_REDACTING_HISTOGRAM,
            time_spent.as_millis() as i64,
        );
    }
}

/// `RedactionToolMetricsRecorder::Create()`: the default recorder, which records
/// into `histograms`.
pub fn create_recorder(histograms: Histograms) -> Box<dyn RedactionToolMetricsRecorder> {
    Box::new(InprocessMetricsRecorder::new(histograms))
}

/// `RedactionToolMetricsRecorder::GetTimeSpentRedactingHistogramNameForTesting()`.
pub fn time_spent_redacting_histogram_name_for_testing() -> &'static str {
    TIME_SPENT_REDACTING_HISTOGRAM
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the calls in the order they were made.
    #[derive(Default)]
    struct FakeRecorder {
        calls: RefCell<Vec<String>>,
    }

    impl RedactionToolMetricsRecorder for FakeRecorder {
        fn record_pii_redacted_histogram(&self, pii_type: PIIType) {
            self.calls
                .borrow_mut()
                .push(format!("pii {}", pii_type as u8));
        }

        fn record_credit_card_redaction_histogram(&self, step: CreditCardDetection) {
            self.calls.borrow_mut().push(format!("card {}", step as u8));
        }

        fn record_redaction_tool_caller_histogram(&self, step: RedactionToolCaller) {
            self.calls
                .borrow_mut()
                .push(format!("caller {}", step as u8));
        }

        fn record_time_spent_redacting_histogram(&self, time_spent: Duration) {
            self.calls
                .borrow_mut()
                .push(format!("time {}", time_spent.as_millis()));
        }
    }

    #[test]
    fn histogram_names_match_the_cpp() {
        assert_eq!("Feedback.RedactionTool", PII_REDACTED_HISTOGRAM);
        assert_eq!(
            "Feedback.RedactionTool.CreditCardMatch",
            CREDIT_CARD_REDACTION_HISTOGRAM
        );
        assert_eq!(
            "Feedback.RedactionTool.Caller",
            REDACTION_TOOL_CALLER_HISTOGRAM
        );
    }

    #[test]
    fn max_values_match_the_cpp() {
        assert_eq!(
            CreditCardDetection::Validated,
            CreditCardDetection::MAX_VALUE
        );
        assert_eq!(
            RedactionToolCaller::FeedbackToolLogs,
            RedactionToolCaller::MAX_VALUE
        );
        assert_eq!(14, RedactionToolCaller::FeedbackToolLogs as u8);
    }

    #[test]
    fn inprocess_recorder_records_into_the_histograms() {
        let histograms = Histograms::default();
        let recorder = InprocessMetricsRecorder::new(histograms.clone());
        recorder.record_pii_redacted_histogram(PIIType::Url);
        recorder.record_credit_card_redaction_histogram(CreditCardDetection::Validated);
        recorder.record_redaction_tool_caller_histogram(RedactionToolCaller::CrashTool);
        recorder.record_time_spent_redacting_histogram(Duration::from_micros(12_345));
        assert_eq!(vec![9], histograms.samples(PII_REDACTED_HISTOGRAM));
        assert_eq!(vec![5], histograms.samples(CREDIT_CARD_REDACTION_HISTOGRAM));
        assert_eq!(
            vec![10],
            histograms.samples(REDACTION_TOOL_CALLER_HISTOGRAM)
        );
        assert_eq!(
            vec![12],
            histograms.samples(time_spent_redacting_histogram_name_for_testing())
        );
    }

    #[test]
    fn create_recorder_returns_the_inprocess_recorder() {
        let histograms = Histograms::default();
        let recorder = create_recorder(histograms.clone());
        recorder.record_pii_redacted_histogram(PIIType::Email);
        assert_eq!(vec![2], histograms.samples(PII_REDACTED_HISTOGRAM));
    }

    #[test]
    fn time_spent_histogram_name_matches_the_cpp() {
        assert_eq!(
            "Feedback.RedactionTool.TimeSpentRedacting",
            time_spent_redacting_histogram_name_for_testing()
        );
    }

    #[test]
    fn recorder_trait_is_usable() {
        let recorder = FakeRecorder::default();
        recorder.record_pii_redacted_histogram(PIIType::Email);
        recorder.record_credit_card_redaction_histogram(CreditCardDetection::Timestamp);
        recorder.record_redaction_tool_caller_histogram(RedactionToolCaller::UnitTest);
        recorder.record_time_spent_redacting_histogram(Duration::from_millis(12));
        assert_eq!(
            vec!["pii 2", "card 2", "caller 7", "time 12"],
            *recorder.calls.borrow()
        );
    }
}
