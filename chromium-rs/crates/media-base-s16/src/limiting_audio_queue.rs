// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/limiting_audio_queue.h` and `.cc`.
//!
//! `LimitingAudioQueue` limits the input to the [-1.0, 1.0] range with an
//! `AudioLimiter`, and delivers the output as `AudioBuffer`s.

use std::sync::Arc;

use chromium_base::time::TimeDelta;
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::channel_layout::ChannelLayout;
use media_base_s1::sample_format::SampleFormat;
use media_base_s3::audio_buffer::{AudioBuffer, AudioBufferMemoryPool, AudioBufferSpec};

use crate::audio_limiter::{AudioLimiter, OutputChannels};

/// Called with the limited buffer, once its frames are all written.
pub type OutputCb = Box<dyn FnOnce(Arc<AudioBuffer>)>;

/// Bytes of one `f32` sample.
const SAMPLE_SIZE: usize = std::mem::size_of::<f32>();

/// Simple wrapper around an `AudioLimiter` which takes in input as an
/// `AudioBus`, limits the audio to the [-1.0, 1.0] range, and outputs it as an
/// `AudioBuffer`.
pub struct LimitingAudioQueue {
    // Parameters used to create the AudioBuffer.
    channel_layout: ChannelLayout,
    max_buffer_size: i32,
    channels: i32,
    sample_rate: i32,
    // Limits the incoming audio to the [-1.0, 1.0] range.
    limiter: AudioLimiter,
    // Memory pool used to prevent memory thrashing.
    pool: Arc<AudioBufferMemoryPool>,
}

impl LimitingAudioQueue {
    /// `channel_layout`, `sample_rate` and `channels` are used to create all
    /// AudioBuffer outputs. `max_buffer_size` is the biggest size an
    /// `AudioBuffer` can have.
    pub fn new(
        channel_layout: ChannelLayout,
        sample_rate: i32,
        channels: i32,
        max_buffer_size: i32,
    ) -> Self {
        Self {
            channel_layout,
            max_buffer_size,
            channels,
            sample_rate,
            limiter: AudioLimiter::new(sample_rate, channels),
            pool: AudioBufferMemoryPool::new(),
        }
    }

    /// Pushes in `num_frames` of audio from `input`. The gain adjusted audio
    /// is delivered as an AudioBuffer with `num_frames` frames, via
    /// `output_cb`, once enough data has been pushed in, or `flush` is called.
    ///
    /// # Panics
    ///
    /// Panics when `num_frames` is not in `1..=max_buffer_size`, when `input`
    /// has more channels than the queue, or as the limiter does.
    pub fn push(
        &mut self,
        input: &AudioBus<'_>,
        num_frames: i32,
        timestamp: TimeDelta,
        output_cb: OutputCb,
    ) {
        assert!(num_frames > 0);
        assert!(num_frames <= self.max_buffer_size);
        assert!(input.channels() <= self.channels);

        // The buffer is created when its frames are all written, from the pool
        // and with the size of `max_buffer_size`, as in the C++ constructor of
        // the buffer. Until then the limiter writes into plain memory.
        let frames = num_frames as usize;
        let output_channels: OutputChannels =
            vec![vec![0u8; frames * SAMPLE_SIZE]; self.channels as usize];

        let spec = AudioBufferSpec {
            sample_format: SampleFormat::PlanarF32,
            channel_layout: self.channel_layout,
            channel_count: self.channels,
            sample_rate: self.sample_rate,
            frame_count: self.max_buffer_size,
        };
        let pool = Arc::clone(&self.pool);
        let max_buffer_size = self.max_buffer_size;
        let limited_cb: crate::audio_limiter::OutputFilledCb = Box::new(move |filled| {
            let mut buffer = AudioBuffer::create_buffer(spec, Some(pool));
            for (channel, bytes) in filled.iter().enumerate() {
                buffer.planar_channel_mut(channel)[..bytes.len()].copy_from_slice(bytes);
            }
            buffer.set_timestamp(timestamp);
            buffer.trim_end(max_buffer_size - num_frames);
            // The output type is `Arc<AudioBuffer>`, as in `audio_decoder::OutputCb`.
            #[allow(clippy::arc_with_non_send_sync)]
            let shared_buffer = Arc::new(buffer);
            output_cb(shared_buffer);
        });

        self.limiter
            .limit_peaks_partial(input, num_frames, output_channels, limited_cb);
    }

    /// Outputs the remaining audio from the limiter through the output
    /// callbacks that pushed the audio in. Does nothing if no audio was ever
    /// pushed in.
    ///
    /// Can only be called once, unless [`LimitingAudioQueue::clear`] is called.
    pub fn flush(&mut self) {
        self.limiter.flush();
    }

    /// Resets the internal state, dropping any pending frames and pending
    /// output callbacks.
    pub fn clear(&mut self) {
        self.limiter = AudioLimiter::new(self.sample_rate, self.channels);
    }
}

#[cfg(test)]
#[path = "limiting_audio_queue_tests.rs"]
mod tests;
