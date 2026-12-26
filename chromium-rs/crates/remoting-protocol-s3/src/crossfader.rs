// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/crossfader.h` and `services/audio/crossfader.cc`.
//!
//! The C++ `Crossfade()` takes `destination` by reference, and it may alias
//! `from` or `to`. A Rust `&mut` cannot alias a `&`, so this port has three
//! methods with the same arithmetic: [`Crossfader::crossfade`] for a separate
//! destination, and [`Crossfader::crossfade_into_from`] and
//! [`Crossfader::crossfade_into_to`] for the two aliasing cases.

use media_base_s1::audio_bus::AudioBus;

/// `ComputeFadeInWindow`: `w[n] = sin^2(pi * (n + 1) / (2 * N))`, in `f32`, as the
/// C++ code computes it.
///
/// The C++ `CHECK_GT(num_frames, 0)` is an `assert!` here.
fn compute_fade_in_window(num_frames: i32) -> Vec<f32> {
    assert!(num_frames > 0, "frames_per_buffer must be positive");
    let phase_step = std::f32::consts::PI / (2 * num_frames) as f32;
    (0..num_frames)
        .map(|i| {
            let sine = (phase_step * (i + 1) as f32).sin();
            sine * sine
        })
        .collect()
}

/// `Crossfader`: crossfades audio buses within a single buffer, with a rising
/// half-Hann window of `N` gains. The object is immutable after construction.
#[derive(Clone, Debug)]
pub struct Crossfader {
    /// `fade_in_window_`.
    fade_in_window: Vec<f32>,
}

impl Crossfader {
    /// `frames_per_buffer` is `N`, the length of every bus passed to this object.
    /// The constructor allocates the window.
    ///
    /// # Panics
    ///
    /// Panics if `frames_per_buffer` is not positive, as the C++ `CHECK` does.
    pub fn new(frames_per_buffer: i32) -> Self {
        Self {
            fade_in_window: compute_fade_in_window(frames_per_buffer),
        }
    }

    /// Writes `destination[n] = (1 - w[n]) * from[n] + w[n] * to[n]`.
    pub fn crossfade(&self, from: &AudioBus, to: &AudioBus, destination: &mut AudioBus) {
        debug_assert_eq!(from.channels(), destination.channels());
        debug_assert_eq!(to.channels(), destination.channels());
        debug_assert_eq!(from.frames(), destination.frames());
        debug_assert_eq!(to.frames(), destination.frames());
        debug_assert_eq!(
            usize::try_from(destination.frames()).ok(),
            Some(self.fade_in_window.len())
        );
        for ch in 0..destination.channels() {
            let from_channel = from.channel(ch);
            let to_channel = to.channel(ch);
            let destination_channel = destination.channel_mut(ch);
            for (((out, &from_sample), &to_sample), &fade_in) in destination_channel
                .iter_mut()
                .zip(from_channel)
                .zip(to_channel)
                .zip(&self.fade_in_window)
            {
                *out = (1.0 - fade_in) * from_sample + fade_in * to_sample;
            }
        }
    }

    /// The C++ `Crossfade()` with `destination` the same bus as `from`. Each sample
    /// is read before it is written, as in the C++ code.
    pub fn crossfade_into_from(&self, from: &mut AudioBus, to: &AudioBus) {
        debug_assert_eq!(from.channels(), to.channels());
        debug_assert_eq!(from.frames(), to.frames());
        for ch in 0..from.channels() {
            let to_channel = to.channel(ch);
            let from_channel = from.channel_mut(ch);
            for ((out, &to_sample), &fade_in) in from_channel
                .iter_mut()
                .zip(to_channel)
                .zip(&self.fade_in_window)
            {
                *out = (1.0 - fade_in) * *out + fade_in * to_sample;
            }
        }
    }

    /// The C++ `Crossfade()` with `destination` the same bus as `to`. Each sample
    /// is read before it is written, as in the C++ code.
    pub fn crossfade_into_to(&self, from: &AudioBus, to: &mut AudioBus) {
        debug_assert_eq!(from.channels(), to.channels());
        debug_assert_eq!(from.frames(), to.frames());
        for ch in 0..to.channels() {
            let from_channel = from.channel(ch);
            let to_channel = to.channel_mut(ch);
            for ((out, &from_sample), &fade_in) in to_channel
                .iter_mut()
                .zip(from_channel)
                .zip(&self.fade_in_window)
            {
                *out = (1.0 - fade_in) * from_sample + fade_in * *out;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONO_CHANNELS: i32 = 1;
    const STEREO_CHANNELS: i32 = 2;
    const FRAMES_PER_BUFFER: i32 = 480;
    const FROM_LEVEL: f32 = 0.8;
    const TO_LEVEL: f32 = -0.3;
    const TOLERANCE: f32 = 1e-6;

    fn expected_fade_in(index: i32, num_frames: i32) -> f32 {
        let sine =
            (std::f64::consts::PI * f64::from(index + 1) / (2.0 * f64::from(num_frames))).sin();
        (sine * sine) as f32
    }

    fn bus_with_level(channels: i32, frames: i32, level: f32) -> AudioBus<'static> {
        let mut bus = AudioBus::create(channels, frames);
        for ch in 0..channels {
            bus.channel_mut(ch).fill(level);
        }
        bus
    }

    fn expect_crossfade_of_levels(bus: &AudioBus, from_level: f32, to_level: f32) {
        for ch in 0..bus.channels() {
            let channel = bus.channel(ch);
            for (i, &sample) in channel.iter().enumerate() {
                let fade_in = expected_fade_in(i as i32, bus.frames());
                let expected = (1.0 - fade_in) * from_level + fade_in * to_level;
                assert!(
                    (sample - expected).abs() <= TOLERANCE,
                    "channel {ch}, frame {i}: {sample} vs {expected}"
                );
            }
        }
    }

    #[test]
    fn crossfade_from_silence_to_dc_is_the_window() {
        let crossfader = Crossfader::new(FRAMES_PER_BUFFER);
        let silence = bus_with_level(MONO_CHANNELS, FRAMES_PER_BUFFER, 0.0);
        let dc = bus_with_level(MONO_CHANNELS, FRAMES_PER_BUFFER, 1.0);
        let mut destination = AudioBus::create(MONO_CHANNELS, FRAMES_PER_BUFFER);
        crossfader.crossfade(&silence, &dc, &mut destination);

        // The window matches the reference formula and never decreases.
        let window = destination.channel(0);
        for (i, &sample) in window.iter().enumerate() {
            let expected = expected_fade_in(i as i32, FRAMES_PER_BUFFER);
            assert!((sample - expected).abs() <= TOLERANCE, "frame {i}");
            if i > 0 {
                assert!(sample >= window[i - 1], "frame {i}");
            }
        }
        // Edges: starts near silence, reaches half gain at the midpoint and ends at
        // unity gain so that the following buffer continues without a step.
        assert!(window[0] > 0.0);
        assert!((window[(FRAMES_PER_BUFFER / 2 - 1) as usize] - 0.5).abs() <= TOLERANCE);
        assert_eq!(window[window.len() - 1], 1.0);
    }

    #[test]
    fn crossfade_gains_are_complementary() {
        let crossfader = Crossfader::new(FRAMES_PER_BUFFER);
        let from = bus_with_level(MONO_CHANNELS, FRAMES_PER_BUFFER, FROM_LEVEL);
        let to = bus_with_level(MONO_CHANNELS, FRAMES_PER_BUFFER, TO_LEVEL);
        let mut destination = AudioBus::create(MONO_CHANNELS, FRAMES_PER_BUFFER);
        crossfader.crossfade(&from, &to, &mut destination);
        expect_crossfade_of_levels(&destination, FROM_LEVEL, TO_LEVEL);
        assert_eq!(
            destination.channel(0)[FRAMES_PER_BUFFER as usize - 1],
            TO_LEVEL
        );
    }

    #[test]
    fn crossfade_aliasing_from() {
        let crossfader = Crossfader::new(FRAMES_PER_BUFFER);
        let mut from = bus_with_level(MONO_CHANNELS, FRAMES_PER_BUFFER, FROM_LEVEL);
        let to = bus_with_level(MONO_CHANNELS, FRAMES_PER_BUFFER, TO_LEVEL);
        crossfader.crossfade_into_from(&mut from, &to);
        expect_crossfade_of_levels(&from, FROM_LEVEL, TO_LEVEL);
    }

    #[test]
    fn crossfade_aliasing_to() {
        let crossfader = Crossfader::new(FRAMES_PER_BUFFER);
        let from = bus_with_level(MONO_CHANNELS, FRAMES_PER_BUFFER, FROM_LEVEL);
        let mut to = bus_with_level(MONO_CHANNELS, FRAMES_PER_BUFFER, TO_LEVEL);
        crossfader.crossfade_into_to(&from, &mut to);
        expect_crossfade_of_levels(&to, FROM_LEVEL, TO_LEVEL);
    }

    #[test]
    fn every_channel_is_processed() {
        let from_levels = [0.25f32, -0.5];
        let to_levels = [-0.75f32, 1.0];
        let crossfader = Crossfader::new(FRAMES_PER_BUFFER);
        let mut from = AudioBus::create(STEREO_CHANNELS, FRAMES_PER_BUFFER);
        let mut to = AudioBus::create(STEREO_CHANNELS, FRAMES_PER_BUFFER);
        let mut crossfaded = AudioBus::create(STEREO_CHANNELS, FRAMES_PER_BUFFER);
        // Use a different level per channel to catch channel mix-ups.
        for ch in 0..STEREO_CHANNELS {
            from.channel_mut(ch).fill(from_levels[ch as usize]);
            to.channel_mut(ch).fill(to_levels[ch as usize]);
        }
        crossfader.crossfade(&from, &to, &mut crossfaded);
        for ch in 0..STEREO_CHANNELS {
            let channel = crossfaded.channel(ch);
            for (i, &sample) in channel.iter().enumerate() {
                let fade_in = expected_fade_in(i as i32, FRAMES_PER_BUFFER);
                let expected =
                    (1.0 - fade_in) * from_levels[ch as usize] + fade_in * to_levels[ch as usize];
                assert!(
                    (sample - expected).abs() <= TOLERANCE,
                    "channel {ch}, frame {i}"
                );
            }
        }
    }

    #[test]
    fn single_frame_buffer() {
        let crossfader = Crossfader::new(1);
        let from = bus_with_level(MONO_CHANNELS, 1, FROM_LEVEL);
        let to = bus_with_level(MONO_CHANNELS, 1, TO_LEVEL);
        let mut destination = AudioBus::create(MONO_CHANNELS, 1);
        // With a single frame the window is {1.0}: the output is `to` right away.
        crossfader.crossfade(&from, &to, &mut destination);
        assert_eq!(destination.channel(0)[0], TO_LEVEL);
    }

    #[test]
    #[should_panic]
    fn zero_frames_crashes() {
        let _ = Crossfader::new(0);
    }
}
