// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers shared by the media-base tests of this crate.
//!
//! `SineWaveAudioSource` is a port of `media::SineWaveAudioSource` of
//! `media/audio/simple_sources.cc`, which is in no slice of this crate.

use media_base_s1::audio_bus::AudioBus;

use crate::audio_limiter::OutputChannels;

/// Fills audio buses with a sine wave, as `media::SineWaveAudioSource`.
pub struct SineWaveAudioSource {
    channels: i32,
    f: f64,
    pos_samples: u64,
}

impl SineWaveAudioSource {
    /// A sine of `freq` Hz for audio sampled at `sample_freq` Hz.
    pub fn new(channels: i32, freq: f64, sample_freq: f64) -> Self {
        Self {
            channels,
            f: freq / sample_freq,
            pos_samples: 0,
        }
    }

    /// Fills `dest` with the next frames of the sine. Every channel gets the
    /// same values, as in the C++ source.
    pub fn on_more_data(&mut self, dest: &mut AudioBus<'_>) {
        assert_eq!(dest.channels(), self.channels);
        let frames = dest.frames() as usize;
        let mut first_channel = Vec::with_capacity(frames);
        for _ in 0..frames {
            let value = (2.0 * std::f64::consts::PI * self.f * self.pos_samples as f64).sin();
            first_channel.push(value as f32);
            self.pos_samples += 1;
        }
        for ch in 0..self.channels {
            dest.channel_mut(ch)[..frames].copy_from_slice(&first_channel);
        }
    }
}

/// The samples of every channel of `bus`, copied.
pub fn channel_samples(bus: &AudioBus<'_>) -> Vec<Vec<f32>> {
    bus.all_channels()
        .into_iter()
        .map(<[f32]>::to_vec)
        .collect()
}

/// `channels` buffers of `frames` frames each, all zero, as outputs of a limiter.
pub fn new_outputs(channels: usize, frames: usize) -> OutputChannels {
    vec![vec![0u8; frames * std::mem::size_of::<f32>()]; channels]
}

/// Reads the native-endian `f32` samples of each output buffer.
pub fn output_samples(outputs: &OutputChannels) -> Vec<Vec<f32>> {
    outputs
        .iter()
        .map(|channel| {
            channel
                .chunks_exact(std::mem::size_of::<f32>())
                .map(|bytes| {
                    let mut array = [0u8; 4];
                    array.copy_from_slice(bytes);
                    f32::from_ne_bytes(array)
                })
                .collect()
        })
        .collect()
}
