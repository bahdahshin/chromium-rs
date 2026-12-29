// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/sampler.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

use chromium_proto::components::reporting::proto::synced::metric_data::MetricData;

/// `reporting::Sampler`.
pub trait Sampler {
    /// `MaybeCollect`: collects a metric if the sampler can. `callback` gets
    /// the data, or `None` if there is none.
    fn maybe_collect(&mut self, callback: Box<dyn FnOnce(Option<MetricData>)>);
}
