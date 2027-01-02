// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/common/media_type_converters_unittest.cc`.
//!
//! The struct traits of the decoder configs and of the HDR metadata are not in
//! any crate, so [`FakeTraits`] implements them for the values that the tests
//! use. It maps every field of the configs, and it refuses a value that it does
//! not know, so that a test fails instead of passing on a value it dropped.

use super::*;
use crate::validation_utils::{
    validate_and_convert_mojo_decoder_buffer, validate_and_convert_mojo_decrypt_config,
};
use media_base_s1::channel_layout::channel_layout_to_channel_count;
use media_base_s1::sample_format::{is_planar, SampleFormat as MediaSampleFormat};
use media_base_s2::audio_codecs::{AudioCodec, AudioCodecProfile};
use media_base_s2::video_spatial_format::{VideoProjectionType, VideoSpatialFormat};
use media_base_s2::video_transformation::{VideoRotation, NO_TRANSFORMATION};
use media_base_s3::audio_buffer::AudioBuffer as MediaAudioBuffer;
use media_base_s3::encryption_pattern::EncryptionPattern as MediaEncryptionPattern;
use media_base_s3::video_aspect_ratio::VideoAspectRatio;
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::video_decoder_config::AlphaMode;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrContentLightLevelInformation;
use chromium_mojom::ui::gfx::geometry::mojom::geometry::{Rect as MojomRect, Size as MojomSize};

/// Fake struct traits. See the module documentation.
struct FakeTraits;

/// Returns the entry of `supported` whose value is `value`, or `None`.
fn find_supported<T: Copy>(supported: &[T], value: i32, to_value: fn(T) -> i32) -> Option<T> {
    supported
        .iter()
        .copied()
        .find(|candidate| to_value(*candidate) == value)
}

fn rotation_to_mojom(rotation: VideoRotation) -> mojom::VideoRotation {
    match rotation {
        VideoRotation::Rotate0 => mojom::VideoRotation::kVideoRotation0,
        VideoRotation::Rotate90 => mojom::VideoRotation::kVideoRotation90,
        VideoRotation::Rotate180 => mojom::VideoRotation::kVideoRotation180,
        VideoRotation::Rotate270 => mojom::VideoRotation::kVideoRotation270,
    }
}

fn rotation_from_mojom(rotation: mojom::VideoRotation) -> VideoRotation {
    match rotation {
        mojom::VideoRotation::kVideoRotation0 => VideoRotation::Rotate0,
        mojom::VideoRotation::kVideoRotation90 => VideoRotation::Rotate90,
        mojom::VideoRotation::kVideoRotation180 => VideoRotation::Rotate180,
        mojom::VideoRotation::kVideoRotation270 => VideoRotation::Rotate270,
    }
}

fn projection_to_mojom(projection: VideoProjectionType) -> mojom::VideoProjectionType {
    match projection {
        VideoProjectionType::None => mojom::VideoProjectionType::kNone,
        VideoProjectionType::Equirect180 => mojom::VideoProjectionType::kEquirect180,
        VideoProjectionType::Equirect360 => mojom::VideoProjectionType::kEquirect360,
    }
}

fn projection_from_mojom(projection: mojom::VideoProjectionType) -> VideoProjectionType {
    match projection {
        mojom::VideoProjectionType::kNone => VideoProjectionType::None,
        mojom::VideoProjectionType::kEquirect180 => VideoProjectionType::Equirect180,
        mojom::VideoProjectionType::kEquirect360 => VideoProjectionType::Equirect360,
    }
}

fn stereo_to_mojom(
    mode: media_base_s2::video_spatial_format::VideoStereoMode,
) -> mojom::VideoStereoMode {
    use media_base_s2::video_spatial_format::VideoStereoMode as Media;
    match mode {
        Media::Mono => mojom::VideoStereoMode::kMono,
        Media::SideBySideLeftFirst => mojom::VideoStereoMode::kSideBySideLeftFirst,
        Media::TopBottomLeftFirst => mojom::VideoStereoMode::kTopBottomLeftFirst,
    }
}

fn stereo_from_mojom(
    mode: mojom::VideoStereoMode,
) -> media_base_s2::video_spatial_format::VideoStereoMode {
    use media_base_s2::video_spatial_format::VideoStereoMode as Media;
    match mode {
        mojom::VideoStereoMode::kMono => Media::Mono,
        mojom::VideoStereoMode::kSideBySideLeftFirst => Media::SideBySideLeftFirst,
        mojom::VideoStereoMode::kTopBottomLeftFirst => Media::TopBottomLeftFirst,
    }
}

fn audio_config_to_mojom(input: &AudioDecoderConfig) -> mojom::AudioDecoderConfig {
    mojom::AudioDecoderConfig {
        codec: mojom::AudioCodec(input.codec() as i32),
        sample_format: mojom::SampleFormat(input.sample_format() as i32),
        channel_layout_config: channel_layout_config_to_mojom(&input.channel_layout_config()),
        samples_per_second: input.samples_per_second(),
        extra_data: input.extra_data().to_vec(),
        encryption_scheme: encryption_scheme_to_mojom(input.encryption_scheme()),
        seek_preroll: input.seek_preroll(),
        codec_delay: input.codec_delay(),
        profile: mojom::AudioCodecProfile(input.profile() as i32),
        target_output_channel_layout: channel_layout_config_to_mojom(
            input.target_output_channel_layout(),
        ),
        target_output_sample_format: mojom::SampleFormat(input.target_output_sample_format() as i32),
        should_discard_decoder_delay: input.should_discard_decoder_delay(),
    }
}

/// The fake maps the codec and the profile that the tests use. A value that is
/// not listed gives `None`.
fn audio_config_from_mojom(input: &mojom::AudioDecoderConfig) -> Option<AudioDecoderConfig> {
    let codec = find_supported(&[AudioCodec::Vorbis], input.codec.0, |c| c as i32)?;
    let profile = find_supported(&[AudioCodecProfile::Unknown], input.profile.0, |p| p as i32)?;
    let sample_format = sample_format_from_i32(input.sample_format.0)?;
    let target_sample_format = sample_format_from_i32(input.target_output_sample_format.0)?;
    let channel_layout_config = channel_layout_config_from_mojom(&input.channel_layout_config)?;
    let target_channel_layout =
        channel_layout_config_from_mojom(&input.target_output_channel_layout)?;
    let mut config = AudioDecoderConfig::default();
    config.initialize(
        codec,
        sample_format,
        channel_layout_config,
        input.samples_per_second,
        &input.extra_data,
        encryption_scheme_from_mojom(input.encryption_scheme),
        input.seek_preroll,
        input.codec_delay,
    );
    config.set_profile(profile);
    config.set_target_output_channel_layout(target_channel_layout);
    config.set_target_output_sample_format(target_sample_format);
    if !input.should_discard_decoder_delay {
        config.disable_discard_decoder_delay();
    }
    Some(config)
}

fn size_to_mojom(size: Size) -> MojomSize {
    MojomSize {
        width: size.width(),
        height: size.height(),
    }
}

fn rect_to_mojom(rect: Rect) -> MojomRect {
    MojomRect {
        x: rect.x(),
        y: rect.y(),
        width: rect.width(),
        height: rect.height(),
    }
}

fn video_config_to_mojom(
    input: &VideoDecoderConfig,
    traits: &dyn MojomTypeTraits,
) -> mojom::VideoDecoderConfig {
    let transformation = input.video_transformation();
    let color_space = input.color_space_info();
    mojom::VideoDecoderConfig {
        codec: mojom::VideoCodec(input.codec() as i32),
        profile: mojom::VideoCodecProfile(input.profile() as i32),
        level: input.level(),
        has_alpha: input.alpha_mode() == AlphaMode::HasAlpha,
        transformation: mojom::VideoTransformation {
            rotation: rotation_to_mojom(transformation.rotation),
            mirrored: transformation.mirrored,
        },
        coded_size: size_to_mojom(input.coded_size()),
        visible_rect: rect_to_mojom(input.visible_rect()),
        natural_size: size_to_mojom(input.natural_size()),
        aspect_ratio: aspect_ratio_to_mojom(
            input.aspect_ratio(),
            &input.visible_rect(),
            &input.natural_size(),
        ),
        extra_data: input.extra_data().to_vec(),
        encryption_scheme: encryption_scheme_to_mojom(input.encryption_scheme()),
        color_space_info: mojom::VideoColorSpace {
            primaries: mojom::VideoColorSpace_PrimaryID(color_space.primaries() as i32),
            transfer: mojom::VideoColorSpace_TransferID(color_space.transfer() as i32),
            matrix: mojom::VideoColorSpace_MatrixID(color_space.matrix() as i32),
            range: ui_gfx_s6::color_space_mojom_traits::range_id_to_mojom(color_space.range()),
        },
        hdr_metadata: traits.hdr_metadata_to_mojom(input.hdr_metadata()),
        spatial_format: mojom::VideoSpatialFormat {
            projection_type: projection_to_mojom(input.spatial_format().projection_type),
            stereo_mode: stereo_to_mojom(input.spatial_format().stereo_mode),
        },
    }
}

/// The fake does not encode the aspect ratio itself, because `VideoAspectRatio`
/// has no accessor for its kind and its value in this crate. The ratio of a
/// config is always the one `VideoAspectRatio::from_natural_size` gives for its
/// visible rect and natural size, so the fake sends only a marker value and
/// rebuilds the ratio from the sizes.
fn aspect_ratio_to_mojom(
    input: VideoAspectRatio,
    visible_rect: &Rect,
    natural_size: &Size,
) -> mojom::VideoAspectRatio {
    assert!(
        input == VideoAspectRatio::from_natural_size(visible_rect, natural_size),
        "the fake maps only the ratio of the natural size"
    );
    mojom::VideoAspectRatio {
        r#type: mojom::VideoAspectRatio_Type::kDisplay,
        value: 0.0,
    }
}

fn aspect_ratio_from_mojom(
    input: &mojom::VideoAspectRatio,
    visible_rect: &Rect,
    natural_size: &Size,
) -> Option<VideoAspectRatio> {
    if input.r#type != mojom::VideoAspectRatio_Type::kDisplay || input.value != 0.0 {
        return None;
    }
    Some(VideoAspectRatio::from_natural_size(
        visible_rect,
        natural_size,
    ))
}

fn video_config_from_mojom(
    input: &mojom::VideoDecoderConfig,
    traits: &dyn MojomTypeTraits,
) -> Option<VideoDecoderConfig> {
    let codec = find_supported(&[VideoCodec::AV1], input.codec.0, |c| c as i32)?;
    let profile = find_supported(&[VideoCodecProfile::Av1ProfileMain], input.profile.0, |p| {
        p as i32
    })?;
    let alpha_mode = if input.has_alpha {
        AlphaMode::HasAlpha
    } else {
        AlphaMode::IsOpaque
    };
    let transformation = media_base_s2::video_transformation::VideoTransformation::new(
        rotation_from_mojom(input.transformation.rotation),
        input.transformation.mirrored,
    );
    let color_space = VideoColorSpace::from_ints(
        input.color_space_info.primaries.0,
        input.color_space_info.transfer.0,
        input.color_space_info.matrix.0,
        ui_gfx_s6::color_space_mojom_traits::range_id_from_mojom(input.color_space_info.range),
    );
    let mut config = VideoDecoderConfig::new(
        codec,
        profile,
        alpha_mode,
        color_space,
        transformation,
        Size::new(input.coded_size.width, input.coded_size.height),
        Rect::from_xywh(
            input.visible_rect.x,
            input.visible_rect.y,
            input.visible_rect.width,
            input.visible_rect.height,
        ),
        Size::new(input.natural_size.width, input.natural_size.height),
        &input.extra_data,
        encryption_scheme_from_mojom(input.encryption_scheme),
    );
    config.set_level(input.level);
    config.set_aspect_ratio(aspect_ratio_from_mojom(
        &input.aspect_ratio,
        &config.visible_rect(),
        &config.natural_size(),
    )?);
    config.set_hdr_metadata(traits.hdr_metadata_from_mojom(&input.hdr_metadata)?);
    config.set_spatial_format(VideoSpatialFormat {
        projection_type: projection_from_mojom(input.spatial_format.projection_type),
        stereo_mode: stereo_from_mojom(input.spatial_format.stereo_mode),
    });
    Some(config)
}

impl MojomTypeTraits for FakeTraits {
    fn audio_decoder_config_to_mojom(
        &self,
        input: &AudioDecoderConfig,
    ) -> mojom::AudioDecoderConfig {
        audio_config_to_mojom(input)
    }

    fn audio_decoder_config_from_mojom(
        &self,
        input: &mojom::AudioDecoderConfig,
    ) -> Option<AudioDecoderConfig> {
        audio_config_from_mojom(input)
    }

    fn video_decoder_config_to_mojom(
        &self,
        input: &VideoDecoderConfig,
    ) -> mojom::VideoDecoderConfig {
        video_config_to_mojom(input, self)
    }

    fn video_decoder_config_from_mojom(
        &self,
        input: &mojom::VideoDecoderConfig,
    ) -> Option<VideoDecoderConfig> {
        video_config_from_mojom(input, self)
    }

    fn hdr_metadata_to_mojom(&self, input: &HdrMetadata) -> MojomHdrMetadata {
        MojomHdrMetadata {
            mdcv: input.get_mdcv().cloned(),
            clli: input.get_clli().cloned(),
            agtm: input.get_agtm().cloned(),
        }
    }

    fn hdr_metadata_from_mojom(&self, input: &MojomHdrMetadata) -> Option<HdrMetadata> {
        let mut hdr_metadata = HdrMetadata::default();
        if let Some(mdcv) = &input.mdcv {
            hdr_metadata.set_mdcv(mdcv.clone());
        }
        if let Some(clli) = &input.clli {
            hdr_metadata.set_clli(clli.clone());
        }
        if let Some(agtm) = &input.agtm {
            hdr_metadata.set_agtm(agtm.clone());
        }
        Some(hdr_metadata)
    }
}

/// `TestAudioConfig::Normal()`.
fn test_audio_config() -> AudioDecoderConfig {
    AudioDecoderConfig::new(
        AudioCodec::Vorbis,
        MediaSampleFormat::PlanarF32,
        ChannelLayoutConfig::stereo(),
        44100,
        &[],
        EncryptionScheme::Unencrypted,
    )
}

/// `TestVideoConfig::Normal()`: an AV1 config of 320 by 240, unencrypted.
fn test_video_config() -> VideoDecoderConfig {
    VideoDecoderConfig::new(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfileMain,
        AlphaMode::IsOpaque,
        VideoColorSpace::jpeg(),
        NO_TRANSFORMATION,
        Size::new(320, 240),
        Rect::from_xywh(0, 0, 320, 240),
        Size::new(320, 240),
        &[],
        EncryptionScheme::Unencrypted,
    )
}

fn compare_bytes(original: &[u8], result: &[u8]) {
    assert!(!original.is_empty());
    assert_eq!(original, result);
}

fn compare_audio_buffers(
    sample_format: MediaSampleFormat,
    original: &MediaAudioBuffer,
    result: &MediaAudioBuffer,
) {
    assert_eq!(original.frame_count(), result.frame_count());
    assert_eq!(original.timestamp(), result.timestamp());
    assert_eq!(original.duration(), result.duration());
    assert_eq!(original.sample_rate(), result.sample_rate());
    assert_eq!(original.channel_count(), result.channel_count());
    assert_eq!(original.channel_layout(), result.channel_layout());
    assert_eq!(original.end_of_stream(), result.end_of_stream());

    if is_bitstream(sample_format) {
        compare_bytes(original.bitstream_data(), result.bitstream_data());
        return;
    }

    // Compare bytes in buffer.
    let bytes_per_channel = original.frame_count() as usize
        * sample_format_to_bytes_per_channel(sample_format) as usize;
    if is_planar(sample_format) {
        for i in 0..original.channel_count() as usize {
            compare_bytes(
                &original.planar_channel(i)[..bytes_per_channel],
                &result.planar_channel(i)[..bytes_per_channel],
            );
        }
        return;
    }

    assert!(is_interleaved(sample_format));
    let interleaved_bytes = bytes_per_channel * original.channel_count() as usize;
    compare_bytes(
        &original.interleaved_data()[..interleaved_bytes],
        &result.interleaved_data()[..interleaved_bytes],
    );
}

/// `MakeAudioBuffer<T>`: `value(channel, frame)` gives each sample.
fn make_buffer<T: media_base_s1::audio_bus::SampleValue + 'static>(
    sample_format: MediaSampleFormat,
    channel_layout: ChannelLayout,
    channel_count: i32,
    sample_rate: i32,
    frames: i32,
    timestamp: TimeDelta,
    value: impl Fn(usize, usize) -> T,
) -> MediaAudioBuffer {
    let mut buffer = MediaAudioBuffer::create_buffer(
        media_base_s3::audio_buffer::AudioBufferSpec {
            sample_format,
            channel_layout,
            channel_count,
            sample_rate,
            frame_count: frames,
        },
        None,
    );
    buffer.set_timestamp(timestamp);
    let channels = channel_count as usize;
    let count = frames as usize;
    if is_planar(sample_format) {
        for ch in 0..channels {
            let samples: Vec<T> = (0..count).map(|i| value(ch, i)).collect();
            buffer.update_planar_channel_cast::<T>(ch, &samples);
        }
    } else {
        let samples: Vec<T> = (0..count * channels)
            .map(|k| value(k % channels, k / channels))
            .collect();
        buffer.update_interleaved_cast::<T>(&samples);
    }
    buffer
}

/// The values of `MakeAudioBuffer<uint8_t>`, with the C++ wrap-around.
fn u8_value(start: i64, increment: i64, frames: usize) -> impl Fn(usize, usize) -> u8 {
    move |ch, i| (start + (ch * frames) as i64 * increment + i as i64 * increment) as u8
}

/// The values of `MakeAudioBuffer<float>`: each integer value divided by 65535.
fn float_value(start: f32, increment: f32, frames: usize) -> impl Fn(usize, usize) -> f32 {
    move |ch, i| {
        let v = start + (ch * frames) as f32 * increment;
        (v + i as f32 * increment) / 65535.0
    }
}

#[test]
fn convert_decoder_buffer_normal() {
    // The C++ array includes its terminating NUL, so the size is 13.
    const DATA: &[u8] = b"hello, world\0";
    const ALPHA_DATA: &[u8] = b"sideshow bob";
    const SPATIAL_LAYERS: [u32; 3] = [36, 24, 36];
    const SECURE_HANDLE: u64 = 42;

    // Original.
    let mut buffer = DecoderBuffer::copy_from(DATA);
    buffer.set_timestamp(TimeDelta::from_millis(123));
    buffer.set_duration(TimeDelta::from_millis(456));
    buffer.set_discard_padding((TimeDelta::from_millis(5), TimeDelta::from_millis(6)));
    {
        let side_data = buffer.writable_side_data();
        side_data.alpha_data = ALPHA_DATA.to_vec();
        side_data.spatial_layers = SPATIAL_LAYERS.to_vec();
        side_data.secure_handle = SECURE_HANDLE;
    }

    // Convert from and back.
    let ptr = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("size fits");
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");

    // Compare.
    // Note: We intentionally do not serialize the data section of the
    // DecoderBuffer; no need to check the data here.
    assert_eq!(DATA.len(), result.size());
    let result_side = result.side_data().expect("side data");
    assert!(buffer.side_data().expect("side data").matches(result_side));
    assert_eq!(buffer.timestamp(), result.timestamp());
    assert_eq!(buffer.duration(), result.duration());
    assert_eq!(buffer.is_key_frame(), result.is_key_frame());
    assert_eq!(buffer.discard_padding(), result.discard_padding());

    // Both |buffer| and |result| are not encrypted.
    assert!(buffer.decrypt_config().is_none());
    assert!(result.decrypt_config().is_none());
}

#[test]
fn convert_decoder_buffer_hdr_metadata() {
    const DATA: &[u8] = b"hello, world\0";
    let mut buffer = DecoderBuffer::copy_from(DATA);

    let mut hdr_metadata = HdrMetadata::default();
    hdr_metadata.set_clli(SkHdrContentLightLevelInformation {
        max_cll: 1000.0,
        max_fall: 400.0,
    });
    buffer.writable_side_data().hdr_metadata = hdr_metadata;

    // 1. Test TypeConverter (Round-trip)
    let ptr = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("size fits");
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");
    assert_eq!(
        buffer.side_data().expect("side data").hdr_metadata,
        result.side_data().expect("side data").hdr_metadata
    );

    // 2. Test ValidateAndConvertMojoDecoderBuffer (Used in OOPVD)
    let ptr2 = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("size fits");
    let result2 = validate_and_convert_mojo_decoder_buffer(Some(ptr2), &FakeTraits).expect("valid");
    assert_eq!(
        buffer.side_data().expect("side data").hdr_metadata,
        result2.side_data().expect("side data").hdr_metadata
    );
}

// Durations arrive from another process and must be validated before they
// reach DecoderBuffer::set_duration().
#[test]
fn convert_decoder_buffer_invalid_duration() {
    for duration in [TimeDelta::from_micros(-1), INFINITE_DURATION] {
        let data = mojom::DataDecoderBuffer {
            duration,
            ..Default::default()
        };
        let ptr = mojom::DecoderBuffer::Data(data);
        assert!(decoder_buffer_from_mojom(&ptr, &FakeTraits).is_none());
    }
}

#[test]
fn convert_decoder_buffer_unknown_duration() {
    let data = mojom::DataDecoderBuffer {
        duration: NO_TIMESTAMP,
        ..Default::default()
    };
    let ptr = mojom::DecoderBuffer::Data(data);
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");
    assert_eq!(NO_TIMESTAMP, result.duration());
}

// Makes sure invalid `front_discard` / `back_discard` values arriving from
// another process are rejected by both the Mojo `TypeConverter` and
// `ValidateAndConvertMojoDecoderBuffer()`.
#[test]
fn convert_decoder_buffer_invalid_discard_padding() {
    let negative_discard = TimeDelta::from_micros(-1);
    let positive_back_discard = TimeDelta::from_micros(1);
    let invalid_cases = [
        (negative_discard, TimeDelta::ZERO),
        (NO_TIMESTAMP, TimeDelta::ZERO),
        (TimeDelta::ZERO, negative_discard),
        (TimeDelta::ZERO, NO_TIMESTAMP),
        (TimeDelta::ZERO, INFINITE_DURATION),
        (INFINITE_DURATION, positive_back_discard),
        (INFINITE_DURATION, INFINITE_DURATION),
    ];

    for (front_discard, back_discard) in invalid_cases {
        let side_data = mojom::DecoderBufferSideData {
            front_discard,
            back_discard,
            ..Default::default()
        };
        assert!(side_data_from_mojom(&side_data, &FakeTraits).is_none());

        let data = mojom::DataDecoderBuffer {
            side_data: Some(side_data),
            ..Default::default()
        };
        let ptr = mojom::DecoderBuffer::Data(data);
        assert!(decoder_buffer_from_mojom(&ptr, &FakeTraits).is_none());
        assert!(validate_and_convert_mojo_decoder_buffer(Some(ptr), &FakeTraits).is_none());
    }
}

#[test]
fn convert_decoder_buffer_valid_discard_padding() {
    let front_discard = TimeDelta::from_millis(5);
    let back_discard = TimeDelta::from_millis(6);
    let valid_cases = [
        (TimeDelta::ZERO, TimeDelta::ZERO),
        (front_discard, TimeDelta::ZERO),
        (TimeDelta::ZERO, back_discard),
        (front_discard, back_discard),
        (INFINITE_DURATION, TimeDelta::ZERO),
    ];

    for expected_padding in valid_cases {
        let data = mojom::DataDecoderBuffer {
            side_data: Some(mojom::DecoderBufferSideData {
                front_discard: expected_padding.0,
                back_discard: expected_padding.1,
                ..Default::default()
            }),
            ..Default::default()
        };
        let ptr = mojom::DecoderBuffer::Data(data);

        let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");
        assert_eq!(Some(expected_padding), result.discard_padding());

        let validated =
            validate_and_convert_mojo_decoder_buffer(Some(ptr), &FakeTraits).expect("valid");
        assert_eq!(Some(expected_padding), validated.discard_padding());
    }
}

#[test]
fn convert_decoder_buffer_eos() {
    // Original.
    let buffer = DecoderBuffer::create_eos_buffer(None);

    // Convert from and back.
    let ptr = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("valid");
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");

    // Compare.
    assert!(result.end_of_stream());
}

#[test]
fn convert_decoder_buffer_eos_audio_next_config() {
    // Original.
    let buffer = DecoderBuffer::create_eos_buffer(Some(ConfigVariant::Audio(test_audio_config())));

    // Convert from and back.
    let ptr = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("valid");
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");

    // Compare.
    assert!(result.end_of_stream());
    match result.next_config() {
        Some(ConfigVariant::Audio(audio)) => assert!(audio.matches(&test_audio_config())),
        _ => panic!("expected an audio next config"),
    }
}

#[test]
fn convert_decoder_buffer_eos_video_next_config() {
    // Original.
    let buffer =
        DecoderBuffer::create_eos_buffer(Some(ConfigVariant::Video(Box::new(test_video_config()))));

    // Convert from and back.
    let ptr = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("valid");
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");

    // Compare.
    assert!(result.end_of_stream());
    match result.next_config() {
        Some(ConfigVariant::Video(video)) => assert!(video.matches(&test_video_config())),
        _ => panic!("expected a video next config"),
    }
}

#[test]
fn convert_decoder_buffer_key_frame() {
    // The C++ array includes its terminating NUL, so the size is 13.
    const DATA: &[u8] = b"hello, world\0";

    // Original.
    let mut buffer = DecoderBuffer::copy_from(DATA);
    buffer.set_is_key_frame(true);
    assert!(buffer.is_key_frame());

    // Convert from and back.
    let ptr = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("valid");
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");

    // Compare.
    assert_eq!(DATA.len(), result.size());
    assert!(result.is_key_frame());
}

#[test]
fn convert_decoder_buffer_cenc_encrypted_buffer() {
    // The C++ array includes its terminating NUL, so the size is 13.
    const DATA: &[u8] = b"hello, world\0";
    const KEY_ID: &[u8] = b"00112233445566778899aabbccddeeff";
    const IV: &[u8] = b"0123456789abcdef";

    let subsamples = [SubsampleEntry::new(5, 8)];

    // Original.
    let mut buffer = DecoderBuffer::copy_from(DATA);
    buffer.set_decrypt_config(Some(Box::new(DecryptConfig::create_cenc_config(
        KEY_ID,
        IV,
        &subsamples,
    ))));

    // Convert from and back.
    let ptr = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("valid");
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");

    // Compare.
    assert_eq!(DATA.len(), result.size());
    assert!(buffer
        .decrypt_config()
        .expect("decrypt config")
        .matches(result.decrypt_config().expect("decrypt config")));

    // Test without DecryptConfig. This is used for clear buffer in an
    // encrypted stream.
    buffer.set_decrypt_config(None);
    assert!(buffer.decrypt_config().is_none());
    let ptr = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("valid");
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");
    assert!(result.decrypt_config().is_none());
}

#[test]
fn convert_decoder_buffer_cbcs_encrypted_buffer() {
    // The C++ array includes its terminating NUL, so the size is 13.
    const DATA: &[u8] = b"hello, world\0";
    const KEY_ID: &[u8] = b"00112233445566778899aabbccddeeff";
    const IV: &[u8] = b"0123456789abcdef";

    let subsamples = [SubsampleEntry::new(5, 8)];
    let pattern = MediaEncryptionPattern::create(1, 2);

    // Original.
    let mut buffer = DecoderBuffer::copy_from(DATA);
    buffer.set_decrypt_config(Some(Box::new(DecryptConfig::create_cbcs_config(
        KEY_ID,
        IV,
        &subsamples,
        pattern,
    ))));

    // Convert from and back.
    let ptr = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("valid");
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");

    // Compare.
    assert_eq!(DATA.len(), result.size());
    assert!(buffer
        .decrypt_config()
        .expect("decrypt config")
        .matches(result.decrypt_config().expect("decrypt config")));

    // Test without DecryptConfig. This is used for clear buffer in an
    // encrypted stream.
    buffer.set_decrypt_config(None);
    assert!(buffer.decrypt_config().is_none());
    let ptr = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("valid");
    let result = decoder_buffer_from_mojom(&ptr, &FakeTraits).expect("valid");
    assert!(result.decrypt_config().is_none());
}

#[test]
fn convert_audio_buffer_eos() {
    // Original.
    let buffer = MediaAudioBuffer::create_eos_buffer();

    // Convert to mojom and verify we took the EOS early return (`timestamp`
    // stays zero rather than `kNoTimestamp`).
    let ptr = audio_buffer_to_mojom(&buffer);
    assert!(ptr.end_of_stream);
    assert_eq!(ptr.timestamp, TimeDelta::ZERO);

    // The C++ test then serializes the mojom value with the Mojo wire format
    // and reads it back. That encoder is generated by the mojom compiler, and
    // it is not in the source tree, so that step is not ported.
    let result = audio_buffer_from_mojom(&ptr).expect("valid");
    assert!(result.end_of_stream());
}

#[test]
fn convert_audio_buffer_mono() {
    // Original.
    let channel_layout = ChannelLayout::Mono;
    let sample_rate = 48000;
    let buffer = make_buffer::<u8>(
        MediaSampleFormat::U8,
        channel_layout,
        channel_layout_to_channel_count(channel_layout),
        sample_rate,
        480,
        TimeDelta::ZERO,
        u8_value(1, 1, 480),
    );

    // Convert to and back.
    let ptr = audio_buffer_to_mojom(&buffer);
    let result = audio_buffer_from_mojom(&ptr).expect("valid");

    // Compare.
    compare_audio_buffers(MediaSampleFormat::U8, &buffer, &result);
}

#[test]
fn convert_audio_buffer_float() {
    // Original.
    let channel_layout = ChannelLayout::FourZero;
    let sample_rate = 48000;
    let start_time = TimeDelta::from_secs(1000);
    let buffer = make_buffer::<f32>(
        MediaSampleFormat::PlanarF32,
        channel_layout,
        channel_layout_to_channel_count(channel_layout),
        sample_rate,
        sample_rate / 10,
        start_time,
        float_value(0.0, 1.0, (sample_rate / 10) as usize),
    );

    // Convert to and back.
    let ptr = audio_buffer_to_mojom(&buffer);
    let result = audio_buffer_from_mojom(&ptr).expect("valid");

    // Compare.
    compare_audio_buffers(MediaSampleFormat::PlanarF32, &buffer, &result);
}

#[test]
fn convert_audio_buffer_planar_with_channel_padding() {
    const FRAME_COUNT: i32 = 3;
    const DEFAULT_CHANNEL_COUNT: i32 = 2;
    const DEFAULT_SAMPLE_RATE: i32 = 48000;
    let payload_size = DEFAULT_CHANNEL_COUNT as usize
        * FRAME_COUNT as usize
        * sample_format_to_bytes_per_channel(MediaSampleFormat::PlanarF32) as usize;
    let start_time = TimeDelta::from_secs(1000);
    let buffer = make_buffer::<f32>(
        MediaSampleFormat::PlanarF32,
        ChannelLayout::Stereo,
        DEFAULT_CHANNEL_COUNT,
        DEFAULT_SAMPLE_RATE,
        FRAME_COUNT,
        start_time,
        float_value(0.0, 1.0, FRAME_COUNT as usize),
    );

    let ptr = audio_buffer_to_mojom(&buffer);

    // Planar channels are serialized compactly without inter-channel alignment
    // padding.
    assert_eq!(ptr.data.len(), payload_size);

    let result = audio_buffer_from_mojom(&ptr).expect("valid");
    compare_audio_buffers(MediaSampleFormat::PlanarF32, &buffer, &result);
}

#[test]
fn convert_audio_buffer_trimmed() {
    // Trimming an AudioBuffer reduces its frame count, but its underlying memory
    // allocation might remain larger. The serialization process must only copy
    // the valid, trimmed data.
    const FRAMES: i32 = 100;
    const TRIM_FRAMES: i32 = 20;
    const DEFAULT_CHANNEL_COUNT: i32 = 2;
    let mut buffer = make_buffer::<f32>(
        MediaSampleFormat::PlanarF32,
        ChannelLayout::Stereo,
        DEFAULT_CHANNEL_COUNT,
        48000,
        FRAMES,
        TimeDelta::ZERO,
        float_value(0.0, 1.0, FRAMES as usize),
    );
    buffer.trim_end(TRIM_FRAMES);

    let ptr = audio_buffer_to_mojom(&buffer);
    assert_eq!(ptr.frame_count, buffer.frame_count());
    assert_eq!(
        ptr.data.len(),
        DEFAULT_CHANNEL_COUNT as usize * buffer.frame_count() as usize * size_of::<f32>()
    );

    let result = audio_buffer_from_mojom(&ptr).expect("valid");
    compare_audio_buffers(MediaSampleFormat::PlanarF32, &buffer, &result);
}

#[test]
fn convert_audio_buffer_bitstream() {
    const FRAME_COUNT: i32 = 100;
    const FAKE_BITSTREAM_DATA: [u8; 6] = [0x0b, 0x77, 0x01, 0x02, 0x03, 0x04];

    let buffer = MediaAudioBuffer::copy_bitstream_from(
        media_base_s3::audio_buffer::AudioBufferSpec {
            sample_format: MediaSampleFormat::Ac3,
            channel_layout: ChannelLayout::Stereo,
            channel_count: 2,
            sample_rate: 48000,
            frame_count: FRAME_COUNT,
        },
        &FAKE_BITSTREAM_DATA,
        TimeDelta::from_secs(1),
        None,
    );

    let ptr = audio_buffer_to_mojom(&buffer);
    assert_eq!(ptr.data.as_slice(), &FAKE_BITSTREAM_DATA[..]);

    let result = audio_buffer_from_mojom(&ptr).expect("valid");
    compare_audio_buffers(MediaSampleFormat::Ac3, &buffer, &result);
}

#[test]
fn convert_audio_buffer_discrete() {
    // Original.
    const CHANNEL_COUNT: i32 = 12;
    const SAMPLE_RATE: i32 = 48000;
    let start_time = TimeDelta::from_secs(1000);
    let buffer = make_buffer::<f32>(
        MediaSampleFormat::PlanarF32,
        ChannelLayout::Discrete,
        CHANNEL_COUNT,
        SAMPLE_RATE,
        SAMPLE_RATE / 10,
        start_time,
        float_value(0.0, 1.0, (SAMPLE_RATE / 10) as usize),
    );

    // Convert to and back.
    let ptr = audio_buffer_to_mojom(&buffer);
    let result = audio_buffer_from_mojom(&ptr).expect("valid");

    // Compare.
    compare_audio_buffers(MediaSampleFormat::PlanarF32, &buffer, &result);
}

// This test ensures that a `mojom::DecoderBuffer` with maliciously oversized
// subsamples is correctly rejected during conversion to a C++ `DecoderBuffer`,
// resulting in a `nullptr` return.
#[test]
fn reject_oob_subsample() {
    const DATA_SIZE: usize = 100;
    let mut buffer = DecoderBuffer::new(DATA_SIZE);

    // Set a malicious DecryptConfig with subsamples larger than data size.
    let subsamples = [SubsampleEntry::new(50, 500)];
    buffer.set_decrypt_config(Some(Box::new(DecryptConfig::create_cenc_config(
        b"key_id",
        b"0123456789abcdef",
        &subsamples,
    ))));

    // Convert to Mojom, then back to DecoderBuffer.
    let mojo_buffer = decoder_buffer_to_mojom(&buffer, &FakeTraits).expect("valid");
    assert!(decoder_buffer_from_mojom(&mojo_buffer, &FakeTraits).is_none());
}

#[test]
fn convert_decrypt_config_rejects_unbounded_subsamples() {
    let mojo_decrypt_config = mojom::DecryptConfig {
        key_id: b"key_id".to_vec(),
        iv: b"0123456789abcdef".to_vec(),
        encryption_scheme: mojom::EncryptionScheme::kCenc,
        subsamples: vec![mojom::SubsampleEntry::default(); MAX_SUBSAMPLES_PER_BUFFER as usize + 1],
        ..Default::default()
    };

    assert!(decrypt_config_from_mojom(&mojo_decrypt_config).is_none());
    assert!(validate_and_convert_mojo_decrypt_config(mojo_decrypt_config).is_none());
}

#[test]
fn convert_audio_buffer_bitstream_empty_data() {
    let ptr = mojom::AudioBuffer {
        sample_format: mojom::SampleFormat(MediaSampleFormat::Ac3 as i32),
        channel_layout_config: MojomChannelLayoutConfig::PredefinedLayout(
            MojomChannelLayout::kStereo,
        ),
        sample_rate: 48000,
        frame_count: 100,
        end_of_stream: false,
        timestamp: TimeDelta::ZERO,
        // Explicitly provide empty data for a bitstream buffer.
        data: Vec::new(),
    };

    // Bitstream buffers with empty data should be replaced with EOS.
    let result = audio_buffer_from_mojom(&ptr).expect("valid");
    assert!(result.end_of_stream());
}
