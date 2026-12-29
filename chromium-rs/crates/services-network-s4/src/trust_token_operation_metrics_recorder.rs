// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/trust_tokens/trust_token_operation_metrics_recorder.h
//! and .cc.
//!
//! The `base::UmaHistogram*` calls go to a [`Histograms`] that the caller
//! passes in. The `base::TimeTicks::Now()` calls go to a [`Clock`]. Times are
//! recorded in milliseconds, as `UmaHistogramTimes` records them.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};
use chromium_mojom::services::network::public::mojom::trust_tokens::{
    TrustTokenOperationStatus, TrustTokenOperationType,
};

/// The `network::internal` namespace of the C++ file.
pub mod internal {
    pub const kTrustTokenServerTimeHistogramNameBase: &str = "Net.TrustTokens.OperationServerTime";
    pub const kTrustTokenTotalTimeHistogramNameBase: &str = "Net.TrustTokens.OperationTotalTime";
    pub const kTrustTokenFinalizeTimeHistogramNameBase: &str =
        "Net.TrustTokens.OperationFinalizeTime";
    pub const kTrustTokenBeginTimeHistogramNameBase: &str = "Net.TrustTokens.OperationBeginTime";
}

const kHistogramPartsSeparator: &str = ".";

/// `StatusToSuccessOrFailure`: the statuses that count as a success.
fn StatusToSuccessOrFailure(status: TrustTokenOperationStatus) -> &'static str {
    match status {
        TrustTokenOperationStatus::kOk
        | TrustTokenOperationStatus::kAlreadyExists
        | TrustTokenOperationStatus::kOperationSuccessfullyFulfilledLocally => "Success",
        _ => "Failure",
    }
}

/// `TypeToString`.
fn TypeToString(type_: TrustTokenOperationType) -> &'static str {
    match type_ {
        TrustTokenOperationType::kIssuance => "Issuance",
        TrustTokenOperationType::kRedemption => "Redemption",
        TrustTokenOperationType::kSigning => "Signing",
    }
}

/// Joins a histogram name base with the success or failure and the type.
fn histogram_name(
    base: &str,
    status: TrustTokenOperationStatus,
    type_: TrustTokenOperationType,
) -> String {
    [base, StatusToSuccessOrFailure(status), TypeToString(type_)].join(kHistogramPartsSeparator)
}

/// `TrustTokenOperationMetricsRecorder`. The C++ class records the times of
/// the Begin and Finalize parts of one operation.
pub struct TrustTokenOperationMetricsRecorder {
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    type_: TrustTokenOperationType,

    // Start and end times for the Begin part of the operation.
    begin_start_: TimeTicks,
    begin_end_: TimeTicks,

    // Start time for the Finalize part of the operation.
    finalize_start_: TimeTicks,
}

impl TrustTokenOperationMetricsRecorder {
    /// `explicit TrustTokenOperationMetricsRecorder(type)`. `clock` stands for
    /// `base::TimeTicks::Now()`, and `histograms` for the global histograms.
    pub fn new(
        type_: TrustTokenOperationType,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        Self {
            clock,
            histograms,
            type_,
            begin_start_: TimeTicks::default(),
            begin_end_: TimeTicks::default(),
            finalize_start_: TimeTicks::default(),
        }
    }

    /// `BeginBegin()`.
    pub fn BeginBegin(&mut self) {
        self.begin_start_ = self.clock.now_ticks();
    }

    /// `FinishBegin(status)`.
    pub fn FinishBegin(&mut self, status: TrustTokenOperationStatus) {
        self.begin_end_ = self.clock.now_ticks();

        let name = histogram_name(
            internal::kTrustTokenBeginTimeHistogramNameBase,
            status,
            self.type_,
        );
        self.histograms
            .record(&name, (self.begin_end_ - self.begin_start_).in_millis());
    }

    /// `BeginFinalize()`. The server time is recorded as a success or a failure
    /// in `FinishFinalize`, so this only saves the start time.
    pub fn BeginFinalize(&mut self) {
        self.finalize_start_ = self.clock.now_ticks();
    }

    /// `FinishFinalize(status)`.
    pub fn FinishFinalize(&mut self, status: TrustTokenOperationStatus) {
        let finalize_end = self.clock.now_ticks();

        let server_name = histogram_name(
            internal::kTrustTokenServerTimeHistogramNameBase,
            status,
            self.type_,
        );
        self.histograms.record(
            &server_name,
            (self.finalize_start_ - self.begin_end_).in_millis(),
        );

        let total_name = histogram_name(
            internal::kTrustTokenTotalTimeHistogramNameBase,
            status,
            self.type_,
        );
        self.histograms
            .record(&total_name, (finalize_end - self.begin_start_).in_millis());

        let finalize_name = histogram_name(
            internal::kTrustTokenFinalizeTimeHistogramNameBase,
            status,
            self.type_,
        );
        self.histograms.record(
            &finalize_name,
            (finalize_end - self.finalize_start_).in_millis(),
        );
    }
}

/// `HistogramTrustTokenOperationNetError`. `UmaHistogramSparse` records the
/// net error as it is.
pub fn HistogramTrustTokenOperationNetError(
    histograms: &Histograms,
    type_: TrustTokenOperationType,
    status: TrustTokenOperationStatus,
    net_error: i32,
) {
    let name = [
        "Net.TrustTokens.NetErrorForTrustTokenOperation",
        StatusToSuccessOrFailure(status),
        TypeToString(type_),
    ]
    .join(kHistogramPartsSeparator);
    histograms.record(&name, i64::from(net_error));
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;

    fn Seconds(n: i64) -> TimeDelta {
        TimeDelta::from_secs(n)
    }

    /// `ExpectUniqueTimeSample`: exactly one sample, with this value in ms.
    fn expect_unique_time_sample(histograms: &Histograms, name: &str, sample: TimeDelta) {
        assert_eq!(1, histograms.total(name), "{name}");
        assert_eq!(vec![sample.in_millis()], histograms.samples(name), "{name}");
    }

    fn recorder_for(
        queue: &TaskQueue,
        histograms: &Histograms,
        type_: TrustTokenOperationType,
    ) -> TrustTokenOperationMetricsRecorder {
        TrustTokenOperationMetricsRecorder::new(type_, Rc::new(queue.clone()), histograms.clone())
    }

    #[test]
    fn Success() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let mut recorder = recorder_for(&queue, &histograms, TrustTokenOperationType::kIssuance);

        recorder.BeginBegin();
        queue.fast_forward_by(Seconds(1));
        recorder.FinishBegin(TrustTokenOperationStatus::kOk);

        queue.fast_forward_by(Seconds(2));
        recorder.BeginFinalize();
        queue.fast_forward_by(Seconds(3));
        recorder.FinishFinalize(TrustTokenOperationStatus::kOk);

        expect_unique_time_sample(
            &histograms,
            "Net.TrustTokens.OperationBeginTime.Success.Issuance",
            Seconds(1),
        );
        expect_unique_time_sample(
            &histograms,
            "Net.TrustTokens.OperationServerTime.Success.Issuance",
            Seconds(2),
        );
        expect_unique_time_sample(
            &histograms,
            "Net.TrustTokens.OperationFinalizeTime.Success.Issuance",
            Seconds(3),
        );
        expect_unique_time_sample(
            &histograms,
            "Net.TrustTokens.OperationTotalTime.Success.Issuance",
            Seconds(1 + 2 + 3),
        );
    }

    #[test]
    fn BeginFailure() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let mut recorder = recorder_for(&queue, &histograms, TrustTokenOperationType::kRedemption);

        recorder.BeginBegin();
        queue.fast_forward_by(Seconds(1));
        recorder.FinishBegin(TrustTokenOperationStatus::kUnknownError);

        expect_unique_time_sample(
            &histograms,
            "Net.TrustTokens.OperationBeginTime.Failure.Redemption",
            Seconds(1),
        );
    }

    #[test]
    fn FinalizeFailure() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let mut recorder = recorder_for(&queue, &histograms, TrustTokenOperationType::kSigning);

        recorder.BeginBegin();
        queue.fast_forward_by(Seconds(1));
        recorder.FinishBegin(TrustTokenOperationStatus::kOk);

        queue.fast_forward_by(Seconds(2));
        recorder.BeginFinalize();
        queue.fast_forward_by(Seconds(3));
        recorder.FinishFinalize(TrustTokenOperationStatus::kUnknownError);

        expect_unique_time_sample(
            &histograms,
            "Net.TrustTokens.OperationBeginTime.Success.Signing",
            Seconds(1),
        );
        expect_unique_time_sample(
            &histograms,
            "Net.TrustTokens.OperationServerTime.Failure.Signing",
            Seconds(2),
        );
        expect_unique_time_sample(
            &histograms,
            "Net.TrustTokens.OperationFinalizeTime.Failure.Signing",
            Seconds(3),
        );
        expect_unique_time_sample(
            &histograms,
            "Net.TrustTokens.OperationTotalTime.Failure.Signing",
            Seconds(1 + 2 + 3),
        );
    }

    #[test]
    fn net_error_is_recorded_sparse() {
        let histograms = Histograms::default();
        HistogramTrustTokenOperationNetError(
            &histograms,
            TrustTokenOperationType::kRedemption,
            TrustTokenOperationStatus::kOk,
            -101,
        );
        assert_eq!(
            vec![-101],
            histograms.samples("Net.TrustTokens.NetErrorForTrustTokenOperation.Success.Redemption")
        );
    }
}
