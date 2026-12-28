// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the TEST of `media/mojo/mojom/audio_parameters_mojom_traits_unittest.cc`.
//! `mojo::test::SerializeAndDeserialize` is a conversion to the mojom struct
//! and back, as in [`audio_parameters_to_mojom`] and [`audio_parameters_from_mojom`].

use chromium_mojom::media::mojo::mojom::audio_parameters::AudioParameters as MojomAudioParameters;
use chromium_mojom::media::mojo::mojom::channel_layout::ChannelLayoutConfig as MojomChannelLayoutConfig;
use media_base_s1::audio_latency::AudioLatencyType;
use media_base_s1::audio_parameters::{
    AudioParameters, Format, HardwareCapabilities, DUCKING, ECHO_CANCELLER,
};
use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use media_base_s1::limits::MAX_CHANNELS;
use ui_gfx_s4::geometry::point3_f::Point3F;

use crate::audio_parameters_mojom_traits::{
    audio_parameters_from_mojom, audio_parameters_to_mojom,
};

fn round_trip(input: &AudioParameters) -> Option<AudioParameters> {
    audio_parameters_from_mojom(&audio_parameters_to_mojom(input))
}

/// `CreateValidMojomAudioParameters()`.
fn create_valid_mojom_audio_parameters() -> MojomAudioParameters {
    MojomAudioParameters {
        format: crate::audio_parameters_mojom_traits::format_to_mojom(Format::PcmLowLatency),
        channel_layout_config: MojomChannelLayoutConfig::PredefinedLayout(
            crate::audio_parameters_mojom_traits::channel_layout_to_mojom(ChannelLayout::Stereo),
        ),
        sample_rate: 48000,
        frames_per_buffer: 480,
        effects: 0,
        mic_positions: Vec::new(),
        latency_tag: crate::audio_parameters_mojom_traits::latency_to_mojom(
            AudioLatencyType::ExactMs,
        ),
        hardware_capabilities: None,
    }
}

#[test]
fn normal_round_trip() {
    let mut input = AudioParameters::new(
        Format::PcmLowLatency,
        ChannelLayoutConfig::stereo(),
        48000,
        480,
    );
    input.set_effects(ECHO_CANCELLER | DUCKING);
    input.set_mic_positions(vec![
        Point3F::new(1.0, 2.0, 3.0),
        Point3F::new(4.0, 5.0, 6.0),
    ]);
    input.set_latency_tag(AudioLatencyType::Rtc);
    let mut hardware_capabilities = HardwareCapabilities::new(128, 1024, 512, false);
    hardware_capabilities.require_encapsulation = true;
    hardware_capabilities.total_channels = 6;
    input.set_hardware_capabilities(Some(hardware_capabilities));

    let output = round_trip(&input).expect("the round trip must succeed");
    assert_eq!(output.format(), input.format());
    assert_eq!(
        output.channel_layout_config(),
        input.channel_layout_config()
    );
    assert_eq!(output.sample_rate(), input.sample_rate());
    assert_eq!(output.frames_per_buffer(), input.frames_per_buffer());
    assert_eq!(output.effects(), input.effects());
    assert_eq!(output.mic_positions(), input.mic_positions());
    assert_eq!(output.latency_tag(), input.latency_tag());
    assert_eq!(output.hardware_capabilities(), Some(&hardware_capabilities));
}

#[test]
fn discrete_round_trip() {
    let input = AudioParameters::new(
        Format::PcmLowLatency,
        ChannelLayoutConfig::new(ChannelLayout::Discrete, 5),
        44100,
        256,
    );
    let output = round_trip(&input).expect("the round trip must succeed");
    assert_eq!(output.format(), input.format());
    assert_eq!(
        output.channel_layout_config(),
        input.channel_layout_config()
    );
    assert_eq!(output.sample_rate(), input.sample_rate());
    assert_eq!(output.frames_per_buffer(), input.frames_per_buffer());
}

#[test]
fn valid_mojom_audio_parameters_are_read() {
    let input = create_valid_mojom_audio_parameters();
    assert!(audio_parameters_from_mojom(&input).is_some());
}

#[test]
fn invalid_sample_rate() {
    let mut input = create_valid_mojom_audio_parameters();
    input.sample_rate = -1000;
    assert!(audio_parameters_from_mojom(&input).is_none());
}

#[test]
fn invalid_frames_per_buffer() {
    let mut input = create_valid_mojom_audio_parameters();
    input.frames_per_buffer = -5;
    assert!(audio_parameters_from_mojom(&input).is_none());
}

#[test]
fn invalid_hardware_capabilities() {
    let mut input = create_valid_mojom_audio_parameters();
    // An invalid min_frames_per_buffer.
    input.hardware_capabilities = Some(audio_parameters_hardware(-10, 512));
    assert!(audio_parameters_from_mojom(&input).is_none());
}

/// A hardware capabilities value of the mojom struct, with the given frame sizes.
fn audio_parameters_hardware(
    min_frames_per_buffer: i32,
    max_frames_per_buffer: i32,
) -> chromium_mojom::media::mojo::mojom::audio_parameters::AudioParametersHardwareCapabilities {
    chromium_mojom::media::mojo::mojom::audio_parameters::AudioParametersHardwareCapabilities {
        min_frames_per_buffer,
        max_frames_per_buffer,
        default_frames_per_buffer: 0,
        bitstream_formats: 0,
        require_encapsulation: false,
        require_audio_offload: false,
        total_channels: 0,
    }
}

#[test]
fn valid_hardware_capabilities_total_channels_boundaries() {
    for total_channels in [0, MAX_CHANNELS] {
        let mut input = create_valid_mojom_audio_parameters();
        let mut capabilities = audio_parameters_hardware(128, 512);
        capabilities.total_channels = total_channels;
        input.hardware_capabilities = Some(capabilities);
        let output = audio_parameters_from_mojom(&input)
            .unwrap_or_else(|| panic!("total_channels {total_channels} must be valid"));
        let hardware = output
            .hardware_capabilities()
            .expect("the hardware capabilities are read");
        assert_eq!(total_channels, hardware.total_channels);
    }
}

#[test]
fn invalid_hardware_capabilities_total_channels_negative() {
    let mut input = create_valid_mojom_audio_parameters();
    let mut capabilities = audio_parameters_hardware(128, 512);
    capabilities.total_channels = -1;
    input.hardware_capabilities = Some(capabilities);
    assert!(audio_parameters_from_mojom(&input).is_none());
}

#[test]
fn invalid_hardware_capabilities_total_channels_too_large() {
    let mut input = create_valid_mojom_audio_parameters();
    let mut capabilities = audio_parameters_hardware(128, 512);
    capabilities.total_channels = MAX_CHANNELS + 1;
    input.hardware_capabilities = Some(capabilities);
    assert!(audio_parameters_from_mojom(&input).is_none());
}

#[test]
fn invalid_channel_layout_discrete_too_large() {
    let mut input = create_valid_mojom_audio_parameters();
    input.channel_layout_config = MojomChannelLayoutConfig::DiscreteChannels(10000);
    assert!(audio_parameters_from_mojom(&input).is_none());
}
