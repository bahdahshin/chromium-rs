// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/private_metrics/private_metrics_features.{h,cc}`.

use chromium_base::feature::Feature;

/// Enables Private Metrics reporting. This flag enables the flow for reporting
/// `PrivateMetricReport` protocol buffer as described in
/// go/chrome-trusted-private-metrics and go/etld-plus-one-metrics.
///
/// DEPRECATED: PUMA has been removed and DWA is deprecated (server endpoints are
/// no-ops) and scheduled for removal. Do not enable.
pub const PRIVATE_METRICS_FEATURE: Feature = Feature {
    name: "PrivateMetricsFeature",
    enabled_by_default: false,
};
