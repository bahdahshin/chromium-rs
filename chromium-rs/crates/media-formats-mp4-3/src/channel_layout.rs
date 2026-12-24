// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The channel layouts that the E-AC-3 parser can return.
//!
//! The C++ `media::ChannelLayout` has about forty values. This list has the
//! ones that the AC-3 coding mode table and the E-AC-3 dependent substream
//! locations use. The discriminants are the C++ values, so the ordering
//! matches the C++ `>` comparisons.

/// A speaker layout, named as the C++ `CHANNEL_LAYOUT_*` values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
pub enum ChannelLayout {
    /// `CHANNEL_LAYOUT_NONE`.
    None = 0,
    /// `CHANNEL_LAYOUT_UNSUPPORTED`. The default before a layout is found.
    #[default]
    Unsupported = 1,
    /// Mono: C.
    Mono = 2,
    /// Stereo: L, R.
    Stereo = 3,
    /// 2.1: L, R, S.
    TwoOne = 4,
    /// Surround: L, C, R.
    Surround = 5,
    /// 4.0: L, C, R, S.
    FourZero = 6,
    /// 2.2: L, R, Ls, Rs.
    TwoTwo = 7,
    /// 6.0: L, R, C, Ls, Rs, S. Used for the dependent substream.
    SixZero = 20,
    /// 6.1: L, R, C, Ls, Rs, S, LFE.
    SixOne = 23,
    /// 5.0: L, C, R, Ls, Rs.
    FiveZero = 9,
    /// 5.1: L, C, R, Ls, Rs, LFE.
    FiveOne = 10,
    /// 7.0: L, C, R, Ls, Rs, Lrs, Rrs.
    SevenZero = 13,
    /// 7.1: L, C, R, Ls, Rs, Lrs, Rrs, LFE.
    SevenOne = 14,
    /// 7.1 wide: L, C, R, Lc, Rc, Ls, Rs, LFE.
    SevenOneWide = 15,
    /// 7.0 front: L, C, R, Lc, Rc, Ls, Rs.
    SevenZeroFront = 26,
    /// 2.1 with LFE: L, R, LFE.
    TwoPointOne = 17,
    /// 3.1: L, C, R, LFE.
    ThreeOne = 18,
    /// 3.1 back: L, R, S, LFE.
    ThreeOneBack = 35,
    /// 4.1: L, C, R, S, LFE.
    FourOne = 19,
    /// 4.1 quad side: L, R, Ls, Rs, LFE.
    FourOneQuadSide = 31,
    /// 1.1: C, LFE.
    OneOne = 34,
}

impl ChannelLayout {
    /// The number of channels in the layout, counting the LFE channel.
    /// Zero for `None` and `Unsupported`.
    pub fn channel_count(self) -> u32 {
        match self {
            Self::None | Self::Unsupported => 0,
            Self::Mono => 1,
            Self::Stereo | Self::OneOne => 2,
            Self::TwoPointOne | Self::TwoOne | Self::Surround => 3,
            Self::FourZero | Self::TwoTwo | Self::ThreeOne | Self::ThreeOneBack => 4,
            Self::FiveZero | Self::FourOne | Self::FourOneQuadSide => 5,
            Self::FiveOne | Self::SixZero => 6,
            Self::SixOne | Self::SevenZero | Self::SevenZeroFront => 7,
            Self::SevenOne | Self::SevenOneWide => 8,
        }
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn counts_match_the_layout_names() {
        assert_eq!(ChannelLayout::Mono.channel_count(), 1);
        assert_eq!(ChannelLayout::Stereo.channel_count(), 2);
        assert_eq!(ChannelLayout::TwoPointOne.channel_count(), 3);
        assert_eq!(ChannelLayout::FourZero.channel_count(), 4);
        assert_eq!(ChannelLayout::FiveOne.channel_count(), 6);
        assert_eq!(ChannelLayout::SevenOne.channel_count(), 8);
        assert_eq!(ChannelLayout::Unsupported.channel_count(), 0);
    }

    #[test]
    fn unsupported_is_the_first_real_comparison_point() {
        assert!(ChannelLayout::Mono > ChannelLayout::Unsupported);
        assert!(ChannelLayout::None < ChannelLayout::Unsupported);
    }
}
