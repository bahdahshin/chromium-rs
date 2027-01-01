// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/channel_layout_mojom_traits.{h,cc}`.
//!
//! The C++ `UnionTraits` and `EnumTraits` become plain functions. A mojom union
//! that cannot be converted gives `None`, where the C++ `Read` returns false.

use chromium_mojom::media::mojo::mojom::channel_layout::{
    ChannelLayout as MojomChannelLayout, ChannelLayoutConfig as MojomChannelLayoutConfig,
};
use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use media_base_s1::limits::ABSOLUTE_MAX_CHANNELS;

/// `EnumTraits<mojom::ChannelLayout, ChannelLayout>::ToMojom`.
pub fn channel_layout_to_mojom(layout: ChannelLayout) -> MojomChannelLayout {
    match layout {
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

/// `EnumTraits<mojom::ChannelLayout, ChannelLayout>::FromMojom`.
pub fn channel_layout_from_mojom(layout: MojomChannelLayout) -> ChannelLayout {
    match layout {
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

/// `UnionTraits<ChannelLayoutConfigDataView, ChannelLayoutConfig>::GetTag` and
/// the two fields, as the mojom union value. A discrete layout is sent as its
/// channel count, any other layout as the predefined layout.
pub fn channel_layout_config_to_mojom(input: &ChannelLayoutConfig) -> MojomChannelLayoutConfig {
    if input.channel_layout() == ChannelLayout::Discrete {
        // DCHECK_EQ(input.channel_layout(), CHANNEL_LAYOUT_DISCRETE) holds here.
        MojomChannelLayoutConfig::DiscreteChannels(input.channels() as u32)
    } else {
        // DCHECK_NE(input.channel_layout(), CHANNEL_LAYOUT_DISCRETE) holds here.
        MojomChannelLayoutConfig::PredefinedLayout(channel_layout_to_mojom(input.channel_layout()))
    }
}

/// `UnionTraits<ChannelLayoutConfigDataView, ChannelLayoutConfig>::Read`.
/// Returns `None` where the C++ returns false: a predefined layout that is
/// discrete, or a discrete count that is zero or above the maximum.
pub fn read_channel_layout_config(input: &MojomChannelLayoutConfig) -> Option<ChannelLayoutConfig> {
    match input {
        MojomChannelLayoutConfig::PredefinedLayout(predefined_layout) => {
            if *predefined_layout == MojomChannelLayout::kDiscrete {
                return None;
            }
            Some(ChannelLayoutConfig::from_layout(channel_layout_from_mojom(
                *predefined_layout,
            )))
        }
        MojomChannelLayoutConfig::DiscreteChannels(channels) => {
            let max = u32::try_from(ABSOLUTE_MAX_CHANNELS).ok()?;
            if *channels == 0 || *channels > max {
                return None;
            }
            let channels = i32::try_from(*channels).ok()?;
            Some(ChannelLayoutConfig::new(ChannelLayout::Discrete, channels))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_round_trip() {
        let input = MojomChannelLayoutConfig::PredefinedLayout(MojomChannelLayout::kStereo);
        let output = read_channel_layout_config(&input).expect("stereo reads");
        assert_eq!(output.channel_layout(), ChannelLayout::Stereo);
        assert_eq!(output.channels(), 2);
        assert_eq!(channel_layout_config_to_mojom(&output), input);
    }

    #[test]
    fn discrete_round_trip() {
        let input = MojomChannelLayoutConfig::DiscreteChannels(9);
        let output = read_channel_layout_config(&input).expect("nine discrete channels read");
        assert_eq!(output.channel_layout(), ChannelLayout::Discrete);
        assert_eq!(output.channels(), 9);
        assert_eq!(channel_layout_config_to_mojom(&output), input);
    }

    #[test]
    fn discrete_must_not_be_zero_channels() {
        let input = MojomChannelLayoutConfig::DiscreteChannels(0);
        assert!(read_channel_layout_config(&input).is_none());
    }

    #[test]
    fn discrete_must_not_exceed_the_maximum() {
        let max = u32::try_from(ABSOLUTE_MAX_CHANNELS).expect("max fits");
        assert!(
            read_channel_layout_config(&MojomChannelLayoutConfig::DiscreteChannels(max)).is_some()
        );
        assert!(
            read_channel_layout_config(&MojomChannelLayoutConfig::DiscreteChannels(max + 1))
                .is_none()
        );
    }

    #[test]
    fn predefined_layout_must_not_be_discrete() {
        let input = MojomChannelLayoutConfig::PredefinedLayout(MojomChannelLayout::kDiscrete);
        assert!(read_channel_layout_config(&input).is_none());
    }

    #[test]
    fn every_layout_maps_to_itself_by_value() {
        for layout in MojomChannelLayout::ALL {
            let base = channel_layout_from_mojom(*layout);
            assert_eq!(channel_layout_to_mojom(base), *layout);
        }
    }
}
