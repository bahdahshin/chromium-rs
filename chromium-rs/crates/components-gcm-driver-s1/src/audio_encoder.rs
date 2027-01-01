// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/speech/audio_encoder.h` and `.cc`.
//!
//! libFLAC is not in the tree. The calls that [`AudioEncoder`] makes on the
//! FLAC stream encoder are the trait [`FlacStreamEncoder`], which the caller
//! supplies. The C++ write callback receives the encoded bytes through the
//! `client_data` pointer. Here the sink is passed to each call that can write.
//! The C++ `FlacStreamEncoderDeleter` is the `Drop` of the implementation, which
//! frees the libFLAC encoder.

use std::sync::Arc;

use components_speech_s1::audio_buffer::{AudioBuffer, AudioChunk};

/// The MIME type prefix. The sample rate follows it.
pub const CONTENT_TYPE_FLAC: &str = "audio/x-flac; rate=";

/// 0 for speed.
pub const FLAC_COMPRESSION_LEVEL: u32 = 0;

/// The calls that the audio encoder makes on a FLAC stream encoder
/// (`FLAC__StreamEncoder`).
pub trait FlacStreamEncoder {
    /// `FLAC__stream_encoder_set_channels`.
    fn set_channels(&mut self, channels: u32);
    /// `FLAC__stream_encoder_set_bits_per_sample`.
    fn set_bits_per_sample(&mut self, bits_per_sample: u32);
    /// `FLAC__stream_encoder_set_sample_rate`.
    fn set_sample_rate(&mut self, sample_rate: u32);
    /// `FLAC__stream_encoder_set_compression_level`.
    fn set_compression_level(&mut self, level: u32);
    /// `FLAC__stream_encoder_init_stream`. Returns `true` for
    /// `FLAC__STREAM_ENCODER_INIT_STATUS_OK`. The stream header is written to
    /// `write`.
    fn init_stream(&mut self, write: &mut dyn FnMut(&[u8])) -> bool;
    /// `FLAC__stream_encoder_process` on one channel of interleaved samples.
    fn process(&mut self, samples: &[i32], write: &mut dyn FnMut(&[u8])) -> bool;
    /// `FLAC__stream_encoder_finish`: flushes the pending bits.
    fn finish(&mut self, write: &mut dyn FnMut(&[u8])) -> bool;
    /// `FLAC__stream_encoder_get_sample_rate`.
    fn sample_rate(&self) -> u32;
    /// `FLAC__stream_encoder_get_bits_per_sample`.
    fn bits_per_sample(&self) -> u32;
}

/// Encodes 16-bit PCM audio to FLAC.
pub struct AudioEncoder<E: FlacStreamEncoder> {
    /// The encoded bytes, with byte granularity.
    encoded_audio_buffer: AudioBuffer,
    encoder: E,
    is_encoder_initialized: bool,
}

impl<E: FlacStreamEncoder> AudioEncoder<E> {
    /// Creates an encoder for mono audio of `sampling_rate` and
    /// `bits_per_sample`. The stream is not initialized until the first
    /// [`Self::encode`], because the header is written at initialization.
    pub fn new(mut encoder: E, sampling_rate: i32, bits_per_sample: i32) -> Self {
        encoder.set_channels(1);
        encoder.set_bits_per_sample(bits_per_sample as u32);
        encoder.set_sample_rate(sampling_rate as u32);
        encoder.set_compression_level(FLAC_COMPRESSION_LEVEL);
        Self {
            // Byte granularity of the encoded samples.
            encoded_audio_buffer: AudioBuffer::new(1),
            encoder,
            is_encoder_initialized: false,
        }
    }

    /// Encodes `raw_audio` to the internal buffer. Use
    /// [`Self::get_encoded_data_and_clear`] to read the result.
    pub fn encode(&mut self, raw_audio: &AudioChunk) {
        debug_assert_eq!(raw_audio.bytes_per_sample(), 2);
        let Self {
            encoded_audio_buffer,
            encoder,
            is_encoder_initialized,
        } = self;

        if !*is_encoder_initialized {
            let status = encoder.init_stream(&mut |bytes| encoded_audio_buffer.enqueue(bytes));
            debug_assert!(status, "FLAC stream initialization failed");
            *is_encoder_initialized = true;
        }

        // The FLAC encoder takes the samples as 32-bit integers.
        let num_samples = raw_audio.num_samples();
        let samples: Vec<i32> = (0..num_samples)
            .map(|index| i32::from(raw_audio.get_sample16(index).unwrap_or(0)))
            .collect();
        encoder.process(&samples, &mut |bytes| encoded_audio_buffer.enqueue(bytes));
    }

    /// Finishes encoding and flushes the pending encoded bits.
    pub fn flush(&mut self) {
        let Self {
            encoded_audio_buffer,
            encoder,
            ..
        } = self;
        encoder.finish(&mut |bytes| encoded_audio_buffer.enqueue(bytes));
    }

    /// Merges, returns and clears all the encoded audio.
    pub fn get_encoded_data_and_clear(&mut self) -> Arc<AudioChunk> {
        self.encoded_audio_buffer.dequeue_all()
    }

    /// The MIME type of the output: the prefix and the sample rate.
    pub fn get_mime_type(&self) -> String {
        format!("{CONTENT_TYPE_FLAC}{}", self.encoder.sample_rate())
    }

    /// The bits per sample of the encoder, as the FLAC encoder reports them.
    pub fn get_bits_per_sample(&self) -> i32 {
        self.encoder.bits_per_sample() as i32
    }
}

#[cfg(test)]
mod tests;
