// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/service/display/overlay_candidate_temporal_tracker.{h,cc}`.

use components_viz_s2::resource_id::{ResourceId, K_INVALID_RESOURCE_ID};

/// `OverlayCandidateTemporalTracker::Config`: the inputs of the heuristic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// The only heuristic input constant of the power model. It sets the
    /// threshold for a positive power gain.
    pub damage_rate_threshold: f32,
    /// The number of frames that are averaged before exponential averaging
    /// starts. It is also the frame count after which an unchanging candidate is
    /// inactive, see [`OverlayCandidateTemporalTracker::is_actively_changing`].
    pub max_num_frames_avg: i32,
    /// The hysteresis range that is used to update the damage rate category.
    pub damage_rate_hysteresis_range: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            damage_rate_threshold: 0.3,
            max_num_frames_avg: 100,
            damage_rate_hysteresis_range: 0.1,
        }
    }
}

/// `viz::OverlayCandidateTemporalTracker`: follows how much of an overlay
/// candidate changes from frame to frame, and models the power gain of
/// promoting it to an overlay.
#[derive(Debug)]
pub struct OverlayCandidateTemporalTracker {
    prev_resource_id: ResourceId,
    ratio_rate_category: f32,
    config: Config,
    /// Set by [`Self::is_absent`], and cleared by [`Self::add_record`].
    absent: bool,
    frame_record_prev: u64,
    damage_record_avg: f32,
    num_samples: i32,
}

impl OverlayCandidateTemporalTracker {
    /// `OverlayCandidateTemporalTracker(config)`.
    pub fn new(config: Config) -> Self {
        Self {
            prev_resource_id: K_INVALID_RESOURCE_ID,
            ratio_rate_category: 0.0,
            config,
            absent: false,
            frame_record_prev: 0,
            damage_record_avg: 0.0,
            num_samples: 0,
        }
    }

    /// `GetModeledPowerGain(curr_frame, display_area, is_fullscreen)`: an
    /// opaque value that compares the power of promoting the candidate. Negative
    /// values mean that the model expects a loss of power.
    ///
    /// The float results are converted with `as`, which saturates and gives 0
    /// for NaN, where the C++ `static_cast` leaves them undefined.
    pub fn get_modeled_power_gain(
        &self,
        _curr_frame: u64,
        display_area: i32,
        is_fullscreen: bool,
    ) -> i32 {
        // Model of proportional power gained by hw overlay promotion.
        if is_fullscreen {
            // Fullscreen removes the primary plane and saves about twice the
            // power of normal overlays, and has no overhead because there is only
            // one overlay.
            return (self.ratio_rate_category * display_area as f32 * 2.0) as i32;
        }
        ((self.ratio_rate_category - self.config.damage_rate_threshold) * display_area as f32)
            as i32
    }

    /// `IsActivelyChanging(curr_frame)`: true while the last change is newer
    /// than `max_num_frames_avg` frames.
    pub fn is_actively_changing(&self, curr_frame: u64) -> bool {
        self.last_change_frame_count(curr_frame) < self.config.max_num_frames_avg as u64
    }

    /// `AddRecord(curr_frame, damage_area_ratio, resource_id, force_resource_update)`.
    /// A record is added only when the resource changed, or when the update is
    /// forced, and another record was not added in this frame.
    pub fn add_record(
        &mut self,
        curr_frame: u64,
        damage_area_ratio: f32,
        resource_id: ResourceId,
        force_resource_update: bool,
    ) {
        if (self.prev_resource_id != resource_id || force_resource_update)
            && self.frame_record_prev != curr_frame
        {
            // Resume from where the last record was, and treat the gap as one
            // frame. For example, the user sketches with a stylus and stops for
            // some frames, or a video is paused.
            let damage_area_ratio_rate = if self.is_actively_changing(curr_frame) {
                damage_area_ratio / self.last_change_frame_count(curr_frame) as f32
            } else {
                damage_area_ratio
            };
            self.frame_record_prev = curr_frame;
            self.prev_resource_id = resource_id;

            // The new average is computed from the previous one and the new
            // sample. This is the mean formula, but it needs only the average
            // and not each of the previous `num_samples`.
            self.damage_record_avg = ((self.damage_record_avg * self.num_samples as f32)
                + damage_area_ratio_rate)
                / (self.num_samples + 1) as f32;

            // After a fixed number of samples the divisor stops growing, and the
            // average becomes an exponential smoothing. It stays sensitive to the
            // recent samples.
            self.num_samples = self
                .config
                .max_num_frames_avg
                .min(self.num_samples.saturating_add(1));
            self.categorize_damage_ratio_rate();
        }
        self.absent = false;
    }

    /// `IsAbsent()`: returns the previous state of the absent flag, and sets it.
    /// It is true in the frame after a call in which the candidate was not
    /// recorded. The tracker of a candidate that is gone is then removed.
    pub fn is_absent(&mut self) -> bool {
        std::mem::replace(&mut self.absent, true)
    }

    /// `ResetForTesting()`: forgets the number of samples.
    pub fn reset_for_testing(&mut self) {
        self.num_samples = 0;
    }

    /// `GetNumSamplesForTesting()`.
    pub fn get_num_samples_for_testing(&self) -> i32 {
        self.num_samples
    }

    /// `MeanFrameRatioRate()`.
    pub fn mean_frame_ratio_rate(&self) -> f32 {
        self.damage_record_avg
    }

    /// `GetDamageRatioRate()`: the category that the hysteresis keeps.
    pub fn get_damage_ratio_rate(&self) -> f32 {
        self.ratio_rate_category
    }

    /// `LastChangeFrameCount(curr_frame)`. The subtraction wraps, as the C++
    /// `uint64_t` does.
    pub fn last_change_frame_count(&self, curr_frame: u64) -> u64 {
        curr_frame.wrapping_sub(self.frame_record_prev)
    }

    /// `CategorizeDamageRatioRate(curr_frame)`: a simple hysteresis. The category
    /// changes only when the average is at least the hysteresis range away from it.
    fn categorize_damage_ratio_rate(&mut self) {
        let mean_ratio_rate = self.mean_frame_ratio_rate();
        if (mean_ratio_rate - self.ratio_rate_category).abs()
            >= self.config.damage_rate_hysteresis_range
        {
            self.ratio_rate_category = mean_ratio_rate;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracker() -> OverlayCandidateTemporalTracker {
        OverlayCandidateTemporalTracker::new(Config::default())
    }

    #[test]
    fn default_config_matches_the_header() {
        let config = Config::default();
        assert_eq!(config.damage_rate_threshold, 0.3);
        assert_eq!(config.max_num_frames_avg, 100);
        assert_eq!(config.damage_rate_hysteresis_range, 0.1);
    }

    #[test]
    fn new_tracker_is_empty() {
        let t = tracker();
        assert_eq!(t.get_num_samples_for_testing(), 0);
        assert_eq!(t.mean_frame_ratio_rate(), 0.0);
        assert_eq!(t.get_damage_ratio_rate(), 0.0);
        assert_eq!(t.last_change_frame_count(5), 5);
    }

    #[test]
    fn power_gain_for_fullscreen_and_windowed_candidates() {
        let mut t = tracker();
        // A first record at frame 1 with a damage ratio of 0.8 sets the category.
        t.add_record(1, 0.8, ResourceId::new(7), false);
        assert_eq!(t.get_damage_ratio_rate(), 0.8);
        // Fullscreen: 0.8 * 1000 * 2.
        assert_eq!(t.get_modeled_power_gain(1, 1000, true), 1600);
        // Windowed: (0.8 - 0.3) * 1000.
        assert_eq!(t.get_modeled_power_gain(1, 1000, false), 500);
    }

    #[test]
    fn a_record_is_added_only_for_a_new_resource_or_a_forced_update() {
        let mut t = tracker();
        t.add_record(1, 0.5, ResourceId::new(7), false);
        assert_eq!(t.get_num_samples_for_testing(), 1);
        // Same resource, not forced: nothing is added.
        t.add_record(2, 0.9, ResourceId::new(7), false);
        assert_eq!(t.get_num_samples_for_testing(), 1);
        // Forced: added.
        t.add_record(2, 0.9, ResourceId::new(7), true);
        assert_eq!(t.get_num_samples_for_testing(), 2);
        // Same frame as the last record: nothing is added.
        t.add_record(2, 0.1, ResourceId::new(8), false);
        assert_eq!(t.get_num_samples_for_testing(), 2);
    }

    #[test]
    fn average_is_the_mean_while_samples_are_few() {
        let mut t = tracker();
        // The first sample is divided by the frames since frame 0.
        t.add_record(2, 0.4, ResourceId::new(1), false);
        assert_eq!(t.mean_frame_ratio_rate(), 0.4 / 2.0);
        t.add_record(4, 0.6, ResourceId::new(2), false);
        // Second sample: the rate is 0.6 / 2 frames.
        let expected = ((0.2 * 1.0) + 0.3) / 2.0;
        assert!((t.mean_frame_ratio_rate() - expected).abs() < 1e-6);
    }

    #[test]
    fn sample_count_stops_at_the_maximum() {
        let config = Config {
            max_num_frames_avg: 3,
            ..Config::default()
        };
        let mut t = OverlayCandidateTemporalTracker::new(config);
        for frame in 1..=10u64 {
            t.add_record(frame, 0.5, ResourceId::new(frame as u32), false);
        }
        assert_eq!(t.get_num_samples_for_testing(), 3);
    }

    #[test]
    fn reset_for_testing_forgets_the_samples() {
        let mut t = tracker();
        t.add_record(1, 0.5, ResourceId::new(1), false);
        t.reset_for_testing();
        assert_eq!(t.get_num_samples_for_testing(), 0);
    }

    #[test]
    fn category_changes_only_beyond_the_hysteresis_range() {
        let mut t = tracker();
        t.add_record(1, 0.5, ResourceId::new(1), false);
        assert_eq!(t.get_damage_ratio_rate(), 0.5);
        // A small change of the average keeps the category.
        t.add_record(2, 0.45, ResourceId::new(2), false);
        assert_eq!(t.get_damage_ratio_rate(), 0.5);
    }

    #[test]
    fn is_absent_returns_the_old_flag_and_record_clears_it() {
        let mut t = tracker();
        assert!(!t.is_absent());
        assert!(t.is_absent());
        t.add_record(1, 0.5, ResourceId::new(1), false);
        assert!(!t.is_absent());
    }

    #[test]
    fn unchanging_candidate_is_not_actively_changing() {
        let mut t = tracker();
        t.add_record(1, 0.5, ResourceId::new(1), false);
        assert!(t.is_actively_changing(50));
        assert!(!t.is_actively_changing(101));
    }

    #[test]
    fn a_candidate_that_was_not_changing_uses_its_ratio_as_is() {
        let mut t = tracker();
        t.add_record(1, 0.5, ResourceId::new(1), false);
        // 200 frames later the candidate is no longer actively changing, so the
        // ratio is not divided by the gap.
        t.add_record(201, 0.6, ResourceId::new(2), false);
        assert_eq!(t.mean_frame_ratio_rate(), (0.5 / 1.0 + 0.6) / 2.0);
    }
}
