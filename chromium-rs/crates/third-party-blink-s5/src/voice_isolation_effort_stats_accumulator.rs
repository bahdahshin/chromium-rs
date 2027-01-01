// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `platform/mediastream/voice_isolation_effort_stats_accumulator.h` and
//! `.cc`.

/// `VoiceIsolationEffortStatsAccumulator`: accumulates per-buffer voice
/// isolation effort readings normalized to [0.0, 1.0]. It tracks the latest
/// reading alongside the frame-weighted interval average, minimum and maximum.
///
/// The accumulator is not `Clone`, as the C++ class is not copyable. It is
/// moved or passed by reference.
#[derive(Debug, Default)]
pub struct VoiceIsolationEffortStatsAccumulator {
    last_effort: Option<f64>,
    /// Saturating, as `base::ClampedNumeric<uint64_t>`.
    interval_frames: u64,
    interval_weighted_sum: f64,
    interval_minimum_effort: f64,
    interval_maximum_effort: f64,
}

impl VoiceIsolationEffortStatsAccumulator {
    /// Updates the accumulator with a buffer of `frame_count` audio frames and
    /// an optional normalized voice isolation effort in [0.0, 1.0]. Buffers
    /// with `frame_count == 0` are ignored. Buffers carrying `None` clear
    /// `latest()` so all getters return `None`, while the earlier interval
    /// statistics are kept until `reset()`.
    ///
    /// # Panics
    ///
    /// Panics if the effort is outside [0.0, 1.0] (NaN included), as the C++
    /// CHECKs do.
    pub fn update(&mut self, frame_count: usize, voice_isolation_effort: Option<f64>) {
        if frame_count == 0 {
            return;
        }
        self.last_effort = voice_isolation_effort;
        let Some(effort) = voice_isolation_effort else {
            return;
        };
        assert!(effort >= 0.0, "voice isolation effort must be at least 0.0");
        assert!(effort <= 1.0, "voice isolation effort must be at most 1.0");
        self.merge_effort_extremes(effort, effort);
        self.interval_frames = self.interval_frames.saturating_add(frame_count as u64);
        self.interval_weighted_sum += effort * (frame_count as f64);
    }

    /// Updates only `latest()` for a buffer arriving while no audio is flowing,
    /// such as when a track is muted or disabled. The interval statistics are
    /// not touched. `latest()` becomes 0.0 when `has_voice_isolation_effort`
    /// is true and `None` when false.
    pub fn update_without_audio_flow(&mut self, has_voice_isolation_effort: bool) {
        self.last_effort = if has_voice_isolation_effort {
            Some(0.0)
        } else {
            None
        };
    }

    /// Merges the interval statistics of `from` into this object, copies the
    /// latest reading of `from`, and resets the interval statistics of `from`.
    /// `from` must represent a newer interval starting where this interval
    /// ends.
    pub fn absorb(&mut self, from: &mut Self) {
        self.last_effort = from.last_effort;
        if from.interval_frames > 0 {
            self.merge_effort_extremes(from.interval_minimum_effort, from.interval_maximum_effort);
            self.interval_frames = self.interval_frames.saturating_add(from.interval_frames);
            self.interval_weighted_sum += from.interval_weighted_sum;
            from.reset();
        }
    }

    /// Resets the interval statistics so that they report the value of
    /// `latest()` at the time of the reset, or 0.0 if `latest()` is `None`.
    pub fn reset(&mut self) {
        // The reset-time effort is kept in the minimum and maximum, so that
        // `update_without_audio_flow` does not overwrite them while no audio is
        // flowing.
        let reset_effort = self.last_effort.unwrap_or(0.0);
        self.interval_frames = 0;
        self.interval_weighted_sum = 0.0;
        self.interval_minimum_effort = reset_effort;
        self.interval_maximum_effort = reset_effort;
    }

    /// The latest buffer's voice isolation effort, or `None` when absent or
    /// before any buffer is recorded.
    pub fn latest(&self) -> Option<f64> {
        self.last_effort
    }

    /// The frame-weighted average over the readings of the current interval.
    /// `None` whenever `latest()` is `None`. With no active buffer in the
    /// interval, the value captured at the last `reset()` (0.0 before any
    /// reset).
    pub fn average(&self) -> Option<f64> {
        self.last_effort?;
        if self.interval_frames == 0 {
            return Some(self.interval_minimum_effort);
        }
        Some(
            (self.interval_weighted_sum / (self.interval_frames as f64))
                .clamp(self.interval_minimum_effort, self.interval_maximum_effort),
        )
    }

    /// The minimum of the interval. `None` whenever `latest()` is `None`.
    pub fn minimum(&self) -> Option<f64> {
        self.last_effort?;
        Some(self.interval_minimum_effort)
    }

    /// The maximum of the interval. `None` whenever `latest()` is `None`.
    pub fn maximum(&self) -> Option<f64> {
        self.last_effort?;
        Some(self.interval_maximum_effort)
    }

    fn merge_effort_extremes(&mut self, new_minimum: f64, new_maximum: f64) {
        if self.interval_frames > 0 {
            self.interval_minimum_effort = self.interval_minimum_effort.min(new_minimum);
            self.interval_maximum_effort = self.interval_maximum_effort.max(new_maximum);
        } else {
            self.interval_minimum_effort = new_minimum;
            self.interval_maximum_effort = new_maximum;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// gtest's `EXPECT_DOUBLE_EQ`: equal within 4 units in the last place.
    fn assert_double_eq(actual: f64, expected: f64) {
        fn biased(x: f64) -> u64 {
            let bits = x.to_bits();
            if bits & (1 << 63) != 0 {
                (!bits).wrapping_add(1)
            } else {
                bits | (1 << 63)
            }
        }
        let (a, b) = (biased(actual), biased(expected));
        let distance = a.abs_diff(b);
        assert!(distance <= 4, "{actual} is not {expected}");
    }

    #[test]
    fn defaults_to_none() {
        let k_buffer_frames = 480usize;
        // A freshly constructed accumulator reports None for all getters.
        let mut accumulator = VoiceIsolationEffortStatsAccumulator::default();
        assert_eq!(accumulator.latest(), None);
        assert_eq!(accumulator.average(), None);
        assert_eq!(accumulator.minimum(), None);
        assert_eq!(accumulator.maximum(), None);

        // Updating with None keeps all getters at None.
        accumulator.update(k_buffer_frames, None);
        assert_eq!(accumulator.latest(), None);
        assert_eq!(accumulator.average(), None);
        assert_eq!(accumulator.minimum(), None);
        assert_eq!(accumulator.maximum(), None);
    }

    #[test]
    fn ignores_zero_frame_buffers() {
        let k_zero_frames = 0usize;
        let k_buffer_frames = 480usize;
        let k_first_effort = 0.4;
        let k_ignored_effort = 0.9;

        // A zero-frame buffer on an empty accumulator leaves all stats unset.
        let mut accumulator = VoiceIsolationEffortStatsAccumulator::default();
        accumulator.update(k_zero_frames, Some(k_ignored_effort));
        assert_eq!(accumulator.latest(), None);
        assert_eq!(accumulator.average(), None);
        assert_eq!(accumulator.minimum(), None);
        assert_eq!(accumulator.maximum(), None);

        // After a valid buffer, subsequent zero-frame updates (with a value or
        // with None) leave the latest reading and interval aggregates unchanged.
        accumulator.update(k_buffer_frames, Some(k_first_effort));
        accumulator.update(k_zero_frames, Some(k_ignored_effort));
        accumulator.update(k_zero_frames, None);
        assert_eq!(accumulator.latest(), Some(k_first_effort));
        assert_eq!(accumulator.average(), Some(k_first_effort));
        assert_eq!(accumulator.minimum(), Some(k_first_effort));
        assert_eq!(accumulator.maximum(), Some(k_first_effort));
    }

    #[test]
    fn weights_average_by_frame_count_and_preserves_interval_across_none() {
        let k_short_buffer_frames = 480usize;
        let k_long_buffer_frames = 960usize;
        let k_first_effort = 0.4;
        let k_second_effort = 0.7;
        let k_third_effort = 0.9;
        let k_expected_weighted_average = 0.6;
        let k_expected_resumed_average = 0.675;

        // (480 * 0.4 + 960 * 0.7) / 1440 = 0.6.
        let mut accumulator = VoiceIsolationEffortStatsAccumulator::default();
        accumulator.update(k_short_buffer_frames, Some(k_first_effort));
        accumulator.update(k_long_buffer_frames, Some(k_second_effort));
        assert_eq!(accumulator.latest(), Some(k_second_effort));
        assert_double_eq(
            accumulator.average().expect("average"),
            k_expected_weighted_average,
        );
        assert_eq!(accumulator.minimum(), Some(k_first_effort));
        assert_eq!(accumulator.maximum(), Some(k_second_effort));

        // A buffer with None masks all getters to None while the accumulated
        // interval is kept internally.
        accumulator.update(k_short_buffer_frames, None);
        assert_eq!(accumulator.latest(), None);
        assert_eq!(accumulator.average(), None);
        assert_eq!(accumulator.minimum(), None);
        assert_eq!(accumulator.maximum(), None);

        // (480 * 0.4 + 960 * 0.7 + 480 * 0.9) / 1920 = 0.675.
        accumulator.update(k_short_buffer_frames, Some(k_third_effort));
        assert_eq!(accumulator.latest(), Some(k_third_effort));
        assert_double_eq(
            accumulator.average().expect("average"),
            k_expected_resumed_average,
        );
        assert_eq!(accumulator.minimum(), Some(k_first_effort));
        assert_eq!(accumulator.maximum(), Some(k_third_effort));
    }

    #[test]
    fn records_boundary_efforts_zero_and_one() {
        let k_buffer_frames = 480usize;
        let k_min_effort = 0.0;
        let k_max_effort = 1.0;
        let k_expected_average = 0.5;

        // The lower boundary (0.0) is a valid reading, not None.
        let mut accumulator = VoiceIsolationEffortStatsAccumulator::default();
        accumulator.update(k_buffer_frames, Some(k_min_effort));
        assert_eq!(accumulator.latest(), Some(k_min_effort));
        assert_eq!(accumulator.average(), Some(k_min_effort));
        assert_eq!(accumulator.minimum(), Some(k_min_effort));
        assert_eq!(accumulator.maximum(), Some(k_min_effort));

        // The upper boundary (1.0) is accepted and combines with 0.0 to give an
        // interval average of 0.5.
        accumulator.update(k_buffer_frames, Some(k_max_effort));
        assert_eq!(accumulator.latest(), Some(k_max_effort));
        assert_double_eq(accumulator.average().expect("average"), k_expected_average);
        assert_eq!(accumulator.minimum(), Some(k_min_effort));
        assert_eq!(accumulator.maximum(), Some(k_max_effort));
    }

    #[test]
    fn average_is_clamped_within_minimum_and_maximum() {
        let k_buffer_frames = 480usize;
        let k_constant_effort = 0.29;
        let k_upper_drift_buffer_count = 7usize;
        let k_lower_drift_buffer_count = 29usize;

        // Summing the buffers drifts above k_constant_effort without clamping;
        // average() stays clamped to maximum().
        let mut upper_unclamped_sum = 0.0;
        let mut upper_accumulator = VoiceIsolationEffortStatsAccumulator::default();
        for _ in 0..k_upper_drift_buffer_count {
            upper_unclamped_sum += k_constant_effort * (k_buffer_frames as f64);
            upper_accumulator.update(k_buffer_frames, Some(k_constant_effort));
        }
        assert!(
            upper_unclamped_sum / ((k_upper_drift_buffer_count * k_buffer_frames) as f64)
                > k_constant_effort
        );
        assert_eq!(upper_accumulator.minimum(), Some(k_constant_effort));
        assert_eq!(upper_accumulator.maximum(), Some(k_constant_effort));
        assert_eq!(upper_accumulator.average(), Some(k_constant_effort));

        // Summing the buffers drifts below k_constant_effort without clamping;
        // average() stays clamped to minimum().
        let mut lower_unclamped_sum = 0.0;
        let mut lower_accumulator = VoiceIsolationEffortStatsAccumulator::default();
        for _ in 0..k_lower_drift_buffer_count {
            lower_unclamped_sum += k_constant_effort * (k_buffer_frames as f64);
            lower_accumulator.update(k_buffer_frames, Some(k_constant_effort));
        }
        assert!(
            lower_unclamped_sum / ((k_lower_drift_buffer_count * k_buffer_frames) as f64)
                < k_constant_effort
        );
        assert_eq!(lower_accumulator.minimum(), Some(k_constant_effort));
        assert_eq!(lower_accumulator.maximum(), Some(k_constant_effort));
        assert_eq!(lower_accumulator.average(), Some(k_constant_effort));
    }

    #[test]
    fn update_without_audio_flow_tracks_presence_without_modifying_interval() {
        let k_buffer_frames = 480usize;
        let k_zero_effort = 0.0;
        let k_first_effort = 0.4;
        let k_second_effort = 0.8;
        let k_expected_average = 0.6;

        // Starting with no audio flow and a present reading reports 0.0 across
        // all getters.
        let mut accumulator = VoiceIsolationEffortStatsAccumulator::default();
        accumulator.update_without_audio_flow(true);
        assert_eq!(accumulator.latest(), Some(k_zero_effort));
        assert_eq!(accumulator.average(), Some(k_zero_effort));
        assert_eq!(accumulator.minimum(), Some(k_zero_effort));
        assert_eq!(accumulator.maximum(), Some(k_zero_effort));

        // An absent reading while no audio is flowing switches all getters to
        // None.
        accumulator.update_without_audio_flow(false);
        assert_eq!(accumulator.latest(), None);
        assert_eq!(accumulator.average(), None);
        assert_eq!(accumulator.minimum(), None);
        assert_eq!(accumulator.maximum(), None);

        // Record active audio, then move to no audio flow while readings remain
        // present: latest() drops to 0.0 while the interval stays unchanged.
        accumulator.update(k_buffer_frames, Some(k_first_effort));
        accumulator.update(k_buffer_frames, Some(k_second_effort));
        accumulator.update_without_audio_flow(true);
        assert_eq!(accumulator.latest(), Some(k_zero_effort));
        assert_double_eq(accumulator.average().expect("average"), k_expected_average);
        assert_eq!(accumulator.minimum(), Some(k_first_effort));
        assert_eq!(accumulator.maximum(), Some(k_second_effort));

        // Losing the effort measurement during no-flow masks all getters to
        // None.
        accumulator.update_without_audio_flow(false);
        assert_eq!(accumulator.latest(), None);
        assert_eq!(accumulator.average(), None);
        assert_eq!(accumulator.minimum(), None);
        assert_eq!(accumulator.maximum(), None);

        // Regaining the effort measurement during no-flow restores latest() to
        // 0.0 along with the preserved interval aggregates.
        accumulator.update_without_audio_flow(true);
        assert_eq!(accumulator.latest(), Some(k_zero_effort));
        assert_double_eq(accumulator.average().expect("average"), k_expected_average);
        assert_eq!(accumulator.minimum(), Some(k_first_effort));
        assert_eq!(accumulator.maximum(), Some(k_second_effort));

        // Resetting while no audio is flowing collapses the interval aggregates
        // to latest() (0.0).
        accumulator.reset();
        assert_eq!(accumulator.latest(), Some(k_zero_effort));
        assert_eq!(accumulator.average(), Some(k_zero_effort));
        assert_eq!(accumulator.minimum(), Some(k_zero_effort));
        assert_eq!(accumulator.maximum(), Some(k_zero_effort));
    }

    #[test]
    fn update_without_audio_flow_after_active_reset_preserves_reset_effort() {
        let k_buffer_frames = 480usize;
        let k_zero_effort = 0.0;
        let k_first_effort = 0.4;
        let k_second_effort = 0.8;
        let k_resumed_effort = 0.5;

        // Record active audio and reset while active; all getters report
        // k_second_effort.
        let mut accumulator = VoiceIsolationEffortStatsAccumulator::default();
        accumulator.update(k_buffer_frames, Some(k_first_effort));
        accumulator.update(k_buffer_frames, Some(k_second_effort));
        accumulator.reset();
        assert_eq!(accumulator.latest(), Some(k_second_effort));
        assert_eq!(accumulator.average(), Some(k_second_effort));
        assert_eq!(accumulator.minimum(), Some(k_second_effort));
        assert_eq!(accumulator.maximum(), Some(k_second_effort));

        // Moving to no audio flow right after reset() updates latest() to 0.0
        // without overwriting the reset-time interval aggregates.
        accumulator.update_without_audio_flow(true);
        assert_eq!(accumulator.latest(), Some(k_zero_effort));
        assert_eq!(accumulator.average(), Some(k_second_effort));
        assert_eq!(accumulator.minimum(), Some(k_second_effort));
        assert_eq!(accumulator.maximum(), Some(k_second_effort));

        // Losing the effort measurement while no audio is flowing masks all
        // getters to None.
        accumulator.update_without_audio_flow(false);
        assert_eq!(accumulator.latest(), None);
        assert_eq!(accumulator.average(), None);
        assert_eq!(accumulator.minimum(), None);
        assert_eq!(accumulator.maximum(), None);

        // Regaining the effort measurement while no audio is flowing restores
        // latest() to 0.0 and reveals the preserved reset-time aggregates.
        accumulator.update_without_audio_flow(true);
        assert_eq!(accumulator.latest(), Some(k_zero_effort));
        assert_eq!(accumulator.average(), Some(k_second_effort));
        assert_eq!(accumulator.minimum(), Some(k_second_effort));
        assert_eq!(accumulator.maximum(), Some(k_second_effort));

        // Calling reset() while no audio is flowing collapses the aggregates
        // to 0.0.
        accumulator.reset();
        assert_eq!(accumulator.latest(), Some(k_zero_effort));
        assert_eq!(accumulator.average(), Some(k_zero_effort));
        assert_eq!(accumulator.minimum(), Some(k_zero_effort));
        assert_eq!(accumulator.maximum(), Some(k_zero_effort));

        // Subsequent active audio starts a fresh interval without carrying over
        // 0.0 or the earlier reset-time effort.
        accumulator.update(k_buffer_frames, Some(k_resumed_effort));
        assert_eq!(accumulator.latest(), Some(k_resumed_effort));
        assert_eq!(accumulator.average(), Some(k_resumed_effort));
        assert_eq!(accumulator.minimum(), Some(k_resumed_effort));
        assert_eq!(accumulator.maximum(), Some(k_resumed_effort));
    }

    #[test]
    fn absorb_merges_intervals_and_resets_source() {
        let k_short_buffer_frames = 480usize;
        let k_long_buffer_frames = 960usize;
        let k_first_effort = 0.25;
        let k_second_effort = 0.75;
        let k_third_effort = 0.5;
        let k_expected_merged_average = 0.5625;

        // (480 * 0.25 + 960 * 0.75 + 480 * 0.5) / 1920 = 0.5625.
        let mut source = VoiceIsolationEffortStatsAccumulator::default();
        let mut destination = VoiceIsolationEffortStatsAccumulator::default();
        source.update(k_short_buffer_frames, Some(k_first_effort));
        destination.absorb(&mut source);
        source.update(k_long_buffer_frames, Some(k_second_effort));
        source.update(k_short_buffer_frames, Some(k_third_effort));
        destination.absorb(&mut source);
        assert_eq!(destination.latest(), Some(k_third_effort));
        assert_double_eq(
            destination.average().expect("average"),
            k_expected_merged_average,
        );
        assert_eq!(destination.minimum(), Some(k_first_effort));
        assert_eq!(destination.maximum(), Some(k_second_effort));

        // After absorb(), the source interval is reset to its latest reading.
        assert_eq!(source.latest(), Some(k_third_effort));
        assert_eq!(source.average(), Some(k_third_effort));
        assert_eq!(source.minimum(), Some(k_third_effort));
        assert_eq!(source.maximum(), Some(k_third_effort));

        // Absorbing the drained source again leaves the destination unchanged.
        destination.absorb(&mut source);
        assert_eq!(destination.latest(), Some(k_third_effort));
        assert_double_eq(
            destination.average().expect("average"),
            k_expected_merged_average,
        );
        assert_eq!(destination.minimum(), Some(k_first_effort));
        assert_eq!(destination.maximum(), Some(k_second_effort));
    }

    #[test]
    fn absorb_without_audio_flow_updates_latest_without_modifying_interval() {
        let k_buffer_frames = 480usize;
        let k_zero_effort = 0.0;
        let k_first_effort = 0.4;
        let k_second_effort = 0.8;
        let k_expected_average = 0.6;

        // Absorbing a no-flow presence update into an empty destination reports
        // 0.0 across all getters.
        let mut source = VoiceIsolationEffortStatsAccumulator::default();
        let mut destination = VoiceIsolationEffortStatsAccumulator::default();
        source.update_without_audio_flow(true);
        destination.absorb(&mut source);
        assert_eq!(destination.latest(), Some(k_zero_effort));
        assert_eq!(destination.average(), Some(k_zero_effort));
        assert_eq!(destination.minimum(), Some(k_zero_effort));
        assert_eq!(destination.maximum(), Some(k_zero_effort));

        // Populate the destination with active audio, then absorb a no-flow
        // update: latest() becomes 0.0 while the interval stays intact.
        source.update(k_buffer_frames, Some(k_first_effort));
        destination.absorb(&mut source);
        source.update_without_audio_flow(true);
        destination.absorb(&mut source);
        assert_eq!(destination.latest(), Some(k_zero_effort));
        assert_eq!(destination.average(), Some(k_first_effort));
        assert_eq!(destination.minimum(), Some(k_first_effort));
        assert_eq!(destination.maximum(), Some(k_first_effort));

        // Absorbing an unmeasured no-flow update masks the destination to None
        // without discarding its interval.
        source.update_without_audio_flow(false);
        destination.absorb(&mut source);
        assert_eq!(destination.latest(), None);
        assert_eq!(destination.average(), None);
        assert_eq!(destination.minimum(), None);
        assert_eq!(destination.maximum(), None);

        // Resuming active audio merges into the preserved interval.
        source.update(k_buffer_frames, Some(k_second_effort));
        destination.absorb(&mut source);
        assert_eq!(destination.latest(), Some(k_second_effort));
        assert_double_eq(destination.average().expect("average"), k_expected_average);
        assert_eq!(destination.minimum(), Some(k_first_effort));
        assert_eq!(destination.maximum(), Some(k_second_effort));

        // Resetting the destination while active, then absorbing a no-flow
        // update, preserves the reset-time effort (k_second_effort).
        destination.reset();
        source.update_without_audio_flow(true);
        destination.absorb(&mut source);
        assert_eq!(destination.latest(), Some(k_zero_effort));
        assert_eq!(destination.average(), Some(k_second_effort));
        assert_eq!(destination.minimum(), Some(k_second_effort));
        assert_eq!(destination.maximum(), Some(k_second_effort));
    }

    #[test]
    fn absorb_none_masks_getters_and_preserves_interval() {
        let k_buffer_frames = 480usize;
        let k_first_effort = 0.4;
        let k_second_effort = 0.8;
        let k_expected_average = 0.6;

        // Populate the destination via absorb().
        let mut source = VoiceIsolationEffortStatsAccumulator::default();
        let mut destination = VoiceIsolationEffortStatsAccumulator::default();
        source.update(k_buffer_frames, Some(k_first_effort));
        destination.absorb(&mut source);

        // Absorbing a None update masks all destination getters while keeping
        // the earlier interval history internally.
        source.update(k_buffer_frames, None);
        destination.absorb(&mut source);
        assert_eq!(destination.latest(), None);
        assert_eq!(destination.average(), None);
        assert_eq!(destination.minimum(), None);
        assert_eq!(destination.maximum(), None);

        // Absorbing a subsequent active reading merges into the preserved
        // interval.
        source.update(k_buffer_frames, Some(k_second_effort));
        destination.absorb(&mut source);
        assert_eq!(destination.latest(), Some(k_second_effort));
        assert_double_eq(destination.average().expect("average"), k_expected_average);
        assert_eq!(destination.minimum(), Some(k_first_effort));
        assert_eq!(destination.maximum(), Some(k_second_effort));
    }

    #[test]
    fn reset_collapses_interval_to_latest_effort_and_clears_stored_history() {
        let k_buffer_frames = 480usize;
        let k_first_effort = 0.25;
        let k_second_effort = 0.75;
        let k_post_active_reset_effort = 0.5;
        let k_post_null_reset_effort = 0.6;

        // Record two readings and reset: the interval state clears while the
        // getters report the reset-time effort reading.
        let mut accumulator = VoiceIsolationEffortStatsAccumulator::default();
        accumulator.update(k_buffer_frames, Some(k_first_effort));
        accumulator.update(k_buffer_frames, Some(k_second_effort));
        accumulator.reset();
        assert_eq!(accumulator.latest(), Some(k_second_effort));
        assert_eq!(accumulator.average(), Some(k_second_effort));
        assert_eq!(accumulator.minimum(), Some(k_second_effort));
        assert_eq!(accumulator.maximum(), Some(k_second_effort));

        // The next active buffer starts a fresh interval without carrying over
        // k_first_effort or k_second_effort.
        accumulator.update(k_buffer_frames, Some(k_post_active_reset_effort));
        assert_eq!(accumulator.latest(), Some(k_post_active_reset_effort));
        assert_eq!(accumulator.average(), Some(k_post_active_reset_effort));
        assert_eq!(accumulator.minimum(), Some(k_post_active_reset_effort));
        assert_eq!(accumulator.maximum(), Some(k_post_active_reset_effort));

        // Resetting while the latest effort is None clears any preserved
        // interval history while all getters stay at None.
        accumulator.update(k_buffer_frames, Some(k_first_effort));
        accumulator.update(k_buffer_frames, None);
        accumulator.reset();
        assert_eq!(accumulator.latest(), None);
        assert_eq!(accumulator.average(), None);
        assert_eq!(accumulator.minimum(), None);
        assert_eq!(accumulator.maximum(), None);

        // The next active buffer starts a fresh interval without prior values.
        accumulator.update(k_buffer_frames, Some(k_post_null_reset_effort));
        assert_eq!(accumulator.latest(), Some(k_post_null_reset_effort));
        assert_eq!(accumulator.average(), Some(k_post_null_reset_effort));
        assert_eq!(accumulator.minimum(), Some(k_post_null_reset_effort));
        assert_eq!(accumulator.maximum(), Some(k_post_null_reset_effort));
    }

    #[test]
    #[should_panic]
    fn update_panics_on_effort_above_one() {
        let mut accumulator = VoiceIsolationEffortStatsAccumulator::default();
        accumulator.update(1, Some(1.5));
    }
}
