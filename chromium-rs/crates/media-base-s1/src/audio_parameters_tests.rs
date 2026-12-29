// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `audio_parameters.rs`, from `media/base/audio_parameters_unittest.cc`.

use chromium_base::time::TimeDelta;

use super::*;
use crate::audio_glitch_info::AudioGlitchInfo;
use crate::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use crate::limits;
use crate::sample_format::SampleFormat;

#[test]
fn constructor_default() {
    let params = AudioParameters::default();
    assert_eq!(Format::PcmLinear, params.format());
    assert_eq!(0, params.channels());
    assert_eq!(ChannelLayout::None, params.channel_layout());
    assert_eq!(0, params.sample_rate());
    assert_eq!(0, params.frames_per_buffer());
    assert_eq!(NO_EFFECTS, params.effects());
    assert!(params.mic_positions().is_empty());
}

#[test]
fn constructor_parameter_values() {
    let params = AudioParameters::new(
        Format::PcmLowLatency,
        ChannelLayoutConfig::from_layout(ChannelLayout::FiveOne),
        44100,
        880,
    );
    assert_eq!(Format::PcmLowLatency, params.format());
    assert_eq!(6, params.channels());
    assert_eq!(ChannelLayout::FiveOne, params.channel_layout());
    assert_eq!(44100, params.sample_rate());
    assert_eq!(880, params.frames_per_buffer());
    assert!(!params.require_encapsulation());
}

#[test]
fn constructor_parameter_values_plus_hardware_capabilities() {
    let mut hardware_capabilities = HardwareCapabilities::from_bitstream(0, true);
    hardware_capabilities.require_audio_offload = true;
    let params = AudioParameters::new_with_hardware_capabilities(
        Format::PcmLowLatency,
        ChannelLayoutConfig::from_layout(ChannelLayout::FiveOne),
        44100,
        880,
        hardware_capabilities,
    );
    assert_eq!(Format::PcmLowLatency, params.format());
    assert_eq!(6, params.channels());
    assert_eq!(ChannelLayout::FiveOne, params.channel_layout());
    assert_eq!(44100, params.sample_rate());
    assert_eq!(880, params.frames_per_buffer());
    assert!(params.require_encapsulation());
    assert!(params.require_offload());
}

#[test]
fn hardware_capabilities_total_channels_validation() {
    let mut capabilities = HardwareCapabilities::from_range(128, 1024);
    capabilities.total_channels = 0;
    let mut params = AudioParameters::new_with_hardware_capabilities(
        Format::PcmLowLatency,
        ChannelLayoutConfig::stereo(),
        48000,
        480,
        capabilities,
    );
    assert!(params.is_valid());
    capabilities.total_channels = limits::MAX_CHANNELS;
    params.set_hardware_capabilities(Some(capabilities));
    assert!(params.is_valid());
    capabilities.total_channels = -1;
    params.set_hardware_capabilities(Some(capabilities));
    assert!(!params.is_valid());
    capabilities.total_channels = limits::MAX_CHANNELS + 1;
    params.set_hardware_capabilities(Some(capabilities));
    assert!(!params.is_valid());
}

#[test]
fn get_bytes_per_buffer() {
    let mono = ChannelLayoutConfig::mono();
    let stereo = ChannelLayoutConfig::stereo();
    let params =
        |config, rate, frames| AudioParameters::new(Format::PcmLinear, config, rate, frames);
    assert_eq!(
        100,
        params(mono, 1000, 100).get_bytes_per_buffer(SampleFormat::U8)
    );
    assert_eq!(
        200,
        params(mono, 1000, 100).get_bytes_per_buffer(SampleFormat::S16)
    );
    assert_eq!(
        200,
        params(stereo, 1000, 100).get_bytes_per_buffer(SampleFormat::U8)
    );
    assert_eq!(
        200,
        params(mono, 1000, 200).get_bytes_per_buffer(SampleFormat::U8)
    );
    assert_eq!(
        800,
        params(stereo, 1000, 200).get_bytes_per_buffer(SampleFormat::S16)
    );
}

#[test]
fn compare() {
    let mut values = Vec::new();
    for format in [Format::PcmLinear, Format::PcmLowLatency] {
        for config in [ChannelLayoutConfig::mono(), ChannelLayoutConfig::stereo()] {
            for rate in [1000, 2000] {
                for frames in [100, 200] {
                    values.push(AudioParameters::new(format, config, rate, frames));
                }
            }
        }
    }
    for (i, a) in values.iter().enumerate() {
        for (j, b) in values.iter().enumerate() {
            assert_eq!(i < j, audio_parameters_less(a, b), "i={i} j={j}");
        }
        assert!(!audio_parameters_less(a, a));
    }
}

#[test]
fn constructor_valid_channel_counts() {
    let channel_layout_config = ChannelLayoutConfig::new(ChannelLayout::Discrete, 8);
    let params = AudioParameters::new(Format::PcmLowLatency, channel_layout_config, 44100, 880);
    assert_eq!(8, params.channels());
    assert_eq!(ChannelLayout::Discrete, params.channel_layout());
    assert!(params.is_valid());
}

#[test]
fn constructor_valid_channel_counts_for_5_1_4_downmix() {
    let layout = ChannelLayout::FiveOneFourDownmix;
    let channel_layout_config = ChannelLayoutConfig::new(layout, 6);
    let mut params = AudioParameters::new(Format::PcmLowLatency, channel_layout_config, 44100, 880);
    assert_eq!(6, params.channels());
    assert_eq!(layout, params.channel_layout());
    assert!(params.is_valid());
    params.reset(
        Format::PcmLowLatency,
        ChannelLayoutConfig::from_layout(layout),
        44100,
        880,
    );
    assert_eq!(6, params.channels());
    assert_eq!(layout, params.channel_layout());
    assert!(params.is_valid());
}

#[test]
fn constructor_copy_channel_layout_config() {
    let channel_layout_config = ChannelLayoutConfig::new(ChannelLayout::Discrete, 8);
    let params1 = AudioParameters::new(Format::PcmLowLatency, channel_layout_config, 44100, 880);
    let params2 = AudioParameters::new(
        Format::PcmLowLatency,
        params1.channel_layout_config(),
        44100,
        880,
    );
    assert_eq!(8, params2.channels());
    assert_eq!(ChannelLayout::Discrete, params2.channel_layout());
    assert!(params2.is_valid());
}

#[test]
fn effects_mask_to_string_fuchsia_usage() {
    assert_eq!(
        "NONE",
        AudioParameters::effects_mask_to_string(FUCHSIA_RENDER_USAGE_UNKNOWN)
    );
    let cases = [
        (
            FUCHSIA_RENDER_USAGE_BACKGROUND,
            "FUCHSIA_RENDER_USAGE_BACKGROUND",
        ),
        (FUCHSIA_RENDER_USAGE_MEDIA, "FUCHSIA_RENDER_USAGE_MEDIA"),
        (
            FUCHSIA_RENDER_USAGE_INTERRUPTION,
            "FUCHSIA_RENDER_USAGE_INTERRUPTION",
        ),
        (
            FUCHSIA_RENDER_USAGE_SYSTEM_AGENT,
            "FUCHSIA_RENDER_USAGE_SYSTEM_AGENT",
        ),
        (
            FUCHSIA_RENDER_USAGE_COMMUNICATION,
            "FUCHSIA_RENDER_USAGE_COMMUNICATION",
        ),
        (
            FUCHSIA_RENDER_USAGE_ACCESSIBILITY,
            "FUCHSIA_RENDER_USAGE_ACCESSIBILITY",
        ),
        (
            7 << FUCHSIA_RENDER_USAGE_SHIFT,
            "FUCHSIA_RENDER_USAGE_INVALID",
        ),
    ];
    for (mask, expected) in cases {
        assert_eq!(expected, AudioParameters::effects_mask_to_string(mask));
    }
}

#[test]
fn effects_mask_to_string_joins_names() {
    assert_eq!(
        "ECHO_CANCELLER | DUCKING",
        AudioParameters::effects_mask_to_string(ECHO_CANCELLER | DUCKING)
    );
}

#[test]
fn output_buffer_parameters_helper_load_and_write_glitch_info() {
    let mut params = AudioOutputBufferParameters::default();
    let mut helper = AudioOutputBufferParametersHelper::default();
    let glitch_info = helper.get_glitch_increment_since_last_call(&mut params);
    assert_eq!(TimeDelta::ZERO, glitch_info.duration);
    assert_eq!(0, glitch_info.count);

    let glitch1 = AudioGlitchInfo {
        duration: TimeDelta::from_millis(100),
        count: 1,
    };
    AudioOutputBufferParametersHelper::add_glitch_increment_to_buffer(&mut params, glitch1);
    let glitch_info = helper.get_glitch_increment_since_last_call(&mut params);
    assert_eq!(glitch1.duration, glitch_info.duration);
    assert_eq!(glitch1.count, glitch_info.count);
    let glitch_info = helper.get_glitch_increment_since_last_call(&mut params);
    assert_eq!(TimeDelta::ZERO, glitch_info.duration);
    assert_eq!(0, glitch_info.count);

    let glitch2 = AudioGlitchInfo {
        duration: TimeDelta::from_millis(200),
        count: 2,
    };
    AudioOutputBufferParametersHelper::add_glitch_increment_to_buffer(&mut params, glitch2);
    let glitch_info = helper.get_glitch_increment_since_last_call(&mut params);
    assert_eq!(glitch2.duration, glitch_info.duration);
    assert_eq!(glitch2.count, glitch_info.count);

    let mut helper2 = AudioOutputBufferParametersHelper::default();
    let glitch_info = helper2.get_glitch_increment_since_last_call(&mut params);
    assert_eq!(glitch1.duration + glitch2.duration, glitch_info.duration);
    assert_eq!(glitch1.count + glitch2.count, glitch_info.count);
}

#[test]
fn buffer_sizes_and_unavailable_device_params() {
    let params = AudioParameters::unavailable_device_params();
    assert_eq!(Format::Fake, params.format());
    assert_eq!(2, params.channels());
    assert_eq!(44100, params.sample_rate());
    assert_eq!(441, params.frames_per_buffer());
    assert!(params.is_valid());
    assert_eq!(
        AudioBus::calculate_memory_size(2, 441) as u32 + 48,
        compute_audio_output_buffer_size(&params)
    );
    assert_eq!(
        compute_audio_input_buffer_size_for(2, 441, 3),
        3 * (AudioBus::calculate_memory_size(2, 441) as u32 + 48)
    );
}

#[test]
fn buffer_parameter_structs_have_their_alignment() {
    assert_eq!(
        PARAMETERS_ALIGNMENT,
        std::mem::align_of::<AudioInputBufferParameters>()
    );
    assert_eq!(
        PARAMETERS_ALIGNMENT,
        std::mem::align_of::<AudioOutputBufferParameters>()
    );
    assert_eq!(48, std::mem::size_of::<AudioInputBufferParameters>());
}

#[test]
fn format_to_string_names() {
    assert_eq!("PCM_LOW_LATENCY", format_to_string(Format::PcmLowLatency));
    assert_eq!("FAKE", format_to_string(Format::Fake));
    assert!(AudioParameters::new(
        Format::BitstreamAc3,
        ChannelLayoutConfig::stereo(),
        48000,
        512
    )
    .is_bitstream_format());
}
