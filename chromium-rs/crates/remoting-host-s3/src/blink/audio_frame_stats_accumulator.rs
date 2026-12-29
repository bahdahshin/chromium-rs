// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/audio/audio_frame_stats_accumulator.h`
//! and `.cc`.

use chromium_base::time::TimeDelta;
use media_base_s1::audio_glitch_info::AudioGlitchInfo;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;

/// Adds a signed amount to an unsigned counter, and clamps the result to
/// `[0, u64::MAX]`. This is `base::ClampedNumeric<uint64_t>` with a signed
/// operand.
fn clamped_add_signed(counter: u64, delta: i64) -> u64 {
    let sum = i128::from(counter) + i128::from(delta);
    u64::try_from(sum.clamp(0, i128::from(u64::MAX))).unwrap_or(u64::MAX)
}

/// Adds `value` to a `ClampedNumeric<uint64_t>` counter, saturating at the
/// maximum.
fn clamped_add_unsigned(counter: u64, value: u64) -> u64 {
    counter.saturating_add(value)
}

/// Accumulates the frame and latency statistics of an audio stream.
#[derive(Debug, Default)]
pub struct AudioFrameStatsAccumulator {
    // Counters for observed frames, glitched frames and glitch events. These
    // only increase.
    observed_frames: u64,
    observed_frames_duration: TimeDelta,
    glitch_frames: u64,
    glitch_frames_duration: TimeDelta,
    glitch_event_count: usize,

    // Latency of the last audio buffer.
    last_latency: TimeDelta,

    // Latency information about an interval. It is accumulated by update() and
    // absorb(), and reset when the object is the input of absorb() on another
    // accumulator.
    interval_frames: u64,
    interval_frames_latency_sum: TimeDelta,
    interval_minimum_latency: TimeDelta,
    interval_maximum_latency: TimeDelta,
}

impl AudioFrameStatsAccumulator {
    /// Creates an accumulator with no statistics.
    pub fn new() -> Self {
        Self::default()
    }

    /// Updates the statistics with a new buffer.
    pub fn update(
        &mut self,
        observed_frames: usize,
        sample_rate: i32,
        latency: TimeDelta,
        glitch_info: &AudioGlitchInfo,
    ) {
        let observed_frames = u64::try_from(observed_frames).unwrap_or(u64::MAX);
        let sample_rate = f64::from(sample_rate);

        self.observed_frames = clamped_add_unsigned(self.observed_frames, observed_frames);
        self.observed_frames_duration += AudioTimestampHelper::frames_to_time(
            i64::try_from(observed_frames).unwrap_or(i64::MAX),
            sample_rate,
        );
        let glitch_frames = AudioTimestampHelper::time_to_frames(glitch_info.duration, sample_rate);
        self.glitch_frames = clamped_add_signed(self.glitch_frames, glitch_frames);
        self.glitch_frames_duration += glitch_info.duration;
        self.glitch_event_count = self
            .glitch_event_count
            .wrapping_add(usize::try_from(glitch_info.count).unwrap_or(usize::MAX));
        self.last_latency = latency;
        self.merge_latency_extremes(latency, latency);
        self.interval_frames = clamped_add_unsigned(self.interval_frames, observed_frames);
        self.interval_frames_latency_sum +=
            latency.mul(i64::try_from(observed_frames).unwrap_or(i64::MAX));
    }

    /// Takes the statistics of `from`, which has newer statistics than this
    /// object. The latency information of `from` is merged into this object,
    /// and reset in `from`. The counters and the current latency are copied.
    ///
    /// # Panics
    ///
    /// Panics if a counter of `from` is lower than the same counter of this
    /// object, as the C++ CHECK does.
    pub fn absorb(&mut self, from: &mut AudioFrameStatsAccumulator) {
        // `from` should have newer statistics, so its counters should be at
        // least as high as the counters of this object.
        assert!(from.observed_frames >= self.observed_frames);
        assert!(from.observed_frames_duration >= self.observed_frames_duration);
        assert!(from.glitch_frames >= self.glitch_frames);
        assert!(from.glitch_frames_duration >= self.glitch_frames_duration);
        assert!(from.glitch_event_count >= self.glitch_event_count);

        // Copy the stats that are not for an interval.
        self.observed_frames = from.observed_frames;
        self.observed_frames_duration = from.observed_frames_duration;
        self.glitch_frames = from.glitch_frames;
        self.glitch_frames_duration = from.glitch_frames_duration;
        self.glitch_event_count = from.glitch_event_count;
        self.last_latency = from.last_latency;

        // Add the interval stats of `from` to ours before they are reset there.
        self.merge_latency_extremes(from.interval_minimum_latency, from.interval_maximum_latency);
        self.interval_frames = clamped_add_unsigned(self.interval_frames, from.interval_frames);
        self.interval_frames_latency_sum += from.interval_frames_latency_sum;

        // Reset the interval stats in the absorbed object, since they have been
        // moved. The minimum and maximum latency are set to the last latency,
        // as the spec says.
        from.interval_frames = 0;
        from.interval_frames_latency_sum = TimeDelta::ZERO;
        from.interval_minimum_latency = self.last_latency;
        from.interval_maximum_latency = self.last_latency;
    }

    /// The number of frames that were observed.
    pub fn observed_frames(&self) -> u64 {
        self.observed_frames
    }

    /// The duration of the observed frames.
    pub fn observed_frames_duration(&self) -> TimeDelta {
        self.observed_frames_duration
    }

    /// The number of glitched frames.
    pub fn glitch_frames(&self) -> u64 {
        self.glitch_frames
    }

    /// The duration of the glitched frames.
    pub fn glitch_frames_duration(&self) -> TimeDelta {
        self.glitch_frames_duration
    }

    /// The number of glitch events.
    pub fn glitch_event_count(&self) -> usize {
        self.glitch_event_count
    }

    /// The latency of the last buffer.
    pub fn latency(&self) -> TimeDelta {
        self.last_latency
    }

    /// The average latency of the interval. It is the latency of the last
    /// buffer if the interval has no frames.
    pub fn average_latency(&self) -> TimeDelta {
        if self.interval_frames > 0 {
            divide_time_delta(self.interval_frames_latency_sum, self.interval_frames)
        } else {
            self.last_latency
        }
    }

    /// The minimum latency of the interval.
    pub fn min_latency(&self) -> TimeDelta {
        self.interval_minimum_latency
    }

    /// The maximum latency of the interval.
    pub fn max_latency(&self) -> TimeDelta {
        self.interval_maximum_latency
    }

    /// Merges new latency extremes into the extremes of the interval.
    fn merge_latency_extremes(&mut self, new_minimum: TimeDelta, new_maximum: TimeDelta) {
        // If there are already latency stats, they are merged.
        if self.interval_frames > 0 {
            self.interval_minimum_latency = self.interval_minimum_latency.min(new_minimum);
            self.interval_maximum_latency = self.interval_maximum_latency.max(new_maximum);
        } else {
            self.interval_minimum_latency = new_minimum;
            self.interval_maximum_latency = new_maximum;
        }
    }
}

/// `TimeDelta / int64_t`. `divisor` is never 0 here, since the caller checks
/// that the interval has frames.
fn divide_time_delta(delta: TimeDelta, divisor: u64) -> TimeDelta {
    let divisor = i64::try_from(divisor).unwrap_or(i64::MAX);
    TimeDelta::from_micros(delta.in_micros() / divisor)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glitch(duration_micros: i64, count: u32) -> AudioGlitchInfo {
        AudioGlitchInfo {
            duration: TimeDelta::from_micros(duration_micros),
            count,
        }
    }

    #[test]
    fn update_accumulates_frames_and_latency() {
        let mut stats = AudioFrameStatsAccumulator::new();
        stats.update(480, 48000, TimeDelta::from_micros(2000), &glitch(0, 0));
        stats.update(480, 48000, TimeDelta::from_micros(4000), &glitch(0, 0));
        assert_eq!(960, stats.observed_frames());
        assert_eq!(TimeDelta::from_micros(4000), stats.latency());
        assert_eq!(TimeDelta::from_micros(2000), stats.min_latency());
        assert_eq!(TimeDelta::from_micros(4000), stats.max_latency());
        assert_eq!(TimeDelta::from_micros(3000), stats.average_latency());
    }

    #[test]
    fn average_latency_without_frames_is_last_latency() {
        let stats = AudioFrameStatsAccumulator::new();
        assert_eq!(TimeDelta::ZERO, stats.average_latency());
    }

    #[test]
    fn glitch_counters_accumulate() {
        let mut stats = AudioFrameStatsAccumulator::new();
        stats.update(10, 1000, TimeDelta::ZERO, &glitch(5000, 2));
        assert_eq!(2, stats.glitch_event_count());
        assert_eq!(TimeDelta::from_micros(5000), stats.glitch_frames_duration());
    }

    #[test]
    fn absorb_moves_counters_and_resets_interval() {
        let mut older = AudioFrameStatsAccumulator::new();
        older.update(480, 48000, TimeDelta::from_micros(1000), &glitch(0, 0));

        let mut newer = AudioFrameStatsAccumulator::new();
        newer.update(480, 48000, TimeDelta::from_micros(1000), &glitch(0, 0));
        newer.update(480, 48000, TimeDelta::from_micros(3000), &glitch(0, 0));

        older.absorb(&mut newer);

        assert_eq!(960, older.observed_frames());
        assert_eq!(TimeDelta::from_micros(3000), older.latency());
        assert_eq!(TimeDelta::from_micros(1000), older.min_latency());
        assert_eq!(TimeDelta::from_micros(3000), older.max_latency());
        assert_eq!(TimeDelta::from_micros(3000), newer.min_latency());
        assert_eq!(TimeDelta::from_micros(3000), newer.max_latency());
        assert_eq!(TimeDelta::from_micros(3000), newer.average_latency());
    }
}
