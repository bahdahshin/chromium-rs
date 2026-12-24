// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The channel layouts that the MP4 audio parsers use.
//!
//! The C++ `media::ChannelLayout` enum has about 40 values. This crate only
//! needs the layouts that the AAC, AC-3 and AC-4 parsers can return. The
//! variants keep the C++ enum values, so the order of the variants is the
//! same as in C++.

/// A channel layout. Names follow the C++ `CHANNEL_LAYOUT_*` names, with
/// `Point` for the decimal point, since Rust names cannot contain `.`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ChannelLayout {
    /// `CHANNEL_LAYOUT_NONE`.
    None = 0,
    /// `CHANNEL_LAYOUT_UNSUPPORTED`. The default value.
    #[default]
    Unsupported = 1,
    /// `CHANNEL_LAYOUT_MONO`.
    Mono = 2,
    /// `CHANNEL_LAYOUT_STEREO`.
    Stereo = 3,
    /// `CHANNEL_LAYOUT_2_1`: L, R, S.
    TwoOne = 4,
    /// `CHANNEL_LAYOUT_SURROUND`: L, C, R.
    Surround = 5,
    /// `CHANNEL_LAYOUT_4_0`: L, C, R, S.
    FourZero = 6,
    /// `CHANNEL_LAYOUT_2_2`: L, R, Ls, Rs.
    TwoTwo = 7,
    /// `CHANNEL_LAYOUT_5_0`: L, C, R, Ls, Rs.
    FiveZero = 9,
    /// `CHANNEL_LAYOUT_5_1`: L, C, R, Ls, Rs, LFE.
    FiveOne = 10,
    /// `CHANNEL_LAYOUT_5_0_BACK`: L, C, R, Lb, Rb.
    FiveZeroBack = 11,
    /// `CHANNEL_LAYOUT_5_1_BACK`: L, C, R, Lb, Rb, LFE.
    FiveOneBack = 12,
    /// `CHANNEL_LAYOUT_7_1`: L, C, R, Ls, Rs, Lb, Rb, LFE.
    SevenOne = 14,
    /// `CHANNEL_LAYOUT_2POINT1`: L, R, LFE.
    TwoPointOne = 17,
    /// `CHANNEL_LAYOUT_3_1`: L, C, R, LFE.
    ThreeOne = 18,
    /// `CHANNEL_LAYOUT_4_1`: L, C, R, S, LFE.
    FourOne = 19,
    /// `CHANNEL_LAYOUT_4_1_QUAD_SIDE`: L, R, Ls, Rs, LFE.
    FourOneQuadSide = 31,
    /// `CHANNEL_LAYOUT_1_1`: C, LFE.
    OneOne = 34,
    /// `CHANNEL_LAYOUT_3_1_BACK`: L, R, S, LFE.
    ThreeOneBack = 35,
}

impl ChannelLayout {
    /// The number of channels in the layout. The C++ table
    /// `ChannelLayoutToChannelCount()` gives the same values for these
    /// layouts. `None` and `Unsupported` have no channels.
    pub fn channel_count(self) -> u32 {
        match self {
            Self::None | Self::Unsupported => 0,
            Self::Mono => 1,
            Self::Stereo | Self::OneOne => 2,
            Self::TwoOne | Self::Surround | Self::TwoPointOne => 3,
            Self::FourZero | Self::TwoTwo | Self::ThreeOne | Self::ThreeOneBack => 4,
            Self::FiveZero | Self::FiveZeroBack | Self::FourOne | Self::FourOneQuadSide => 5,
            Self::FiveOne | Self::FiveOneBack => 6,
            Self::SevenOne => 8,
        }
    }
}

/// A channel layout together with its channel count. The C++
/// `ChannelLayoutConfig`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChannelLayoutConfig {
    layout: ChannelLayout,
    channels: u32,
}

impl ChannelLayoutConfig {
    /// Builds the config for `layout`. The count comes from the layout.
    pub fn from_layout(layout: ChannelLayout) -> Self {
        Self {
            layout,
            channels: layout.channel_count(),
        }
    }

    /// The config for `CHANNEL_LAYOUT_MONO`.
    pub fn mono() -> Self {
        Self::from_layout(ChannelLayout::Mono)
    }

    /// The config for `CHANNEL_LAYOUT_STEREO`.
    pub fn stereo() -> Self {
        Self::from_layout(ChannelLayout::Stereo)
    }

    /// The layout.
    pub fn layout(&self) -> ChannelLayout {
        self.layout
    }

    /// The number of channels.
    pub fn channels(&self) -> u32 {
        self.channels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_and_mono_configs() {
        assert_eq!(ChannelLayoutConfig::stereo().channels(), 2);
        assert_eq!(ChannelLayoutConfig::mono().channels(), 1);
        assert_eq!(
            ChannelLayoutConfig::stereo().layout(),
            ChannelLayout::Stereo
        );
    }

    #[test]
    fn unsupported_has_no_channels() {
        let config = ChannelLayoutConfig::from_layout(ChannelLayout::Unsupported);
        assert_eq!(config.channels(), 0);
    }
}
