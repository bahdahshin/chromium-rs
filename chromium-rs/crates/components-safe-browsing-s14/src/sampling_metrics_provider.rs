// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/sampling_metrics_provider.{h,cc}`.
//!
//! `base::SparseHistogram::FactoryGet` with the stability flag is recorded
//! into the [`Histograms`] that the caller gives. The flag only decides which
//! log the histogram is uploaded in, and this port does not model that.

use chromium_base::metrics::Histograms;
use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;
use components_metrics_s1::metrics_provider::MetricsProvider;

/// `metrics::SamplingMetricsProvider`: the rate at which clients are sampled.
pub struct SamplingMetricsProvider {
    emitted: bool,
    /// The number of clients per 1000 that are in the sample.
    sampling_rate_per_mille: i32,
    histograms: Histograms,
}

impl SamplingMetricsProvider {
    /// Creates the provider. `sampling_rate_per_mille` is the number of clients
    /// per 1000 that are in the sample.
    pub fn new(sampling_rate_per_mille: i32, histograms: Histograms) -> Self {
        Self {
            emitted: false,
            sampling_rate_per_mille,
            histograms,
        }
    }
}

impl MetricsProvider for SamplingMetricsProvider {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    /// `ProvideStabilityMetrics`: adds the `UMA.SamplingRatePerMille` sample.
    fn provide_stability_metrics(&mut self, _system_profile_proto: &mut SystemProfileProto) {
        self.histograms.record(
            "UMA.SamplingRatePerMille",
            i64::from(self.sampling_rate_per_mille),
        );
    }
}
