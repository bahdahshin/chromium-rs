// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/processing/feature_aggregator.h`.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s2::internal::database::signal_database::DbEntry;

/// `FeatureAggregator`: converts the metadata and a vector of samples into the
/// floats that the ML model accepts. It is an interface.
pub trait FeatureAggregator {
    /// Calculates the aggregated result for the feature metadata and samples.
    /// It assumes that all the samples are valid within the required time
    /// frame. Returns `None` if the aggregation cannot be applied to the
    /// samples.
    #[allow(clippy::too_many_arguments)]
    fn process(
        &self,
        signal_type: SignalType,
        name_hash: u64,
        aggregation: Aggregation,
        bucket_count: u64,
        start_time: &Time,
        end_time: &Time,
        bucket_duration: &TimeDelta,
        accepted_enum_ids: &[i32],
        all_samples: &[DbEntry],
    ) -> Option<Vec<f32>>;
}
