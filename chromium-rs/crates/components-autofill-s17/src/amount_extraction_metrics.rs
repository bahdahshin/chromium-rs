// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/amount_extraction_metrics.{h,cc}`.
//!
//! The `UmaHistogram*` calls record into `Histograms`. The UKM entry is built
//! with `UkmEntryBuilder` and recorded to the `UkmRecorder` that the caller
//! passes; the C++ uses the global `ukm::UkmRecorder::Get()`.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder::UkmRecorder;

/// `AmountExtractionComponentInstallationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AmountExtractionComponentInstallationResult {
    /// The component installation was successful.
    Successful = 0,
    /// The installation path is invalid.
    InvalidInstallationPath = 1,
    /// The binary file is empty.
    EmptyBinaryFile = 2,
    /// Reading from the binary file failed.
    ReadingBinaryFileFailed = 3,
    /// The raw regex string was unable to be parsed into the proto.
    ParsingToProtoFailed = 4,
    /// The generic details proto is empty.
    EmptyGenericDetails = 5,
}

impl AmountExtractionComponentInstallationResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::EmptyGenericDetails;
}

/// `AmountExtractionResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AmountExtractionResult {
    /// The amount extraction was successful.
    Successful = 0,
    /// The amount extraction result was empty.
    AmountNotFound = 1,
    /// The amount extraction reached the timeout.
    Timeout = 2,
}

impl AmountExtractionResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Timeout;
}

/// `LogAmountExtractionComponentInstallationResult`.
pub fn log_amount_extraction_component_installation_result(
    histograms: &Histograms,
    result: AmountExtractionComponentInstallationResult,
) {
    histograms.record(
        "Autofill.AmountExtraction.HeuristicRegexesComponentInstallationResult",
        result as i64,
    );
}

/// `LogAmountExtractionResult`. `latency` is `None` only for a timeout: the C++
/// CHECKs that a latency is given for every other result.
///
/// # Panics
///
/// Panics if `latency` is `None` and `result` is not `Timeout`, like the CHECK
/// in the C++.
pub fn log_amount_extraction_result(
    histograms: &Histograms,
    recorder: Option<&dyn UkmRecorder>,
    latency: Option<TimeDelta>,
    result: AmountExtractionResult,
    ukm_source_id: SourceId,
) {
    histograms.record("Autofill.AmountExtraction.Result2", result as i64);
    let is_successful = result == AmountExtractionResult::Successful;
    let mut ukm_builder = UkmEntryBuilder::new(ukm_source_id, "Autofill.AmountExtractionComplete");

    assert!(
        latency.is_some() || result == AmountExtractionResult::Timeout,
        "a latency is required unless the extraction timed out"
    );
    if let Some(latency) = latency {
        let suffix = if is_successful { "Success" } else { "Failure" };
        histograms.record(
            &format!("Autofill.AmountExtraction.Latency2.{suffix}"),
            latency.in_millis(),
        );
        histograms.record("Autofill.AmountExtraction.Latency2", latency.in_millis());
        if is_successful {
            ukm_builder.set_metric("SuccessLatencyInMillis", latency.in_millis());
        } else {
            ukm_builder.set_metric("FailureLatencyInMillis", latency.in_millis());
        }
    }
    ukm_builder.set_metric("Result", result as i64);
    ukm_builder.record(recorder);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installation_result_is_recorded() {
        let histograms = Histograms::default();
        log_amount_extraction_component_installation_result(
            &histograms,
            AmountExtractionComponentInstallationResult::EmptyGenericDetails,
        );
        assert_eq!(
            1,
            histograms.count(
                "Autofill.AmountExtraction.HeuristicRegexesComponentInstallationResult",
                5
            )
        );
    }

    #[test]
    fn success_records_latency_histograms() {
        let histograms = Histograms::default();
        log_amount_extraction_result(
            &histograms,
            None,
            Some(TimeDelta::from_millis(250)),
            AmountExtractionResult::Successful,
            SourceId::default(),
        );
        assert_eq!(
            vec![250],
            histograms.samples("Autofill.AmountExtraction.Latency2.Success")
        );
        assert_eq!(
            vec![250],
            histograms.samples("Autofill.AmountExtraction.Latency2")
        );
        assert_eq!(
            vec![0],
            histograms.samples("Autofill.AmountExtraction.Result2")
        );
        assert!(histograms
            .samples("Autofill.AmountExtraction.Latency2.Failure")
            .is_empty());
    }

    #[test]
    fn failure_records_failure_latency_histogram() {
        let histograms = Histograms::default();
        log_amount_extraction_result(
            &histograms,
            None,
            Some(TimeDelta::from_millis(40)),
            AmountExtractionResult::AmountNotFound,
            SourceId::default(),
        );
        assert_eq!(
            vec![40],
            histograms.samples("Autofill.AmountExtraction.Latency2.Failure")
        );
        assert_eq!(
            vec![1],
            histograms.samples("Autofill.AmountExtraction.Result2")
        );
    }

    #[test]
    fn timeout_without_latency_records_result_only() {
        let histograms = Histograms::default();
        log_amount_extraction_result(
            &histograms,
            None,
            None,
            AmountExtractionResult::Timeout,
            SourceId::default(),
        );
        assert_eq!(
            vec![2],
            histograms.samples("Autofill.AmountExtraction.Result2")
        );
        assert_eq!(0, histograms.total("Autofill.AmountExtraction.Latency2"));
    }

    #[test]
    #[should_panic]
    fn non_timeout_without_latency_panics() {
        let histograms = Histograms::default();
        log_amount_extraction_result(
            &histograms,
            None,
            None,
            AmountExtractionResult::Successful,
            SourceId::default(),
        );
    }
}
