// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/evdev/touch_filter/neural_stylus_palm_detection_filter_model.h`
//! and `.cc`: the configuration of the neural stylus palm detection filter,
//! and the interface of its model.

use std::collections::HashSet;

use chromium_base::time::TimeDelta;

/// `NeuralStylusPalmDetectionFilterModelConfig`: the settings of the filter.
/// The default values are those of the C++ member initializers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NeuralStylusPalmDetectionFilterModelConfig {
    /// Number of nearest neighbors to use in vector construction.
    pub nearest_neighbor_count: u32,
    /// Number of biggest nearby neighbors to use in vector construction.
    pub biggest_near_neighbor_count: u32,
    /// Maximum distance of neighbor centroid, in millimeters.
    pub max_neighbor_distance_in_mm: f32,
    /// Maximum time a dead neighbor is kept.
    pub max_dead_neighbor_time: TimeDelta,
    /// Minimum count of samples in a stroke for neural comparison.
    pub min_sample_count: u32,
    /// Maximum sample count.
    pub max_sample_count: u32,
    /// Minimum count of samples for a stroke to be considered as a neighbor.
    pub neighbor_min_sample_count: u32,
    /// Whether the sequence count is included in the strokes.
    pub include_sequence_count_in_strokes: bool,
    /// If positive, short strokes with a touch major at or above this are a
    /// palm. If 0 or less, no effect.
    pub heuristic_palm_touch_limit: f32,
    /// If positive, short strokes with any touch area at or above this are a
    /// palm. If 0 or less, no effect.
    pub heuristic_palm_area_limit: f32,
    /// If true, the heuristic palm check delays the start of short strokes.
    pub heuristic_delay_start_if_palm: bool,
    /// Like `heuristic_delay_start_if_palm`, with the NN model for the early
    /// check.
    pub nn_delay_start_if_palm: bool,
    /// Maximum blank time within a session.
    pub max_blank_time: TimeDelta,
    /// If true, the tracking_id count within a session is a feature.
    pub use_tracking_id_count: bool,
    /// If true, the current active tracking_id count is a feature.
    pub use_active_tracking_id_count: bool,
    /// The model version (for example "alpha" or "beta") to use.
    pub model_version: String,
    /// If empty, the radius reported by the device is left as is. Otherwise
    /// the radius is replaced by this polynomial, with the coefficients of the
    /// highest power first.
    pub radius_polynomial_resize: Vec<f32>,
    /// The output threshold of the model.
    pub output_threshold: f32,
    /// If a stroke has one of these sample counts, an early stage detection
    /// marks it as held when it is spurious.
    pub early_stage_sample_counts: HashSet<u32>,
    /// If set, the time between the values to resample. If not set, no
    /// resampling is done.
    pub resample_period: Option<TimeDelta>,
}

impl NeuralStylusPalmDetectionFilterModelConfig {
    /// `GetEquivalentDuration`: converts `sample_count` to a duration. Only
    /// valid when resampling is enabled.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `resample_period` is not set (the C++
    /// `LOG(DFATAL)`). Release builds return zero.
    pub fn get_equivalent_duration(&self, sample_count: u32) -> TimeDelta {
        let Some(period) = self.resample_period else {
            debug_assert!(
                false,
                "get_equivalent_duration should only be called if resampling is enabled"
            );
            return TimeDelta::from_micros(0);
        };
        if sample_count <= 1 {
            return TimeDelta::from_micros(0);
        }
        period.mul(i64::from(sample_count - 1))
    }
}

/// `NeuralStylusPalmDetectionFilterModel`: a model that scores a feature
/// vector.
pub trait NeuralStylusPalmDetectionFilterModel {
    /// Runs the model on `features`. If the length of `features` is not
    /// correct, the result is NaN. A value greater than 0 is a positive result.
    fn inference(&self, features: &[f32]) -> f32;

    /// The configuration of the model.
    fn config(&self) -> &NeuralStylusPalmDetectionFilterModelConfig;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equivalent_duration_is_sample_gaps_times_period() {
        let config = NeuralStylusPalmDetectionFilterModelConfig {
            resample_period: Some(TimeDelta::from_micros(8_000)),
            ..Default::default()
        };
        assert_eq!(config.get_equivalent_duration(0), TimeDelta::from_micros(0));
        assert_eq!(config.get_equivalent_duration(1), TimeDelta::from_micros(0));
        assert_eq!(
            config.get_equivalent_duration(2),
            TimeDelta::from_micros(8_000)
        );
        assert_eq!(
            config.get_equivalent_duration(5),
            TimeDelta::from_micros(32_000)
        );
    }
}
