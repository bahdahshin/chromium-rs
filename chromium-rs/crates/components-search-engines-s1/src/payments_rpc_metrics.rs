// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Payments RPC metrics, from
//! `components/autofill/core/browser/metrics/payments/payments_rpc_metrics.h`
//! and `.cc`.

use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;

/// `PaymentsRpcResultMetric`: the result of a Payments RPC, as logged. The
/// values are persisted in logs, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentsRpcResultMetric {
    /// `kSuccess`.
    Success = 0,
    /// `kFailure`.
    Failure = 1,
    /// `kTimeout`.
    Timeout = 2,
}

impl PaymentsRpcResultMetric {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Timeout;
}

/// `GetPaymentsRpcResultMetric(result)`: converts `result` to the metric to log.
pub fn get_payments_rpc_result_metric(result: PaymentsRpcResult) -> PaymentsRpcResultMetric {
    match result {
        PaymentsRpcResult::Success => PaymentsRpcResultMetric::Success,
        PaymentsRpcResult::ClientSideTimeout => PaymentsRpcResultMetric::Timeout,
        PaymentsRpcResult::None
        | PaymentsRpcResult::TryAgainFailure
        | PaymentsRpcResult::PermanentFailure
        | PaymentsRpcResult::NetworkError
        | PaymentsRpcResult::VcnRetrievalTryAgainFailure
        | PaymentsRpcResult::VcnRetrievalPermanentFailure => PaymentsRpcResultMetric::Failure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_maps_to_success() {
        assert_eq!(
            get_payments_rpc_result_metric(PaymentsRpcResult::Success),
            PaymentsRpcResultMetric::Success
        );
    }

    #[test]
    fn client_side_timeout_maps_to_timeout() {
        assert_eq!(
            get_payments_rpc_result_metric(PaymentsRpcResult::ClientSideTimeout),
            PaymentsRpcResultMetric::Timeout
        );
    }

    #[test]
    fn every_failure_maps_to_failure() {
        for result in [
            PaymentsRpcResult::None,
            PaymentsRpcResult::TryAgainFailure,
            PaymentsRpcResult::PermanentFailure,
            PaymentsRpcResult::NetworkError,
            PaymentsRpcResult::VcnRetrievalTryAgainFailure,
            PaymentsRpcResult::VcnRetrievalPermanentFailure,
        ] {
            assert_eq!(
                get_payments_rpc_result_metric(result),
                PaymentsRpcResultMetric::Failure
            );
        }
    }
}
