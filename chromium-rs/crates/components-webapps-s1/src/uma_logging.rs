// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/isolated_web_apps/error/uma_logging.{h,cc}`.
//!
//! The C++ records to the global UMA histograms. Here the histograms go to a
//! [`Histograms`] recorder that the caller passes in. A boolean histogram
//! records 0 or 1, and an enumeration histogram records the sample of the
//! error, which is [`ToErrorEnum::to_error_enum`].

use chromium_base::metrics::Histograms;

/// The suffix of the histogram of the successes.
const UMA_SUCCESS_SUFFIX: &str = "Success";
/// The suffix of the histogram of the errors.
const UMA_ERROR_SUFFIX: &str = "Error";

/// `web_app::ToErrorEnum`: the sample of an error for its enumeration
/// histogram. The C++ overloads this function for each error type.
pub trait ToErrorEnum {
    /// The enumeration value of the error, as the histogram records it.
    fn to_error_enum(&self) -> i64;
}

/// `web_app::ToSuccessHistogramName`.
pub fn to_success_histogram_name(base_name: &str) -> String {
    format!("{base_name}{UMA_SUCCESS_SUFFIX}")
}

/// `web_app::ToErrorHistogramName`.
pub fn to_error_histogram_name(base_name: &str) -> String {
    format!("{base_name}{UMA_ERROR_SUFFIX}")
}

/// `web_app::UmaLogExpectedStatus` for an `expected<T, E>`. Records whether
/// `status` has a value, and for an error, the error's enumeration value.
pub fn uma_log_expected_status<T, E: ToErrorEnum>(
    histograms: &Histograms,
    base_name: &str,
    status: &Result<T, E>,
) {
    histograms.record(
        &to_success_histogram_name(base_name),
        i64::from(status.is_ok()),
    );
    if let Err(error) = status {
        histograms.record(&to_error_histogram_name(base_name), error.to_error_enum());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TestingErrorEnum {
        First = 0,
        Second = 1,
    }

    impl ToErrorEnum for TestingErrorEnum {
        fn to_error_enum(&self) -> i64 {
            *self as i64
        }
    }

    #[derive(Debug)]
    struct CustomErrorType {
        message: String,
        error_enum: TestingErrorEnum,
    }

    impl ToErrorEnum for CustomErrorType {
        fn to_error_enum(&self) -> i64 {
            self.error_enum.to_error_enum()
        }
    }

    #[test]
    fn enumeration() {
        let base_name = "Testing.UMA.ExpectedEnumeration";
        let error_histogram = to_error_histogram_name(base_name);
        let success_histogram = to_success_histogram_name(base_name);
        let histograms = Histograms::default();

        // Log an error.
        let status_error_1: Result<(), TestingErrorEnum> = Err(TestingErrorEnum::First);
        uma_log_expected_status(&histograms, base_name, &status_error_1);
        assert_eq!(
            histograms.count(&error_histogram, TestingErrorEnum::First as i64),
            1
        );
        assert_eq!(
            histograms.count(&error_histogram, TestingErrorEnum::Second as i64),
            0
        );
        assert_eq!(histograms.count(&success_histogram, 0), 1);
        assert_eq!(histograms.count(&success_histogram, 1), 0);

        // Log the same error one more time.
        uma_log_expected_status(&histograms, base_name, &status_error_1);
        assert_eq!(
            histograms.count(&error_histogram, TestingErrorEnum::First as i64),
            2
        );
        assert_eq!(
            histograms.count(&error_histogram, TestingErrorEnum::Second as i64),
            0
        );
        assert_eq!(histograms.count(&success_histogram, 0), 2);
        assert_eq!(histograms.count(&success_histogram, 1), 0);

        // Log another error.
        let status_error_2: Result<(), TestingErrorEnum> = Err(TestingErrorEnum::Second);
        uma_log_expected_status(&histograms, base_name, &status_error_2);
        assert_eq!(
            histograms.count(&error_histogram, TestingErrorEnum::First as i64),
            2
        );
        assert_eq!(
            histograms.count(&error_histogram, TestingErrorEnum::Second as i64),
            1
        );
        assert_eq!(histograms.count(&success_histogram, 0), 3);
        assert_eq!(histograms.count(&success_histogram, 1), 0);

        // Log no error status.
        let status_ok: Result<(), TestingErrorEnum> = Ok(());
        uma_log_expected_status(&histograms, base_name, &status_ok);
        assert_eq!(
            histograms.count(&error_histogram, TestingErrorEnum::First as i64),
            2
        );
        assert_eq!(
            histograms.count(&error_histogram, TestingErrorEnum::Second as i64),
            1
        );
        assert_eq!(histograms.count(&success_histogram, 0), 3);
        assert_eq!(histograms.count(&success_histogram, 1), 1);
        assert_eq!(histograms.total(&error_histogram), 3);
        assert_eq!(histograms.total(&success_histogram), 4);
    }

    #[test]
    fn custom_type() {
        let base_name = "Testing.UMA.ExpectedCustomType";
        let error_histogram = to_error_histogram_name(base_name);
        let success_histogram = to_success_histogram_name(base_name);
        let histograms = Histograms::default();

        let status_error_1: Result<(), CustomErrorType> = Err(CustomErrorType {
            message: "msg1".to_string(),
            error_enum: TestingErrorEnum::First,
        });
        uma_log_expected_status(&histograms, base_name, &status_error_1);
        assert_eq!(
            histograms.count(&error_histogram, TestingErrorEnum::First as i64),
            1
        );
        assert_eq!(histograms.count(&success_histogram, 0), 1);

        let status_ok: Result<(), CustomErrorType> = Ok(());
        uma_log_expected_status(&histograms, base_name, &status_ok);
        assert_eq!(
            histograms.count(&error_histogram, TestingErrorEnum::First as i64),
            1
        );
        assert_eq!(histograms.count(&success_histogram, 0), 1);
        assert_eq!(histograms.count(&success_histogram, 1), 1);
        // The message is not recorded.
        if let Err(error) = status_error_1 {
            assert_eq!(error.message, "msg1");
        }
    }

    #[test]
    fn histogram_naming() {
        assert_eq!(
            to_error_histogram_name("Hist.Base.Name"),
            "Hist.Base.NameError"
        );
        assert_eq!(
            to_success_histogram_name("Hist.Base.Name"),
            "Hist.Base.NameSuccess"
        );
    }
}
