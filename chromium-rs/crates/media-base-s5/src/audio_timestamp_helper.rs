// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_timestamp_helper.h` and `.cc`.
//!
//! The helper turns a count of audio frames into a timestamp, from a base
//! timestamp and a sample rate. The timestamp is rounded down to the nearest
//! microsecond, and the frame count is kept exactly.

use chromium_base::time::TimeDelta;

/// Microseconds in a second, as the C++ `base::Time::kMicrosecondsPerSecond`.
const MICROSECONDS_PER_SECOND: i64 = 1_000_000;

/// The C++ `AudioTimestampHelper`.
#[derive(Clone, Debug)]
pub struct AudioTimestampHelper {
    microseconds_per_frame: f64,
    base_timestamp: Option<TimeDelta>,
    // Number of frames accumulated by `add_frames` calls.
    frame_count: i64,
}

impl AudioTimestampHelper {
    /// `AudioTimestampHelper::FramesToTime`: the time duration of `frames` frames
    /// of audio at `samples_per_second`.
    ///
    /// # Panics
    ///
    /// Panics if `samples_per_second` is not greater than 0 (a C++ `CHECK`).
    pub fn frames_to_time(frames: i64, samples_per_second: f64) -> TimeDelta {
        assert!(samples_per_second > 0.0, "samples_per_second must be > 0");
        // The C++ multiplies in int64, and the product is then divided as a
        // double. The multiplication saturates here instead of overflowing.
        let micros = frames.saturating_mul(MICROSECONDS_PER_SECOND) as f64 / samples_per_second;
        TimeDelta::from_micros(micros as i64)
    }

    /// `AudioTimestampHelper::TimeToFrames`: the number of frames in `time` of
    /// audio at `samples_per_second`, rounded to the nearest frame.
    ///
    /// # Panics
    ///
    /// Panics if `samples_per_second` is not greater than 0 (a C++ `CHECK`).
    pub fn time_to_frames(time: TimeDelta, samples_per_second: f64) -> i64 {
        assert!(samples_per_second > 0.0, "samples_per_second must be > 0");
        (time.in_secs_f64() * samples_per_second).round() as i64
    }

    /// The C++ constructor.
    ///
    /// # Panics
    ///
    /// Panics if `samples_per_second` is not greater than 0 (a C++ `CHECK`).
    pub fn new(samples_per_second: i32) -> Self {
        assert!(samples_per_second > 0, "samples_per_second must be > 0");
        let fps = f64::from(samples_per_second);
        Self {
            microseconds_per_frame: MICROSECONDS_PER_SECOND as f64 / fps,
            base_timestamp: None,
            frame_count: 0,
        }
    }

    /// `AudioTimestampHelper::SetBaseTimestamp`: sets the base timestamp to
    /// `base_timestamp` and the frame count to 0.
    pub fn set_base_timestamp(&mut self, base_timestamp: TimeDelta) {
        self.base_timestamp = Some(base_timestamp);
        self.frame_count = 0;
    }

    /// `AudioTimestampHelper::base_timestamp`.
    pub fn base_timestamp(&self) -> Option<TimeDelta> {
        self.base_timestamp
    }

    /// `AudioTimestampHelper::frame_count`.
    pub fn frame_count(&self) -> i64 {
        self.frame_count
    }

    /// `AudioTimestampHelper::AddFrames`: adds `frame_count` to the frame
    /// counter.
    ///
    /// # Panics
    ///
    /// Panics if `frame_count` is negative, or if the base timestamp was not set
    /// (C++ `CHECK`s).
    pub fn add_frames(&mut self, frame_count: i32) {
        assert!(frame_count >= 0, "frame_count must be >= 0");
        assert!(
            self.base_timestamp.is_some(),
            "SetBaseTimestamp must be called first"
        );
        self.frame_count = self.frame_count.saturating_add(i64::from(frame_count));
    }

    /// `AudioTimestampHelper::GetTimestamp`: the current timestamp, computed from
    /// the base timestamp and the frames added so far.
    ///
    /// # Panics
    ///
    /// Panics if the base timestamp was not set.
    pub fn get_timestamp(&self) -> TimeDelta {
        self.compute_timestamp(self.frame_count)
    }

    /// `AudioTimestampHelper::GetFrameDuration`: the duration of `frame_count`
    /// frames, from the current timestamp.
    ///
    /// # Panics
    ///
    /// Panics if `frame_count` is negative, or if the base timestamp was not set.
    pub fn get_frame_duration(&self, frame_count: i32) -> TimeDelta {
        assert!(frame_count >= 0, "frame_count must be >= 0");
        let current_timestamp = self.get_timestamp();
        let end_timestamp =
            self.compute_timestamp(self.frame_count.saturating_add(i64::from(frame_count)));

        if (current_timestamp == TimeDelta::MIN && end_timestamp == TimeDelta::MIN)
            || (current_timestamp == TimeDelta::MAX && end_timestamp == TimeDelta::MAX)
        {
            return TimeDelta::default();
        }

        end_timestamp - current_timestamp
    }

    /// `AudioTimestampHelper::GetFramesToTarget`: the number of frames needed to
    /// reach `target`.
    ///
    /// # Panics
    ///
    /// Panics if the base timestamp was not set, or if `target` is before it
    /// (C++ `CHECK`s).
    pub fn get_frames_to_target(&self, target: TimeDelta) -> i64 {
        let base = self.base_timestamp;
        assert!(base.is_some(), "SetBaseTimestamp must be called first");
        let base = base.unwrap_or_default();
        assert!(target >= base, "target must be >= the base timestamp");

        let delta_in_us = (target - self.get_timestamp()).in_micros();
        if delta_in_us == 0 {
            return 0;
        }

        // Compute a timestamp relative to the base timestamp, since timestamps
        // created from `frame_count` are computed relative to this base. This
        // makes the time to frame computation the inverse of the frame to time
        // computation in `compute_timestamp`.
        let delta_from_base = target - base;

        // Compute the frame count for the time delta. This rounds to the
        // nearest whole number of frames.
        let threshold = self.microseconds_per_frame / 2.0;
        let target_frame_count =
            ((delta_from_base.in_micros() as f64 + threshold) / self.microseconds_per_frame) as i64;
        target_frame_count.saturating_sub(self.frame_count)
    }

    /// `AudioTimestampHelper::Reset`: clears the base timestamp and the frame
    /// count. `set_base_timestamp` must be called again.
    pub fn reset(&mut self) {
        self.base_timestamp = None;
        self.frame_count = 0;
    }

    /// `AudioTimestampHelper::ComputeTimestamp`.
    ///
    /// # Panics
    ///
    /// Panics if `frame_count` is negative, or if the base timestamp was not set.
    fn compute_timestamp(&self, frame_count: i64) -> TimeDelta {
        assert!(frame_count >= 0, "frame_count must be >= 0");
        let base = self.base_timestamp;
        assert!(base.is_some(), "SetBaseTimestamp must be called first");
        let frames_us = self.microseconds_per_frame * frame_count as f64;
        base.unwrap_or_default() + TimeDelta::from_micros(frames_us as i64)
    }
}

#[cfg(test)]
#[path = "audio_timestamp_helper_tests.rs"]
mod tests;
