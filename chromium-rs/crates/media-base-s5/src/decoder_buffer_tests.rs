// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decoder_buffer_unittest.cc`.
//!
//! The death tests of the C++ (`EXPECT_CHECK_DEATH`) are `should_panic` tests
//! here. The `set_duration` checks are `debug_assert!`s, so their death tests
//! run only in debug builds.

use super::*;
use crate::decoder_buffer_side_data::ConfigVariant;
use crate::video_decoder_config::{AlphaMode, VideoDecoderConfig};
use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use media_base_s1::sample_format::SampleFormat;
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s2::encryption_scheme::EncryptionScheme as Scheme;
use media_base_s2::video_transformation::NO_TRANSFORMATION;
use media_base_s3::subsample_entry::SubsampleEntry;
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::video_color_space::VideoColorSpace;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `TestAudioConfig::Normal()`: a valid AAC config.
fn test_audio_config() -> AudioDecoderConfig {
    AudioDecoderConfig::new(
        AudioCodec::Aac,
        SampleFormat::F32,
        ChannelLayoutConfig::from_layout(ChannelLayout::Stereo),
        44100,
        &[],
        Scheme::Unencrypted,
    )
}

/// `TestVideoConfig::Normal()`: a valid VP8 config.
fn test_video_config() -> VideoDecoderConfig {
    VideoDecoderConfig::new(
        VideoCodec::VP8,
        VideoCodecProfile::Unknown,
        AlphaMode::IsOpaque,
        VideoColorSpace::default(),
        NO_TRANSFORMATION,
        Size::new(320, 240),
        Rect::from_xywh(0, 0, 320, 240),
        Size::new(320, 240),
        &[],
        Scheme::Unencrypted,
    )
}

/// `ExternalMemoryAdapterForTesting`: external memory over a static span.
struct ExternalMemoryAdapterForTesting(&'static [u8]);

impl ExternalMemory for ExternalMemoryAdapterForTesting {
    fn span(&self) -> &[u8] {
        self.0
    }
}

/// A shared memory region, which is mapped by copying the requested part.
struct FakeSharedMemoryRegion(Vec<u8>);

impl MapSharedMemoryRegion for FakeSharedMemoryRegion {
    fn map_at(self, offset: u64, size: usize) -> Option<Box<dyn ExternalMemory>> {
        let offset = usize::try_from(offset).ok()?;
        let end = offset.checked_add(size)?;
        let bytes = self.0.get(offset..end)?;
        Some(Box::new(UnownedExternalMemory::new(bytes)))
    }
}

#[test]
fn constructors() {
    let buffer = DecoderBuffer::new(0);
    assert!(buffer.span().is_empty());
    assert!(buffer.empty());
    assert!(!buffer.end_of_stream());
    assert!(!buffer.is_key_frame());

    let buffer3 = DecoderBuffer::new(10);
    assert_eq!(10, buffer3.size());
    assert!(!buffer3.empty());
}

#[test]
fn create_eos_buffer() {
    let buffer = DecoderBuffer::create_eos_buffer(None);
    assert!(buffer.end_of_stream());
    assert!(buffer.next_config().is_none());

    let buffer = DecoderBuffer::create_eos_buffer(Some(ConfigVariant::Audio(test_audio_config())));
    assert!(buffer.end_of_stream());
    match buffer.next_config() {
        Some(ConfigVariant::Audio(ac)) => assert!(ac.matches(&test_audio_config())),
        other => panic!("expected an audio config, got {other:?}"),
    }

    let buffer =
        DecoderBuffer::create_eos_buffer(Some(ConfigVariant::Video(Box::new(test_video_config()))));
    assert!(buffer.end_of_stream());
    match buffer.next_config() {
        Some(ConfigVariant::Video(vc)) => assert!(vc.matches(&test_video_config())),
        other => panic!("expected a video config, got {other:?}"),
    }
}

#[test]
fn copy_from() {
    let data = b"hello";
    let buffer2 = DecoderBuffer::copy_from(data);
    assert_eq!(buffer2.span(), data);
    assert_eq!(buffer2.size(), data.len());
    assert!(!buffer2.end_of_stream());
    assert!(!buffer2.is_key_frame());
}

#[test]
fn from_array() {
    let data = b"hello".to_vec();
    let buffer = DecoderBuffer::from_array(data.clone());
    assert_eq!(buffer.size(), data.len());
    assert_eq!(buffer.span(), &data[..]);
    assert!(!buffer.end_of_stream());
    assert!(!buffer.is_key_frame());
}

#[test]
fn from_shared_memory_region() {
    let data = b"hello";
    let buffer = DecoderBuffer::from_shared_memory_region(
        FakeSharedMemoryRegion(data.to_vec()),
        0,
        data.len(),
    )
    .expect("the mapping is valid");
    assert_eq!(buffer.size(), data.len());
    assert_eq!(buffer.span(), data);
    assert!(!buffer.end_of_stream());
    assert!(!buffer.is_key_frame());
}

#[test]
fn from_shared_memory_region_unaligned() {
    let data = b"XXXhello";
    let offset = 3;
    let buffer = DecoderBuffer::from_shared_memory_region(
        FakeSharedMemoryRegion(data.to_vec()),
        offset as u64,
        data.len() - offset,
    )
    .expect("the mapping is valid");
    assert_eq!(buffer.size(), data.len() - offset);
    assert_eq!(buffer.span(), &data[offset..]);
    assert!(!buffer.end_of_stream());
    assert!(!buffer.is_key_frame());
}

#[test]
fn from_shared_memory_region_zero_size() {
    let data = b"hello";
    let buffer =
        DecoderBuffer::from_shared_memory_region(FakeSharedMemoryRegion(data.to_vec()), 0, 0);
    assert!(buffer.is_none());
}

#[test]
fn from_external_memory() {
    static DATA: &[u8] = b"hello";
    let buffer =
        DecoderBuffer::from_external_memory(Box::new(ExternalMemoryAdapterForTesting(DATA)))
            .expect("the memory is not empty");
    assert_eq!(buffer.size(), DATA.len());
    assert_eq!(buffer.span(), DATA);
    assert!(!buffer.end_of_stream());
    assert!(!buffer.is_key_frame());
}

#[test]
fn reading_writing() {
    let data = b"hello";
    let mut buffer = DecoderBuffer::new(data.len());
    assert_eq!(data.len(), buffer.size());
    buffer.writable_data().copy_from_slice(data);
    assert_eq!(buffer.span(), data);
    assert!(!buffer.end_of_stream());
}

#[test]
fn decrypt_config() {
    let mut buffer = DecoderBuffer::new(0);
    assert!(buffer.decrypt_config().is_none());

    let key_id = b"key id";
    let iv = b"0123456789abcdef";
    let subsamples = vec![SubsampleEntry::new(10, 5), SubsampleEntry::new(15, 7)];
    let expected = DecryptConfig::create_cenc_config(key_id, iv, &subsamples);
    buffer.set_decrypt_config(Some(Box::new(DecryptConfig::create_cenc_config(
        key_id,
        iv,
        &subsamples,
    ))));
    let config = buffer.decrypt_config().expect("the config is set");
    assert!(config.matches(&expected));
}

#[test]
fn is_key_frame() {
    let mut buffer = DecoderBuffer::new(0);
    assert!(!buffer.is_key_frame());
    buffer.set_is_key_frame(false);
    assert!(!buffer.is_key_frame());
    buffer.set_is_key_frame(true);
    assert!(buffer.is_key_frame());
}

#[test]
fn side_data() {
    let mut buffer = DecoderBuffer::new(0);
    assert!(buffer.side_data().is_none());

    let secure_handle = 42;
    let spatial_layers = vec![1, 2, 3];
    let alpha_data = vec![9, 8, 7];
    let agtm_data = [0x00, 0x80, 0x07, 0xd0];
    {
        let side_data = buffer.writable_side_data();
        side_data.secure_handle = secure_handle;
        side_data.spatial_layers = spatial_layers.clone();
        side_data.alpha_data = alpha_data.clone();
        side_data
            .hdr_metadata
            .set_serialized_agtm(&agtm_data, &FakeAgtmParser, false);
    }

    let side_data = buffer.side_data().expect("the side data is set");
    assert_eq!(side_data.secure_handle, secure_handle);
    assert_eq!(side_data.spatial_layers, spatial_layers);
    assert_eq!(side_data.alpha_data, alpha_data);
    assert!(side_data.hdr_metadata.has_agtm());
    assert_eq!(
        side_data
            .hdr_metadata
            .get_agtm()
            .unwrap()
            .hdr_reference_white,
        400.0
    );

    let cloned_side_data = side_data.clone();
    assert!(side_data.matches(&cloned_side_data));
    assert_eq!(cloned_side_data.secure_handle, secure_handle);
    assert_eq!(cloned_side_data.spatial_layers, spatial_layers);
    assert_eq!(cloned_side_data.alpha_data, alpha_data);
    assert!(cloned_side_data.hdr_metadata.has_agtm());
    assert_eq!(
        cloned_side_data
            .hdr_metadata
            .get_agtm()
            .unwrap()
            .hdr_reference_white,
        400.0
    );

    buffer.set_side_data(None);
    assert!(buffer.side_data().is_none());
}

/// A stand-in for Skia's `skhdr::AdaptiveGlobalToneMap` parser. The test data
/// `{0x00, 0x80, 0x07, 0xd0}` parses to a reference white of 400 nits.
struct FakeAgtmParser;

impl ui_gfx_s5::hdr_metadata::SkHdrAgtmParser for FakeAgtmParser {
    fn parse(
        &self,
        data: &[u8],
    ) -> Option<chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrAdaptiveGlobalToneMap> {
        if data != [0x00, 0x80, 0x07, 0xd0] {
            return None;
        }
        Some(
            chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrAdaptiveGlobalToneMap {
                hdr_reference_white: 400.0,
                headroom_adaptive_tone_map: None,
            },
        )
    }

    fn default_hdr_reference_white(&self) -> f32 {
        203.0
    }
}

#[test]
fn is_encrypted() {
    let mut buffer = DecoderBuffer::new(0);
    assert!(!buffer.is_encrypted());

    let subsamples = vec![SubsampleEntry::new(10, 5), SubsampleEntry::new(15, 7)];
    buffer.set_decrypt_config(Some(Box::new(DecryptConfig::create_cenc_config(
        b"key id",
        b"0123456789abcdef",
        &subsamples,
    ))));
    assert!(buffer.is_encrypted());
}

#[test]
fn copy_metadata_clear_buffer_from() {
    let mut src = DecoderBuffer::new(10);
    src.set_timestamp(TimeDelta::from_micros(123));
    src.set_duration(TimeDelta::from_micros(456));
    src.set_is_key_frame(true);
    src.writable_side_data().secure_handle = 42;
    assert!(src.decrypt_config().is_none());

    let mut dst = DecoderBuffer::new(5);
    dst.copy_metadata_clear_buffer_from(&src);
    assert!(dst.decrypt_config().is_none());
    assert!(dst.matches_metadata_for_testing(&src));

    // Side data is cleared if the source does not have it.
    let src_no_side_data = DecoderBuffer::new(10);
    dst.copy_metadata_clear_buffer_from(&src_no_side_data);
    assert!(dst.side_data().is_none());

    // The decrypt config is not copied.
    let mut src_encrypted = DecoderBuffer::new(10);
    src_encrypted.set_decrypt_config(Some(Box::new(DecryptConfig::create_cenc_config(
        b"key_id",
        b"0123456789abcdef",
        &[],
    ))));
    let mut dst_clear = DecoderBuffer::new(5);
    dst_clear.copy_metadata_clear_buffer_from(&src_encrypted);
    assert!(dst_clear.decrypt_config().is_none());
    src_encrypted.set_decrypt_config(None);
    assert!(dst_clear.matches_metadata_for_testing(&src_encrypted));
}

#[test]
#[should_panic]
fn copy_metadata_clear_buffer_to_encrypted_destination_panics() {
    let src = DecoderBuffer::new(10);
    let mut dst_encrypted = DecoderBuffer::new(5);
    dst_encrypted.set_decrypt_config(Some(Box::new(DecryptConfig::create_cenc_config(
        b"key_id",
        b"0123456789abcdef",
        &[],
    ))));
    dst_encrypted.copy_metadata_clear_buffer_from(&src);
}

#[test]
#[should_panic]
fn copy_metadata_clear_buffer_eos_destination_panics() {
    let src = DecoderBuffer::new(10);
    let mut dst_eos = DecoderBuffer::create_eos_buffer(None);
    dst_eos.copy_metadata_clear_buffer_from(&src);
}

#[test]
#[should_panic]
fn copy_metadata_clear_buffer_eos_source_panics() {
    let src_eos = DecoderBuffer::create_eos_buffer(None);
    let mut dst = DecoderBuffer::new(5);
    dst.copy_metadata_clear_buffer_from(&src_eos);
}

#[test]
fn set_duration() {
    let mut buffer = DecoderBuffer::new(0);
    buffer.set_duration(NO_TIMESTAMP);
    assert_eq!(NO_TIMESTAMP, buffer.duration());

    buffer.set_duration(TimeDelta::default());
    assert_eq!(TimeDelta::default(), buffer.duration());

    let duration = TimeDelta::from_millis(20);
    buffer.set_duration(duration);
    assert_eq!(duration, buffer.duration());
}

#[test]
#[cfg(debug_assertions)]
#[should_panic]
fn set_duration_negative_panics_in_debug() {
    let mut buffer = DecoderBuffer::new(0);
    buffer.set_duration(TimeDelta::from_micros(-1));
}

#[test]
#[cfg(debug_assertions)]
#[should_panic]
fn set_duration_infinite_panics_in_debug() {
    let mut buffer = DecoderBuffer::new(0);
    buffer.set_duration(INFINITE_DURATION);
}
