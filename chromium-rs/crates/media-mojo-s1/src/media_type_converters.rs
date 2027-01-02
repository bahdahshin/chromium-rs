// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/common/media_type_converters.h` and `.cc`.
//!
//! The C++ file holds the `mojo::TypeConverter` specializations between the
//! media types (`DecryptConfig`, `DecoderBufferSideData`, `DecoderBuffer`,
//! `AudioBuffer`) and their mojom structs. In Rust each conversion is a function
//! pair, `*_to_mojom` and `*_from_mojom`.
//!
//! The C++ `Convert` functions that return `nullptr` return `None` here. The
//! `scoped_refptr` results are `Rc`s.
//!
//! The conversions of two types are not in this crate. The struct traits of
//! `AudioDecoderConfig`, `VideoDecoderConfig` and `gfx::HDRMetadata` are in
//! `media_types_mojom_traits` and `hdr_metadata_mojom_traits`, which no crate
//! of the tree ports. They are taken as the trait [`MojomTypeTraits`], which the
//! caller supplies. The functions that need them take `&dyn MojomTypeTraits`.
//!
//! The channel layout conversions are the union and enum traits of
//! `channel_layout_mojom_traits`. They are written here, from the same table as
//! the `audio_parameters_mojom_traits` of `services-network-s18`.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::NativeValue;
use chromium_mojom::media::mojo::mojom::channel_layout::{
    ChannelLayout as MojomChannelLayout, ChannelLayoutConfig as MojomChannelLayoutConfig,
};
use chromium_mojom::media::mojo::mojom::encryption_pattern::EncryptionPattern as MojomEncryptionPattern;
use chromium_mojom::media::mojo::mojom::media_types as mojom;
use chromium_mojom::ui::gfx::mojom::hdr_metadata::HDRMetadata as MojomHdrMetadata;
use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use media_base_s1::limits::{ABSOLUTE_MAX_CHANNELS, MAX_CHANNELS, MAX_SUBSAMPLES_PER_BUFFER};
use media_base_s1::sample_format::{
    is_bitstream, is_interleaved, sample_format_to_bytes_per_channel, SampleFormat,
};
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s3::audio_buffer::{AudioBuffer, AudioBufferSpec};
use media_base_s3::encryption_pattern::EncryptionPattern;
use media_base_s3::subsample_entry::SubsampleEntry;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::decoder_buffer_side_data::{ConfigVariant, DecoderBufferSideData};
use media_base_s5::decrypt_config::{DecryptConfig, DECRYPTION_KEY_SIZE};
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

/// The struct traits that no crate of the tree ports. The caller supplies them.
///
/// `audio_decoder_config_*` and `video_decoder_config_*` are the traits of
/// `media/mojo/mojom/audio_decoder_config_mojom_traits` and of the video
/// decoder config. A `*_from_mojom` that returns `None` refuses the value, as
/// the C++ `Read` does when it returns false.
pub trait MojomTypeTraits {
    /// `StructTraits<AudioDecoderConfigDataView, AudioDecoderConfig>::codec`
    /// and the other fields, written to a mojom `AudioDecoderConfig`.
    fn audio_decoder_config_to_mojom(
        &self,
        input: &AudioDecoderConfig,
    ) -> mojom::AudioDecoderConfig;
    /// `StructTraits<AudioDecoderConfigDataView, AudioDecoderConfig>::Read`.
    fn audio_decoder_config_from_mojom(
        &self,
        input: &mojom::AudioDecoderConfig,
    ) -> Option<AudioDecoderConfig>;
    /// The video config, written to a mojom `VideoDecoderConfig`.
    fn video_decoder_config_to_mojom(
        &self,
        input: &VideoDecoderConfig,
    ) -> mojom::VideoDecoderConfig;
    /// `StructTraits<VideoDecoderConfigDataView, VideoDecoderConfig>::Read`.
    fn video_decoder_config_from_mojom(
        &self,
        input: &mojom::VideoDecoderConfig,
    ) -> Option<VideoDecoderConfig>;
    /// `StructTraits<HDRMetadataDataView, gfx::HDRMetadata>`, to a mojom value.
    fn hdr_metadata_to_mojom(&self, input: &HdrMetadata) -> MojomHdrMetadata;
    /// `StructTraits<HDRMetadataDataView, gfx::HDRMetadata>::Read`.
    fn hdr_metadata_from_mojom(&self, input: &MojomHdrMetadata) -> Option<HdrMetadata>;
}

/// The sample formats of `media::SampleFormat`, in the order of their values.
/// The mojom `SampleFormat` holds the value, and it must be at most
/// `kMaxValue`, which is the last entry.
const SAMPLE_FORMATS: [SampleFormat; 17] = [
    SampleFormat::Unknown,
    SampleFormat::U8,
    SampleFormat::S16,
    SampleFormat::S32,
    SampleFormat::F32,
    SampleFormat::PlanarS16,
    SampleFormat::PlanarF32,
    SampleFormat::PlanarS32,
    SampleFormat::S24,
    SampleFormat::Ac3,
    SampleFormat::Eac3,
    SampleFormat::MpegHAudio,
    SampleFormat::PlanarU8,
    SampleFormat::Dts,
    SampleFormat::DtsxP2,
    SampleFormat::IecDts,
    SampleFormat::Dtse,
];

/// `static_cast<SampleFormat>(value)` for a value that is at most `kMaxValue`.
/// A negative value, or one above `kMaxValue`, is `None`.
fn sample_format_from_i32(value: i32) -> Option<SampleFormat> {
    usize::try_from(value)
        .ok()
        .and_then(|index| SAMPLE_FORMATS.get(index).copied())
}

/// The mojom `EncryptionScheme` of a media scheme.
fn encryption_scheme_to_mojom(scheme: EncryptionScheme) -> mojom::EncryptionScheme {
    match scheme {
        EncryptionScheme::Unencrypted => mojom::EncryptionScheme::kUnencrypted,
        EncryptionScheme::Cenc => mojom::EncryptionScheme::kCenc,
        EncryptionScheme::Cbcs => mojom::EncryptionScheme::kCbcs,
    }
}

/// The media `EncryptionScheme` of a mojom scheme. Every mojom value has one.
fn encryption_scheme_from_mojom(scheme: mojom::EncryptionScheme) -> EncryptionScheme {
    match scheme {
        mojom::EncryptionScheme::kUnencrypted => EncryptionScheme::Unencrypted,
        mojom::EncryptionScheme::kCenc => EncryptionScheme::Cenc,
        mojom::EncryptionScheme::kCbcs => EncryptionScheme::Cbcs,
    }
}

/// The subsamples of a mojom `DecryptConfig`, each a `media::SubsampleEntry`
/// stored in its native value. `None` if one of them is not a subsample entry.
fn subsamples_from_mojom(input: &[mojom::SubsampleEntry]) -> Option<Vec<SubsampleEntry>> {
    input
        .iter()
        .map(|subsample| subsample.native.get::<SubsampleEntry>().copied())
        .collect()
}

/// The encryption pattern of a mojom `DecryptConfig`. `Err` if it is not a
/// valid pattern, `Ok(None)` if there is none.
fn pattern_from_mojom(
    input: Option<&MojomEncryptionPattern>,
) -> Result<Option<EncryptionPattern>, ()> {
    match input {
        None => Ok(None),
        Some(pattern) => {
            EncryptionPattern::create(pattern.crypt_byte_block, pattern.skip_byte_block)
                .map(Some)
                .ok_or(())
        }
    }
}

/// The mojom `DecryptConfig` of a media `DecryptConfig`. Each subsample is kept
/// in a native value.
pub fn decrypt_config_to_mojom(input: &DecryptConfig) -> mojom::DecryptConfig {
    mojom::DecryptConfig {
        encryption_scheme: encryption_scheme_to_mojom(input.encryption_scheme()),
        key_id: input.key_id().to_vec(),
        iv: input.iv().to_vec(),
        subsamples: input
            .subsamples()
            .iter()
            .map(|subsample| mojom::SubsampleEntry {
                native: NativeValue::new(*subsample),
            })
            .collect(),
        encryption_pattern: input
            .encryption_pattern()
            .map(|pattern| MojomEncryptionPattern {
                crypt_byte_block: pattern.crypt_byte_block(),
                skip_byte_block: pattern.skip_byte_block(),
            }),
    }
}

/// `TypeConverter<std::unique_ptr<DecryptConfig>, DecryptConfigPtr>::Convert`.
///
/// The `DecryptConfig` constructor needs a non-empty key ID and an IV of
/// [`DECRYPTION_KEY_SIZE`] bytes. Both are checked here first, so that untrusted
/// input does not reach a panic: a key ID that is empty, or an IV of another
/// size, gives `None`.
pub fn decrypt_config_from_mojom(input: &mojom::DecryptConfig) -> Option<Box<DecryptConfig>> {
    let scheme = encryption_scheme_from_mojom(input.encryption_scheme);
    // Required invariants by the DecryptConfig constructor.
    if scheme == EncryptionScheme::Unencrypted {
        return None;
    }
    // Pattern not allowed for non-'cbcs' schemes.
    if scheme != EncryptionScheme::Cbcs && input.encryption_pattern.is_some() {
        return None;
    }
    // Enforce a hard upper bound on the number of subsamples to prevent
    // unbounded allocations or HAL vulnerabilities.
    if input.subsamples.len() > MAX_SUBSAMPLES_PER_BUFFER as usize {
        return None;
    }
    build_decrypt_config(input)
}

/// Shared by [`decrypt_config_from_mojom`] and the validation in
/// `validation_utils`: builds the config after the checks of the caller. The
/// checks that the constructor needs are made here, so it never panics.
pub(crate) fn build_decrypt_config(input: &mojom::DecryptConfig) -> Option<Box<DecryptConfig>> {
    let scheme = encryption_scheme_from_mojom(input.encryption_scheme);
    if scheme == EncryptionScheme::Unencrypted || input.key_id.is_empty() {
        return None;
    }
    if input.iv.len() != DECRYPTION_KEY_SIZE {
        return None;
    }
    let pattern = pattern_from_mojom(input.encryption_pattern.as_ref()).ok()?;
    if scheme != EncryptionScheme::Cbcs && pattern.is_some() {
        return None;
    }
    let subsamples = subsamples_from_mojom(&input.subsamples)?;
    Some(Box::new(DecryptConfig::new(
        scheme,
        &input.key_id,
        &input.iv,
        &subsamples,
        pattern,
    )))
}

/// `TypeConverter<DecoderBufferSideDataPtr, DecoderBufferSideData>::Convert`.
/// The `next_config` of the side data is not serialized: it is set only on end
/// of stream buffers.
pub fn side_data_to_mojom(
    input: &DecoderBufferSideData,
    traits: &dyn MojomTypeTraits,
) -> mojom::DecoderBufferSideData {
    mojom::DecoderBufferSideData {
        spatial_layers: input.spatial_layers.clone(),
        alpha_data: input.alpha_data.clone(),
        hdr_metadata: traits.hdr_metadata_to_mojom(&input.hdr_metadata),
        secure_handle: input.secure_handle,
        front_discard: input.discard_padding.0,
        back_discard: input.discard_padding.1,
    }
}

/// `TypeConverter<std::unique_ptr<DecoderBufferSideData>, DecoderBufferSideDataPtr>::Convert`
/// for a value that is present. The discard padding is checked: a negative
/// duration, an infinite back discard, or a non-zero back discard with an
/// infinite front discard is refused.
pub fn side_data_from_mojom(
    input: &mojom::DecoderBufferSideData,
    traits: &dyn MojomTypeTraits,
) -> Option<Box<DecoderBufferSideData>> {
    let front_discard = input.front_discard;
    let back_discard = input.back_discard;
    if front_discard < TimeDelta::ZERO
        || back_discard < TimeDelta::ZERO
        || back_discard == INFINITE_DURATION
        || (front_discard == INFINITE_DURATION && back_discard != TimeDelta::ZERO)
    {
        return None;
    }
    let hdr_metadata = traits.hdr_metadata_from_mojom(&input.hdr_metadata)?;
    let side_data = DecoderBufferSideData {
        spatial_layers: input.spatial_layers.clone(),
        alpha_data: input.alpha_data.clone(),
        hdr_metadata,
        secure_handle: input.secure_handle,
        discard_padding: (front_discard, back_discard),
        ..Default::default()
    };
    // The next config is set only on end of stream buffers.
    Some(Box::new(side_data))
}

/// `TypeConverter<DecoderBufferPtr, DecoderBuffer>::Convert`. The data section
/// is not serialized: it is sent by the clients on their own data pipe.
///
/// Returns `None` if the size does not fit in a `u32`, where the C++
/// `checked_cast` would stop the process.
pub fn decoder_buffer_to_mojom(
    input: &DecoderBuffer,
    traits: &dyn MojomTypeTraits,
) -> Option<mojom::DecoderBuffer> {
    if input.end_of_stream() {
        let next_config = input.next_config().map(|config| match config {
            ConfigVariant::Audio(audio) => mojom::DecoderBufferSideDataNextConfig::NextAudioConfig(
                traits.audio_decoder_config_to_mojom(&audio),
            ),
            ConfigVariant::Video(video) => mojom::DecoderBufferSideDataNextConfig::NextVideoConfig(
                traits.video_decoder_config_to_mojom(&video),
            ),
        });
        return Some(mojom::DecoderBuffer::Eos(mojom::EosDecoderBuffer {
            next_config,
        }));
    }

    let data_size = u32::try_from(input.size()).ok()?;
    let data_buffer = mojom::DataDecoderBuffer {
        timestamp: input.timestamp(),
        duration: input.duration(),
        is_key_frame: input.is_key_frame(),
        data_size,
        side_data: input
            .side_data()
            .map(|side_data| side_data_to_mojom(side_data, traits)),
        decrypt_config: input.decrypt_config().map(decrypt_config_to_mojom),
    };
    // The data section is not serialized here: clients send it on their own
    // data pipe. See http://crbug.com/432960
    Some(mojom::DecoderBuffer::Data(data_buffer))
}

/// The end of stream buffer of a mojom `EosDecoderBuffer`, with its next config
/// if there is one. `None` if the config is refused.
pub(crate) fn eos_buffer_from_mojom(
    input: &mojom::EosDecoderBuffer,
    traits: &dyn MojomTypeTraits,
) -> Option<Rc<DecoderBuffer>> {
    let next_config = match &input.next_config {
        None => None,
        Some(mojom::DecoderBufferSideDataNextConfig::NextAudioConfig(audio)) => {
            let config = traits.audio_decoder_config_from_mojom(audio)?;
            // The DecoderBuffer constructor checks that the config is valid.
            if !config.is_valid_config() {
                return None;
            }
            Some(ConfigVariant::Audio(config))
        }
        Some(mojom::DecoderBufferSideDataNextConfig::NextVideoConfig(video)) => {
            let config = traits.video_decoder_config_from_mojom(video)?;
            if !config.is_valid_config() {
                return None;
            }
            Some(ConfigVariant::Video(Box::new(config)))
        }
    };
    Some(Rc::new(DecoderBuffer::create_eos_buffer(next_config)))
}

/// `TypeConverter<scoped_refptr<DecoderBuffer>, DecoderBufferPtr>::Convert`.
pub fn decoder_buffer_from_mojom(
    input: &mojom::DecoderBuffer,
    traits: &dyn MojomTypeTraits,
) -> Option<Rc<DecoderBuffer>> {
    let mojo_buffer = match input {
        mojom::DecoderBuffer::Eos(eos) => return eos_buffer_from_mojom(eos, traits),
        mojom::DecoderBuffer::Data(data) => data,
    };

    // The duration comes from another process, so reject values that
    // DecoderBuffer does not allow instead of trusting the sender.
    if mojo_buffer.duration != NO_TIMESTAMP
        && (mojo_buffer.duration < TimeDelta::ZERO || mojo_buffer.duration == INFINITE_DURATION)
    {
        return None;
    }

    let side_data = match &mojo_buffer.side_data {
        None => None,
        Some(side_data) => Some(side_data_from_mojom(side_data, traits)?),
    };

    let size = usize::try_from(mojo_buffer.data_size).ok()?;
    let mut buffer = DecoderBuffer::new(size);
    if let Some(side_data) = side_data {
        buffer.set_side_data(Some(side_data));
    }
    buffer.set_timestamp(mojo_buffer.timestamp);
    buffer.set_duration(mojo_buffer.duration);
    buffer.set_is_key_frame(mojo_buffer.is_key_frame);

    if let Some(decrypt_config) = &mojo_buffer.decrypt_config {
        let decrypt_config = decrypt_config_from_mojom(decrypt_config)?;
        buffer.set_decrypt_config(Some(decrypt_config));

        if !DecoderBuffer::do_subsamples_match(&buffer) {
            return None;
        }
    }

    // The data section is not serialized here: clients send it on their own
    // data pipe. See http://crbug.com/432960
    Some(Rc::new(buffer))
}

/// `TypeConverter<AudioBufferPtr, AudioBuffer>::Convert`.
pub fn audio_buffer_to_mojom(input: &AudioBuffer) -> mojom::AudioBuffer {
    if input.end_of_stream() {
        return mojom::AudioBuffer {
            sample_format: mojom::SampleFormat::default(),
            channel_layout_config: MojomChannelLayoutConfig::PredefinedLayout(
                MojomChannelLayout::kNone,
            ),
            sample_rate: 0,
            frame_count: 0,
            end_of_stream: true,
            timestamp: TimeDelta::ZERO,
            data: Vec::new(),
        };
    }

    let sample_format = input.sample_format();
    let data = if input.data_size() > 0 {
        if is_bitstream(sample_format) {
            input.bitstream_data().to_vec()
        } else if is_interleaved(sample_format) {
            input.interleaved_data().to_vec()
        } else {
            // Planar channels are copied one after the other, without the
            // padding that may follow them in memory.
            input
                .planar_data()
                .iter()
                .flat_map(|channel| channel.iter().copied())
                .collect()
        }
    } else {
        Vec::new()
    };

    mojom::AudioBuffer {
        sample_format: mojom::SampleFormat(sample_format as i32),
        channel_layout_config: channel_layout_config_to_mojom(&ChannelLayoutConfig::new(
            input.channel_layout(),
            input.channel_count(),
        )),
        sample_rate: input.sample_rate(),
        frame_count: input.frame_count(),
        end_of_stream: false,
        timestamp: input.timestamp(),
        data,
    }
}

/// `TypeConverter<scoped_refptr<AudioBuffer>, AudioBufferPtr>::Convert`.
///
/// An invalid buffer becomes an end of stream buffer. The channel layout is
/// checked by the union traits in C++, which refuse the whole message, so it
/// returns `None` here. A zero channel count is replaced with an end of stream
/// buffer, for bitstream data too: the audio code of this tree assumes that an
/// `AudioBuffer` has at least one channel.
pub fn audio_buffer_from_mojom(input: &mojom::AudioBuffer) -> Option<Rc<AudioBuffer>> {
    if input.end_of_stream {
        return Some(Rc::new(AudioBuffer::create_eos_buffer()));
    }

    let layout_config = channel_layout_config_from_mojom(&input.channel_layout_config)?;
    let channel_layout = layout_config.channel_layout();
    let channel_count = layout_config.channels();

    let invalid_eos = || Some(Rc::new(AudioBuffer::create_eos_buffer()));
    let sample_format = match sample_format_from_i32(input.sample_format.0) {
        Some(sample_format)
            if input.frame_count > 0 && channel_count > 0 && channel_count <= MAX_CHANNELS =>
        {
            sample_format
        }
        _ => return invalid_eos(),
    };

    let spec = AudioBufferSpec {
        sample_format,
        channel_layout,
        channel_count,
        sample_rate: input.sample_rate,
        frame_count: input.frame_count,
    };

    if is_bitstream(sample_format) {
        if input.data.is_empty() {
            return invalid_eos();
        }
        return Some(Rc::new(AudioBuffer::copy_bitstream_from(
            spec,
            &input.data,
            input.timestamp,
            None,
        )));
    }

    // The size of a channel, and of the whole data, as the C++ computes them
    // with overflow checks: an overflow gives zero, which is an end of stream.
    let bytes_per_channel =
        usize::try_from(sample_format_to_bytes_per_channel(sample_format)).unwrap_or(0);
    let size_per_channel = usize::try_from(input.frame_count)
        .ok()
        .and_then(|frames| frames.checked_mul(bytes_per_channel))
        .unwrap_or(0);
    let expected_data_size = usize::try_from(channel_count)
        .ok()
        .and_then(|channels| channels.checked_mul(size_per_channel))
        .unwrap_or(0);
    if size_per_channel == 0 || expected_data_size == 0 || input.data.len() != expected_data_size {
        return invalid_eos();
    }

    // Setup channel spans. AudioBuffer::CopyFrom() will only use the first one
    // in the case of interleaved data.
    let channel_spans: Vec<&[u8]> = if is_interleaved(sample_format) {
        vec![input.data.as_slice()]
    } else {
        input.data.chunks(size_per_channel).collect()
    };
    Some(Rc::new(AudioBuffer::copy_from(
        spec,
        &channel_spans,
        input.timestamp,
        None,
    )))
}

// The channel layout conversions. They are the same table as in
// `services-network-s18`, for `channel_layout_mojom_traits`.

/// `EnumTraits<media::mojom::ChannelLayout, media::ChannelLayout>::ToMojom`,
/// for the layouts that the mojom enum lists. `None` for the others.
pub fn channel_layout_to_mojom(input: ChannelLayout) -> MojomChannelLayout {
    match input {
        ChannelLayout::None => MojomChannelLayout::kNone,
        ChannelLayout::Unsupported => MojomChannelLayout::kUnsupported,
        ChannelLayout::Mono => MojomChannelLayout::kMono,
        ChannelLayout::Stereo => MojomChannelLayout::kStereo,
        ChannelLayout::TwoOne => MojomChannelLayout::k2_1,
        ChannelLayout::Surround => MojomChannelLayout::kSurround,
        ChannelLayout::FourZero => MojomChannelLayout::k4_0,
        ChannelLayout::TwoTwo => MojomChannelLayout::k2_2,
        ChannelLayout::Quad => MojomChannelLayout::kQuad,
        ChannelLayout::FiveZero => MojomChannelLayout::k5_0,
        ChannelLayout::FiveOne => MojomChannelLayout::k5_1,
        ChannelLayout::FiveZeroBack => MojomChannelLayout::k5_0Back,
        ChannelLayout::FiveOneBack => MojomChannelLayout::k5_1Back,
        ChannelLayout::SevenZero => MojomChannelLayout::k7_0,
        ChannelLayout::SevenOne => MojomChannelLayout::k7_1,
        ChannelLayout::SevenOneWide => MojomChannelLayout::k7_1Wide,
        ChannelLayout::StereoDownmix => MojomChannelLayout::kStereoDownmix,
        ChannelLayout::TwoPointOne => MojomChannelLayout::k2Point1,
        ChannelLayout::ThreeOne => MojomChannelLayout::k3_1,
        ChannelLayout::FourOne => MojomChannelLayout::k4_1,
        ChannelLayout::SixZero => MojomChannelLayout::k6_0,
        ChannelLayout::SixZeroFront => MojomChannelLayout::k6_0Front,
        ChannelLayout::Hexagonal => MojomChannelLayout::kHexagonal,
        ChannelLayout::SixOne => MojomChannelLayout::k6_1,
        ChannelLayout::SixOneBack => MojomChannelLayout::k6_1Back,
        ChannelLayout::SixOneFront => MojomChannelLayout::k6_1Front,
        ChannelLayout::SevenZeroFront => MojomChannelLayout::k7_0Front,
        ChannelLayout::SevenOneWideBack => MojomChannelLayout::k7_1WideBack,
        ChannelLayout::Octagonal => MojomChannelLayout::kOctagonal,
        ChannelLayout::Discrete => MojomChannelLayout::kDiscrete,
        ChannelLayout::StereoAndKeyboardMic => MojomChannelLayout::kStereoAndKeyboardMic,
        ChannelLayout::FourOneQuadSide => MojomChannelLayout::k4_1QuadSide,
        ChannelLayout::Bitstream => MojomChannelLayout::kBitstream,
        ChannelLayout::FiveOneFourDownmix => MojomChannelLayout::k5_1_4Downmix,
        ChannelLayout::OneOne => MojomChannelLayout::k1_1,
        ChannelLayout::ThreeOneBack => MojomChannelLayout::k3_1Back,
        ChannelLayout::FiveOneFour => MojomChannelLayout::k5_1_4,
        ChannelLayout::SevenOneFour => MojomChannelLayout::k7_1_4,
    }
}

/// `EnumTraits<media::mojom::ChannelLayout, media::ChannelLayout>::FromMojom`.
pub fn channel_layout_from_mojom(input: MojomChannelLayout) -> ChannelLayout {
    match input {
        MojomChannelLayout::kNone => ChannelLayout::None,
        MojomChannelLayout::kUnsupported => ChannelLayout::Unsupported,
        MojomChannelLayout::kMono => ChannelLayout::Mono,
        MojomChannelLayout::kStereo => ChannelLayout::Stereo,
        MojomChannelLayout::k2_1 => ChannelLayout::TwoOne,
        MojomChannelLayout::kSurround => ChannelLayout::Surround,
        MojomChannelLayout::k4_0 => ChannelLayout::FourZero,
        MojomChannelLayout::k2_2 => ChannelLayout::TwoTwo,
        MojomChannelLayout::kQuad => ChannelLayout::Quad,
        MojomChannelLayout::k5_0 => ChannelLayout::FiveZero,
        MojomChannelLayout::k5_1 => ChannelLayout::FiveOne,
        MojomChannelLayout::k5_0Back => ChannelLayout::FiveZeroBack,
        MojomChannelLayout::k5_1Back => ChannelLayout::FiveOneBack,
        MojomChannelLayout::k7_0 => ChannelLayout::SevenZero,
        MojomChannelLayout::k7_1 => ChannelLayout::SevenOne,
        MojomChannelLayout::k7_1Wide => ChannelLayout::SevenOneWide,
        MojomChannelLayout::kStereoDownmix => ChannelLayout::StereoDownmix,
        MojomChannelLayout::k2Point1 => ChannelLayout::TwoPointOne,
        MojomChannelLayout::k3_1 => ChannelLayout::ThreeOne,
        MojomChannelLayout::k4_1 => ChannelLayout::FourOne,
        MojomChannelLayout::k6_0 => ChannelLayout::SixZero,
        MojomChannelLayout::k6_0Front => ChannelLayout::SixZeroFront,
        MojomChannelLayout::kHexagonal => ChannelLayout::Hexagonal,
        MojomChannelLayout::k6_1 => ChannelLayout::SixOne,
        MojomChannelLayout::k6_1Back => ChannelLayout::SixOneBack,
        MojomChannelLayout::k6_1Front => ChannelLayout::SixOneFront,
        MojomChannelLayout::k7_0Front => ChannelLayout::SevenZeroFront,
        MojomChannelLayout::k7_1WideBack => ChannelLayout::SevenOneWideBack,
        MojomChannelLayout::kOctagonal => ChannelLayout::Octagonal,
        MojomChannelLayout::kDiscrete => ChannelLayout::Discrete,
        MojomChannelLayout::kStereoAndKeyboardMic => ChannelLayout::StereoAndKeyboardMic,
        MojomChannelLayout::k4_1QuadSide => ChannelLayout::FourOneQuadSide,
        MojomChannelLayout::kBitstream => ChannelLayout::Bitstream,
        MojomChannelLayout::k5_1_4Downmix => ChannelLayout::FiveOneFourDownmix,
        MojomChannelLayout::k1_1 => ChannelLayout::OneOne,
        MojomChannelLayout::k3_1Back => ChannelLayout::ThreeOneBack,
        MojomChannelLayout::k5_1_4 => ChannelLayout::FiveOneFour,
        MojomChannelLayout::k7_1_4 => ChannelLayout::SevenOneFour,
    }
}

/// `UnionTraits<ChannelLayoutConfigDataView, ChannelLayoutConfig>::Read`.
/// A predefined `kDiscrete` layout and a discrete count of 0 or above the
/// absolute maximum are refused.
pub fn channel_layout_config_from_mojom(
    input: &MojomChannelLayoutConfig,
) -> Option<ChannelLayoutConfig> {
    match input {
        MojomChannelLayoutConfig::PredefinedLayout(layout) => {
            if *layout == MojomChannelLayout::kDiscrete {
                return None;
            }
            Some(ChannelLayoutConfig::from_layout(channel_layout_from_mojom(
                *layout,
            )))
        }
        MojomChannelLayoutConfig::DiscreteChannels(channels) => {
            if *channels == 0 || *channels > ABSOLUTE_MAX_CHANNELS as u32 {
                return None;
            }
            Some(ChannelLayoutConfig::new(
                ChannelLayout::Discrete,
                *channels as i32,
            ))
        }
    }
}

/// `UnionTraits<ChannelLayoutConfigDataView, ChannelLayoutConfig>::GetTag`,
/// `predefined_layout` and `discrete_channels`.
pub fn channel_layout_config_to_mojom(input: &ChannelLayoutConfig) -> MojomChannelLayoutConfig {
    if input.channel_layout() == ChannelLayout::Discrete {
        return MojomChannelLayoutConfig::DiscreteChannels(input.channels() as u32);
    }
    MojomChannelLayoutConfig::PredefinedLayout(channel_layout_to_mojom(input.channel_layout()))
}

#[cfg(test)]
#[path = "media_type_converters_tests.rs"]
mod tests;
