// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/lib/histogram_util.{h,cc}`.

use chromium_base::metrics::Histograms;

/// `metrics::structured::StructuredMetricsError`: internal errors of the
/// structured metrics. The values are recorded in a histogram and must not be
/// renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum StructuredMetricsError {
    MissingKey = 0,
    WrongKeyLength = 1,
    MissingLastRotation = 2,
    MissingRotationPeriod = 3,
    FailedUintConversion = 4,
    KeyReadError = 5,
    KeyParseError = 6,
    KeyWriteError = 7,
    KeySerializationError = 8,
    EventReadError = 9,
    EventParseError = 10,
    EventWriteError = 11,
    EventSerializationError = 12,
    UninitializedClient = 13,
    InvalidEventParsed = 14,
}

impl StructuredMetricsError {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::InvalidEventParsed;
}

/// `metrics::structured::LogInternalError`: records the error in
/// `UMA.StructuredMetrics.InternalError2`. The C++ records to the global UMA
/// system; here the samples go to the `Histograms` that the caller passes in.
pub fn log_internal_error(histograms: &Histograms, error: StructuredMetricsError) {
    histograms.record("UMA.StructuredMetrics.InternalError2", error as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_internal_error_records_the_enum_value() {
        let histograms = Histograms::default();
        log_internal_error(&histograms, StructuredMetricsError::KeyParseError);
        log_internal_error(&histograms, StructuredMetricsError::InvalidEventParsed);
        assert_eq!(
            vec![6, 14],
            histograms.samples("UMA.StructuredMetrics.InternalError2")
        );
    }

    #[test]
    fn max_value_is_the_last_error() {
        assert_eq!(14, StructuredMetricsError::MAX_VALUE as i64);
    }
}
