// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_glitch_info.h` and `media/base/audio_glitch_info.cc`.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// `media::AudioGlitchInfo`: the total duration and the number of glitches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioGlitchInfo {
    /// Total glitch duration. For playout this is the duration of inserted
    /// silence.
    pub duration: TimeDelta,
    /// Number of glitches.
    pub count: u32,
}

/// `media::AudioGlitchInfo::Direction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Render,
    Capture,
    Loopback,
}

impl AudioGlitchInfo {
    /// `AudioGlitchInfo::ToString`: `duration (ms): N, count: M`.
    pub fn to_string_cc(&self) -> String {
        format!(
            "duration (ms): {}, count: {}",
            self.duration.in_millis(),
            self.count
        )
    }

    /// `AudioGlitchInfo::SingleBoundedSystemGlitch`: a glitch with the duration
    /// clamped to between 0 and 1 seconds. Also records the duration in
    /// milliseconds to `Media.Audio.<Direction>.SystemGlitchDuration`, in
    /// `histograms`.
    ///
    /// # Panics
    ///
    /// Panics when `duration` is not positive, as the C++ `CHECK` does.
    pub fn single_bounded_system_glitch(
        duration: TimeDelta,
        direction: Direction,
        histograms: &Histograms,
    ) -> AudioGlitchInfo {
        assert!(duration > TimeDelta::ZERO);
        let name = match direction {
            Direction::Render => "Media.Audio.Render.SystemGlitchDuration",
            Direction::Capture => "Media.Audio.Capture.SystemGlitchDuration",
            Direction::Loopback => "Media.Audio.Loopback.SystemGlitchDuration",
        };
        histograms.record(name, duration.in_millis());
        AudioGlitchInfo {
            duration: duration.clamp(TimeDelta::ZERO, TimeDelta::from_secs(1)),
            count: 1,
        }
    }
}

impl std::ops::AddAssign for AudioGlitchInfo {
    /// `AudioGlitchInfo::operator+=`. The count wraps on overflow, as an
    /// unsigned C++ `int` does.
    fn add_assign(&mut self, other: AudioGlitchInfo) {
        self.duration += other.duration;
        self.count = self.count.wrapping_add(other.count);
    }
}

/// `media::AudioGlitchInfo::Accumulator`: collects glitches until they are
/// taken with `get_and_reset`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Accumulator {
    pending_info: AudioGlitchInfo,
}

impl Accumulator {
    /// `Accumulator::Add`.
    pub fn add(&mut self, info: &AudioGlitchInfo) {
        self.pending_info += *info;
    }

    /// `Accumulator::GetAndReset`.
    pub fn get_and_reset(&mut self) -> AudioGlitchInfo {
        std::mem::take(&mut self.pending_info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: i64) -> TimeDelta {
        TimeDelta::from_secs(n)
    }

    #[test]
    fn equality_operator() {
        let info1 = AudioGlitchInfo {
            duration: secs(1),
            count: 123,
        };
        let info2 = AudioGlitchInfo {
            duration: secs(3),
            count: 369,
        };
        let info3 = info1;
        assert_eq!(info1.duration, secs(1));
        assert_eq!(info1.count, 123);
        assert_eq!(info2.duration, secs(3));
        assert_eq!(info2.count, 369);
        assert_ne!(info1, info2);
        assert_eq!(info1, info3);
    }

    #[test]
    fn accumulator() {
        let mut accumulator = Accumulator::default();
        assert_eq!(accumulator.get_and_reset(), AudioGlitchInfo::default());
        accumulator.add(&AudioGlitchInfo {
            duration: secs(1),
            count: 123,
        });
        accumulator.add(&AudioGlitchInfo {
            duration: secs(2),
            count: 246,
        });
        let accumulated = accumulator.get_and_reset();
        assert_eq!(accumulated.duration, secs(3));
        assert_eq!(accumulated.count, 369);
        assert_eq!(accumulator.get_and_reset(), AudioGlitchInfo::default());
    }

    #[test]
    fn to_string() {
        let info = AudioGlitchInfo {
            duration: TimeDelta::from_millis(123),
            count: 456,
        };
        assert_eq!(info.to_string_cc(), "duration (ms): 123, count: 456");
    }

    #[test]
    fn single_bounded_system_glitch() {
        let histograms = Histograms::default();
        let result = AudioGlitchInfo {
            duration: secs(1),
            count: 1,
        };
        assert_eq!(
            AudioGlitchInfo::single_bounded_system_glitch(
                TimeDelta::from_millis(1500),
                Direction::Render,
                &histograms
            ),
            result
        );
        assert_eq!(
            histograms.count("Media.Audio.Render.SystemGlitchDuration", 1500),
            1
        );
        let result = AudioGlitchInfo {
            duration: TimeDelta::from_millis(500),
            count: 1,
        };
        assert_eq!(
            AudioGlitchInfo::single_bounded_system_glitch(
                TimeDelta::from_millis(500),
                Direction::Capture,
                &histograms
            ),
            result
        );
        assert_eq!(
            histograms.count("Media.Audio.Capture.SystemGlitchDuration", 500),
            1
        );
    }
}
