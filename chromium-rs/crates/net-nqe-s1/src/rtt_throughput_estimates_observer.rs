// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/rtt_throughput_estimates_observer.h`.

use chromium_base::time::TimeDelta;

/// `RTTAndThroughputEstimatesObserver`: observes changes in the network
/// quality.
pub trait RttAndThroughputEstimatesObserver {
    /// Notifies the observer when the estimated HTTP RTT, the estimated
    /// transport RTT or the estimated downstream throughput is computed.
    ///
    /// If an estimate of the HTTP or transport RTT is unavailable, it is set to
    /// [`crate::network_quality::invalid_rtt`]. If the throughput estimate is
    /// unavailable, it is set to
    /// [`crate::network_quality::INVALID_RTT_THROUGHPUT`].
    fn on_rtt_or_throughput_estimates_computed(
        &self,
        http_rtt: TimeDelta,
        transport_rtt: TimeDelta,
        downstream_throughput_kbps: i32,
    );
}
