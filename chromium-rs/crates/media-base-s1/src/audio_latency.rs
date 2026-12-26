// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_latency.h` and `media/base/audio_latency.cc`.
//!
//! The Linux branches are the default. The `chromeos` feature selects the
//! ChromeOS branches, which are the `USE_CRAS` and `IS_CHROMEOS` ones. The
//! Windows, Android, Fuchsia and Apple branches are not ported.

use chromium_base::time::TimeDelta;

/// `media::AudioLatency::Type`. The values are used for UMA histograms, so they
/// must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AudioLatencyType {
    /// Specific latency in milliseconds.
    ExactMs = 0,
    /// Lowest possible latency which does not cause glitches.
    Interactive = 1,
    /// Latency optimized for real time communication.
    Rtc = 2,
    /// Latency optimized for continuous playback and power saving.
    Playback = 3,
    /// Default value when the type is unknown.
    Unknown = 4,
}

/// `media::AudioLatency::kMaxValue`.
pub const AUDIO_LATENCY_MAX_VALUE: AudioLatencyType = AudioLatencyType::Unknown;

/// `media::AudioLatency`: static functions that choose buffer sizes.
pub struct AudioLatency;

/// `AudioTimestampHelper::TimeToFrames`, from `media/base/audio_timestamp_helper.h`
/// (not ported here).
fn time_to_frames(time: TimeDelta, samples_per_second: f64) -> i64 {
    assert!(samples_per_second > 0.0);
    // `std::round` on a double, then the `int64_t` return.
    let frames = (time.in_secs_f64() * samples_per_second).round();
    // Saturating `as` cast: NaN gives 0, as the C++ conversion would not.
    frames as i64
}

/// `base::saturated_cast<int>`.
fn saturated_i32(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// `RoundUpToMultiple`.
///
/// # Panics
///
/// Panics when `value` is negative or `multiple` is not positive, as the C++
/// `CHECK`s do.
fn round_up_to_multiple(value: i32, multiple: i32) -> i32 {
    assert!(value >= 0);
    assert!(multiple > 0);
    let rounded =
        ((i64::from(value) + i64::from(multiple) - 1) / i64::from(multiple)) * i64::from(multiple);
    saturated_i32(rounded)
}

impl AudioLatency {
    /// `AudioLatency::IsResamplingPassthroughSupported`. The OS does not need
    /// resampling on ChromeOS. Elsewhere it does.
    pub fn is_resampling_passthrough_supported(_type: AudioLatencyType) -> bool {
        cfg!(feature = "chromeos")
    }

    /// `AudioLatency::GetHighLatencyBufferSize`. `preferred_buffer_size` is 0
    /// when the client has no preference.
    ///
    /// # Panics
    ///
    /// Panics when `sample_rate` is not positive.
    pub fn get_high_latency_buffer_size(sample_rate: i32, preferred_buffer_size: i32) -> i32 {
        // ChromeOS (USE_CRAS) uses an 80 ms period.
        let default_period = if cfg!(feature = "chromeos") {
            TimeDelta::from_millis(80)
        } else {
            TimeDelta::from_millis(20)
        };
        let default_buffer_size =
            saturated_i32(time_to_frames(default_period, f64::from(sample_rate)));
        // Round up to a power of two. An overflow gives 0, as the C++ code
        // does after its conversion to `uint32_t`.
        let high_latency_buffer_size = u32::try_from(default_buffer_size)
            .ok()
            .and_then(|size| size.checked_next_power_of_two())
            .unwrap_or(0) as i32;
        preferred_buffer_size.max(high_latency_buffer_size)
    }

    /// `AudioLatency::GetRtcBufferSize`. WebRTC uses `floor(sample_rate / 100)`
    /// frames per 10 ms, so the integer division is kept. The hardware buffer
    /// size is not used on Linux or ChromeOS.
    pub fn get_rtc_buffer_size(sample_rate: i32, _hardware_buffer_size: i32) -> i32 {
        sample_rate / 100
    }

    /// `AudioLatency::GetInteractiveBufferSize`.
    ///
    /// # Panics
    ///
    /// Panics when `hardware_buffer_size` is not positive.
    pub fn get_interactive_buffer_size(hardware_buffer_size: i32) -> i32 {
        assert!(hardware_buffer_size > 0);
        hardware_buffer_size
    }

    /// `AudioLatency::GetExactBufferSize`: the closest buffer size for this
    /// platform that gives a latency not less than `duration`.
    ///
    /// # Panics
    ///
    /// Panics when the requirements in the C++ header are not met.
    pub fn get_exact_buffer_size(
        duration: TimeDelta,
        sample_rate: i32,
        hardware_buffer_size: i32,
        min_hardware_buffer_size: i32,
        max_hardware_buffer_size: i32,
        max_allowed_buffer_size: i32,
    ) -> i32 {
        assert!(sample_rate > 0);
        assert!(min_hardware_buffer_size > 0);
        assert!(min_hardware_buffer_size <= hardware_buffer_size);
        assert!(hardware_buffer_size <= max_hardware_buffer_size);
        assert!(hardware_buffer_size <= max_allowed_buffer_size);

        // `ClampRound<int>`: a saturating `as` cast after rounding, which also
        // maps an infinite duration to the limits.
        let requested_buffer_size =
            (duration.in_secs_f64() * f64::from(sample_rate)).round() as i32;
        if requested_buffer_size <= min_hardware_buffer_size {
            return min_hardware_buffer_size;
        }
        if requested_buffer_size <= hardware_buffer_size {
            return hardware_buffer_size;
        }

        // The Linux multiplier. Windows uses the hardware buffer size instead.
        let multiplier = min_hardware_buffer_size;
        let mut buffer_size = round_up_to_multiple(requested_buffer_size, multiplier);
        // A request at or above the max hardware size makes the hardware run at
        // that max, so only multiples of it are returned.
        if buffer_size >= max_hardware_buffer_size {
            buffer_size = round_up_to_multiple(requested_buffer_size, max_hardware_buffer_size);
        }
        let platform_max_buffer_size = if max_hardware_buffer_size <= max_allowed_buffer_size {
            (max_allowed_buffer_size / max_hardware_buffer_size) * max_hardware_buffer_size
        } else {
            (max_allowed_buffer_size / multiplier) * multiplier
        };
        buffer_size.min(platform_max_buffer_size)
    }

    /// `AudioLatency::ToString`.
    pub const fn type_to_string(type_: AudioLatencyType) -> &'static str {
        match type_ {
            AudioLatencyType::ExactMs => "LatencyExactMs",
            AudioLatencyType::Interactive => "LatencyInteractive",
            AudioLatencyType::Rtc => "LatencyRtc",
            AudioLatencyType::Playback => "LatencyPlayback",
            AudioLatencyType::Unknown => "LatencyUnknown",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits;

    /// `(hardware_sample_rate, hardware_buffer_size, min_buffer_size,
    /// max_buffer_size)`. On ChromeOS, the values are the constant ones.
    #[cfg(not(feature = "chromeos"))]
    const EXACT_CASES: [(i32, i32, i32, i32); 3] = [
        (44100, 256, 256, 256),
        (44100, 440, 440, 440),
        (48000, 480, 480, 48000),
    ];
    #[cfg(feature = "chromeos")]
    const EXACT_CASES: [(i32, i32, i32, i32); 1] = [(
        44100,
        256,
        limits::MIN_AUDIO_BUFFER_SIZE,
        limits::MAX_AUDIO_BUFFER_SIZE,
    )];

    fn exact(duration: TimeDelta, case: (i32, i32, i32, i32)) -> i32 {
        let (rate, hardware, min, max) = case;
        AudioLatency::get_exact_buffer_size(
            duration,
            rate,
            hardware,
            min,
            max,
            limits::MAX_WEB_AUDIO_BUFFER_SIZE,
        )
    }

    fn test_exact_buffer_sizes(case: (i32, i32, i32, i32)) {
        let (rate, _hardware, min, max) = case;
        // The Linux multiplier.
        let multiplier = min;
        let platform_max = if max <= limits::MAX_WEB_AUDIO_BUFFER_SIZE {
            (limits::MAX_WEB_AUDIO_BUFFER_SIZE / max) * max
        } else {
            (limits::MAX_WEB_AUDIO_BUFFER_SIZE / multiplier) * multiplier
        };
        assert_eq!(min, exact(TimeDelta::MIN, case));
        assert_eq!(min, exact(TimeDelta::from_secs_f64(0.0), case));
        assert_eq!(
            min,
            exact(
                TimeDelta::from_secs_f64(f64::from(min) / f64::from(rate)),
                case
            )
        );
        assert_eq!(
            multiplier * 2,
            exact(
                TimeDelta::from_secs_f64(f64::from(multiplier * 2) / f64::from(rate)),
                case
            )
        );
        assert_eq!(
            multiplier * 2,
            exact(
                TimeDelta::from_secs_f64(f64::from(multiplier) * 1.1 / f64::from(rate)),
                case
            )
        );
        assert_eq!(platform_max, exact(TimeDelta::from_secs(10), case));
        // Exceeds `INT32_MAX` frames at every tested sample rate.
        assert_eq!(platform_max, exact(TimeDelta::from_secs(50_000), case));
        assert_eq!(platform_max, exact(TimeDelta::MAX, case));
        if max <= limits::MAX_WEB_AUDIO_BUFFER_SIZE {
            assert_eq!(
                max,
                exact(
                    TimeDelta::from_secs_f64(f64::from(max) / f64::from(rate)),
                    case
                )
            );
        }
        let mut previous_buffer_size = 0;
        for i in 0..1000 {
            let buffer_size = exact(TimeDelta::from_secs_f64(f64::from(i) / 1000.0), case);
            assert!(buffer_size >= previous_buffer_size);
            assert_eq!(buffer_size, buffer_size / multiplier * multiplier);
            previous_buffer_size = buffer_size;
        }
    }

    #[test]
    fn exact_buffer_sizes() {
        for case in EXACT_CASES {
            test_exact_buffer_sizes(case);
        }
    }

    #[test]
    #[cfg(not(feature = "chromeos"))]
    fn high_latency_buffer_sizes() {
        let mut i = 6400;
        while i <= 204_800 {
            assert_eq!(
                2 * (i / 100),
                AudioLatency::get_high_latency_buffer_size(i, 32)
            );
            i *= 2;
        }
        assert_eq!(1024, AudioLatency::get_high_latency_buffer_size(44100, 32));
        assert_eq!(1024, AudioLatency::get_high_latency_buffer_size(48000, 32));
    }

    #[test]
    #[cfg(feature = "chromeos")]
    fn high_latency_buffer_sizes() {
        let mut i = 6400;
        while i <= 204_800 {
            assert_eq!(
                8 * (i / 100),
                AudioLatency::get_high_latency_buffer_size(i, 32)
            );
            i *= 2;
        }
        assert_eq!(4096, AudioLatency::get_high_latency_buffer_size(44100, 32));
        assert_eq!(4096, AudioLatency::get_high_latency_buffer_size(48000, 32));
    }

    #[test]
    fn interactive_buffer_sizes() {
        for (requested, computed) in [
            (64, 64),
            (128, 128),
            (256, 256),
            (512, 512),
            (1024, 1024),
            (2048, 2048),
        ] {
            assert_eq!(
                computed,
                AudioLatency::get_interactive_buffer_size(requested)
            );
        }
    }

    #[test]
    fn rtc_buffer_sizes() {
        let mut i = 6400;
        while i < 204_800 {
            assert_eq!(i / 100, AudioLatency::get_rtc_buffer_size(i, 0));
            assert_eq!(i / 100, AudioLatency::get_rtc_buffer_size(i, 500));
            i *= 2;
        }
        // Rates not divisible by 100 use the floor, as WebRTC does.
        assert_eq!(220, AudioLatency::get_rtc_buffer_size(22050, 0));
        assert_eq!(110, AudioLatency::get_rtc_buffer_size(11025, 0));
    }

    #[test]
    fn type_names() {
        assert_eq!(
            "LatencyPlayback",
            AudioLatency::type_to_string(AudioLatencyType::Playback)
        );
        assert_eq!(
            "LatencyUnknown",
            AudioLatency::type_to_string(AUDIO_LATENCY_MAX_VALUE)
        );
    }
}
