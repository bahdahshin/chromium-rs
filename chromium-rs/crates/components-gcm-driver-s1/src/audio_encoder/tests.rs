// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the audio encoder. Chromium has no unit test file for it, so these
//! check the calls and the output that the C++ code gives for its input.
//!
//! The fake FLAC encoder writes the stream marker `fLaC` on initialization, two
//! little-endian bytes per sample on each process call, and `!` on finish.

use super::{AudioEncoder, FlacStreamEncoder, CONTENT_TYPE_FLAC};
use components_speech_s1::audio_buffer::AudioChunk;

#[derive(Default)]
struct FakeFlacEncoder {
    channels: Option<u32>,
    bits_per_sample: Option<u32>,
    sample_rate: Option<u32>,
    compression_level: Option<u32>,
    init_calls: usize,
    processed: Vec<Vec<i32>>,
    finish_calls: usize,
}

impl FlacStreamEncoder for FakeFlacEncoder {
    fn set_channels(&mut self, channels: u32) {
        self.channels = Some(channels);
    }

    fn set_bits_per_sample(&mut self, bits_per_sample: u32) {
        self.bits_per_sample = Some(bits_per_sample);
    }

    fn set_sample_rate(&mut self, sample_rate: u32) {
        self.sample_rate = Some(sample_rate);
    }

    fn set_compression_level(&mut self, level: u32) {
        self.compression_level = Some(level);
    }

    fn init_stream(&mut self, write: &mut dyn FnMut(&[u8])) -> bool {
        self.init_calls += 1;
        write(b"fLaC");
        true
    }

    fn process(&mut self, samples: &[i32], write: &mut dyn FnMut(&[u8])) -> bool {
        self.processed.push(samples.to_vec());
        for sample in samples {
            let value = *sample as i16;
            write(&value.to_le_bytes());
        }
        true
    }

    fn finish(&mut self, write: &mut dyn FnMut(&[u8])) -> bool {
        self.finish_calls += 1;
        write(b"!");
        true
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate.unwrap_or(0)
    }

    fn bits_per_sample(&self) -> u32 {
        self.bits_per_sample.unwrap_or(0)
    }
}

/// A chunk of 16-bit samples, little-endian, as the capture code makes them.
fn chunk_of(samples: &[i16]) -> AudioChunk {
    let bytes: Vec<u8> = samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    AudioChunk::from_bytes(&bytes, 2)
}

fn new_encoder() -> AudioEncoder<FakeFlacEncoder> {
    AudioEncoder::new(FakeFlacEncoder::default(), 16000, 16)
}

#[test]
fn constructor_sets_mono_rate_bits_and_compression_level() {
    let encoder = new_encoder();
    assert_eq!(encoder.encoder.channels, Some(1));
    assert_eq!(encoder.encoder.bits_per_sample, Some(16));
    assert_eq!(encoder.encoder.sample_rate, Some(16000));
    assert_eq!(encoder.encoder.compression_level, Some(0));
    assert_eq!(encoder.encoder.init_calls, 0);
}

#[test]
fn mime_type_and_bits_per_sample_come_from_the_encoder() {
    let encoder = new_encoder();
    assert_eq!(encoder.get_mime_type(), format!("{CONTENT_TYPE_FLAC}16000"));
    assert_eq!(encoder.get_mime_type(), "audio/x-flac; rate=16000");
    assert_eq!(encoder.get_bits_per_sample(), 16);
}

#[test]
fn first_encode_initializes_the_stream_once() {
    let mut encoder = new_encoder();

    encoder.encode(&chunk_of(&[1, -2, 3]));
    assert_eq!(encoder.encoder.init_calls, 1);
    let first = encoder.get_encoded_data_and_clear();
    // The header comes first, then the samples: 1, -2 and 3 as little-endian
    // 16-bit values.
    assert_eq!(first.data(), b"fLaC\x01\x00\xfe\xff\x03\x00");

    encoder.encode(&chunk_of(&[4]));
    assert_eq!(encoder.encoder.init_calls, 1);
    assert_eq!(encoder.get_encoded_data_and_clear().data(), b"\x04\x00");
}

#[test]
fn encode_passes_the_samples_as_32_bit_integers() {
    let mut encoder = new_encoder();

    encoder.encode(&chunk_of(&[1, -2, 3]));
    encoder.encode(&chunk_of(&[i16::MIN, i16::MAX]));

    assert_eq!(
        encoder.encoder.processed,
        vec![
            vec![1, -2, 3],
            vec![i32::from(i16::MIN), i32::from(i16::MAX)]
        ]
    );
}

#[test]
fn flush_finishes_the_stream_and_writes_its_last_bytes() {
    let mut encoder = new_encoder();
    encoder.encode(&chunk_of(&[7]));
    let _ = encoder.get_encoded_data_and_clear();

    encoder.flush();

    assert_eq!(encoder.encoder.finish_calls, 1);
    assert_eq!(encoder.get_encoded_data_and_clear().data(), b"!");
}

#[test]
fn get_encoded_data_and_clear_empties_the_buffer() {
    let mut encoder = new_encoder();
    encoder.encode(&chunk_of(&[5, 6]));

    let first = encoder.get_encoded_data_and_clear();
    assert!(!first.is_empty());

    let second = encoder.get_encoded_data_and_clear();
    assert!(second.is_empty());
}
