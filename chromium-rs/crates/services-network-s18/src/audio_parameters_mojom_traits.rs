// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/audio_parameters_mojom_traits.{h,cc}` and of the
//! `ChannelLayoutConfig` union traits of `media/mojo/mojom/channel_layout_mojom_traits`.
//!
//! No crate of the tree ported these conversions, so they are done here, in the
//! crate that needs them. The mojom structs are the generated types of
//! `chromium_mojom`; the media types are those of `media-base-s1`.
//!
//! The C++ `Read` functions return false where the Rust returns `None`. The
//! `ToMojom` functions cannot fail: every media value has a mojom value.

use chromium_mojom::media::mojo::mojom::audio_parameters::{
    AudioLatencyType as MojomAudioLatencyType, AudioParameters as MojomAudioParameters,
    AudioParametersFormat as MojomAudioParametersFormat,
    AudioParametersHardwareCapabilities as MojomHardwareCapabilities,
};
use chromium_mojom::media::mojo::mojom::channel_layout::{
    ChannelLayout as MojomChannelLayout, ChannelLayoutConfig as MojomChannelLayoutConfig,
};
use media_base_s1::audio_latency::AudioLatencyType;
use media_base_s1::audio_parameters::{AudioParameters, Format, HardwareCapabilities};
use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use media_base_s1::limits::{ABSOLUTE_MAX_CHANNELS, MAX_CHANNELS};
use media_base_s2::media_switches::BUILD_ENABLE_PASSTHROUGH_AUDIO_CODECS;
use ui_gfx_s4::geometry::point3_f::Point3F;

/// `EnumTraits<AudioParametersFormat, AudioParameters::Format>::ToMojom`.
/// `None` for a format that the mojom enum does not list.
pub fn format_to_mojom(input: Format) -> MojomAudioParametersFormat {
    match input {
        Format::Fake => MojomAudioParametersFormat::kFake,
        Format::PcmLinear => MojomAudioParametersFormat::kPcmLinear,
        Format::PcmLowLatency => MojomAudioParametersFormat::kPcmLowLatency,
        Format::BitstreamAc3 => MojomAudioParametersFormat::kBitstreamAc3,
        Format::BitstreamEac3 => MojomAudioParametersFormat::kBitstreamEac3,
        Format::BitstreamDts => MojomAudioParametersFormat::kBitstreamDts,
        Format::BitstreamDtsHd => MojomAudioParametersFormat::kBitstreamDtsHd,
        Format::BitstreamDtsxP2 => MojomAudioParametersFormat::kBitstreamDtsxP2,
        Format::BitstreamIec61937 => MojomAudioParametersFormat::kBitstreamIec61937,
        Format::BitstreamDtsHdMa => MojomAudioParametersFormat::kBitstreamDtsHdMa,
    }
}

/// `EnumTraits<AudioParametersFormat, AudioParameters::Format>::FromMojom`.
pub fn format_from_mojom(input: MojomAudioParametersFormat) -> Format {
    match input {
        MojomAudioParametersFormat::kFake => Format::Fake,
        MojomAudioParametersFormat::kPcmLinear => Format::PcmLinear,
        MojomAudioParametersFormat::kPcmLowLatency => Format::PcmLowLatency,
        MojomAudioParametersFormat::kBitstreamAc3 => Format::BitstreamAc3,
        MojomAudioParametersFormat::kBitstreamEac3 => Format::BitstreamEac3,
        MojomAudioParametersFormat::kBitstreamDts => Format::BitstreamDts,
        MojomAudioParametersFormat::kBitstreamDtsHd => Format::BitstreamDtsHd,
        MojomAudioParametersFormat::kBitstreamDtsxP2 => Format::BitstreamDtsxP2,
        MojomAudioParametersFormat::kBitstreamIec61937 => Format::BitstreamIec61937,
        MojomAudioParametersFormat::kBitstreamDtsHdMa => Format::BitstreamDtsHdMa,
    }
}

/// `EnumTraits<AudioLatencyType, AudioLatency::Type>::ToMojom`.
pub fn latency_to_mojom(input: AudioLatencyType) -> MojomAudioLatencyType {
    match input {
        AudioLatencyType::ExactMs => MojomAudioLatencyType::kExactMs,
        AudioLatencyType::Interactive => MojomAudioLatencyType::kInteractive,
        AudioLatencyType::Rtc => MojomAudioLatencyType::kRtc,
        AudioLatencyType::Playback => MojomAudioLatencyType::kPlayback,
        AudioLatencyType::Unknown => MojomAudioLatencyType::kUnknown,
    }
}

/// `EnumTraits<AudioLatencyType, AudioLatency::Type>::FromMojom`.
pub fn latency_from_mojom(input: MojomAudioLatencyType) -> AudioLatencyType {
    match input {
        MojomAudioLatencyType::kExactMs => AudioLatencyType::ExactMs,
        MojomAudioLatencyType::kInteractive => AudioLatencyType::Interactive,
        MojomAudioLatencyType::kRtc => AudioLatencyType::Rtc,
        MojomAudioLatencyType::kPlayback => AudioLatencyType::Playback,
        MojomAudioLatencyType::kUnknown => AudioLatencyType::Unknown,
    }
}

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

/// `StructTraits<AudioParametersHardwareCapabilitiesDataView, ...>::Read`.
pub fn hardware_capabilities_from_mojom(
    input: &MojomHardwareCapabilities,
) -> Option<HardwareCapabilities> {
    if input.min_frames_per_buffer < 0
        || input.max_frames_per_buffer < 0
        || input.default_frames_per_buffer < 0
        || input.bitstream_formats < 0
        || input.total_channels < 0
        || input.total_channels > MAX_CHANNELS
    {
        return None;
    }
    // The C++ check of `kAudioOffload` is for Windows only and is left out.
    Some(HardwareCapabilities {
        min_frames_per_buffer: input.min_frames_per_buffer,
        max_frames_per_buffer: input.max_frames_per_buffer,
        default_frames_per_buffer: input.default_frames_per_buffer,
        bitstream_formats: input.bitstream_formats,
        require_encapsulation: input.require_encapsulation,
        require_audio_offload: input.require_audio_offload,
        total_channels: input.total_channels,
    })
}

/// `StructTraits<AudioParametersHardwareCapabilitiesDataView, ...>` getters.
pub fn hardware_capabilities_to_mojom(input: &HardwareCapabilities) -> MojomHardwareCapabilities {
    MojomHardwareCapabilities {
        min_frames_per_buffer: input.min_frames_per_buffer,
        max_frames_per_buffer: input.max_frames_per_buffer,
        default_frames_per_buffer: input.default_frames_per_buffer,
        bitstream_formats: input.bitstream_formats,
        require_encapsulation: input.require_encapsulation,
        require_audio_offload: input.require_audio_offload,
        total_channels: input.total_channels,
    }
}

/// `StructTraits<AudioParametersDataView, AudioParameters>::Read`. Returns
/// `None` where the C++ `Read` returns false: a negative sample rate or buffer
/// size, a value that does not read, a bitstream format when passthrough is
/// disabled, or parameters that are not valid.
pub fn audio_parameters_from_mojom(input: &MojomAudioParameters) -> Option<AudioParameters> {
    if input.sample_rate < 0 || input.frames_per_buffer < 0 {
        return None;
    }
    let format = format_from_mojom(input.format);
    let channel_layout_config = channel_layout_config_from_mojom(&input.channel_layout_config)?;
    let latency_tag = latency_from_mojom(input.latency_tag);
    let hardware_capabilities = match &input.hardware_capabilities {
        Some(hardware) => Some(hardware_capabilities_from_mojom(hardware)?),
        None => None,
    };
    let mut output = AudioParameters::new(
        format,
        channel_layout_config,
        input.sample_rate,
        input.frames_per_buffer,
    );
    if hardware_capabilities.is_some() {
        output.set_hardware_capabilities(hardware_capabilities);
    }
    // Forbid bitstream formats if passthrough is disabled.
    if !BUILD_ENABLE_PASSTHROUGH_AUDIO_CODECS
        && (output.is_bitstream_format()
            || output
                .hardware_capabilities()
                .is_some_and(|hardware| hardware.bitstream_formats != 0))
    {
        return None;
    }
    // The C++ `uint32_t` is stored in an `int`, as its implicit conversion does.
    output.set_effects(input.effects as i32);
    output.set_mic_positions(input.mic_positions.iter().map(point_from_mojom).collect());
    output.set_latency_tag(latency_tag);
    output.is_valid().then_some(output)
}

/// The mojom `AudioParameters` of a media value. `None` if one of its enums has
/// no mojom value.
pub fn audio_parameters_to_mojom(input: &AudioParameters) -> MojomAudioParameters {
    MojomAudioParameters {
        format: format_to_mojom(input.format()),
        channel_layout_config: channel_layout_config_to_mojom(&input.channel_layout_config()),
        sample_rate: input.sample_rate(),
        frames_per_buffer: input.frames_per_buffer(),
        effects: input.effects() as u32,
        mic_positions: input.mic_positions().iter().map(point_to_mojom).collect(),
        latency_tag: latency_to_mojom(input.latency_tag()),
        hardware_capabilities: input
            .hardware_capabilities()
            .map(hardware_capabilities_to_mojom),
    }
}

/// A microphone position of the mojom struct. `media::Point` and the mojom point
/// have the same three coordinates.
fn point_from_mojom(
    point: &chromium_mojom::ui::gfx::geometry::mojom::geometry::Point3F,
) -> Point3F {
    Point3F::new(point.x, point.y, point.z)
}

fn point_to_mojom(point: &Point3F) -> chromium_mojom::ui::gfx::geometry::mojom::geometry::Point3F {
    chromium_mojom::ui::gfx::geometry::mojom::geometry::Point3F {
        x: point.x(),
        y: point.y(),
        z: point.z(),
    }
}
