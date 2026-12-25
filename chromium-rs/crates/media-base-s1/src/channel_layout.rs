// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/channel_layout.h` and `media/base/channel_layout.cc`.
//!
//! The C++ `ChannelLayout` and `Channels` enums are Rust enums with the same
//! discriminants. Speaker masks are `u32` bit sets, one bit per [`Channels`]
//! value.

use crate::limits;

/// `media::ChannelLayout`. The discriminants are histogrammed, so they must not
/// change. `ThreeOne` is `CHANNEL_LAYOUT_3_1`, and so on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ChannelLayout {
    /// `CHANNEL_LAYOUT_NONE`.
    None = 0,
    /// `CHANNEL_LAYOUT_UNSUPPORTED`.
    Unsupported = 1,
    /// Front C.
    Mono = 2,
    /// Front L, Front R.
    Stereo = 3,
    /// Front L, Front R, Back C.
    TwoOne = 4,
    /// Front L, Front R, Front C.
    Surround = 5,
    /// Front L, Front R, Front C, Back C.
    FourZero = 6,
    /// Front L, Front R, Side L, Side R.
    TwoTwo = 7,
    /// Front L, Front R, Back L, Back R.
    Quad = 8,
    /// Front L, Front R, Front C, Side L, Side R.
    FiveZero = 9,
    /// Front L, Front R, Front C, LFE, Side L, Side R.
    FiveOne = 10,
    /// Front L, Front R, Front C, Back L, Back R.
    FiveZeroBack = 11,
    /// Front L, Front R, Front C, LFE, Back L, Back R.
    FiveOneBack = 12,
    /// Front L, Front R, Front C, Back L, Back R, Side L, Side R.
    SevenZero = 13,
    /// Front L, Front R, Front C, LFE, Back L, Back R, Side L, Side R.
    SevenOne = 14,
    /// Front L, Front R, Front C, LFE, Front LofC, Front RofC, Side L, Side R.
    SevenOneWide = 15,
    /// Front L, Front R.
    StereoDownmix = 16,
    /// Front L, Front R, LFE.
    TwoPointOne = 17,
    /// Front L, Front R, Front C, LFE.
    ThreeOne = 18,
    /// Front L, Front R, Front C, LFE, Back C.
    FourOne = 19,
    /// Front L, Front R, Front C, Back C, Side L, Side R.
    SixZero = 20,
    /// Front L, Front R, Front LofC, Front RofC, Side L, Side R.
    SixZeroFront = 21,
    /// Front L, Front R, Front C, Back L, Back R, Back C.
    Hexagonal = 22,
    /// Front L, Front R, Front C, LFE, Back C, Side L, Side R.
    SixOne = 23,
    /// Front L, Front R, Front C, LFE, Back L, Back R, Back C.
    SixOneBack = 24,
    /// Front L, Front R, LFE, Front LofC, Front RofC, Side L, Side R.
    SixOneFront = 25,
    /// Front L, Front R, Front C, Front LofC, Front RofC, Side L, Side R.
    SevenZeroFront = 26,
    /// Front L, Front R, Front C, LFE, Back L, Back R, Front LofC, Front RofC.
    SevenOneWideBack = 27,
    /// Front L, Front R, Front C, Back L, Back R, Back C, Side L, Side R.
    Octagonal = 28,
    /// Channels are not explicitly mapped to speakers.
    Discrete = 29,
    /// Deprecated, but the value is kept for UMA consistency. Front L, Front R,
    /// Front C, where Front C is the keyboard mic.
    StereoAndKeyboardMic = 30,
    /// Front L, Front R, LFE, Side L, Side R.
    FourOneQuadSide = 31,
    /// The actual layout is in the bitstream, so the channel count is unknown.
    Bitstream = 32,
    /// Six channels (5.1) of a 5.1.4 layout, after downmix, since the eight
    /// channel limit `kMaxConcurrentChannels` applies.
    FiveOneFourDownmix = 33,
    /// Front C, LFE.
    OneOne = 34,
    /// Front L, Front R, LFE, Back C.
    ThreeOneBack = 35,
    /// Front L, Front R, Front C, LFE, Side L, Side R, Top Front L, Top Front R,
    /// Top Back L, Top Back R.
    FiveOneFour = 36,
    /// Front L, Front R, Front C, LFE, Back L, Back R, Side L, Side R, Top Front
    /// L, Top Front R, Top Back L, Top Back R.
    SevenOneFour = 37,
}

/// `CHANNEL_LAYOUT_MAX`: the largest value of [`ChannelLayout`].
pub const CHANNEL_LAYOUT_MAX: ChannelLayout = ChannelLayout::SevenOneFour;

/// Every layout, in the order of their discriminants.
const ALL_LAYOUTS: [ChannelLayout; 38] = [
    ChannelLayout::None,
    ChannelLayout::Unsupported,
    ChannelLayout::Mono,
    ChannelLayout::Stereo,
    ChannelLayout::TwoOne,
    ChannelLayout::Surround,
    ChannelLayout::FourZero,
    ChannelLayout::TwoTwo,
    ChannelLayout::Quad,
    ChannelLayout::FiveZero,
    ChannelLayout::FiveOne,
    ChannelLayout::FiveZeroBack,
    ChannelLayout::FiveOneBack,
    ChannelLayout::SevenZero,
    ChannelLayout::SevenOne,
    ChannelLayout::SevenOneWide,
    ChannelLayout::StereoDownmix,
    ChannelLayout::TwoPointOne,
    ChannelLayout::ThreeOne,
    ChannelLayout::FourOne,
    ChannelLayout::SixZero,
    ChannelLayout::SixZeroFront,
    ChannelLayout::Hexagonal,
    ChannelLayout::SixOne,
    ChannelLayout::SixOneBack,
    ChannelLayout::SixOneFront,
    ChannelLayout::SevenZeroFront,
    ChannelLayout::SevenOneWideBack,
    ChannelLayout::Octagonal,
    ChannelLayout::Discrete,
    ChannelLayout::StereoAndKeyboardMic,
    ChannelLayout::FourOneQuadSide,
    ChannelLayout::Bitstream,
    ChannelLayout::FiveOneFourDownmix,
    ChannelLayout::OneOne,
    ChannelLayout::ThreeOneBack,
    ChannelLayout::FiveOneFour,
    ChannelLayout::SevenOneFour,
];

/// `media::Channels`: the speaker positions. The discriminants are the bit
/// positions of [`ChannelMask`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Channels {
    Left = 0,
    Right = 1,
    Center = 2,
    Lfe = 3,
    BackLeft = 4,
    BackRight = 5,
    LeftOfCenter = 6,
    RightOfCenter = 7,
    BackCenter = 8,
    SideLeft = 9,
    SideRight = 10,
    TopCenter = 11,
    TopFrontLeft = 12,
    TopFrontCenter = 13,
    TopFrontRight = 14,
    TopBackLeft = 15,
    TopBackCenter = 16,
    TopBackRight = 17,
}

/// `media::Channels::CHANNELS_MAX`: the largest value of [`Channels`].
pub const CHANNELS_MAX: Channels = Channels::TopBackRight;

/// `media::kMaxConcurrentChannels`.
pub const MAX_CONCURRENT_CHANNELS: i32 = 12;

/// `media::ChannelMask`: one bit per speaker position of [`Channels`].
pub type ChannelMask = u32;

/// Number of [`Channels`] values, which is the width of each row below.
const NUM_CHANNELS: usize = CHANNELS_MAX as usize + 1;

/// `kChannelOrderings`: for each layout, the index of each speaker position in
/// the layout, or -1 when the layout does not have that speaker.
///
/// Columns: FL | FR | FC | LFE | BL | BR | FLofC | FRofC | BC | SL | SR | TC |
/// TFL | TFC | TFR | TBL | TBC | TBR
const CHANNEL_ORDERINGS: [[i32; NUM_CHANNELS]; 38] = [
    // NONE
    [
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // UNSUPPORTED
    [
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // MONO
    [
        -1, -1, 0, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // STEREO
    [
        0, 1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 2_1
    [
        0, 1, -1, -1, -1, -1, -1, -1, 2, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // SURROUND
    [
        0, 1, 2, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 4_0
    [
        0, 1, 2, -1, -1, -1, -1, -1, 3, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 2_2
    [
        0, 1, -1, -1, -1, -1, -1, -1, -1, 2, 3, -1, -1, -1, -1, -1, -1, -1,
    ],
    // QUAD
    [
        0, 1, -1, -1, 2, 3, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 5_0
    [
        0, 1, 2, -1, -1, -1, -1, -1, -1, 3, 4, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 5_1
    [
        0, 1, 2, 3, -1, -1, -1, -1, -1, 4, 5, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 5_0_BACK
    [
        0, 1, 2, -1, 3, 4, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 5_1_BACK
    [
        0, 1, 2, 3, 4, 5, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 7_0
    [
        0, 1, 2, -1, 3, 4, -1, -1, -1, 5, 6, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 7_1
    [
        0, 1, 2, 3, 4, 5, -1, -1, -1, 6, 7, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 7_1_WIDE
    [
        0, 1, 2, 3, -1, -1, 4, 5, -1, 6, 7, -1, -1, -1, -1, -1, -1, -1,
    ],
    // STEREO_DOWNMIX
    [
        0, 1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 2POINT1
    [
        0, 1, -1, 2, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 3_1
    [
        0, 1, 2, 3, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 4_1
    [
        0, 1, 2, 3, -1, -1, -1, -1, 4, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 6_0
    [
        0, 1, 2, -1, -1, -1, -1, -1, 3, 4, 5, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 6_0_FRONT
    [
        0, 1, -1, -1, -1, -1, 2, 3, -1, 4, 5, -1, -1, -1, -1, -1, -1, -1,
    ],
    // HEXAGONAL
    [
        0, 1, 2, -1, 3, 4, -1, -1, 5, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 6_1
    [
        0, 1, 2, 3, -1, -1, -1, -1, 4, 5, 6, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 6_1_BACK
    [
        0, 1, 2, 3, 4, 5, -1, -1, 6, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 6_1_FRONT
    [
        0, 1, -1, 2, -1, -1, 3, 4, -1, 5, 6, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 7_0_FRONT
    [
        0, 1, 2, -1, -1, -1, 3, 4, -1, 5, 6, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 7_1_WIDE_BACK
    [
        0, 1, 2, 3, 4, 5, 6, 7, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // OCTAGONAL
    [
        0, 1, 2, -1, 3, 4, -1, -1, 5, 6, 7, -1, -1, -1, -1, -1, -1, -1,
    ],
    // DISCRETE
    [
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // STEREO_AND_KEYBOARD_MIC, deprecated
    [
        0, 1, 2, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 4_1_QUAD_SIDE
    [
        0, 1, -1, 2, -1, -1, -1, -1, -1, 3, 4, -1, -1, -1, -1, -1, -1, -1,
    ],
    // BITSTREAM
    [
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 5_1_4_DOWNMIX, downmixed to six channels (5.1)
    [
        0, 1, 2, 3, -1, -1, -1, -1, -1, 4, 5, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 1_1
    [
        -1, -1, 0, 1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 3_1_BACK
    [
        0, 1, -1, 2, -1, -1, -1, -1, 3, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    ],
    // 5_1_4
    [0, 1, 2, 3, -1, -1, -1, -1, -1, 4, 5, -1, 6, -1, 7, 8, -1, 9],
    // 7_1_4
    [0, 1, 2, 3, 4, 5, -1, -1, -1, 6, 7, -1, 8, -1, 9, 10, -1, 11],
];

/// The speaker positions of `layout`, one row of [`CHANNEL_ORDERINGS`].
fn ordering(layout: ChannelLayout) -> &'static [i32; NUM_CHANNELS] {
    // The discriminants are 0 to CHANNEL_LAYOUT_MAX, which are the rows.
    &CHANNEL_ORDERINGS[layout as usize]
}

/// `ComputeChannelMask`.
fn compute_channel_mask(layout: ChannelLayout) -> ChannelMask {
    let mut mask: ChannelMask = 0;
    for (c, &index) in ordering(layout).iter().enumerate() {
        if index != -1 {
            mask |= 1 << c;
        }
    }
    mask
}

/// `ComputeChannelCount`. The C++ `CHECK`s are `assert!`s here.
///
/// # Panics
///
/// Panics when `channels` does not match `channel_layout`, as the C++ `CHECK`
/// does.
fn compute_channel_count(channel_layout: ChannelLayout, channels: i32) -> i32 {
    if channel_layout == ChannelLayout::Discrete {
        assert_ne!(0, channels);
        return channels;
    }
    if channel_layout == ChannelLayout::FiveOneFourDownmix && channels != 0 {
        // `channels` should only be 6 here, but a 5.1.4 count of 10 is accepted
        // and forced down to 6. The C++ check for 10 is `NotFatalUntil` M153,
        // so it reports and does not crash.
        assert!(channels == 6 || channels == 10);
        return 6;
    }
    let calculated_channel_count = channel_layout_to_channel_count(channel_layout);
    assert!(channel_layout == ChannelLayout::Unsupported || calculated_channel_count == channels);
    calculated_channel_count
}

/// `media::ChannelLayoutToChannelCount`.
pub fn channel_layout_to_channel_count(layout: ChannelLayout) -> i32 {
    let count = ordering(layout)
        .iter()
        .filter(|&&index| index != -1)
        .count();
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// `media::GuessChannelLayout`: the layout for a channel count.
pub fn guess_channel_layout(channels: i32) -> ChannelLayout {
    // Use discrete layout for higher channel counts to facilitate audio
    // passthrough, thus avoiding channel mixing.
    if channels > MAX_CONCURRENT_CHANNELS && channels <= limits::MAX_CHANNELS {
        return ChannelLayout::Discrete;
    }
    match channels {
        1 => ChannelLayout::Mono,
        2 => ChannelLayout::Stereo,
        3 => ChannelLayout::Surround,
        4 => ChannelLayout::Quad,
        5 => ChannelLayout::FiveZero,
        6 => ChannelLayout::FiveOne,
        7 => ChannelLayout::SixOne,
        8 => ChannelLayout::SevenOne,
        9 => ChannelLayout::Discrete,
        10 => ChannelLayout::FiveOneFour,
        11 => ChannelLayout::Discrete,
        12 => ChannelLayout::SevenOneFour,
        // DVLOG: the unsupported channel count is not logged here.
        _ => ChannelLayout::Unsupported,
    }
}

/// `media::ChannelMaskToLayout`. The first layout with the mask wins. A mask
/// that names no standard layout gives `Discrete`.
pub fn channel_mask_to_layout(channel_mask: ChannelMask) -> ChannelLayout {
    for layout in ALL_LAYOUTS {
        if compute_channel_mask(layout) == channel_mask {
            return layout;
        }
    }
    // The raw channel data can still be handled with a discrete layout.
    ChannelLayout::Discrete
}

/// `media::ChannelLayoutToMask`.
pub fn channel_layout_to_mask(channel_layout: ChannelLayout) -> ChannelMask {
    compute_channel_mask(channel_layout)
}

/// `media::ChannelOrder`: the index of `channel` in `layout`, or -1 when the
/// layout has no such channel.
pub fn channel_order(layout: ChannelLayout, channel: Channels) -> i32 {
    ordering(layout)[channel as usize]
}

/// `media::ChannelLayoutToString`.
pub const fn channel_layout_to_string(layout: ChannelLayout) -> &'static str {
    match layout {
        ChannelLayout::None => "NONE",
        ChannelLayout::Unsupported => "UNSUPPORTED",
        ChannelLayout::Mono => "MONO",
        ChannelLayout::Stereo => "STEREO",
        ChannelLayout::TwoOne => "2.1",
        ChannelLayout::Surround => "SURROUND",
        ChannelLayout::FourZero => "4.0",
        ChannelLayout::TwoTwo => "QUAD_SIDE",
        ChannelLayout::Quad => "QUAD",
        ChannelLayout::FiveZero => "5.0",
        ChannelLayout::FiveOne => "5.1",
        ChannelLayout::FiveZeroBack => "5.0_BACK",
        ChannelLayout::FiveOneBack => "5.1_BACK",
        ChannelLayout::SevenZero => "7.0",
        ChannelLayout::SevenOne => "7.1",
        ChannelLayout::SevenOneWide => "7.1_WIDE",
        ChannelLayout::StereoDownmix => "STEREO_DOWNMIX",
        ChannelLayout::TwoPointOne => "2POINT1",
        ChannelLayout::ThreeOne => "3.1",
        ChannelLayout::FourOne => "4.1",
        ChannelLayout::SixZero => "6.0",
        ChannelLayout::SixZeroFront => "6.0_FRONT",
        ChannelLayout::Hexagonal => "HEXAGONAL",
        ChannelLayout::SixOne => "6.1",
        ChannelLayout::SixOneBack => "6.1_BACK",
        ChannelLayout::SixOneFront => "6.1_FRONT",
        ChannelLayout::SevenZeroFront => "7.0_FRONT",
        ChannelLayout::SevenOneWideBack => "7.1_WIDE_BACK",
        ChannelLayout::Octagonal => "OCTAGONAL",
        ChannelLayout::Discrete => "DISCRETE",
        ChannelLayout::StereoAndKeyboardMic => "STEREO_AND_KEYBOARD_MIC", // deprecated
        ChannelLayout::FourOneQuadSide => "4.1_QUAD_SIDE",
        ChannelLayout::Bitstream => "BITSTREAM",
        ChannelLayout::FiveOneFourDownmix => "5.1.4 DOWNMIX",
        ChannelLayout::OneOne => "1.1",
        ChannelLayout::ThreeOneBack => "3.1_BACK",
        ChannelLayout::FiveOneFour => "5.1.4",
        ChannelLayout::SevenOneFour => "7.1.4",
    }
}

/// `media::ChannelLayoutConfig`: a layout and its channel count, which always
/// agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelLayoutConfig {
    channel_layout: ChannelLayout,
    channels: i32,
}

impl Default for ChannelLayoutConfig {
    /// The C++ default constructor: `CHANNEL_LAYOUT_NONE` with 0 channels.
    fn default() -> Self {
        Self {
            channel_layout: ChannelLayout::None,
            channels: 0,
        }
    }
}

impl ChannelLayoutConfig {
    /// `ChannelLayoutConfig(ChannelLayout, int)`. Crashes, as a C++ `CHECK`
    /// does, if `channel_layout` and `channels` are incompatible.
    ///
    /// # Panics
    ///
    /// Panics when `channels` does not match `channel_layout`.
    pub fn new(channel_layout: ChannelLayout, channels: i32) -> Self {
        Self {
            channel_layout,
            channels: compute_channel_count(channel_layout, channels),
        }
    }

    /// `ChannelLayoutConfig::FromLayout`. The C++ template form is this
    /// function, called with a constant.
    ///
    /// # Panics
    ///
    /// Never, for a valid [`ChannelLayout`].
    pub fn from_layout(layout: ChannelLayout) -> Self {
        Self::new(layout, channel_layout_to_channel_count(layout))
    }

    /// `ChannelLayoutConfig::Mono`.
    pub const fn mono() -> Self {
        Self {
            channel_layout: ChannelLayout::Mono,
            channels: 1,
        }
    }

    /// `ChannelLayoutConfig::Stereo`.
    pub const fn stereo() -> Self {
        Self {
            channel_layout: ChannelLayout::Stereo,
            channels: 2,
        }
    }

    /// `ChannelLayoutConfig::Guess`. The channel count is not a `u32` here, as
    /// the C++ comment says it should be.
    ///
    /// # Panics
    ///
    /// Never: the guessed layout always matches the count.
    pub fn guess(channels: i32) -> Self {
        Self::new(guess_channel_layout(channels), channels)
    }

    /// `ChannelLayoutConfig::FromChannelMask`: the layout of `channel_mask`
    /// when it names a standard layout with `channels` channels, falling back
    /// to [`ChannelLayoutConfig::guess`]. `Unsupported` for 0 channels or more
    /// than `limits::MAX_CHANNELS`.
    pub fn from_channel_mask(channel_mask: ChannelMask, channels: u32) -> Self {
        if channels == 0 || channels > limits::MAX_CHANNELS as u32 {
            return Self::new(ChannelLayout::Unsupported, 0);
        }
        // `channels` is at most `limits::MAX_CHANNELS`, so it fits an i32.
        let channel_count = channels as i32;
        if channel_mask != 0 {
            let layout = channel_mask_to_layout(channel_mask);
            if layout != ChannelLayout::Discrete
                && layout != ChannelLayout::Unsupported
                && channel_layout_to_channel_count(layout) == channel_count
            {
                return Self::new(layout, channel_count);
            }
        }
        Self::guess(channel_count)
    }

    /// `ChannelLayoutConfig::channel_layout`.
    pub fn channel_layout(&self) -> ChannelLayout {
        self.channel_layout
    }

    /// `ChannelLayoutConfig::channels`.
    pub fn channels(&self) -> i32 {
        self.channels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bit(channel: Channels) -> ChannelMask {
        1 << channel as u32
    }

    #[test]
    fn channel_mask_to_layout_standard_layouts() {
        assert_eq!(
            ChannelLayout::Mono,
            channel_mask_to_layout(bit(Channels::Center))
        );
        assert_eq!(
            ChannelLayout::Stereo,
            channel_mask_to_layout(bit(Channels::Left) | bit(Channels::Right))
        );
        assert_eq!(
            ChannelLayout::FiveOne,
            channel_mask_to_layout(
                bit(Channels::Left)
                    | bit(Channels::Right)
                    | bit(Channels::Center)
                    | bit(Channels::Lfe)
                    | bit(Channels::SideLeft)
                    | bit(Channels::SideRight)
            )
        );
    }

    #[test]
    fn channel_mask_to_layout_duplicate_layouts() {
        // Layouts with a lower index win.
        assert_eq!(
            ChannelLayout::Stereo,
            channel_mask_to_layout(bit(Channels::Left) | bit(Channels::Right))
        );
        assert_eq!(
            ChannelLayout::FiveOne,
            channel_mask_to_layout(
                bit(Channels::Left)
                    | bit(Channels::Right)
                    | bit(Channels::Center)
                    | bit(Channels::Lfe)
                    | bit(Channels::SideLeft)
                    | bit(Channels::SideRight)
            )
        );
        assert_eq!(
            ChannelLayout::Surround,
            channel_mask_to_layout(
                bit(Channels::Left) | bit(Channels::Right) | bit(Channels::Center)
            )
        );
    }

    #[test]
    fn channel_mask_to_layout_nonstandard_layouts() {
        assert_eq!(ChannelLayout::Discrete, channel_mask_to_layout(1 << 31));
        assert_eq!(ChannelLayout::None, channel_mask_to_layout(0));
    }

    #[test]
    fn channel_mask_to_layout_unknown_channels_return_discrete() {
        let unknown_speaker: u32 = 31;
        assert!(unknown_speaker > CHANNELS_MAX as u32);
        assert_eq!(
            ChannelLayout::Discrete,
            channel_mask_to_layout(
                bit(Channels::Left) | bit(Channels::Right) | (1 << unknown_speaker)
            )
        );
        assert_eq!(
            ChannelLayout::Discrete,
            channel_mask_to_layout(
                bit(Channels::Left)
                    | bit(Channels::Right)
                    | bit(Channels::Center)
                    | bit(Channels::Lfe)
                    | bit(Channels::SideLeft)
                    | bit(Channels::SideRight)
                    | (1 << unknown_speaker)
            )
        );
    }

    #[test]
    fn channel_layout_config_constructors() {
        let empty = ChannelLayoutConfig::default();
        assert_eq!(ChannelLayout::None, empty.channel_layout());
        assert_eq!(0, empty.channels());
        let mono = ChannelLayoutConfig::mono();
        assert_eq!(ChannelLayout::Mono, mono.channel_layout());
        assert_eq!(1, mono.channels());
        let stereo = ChannelLayoutConfig::stereo();
        assert_eq!(ChannelLayout::Stereo, stereo.channel_layout());
        assert_eq!(2, stereo.channels());
    }

    #[test]
    fn guess() {
        assert_eq!(
            ChannelLayout::Unsupported,
            ChannelLayoutConfig::guess(0).channel_layout()
        );
        assert_eq!(ChannelLayoutConfig::mono(), ChannelLayoutConfig::guess(1));
        assert_eq!(ChannelLayoutConfig::stereo(), ChannelLayoutConfig::guess(2));
        let six_channels = ChannelLayoutConfig::guess(6);
        assert_eq!(ChannelLayout::FiveOne, six_channels.channel_layout());
        assert_eq!(6, six_channels.channels());
        let large_channel_count = MAX_CONCURRENT_CHANNELS + 1;
        let large_layout = ChannelLayoutConfig::guess(large_channel_count);
        assert_eq!(ChannelLayout::Discrete, large_layout.channel_layout());
        assert_eq!(large_channel_count, large_layout.channels());
        let max_layout = ChannelLayoutConfig::guess(limits::MAX_CHANNELS);
        assert_eq!(ChannelLayout::Discrete, max_layout.channel_layout());
        assert_eq!(limits::MAX_CHANNELS, max_layout.channels());
        let huge_layout = ChannelLayoutConfig::guess(limits::MAX_CHANNELS + 1);
        assert_eq!(ChannelLayout::Unsupported, huge_layout.channel_layout());
        assert_eq!(0, huge_layout.channels());
        let invalid_layout = ChannelLayoutConfig::guess(-1);
        assert_eq!(ChannelLayout::Unsupported, invalid_layout.channel_layout());
        assert_eq!(0, invalid_layout.channels());
    }

    #[test]
    fn from_channel_mask() {
        assert_eq!(
            ChannelLayout::Unsupported,
            ChannelLayoutConfig::from_channel_mask(0, 0).channel_layout()
        );
        assert_eq!(
            ChannelLayout::Unsupported,
            ChannelLayoutConfig::from_channel_mask(0, limits::MAX_CHANNELS as u32 + 1)
                .channel_layout()
        );
        // A valid explicit mask overrides the default 4-channel guess (QUAD).
        let mask_3_1 =
            bit(Channels::Left) | bit(Channels::Right) | bit(Channels::Center) | bit(Channels::Lfe);
        let three_one = ChannelLayoutConfig::from_channel_mask(mask_3_1, 4);
        assert_eq!(ChannelLayout::ThreeOne, three_one.channel_layout());
        assert_eq!(4, three_one.channels());
        // A mismatched mask falls back to guess().
        let mismatch = ChannelLayoutConfig::from_channel_mask(bit(Channels::Center), 4);
        assert_eq!(ChannelLayout::Quad, mismatch.channel_layout());
        assert_eq!(4, mismatch.channels());
        // A zero mask with more than 8 channels falls back to DISCRETE.
        let nine = ChannelLayoutConfig::from_channel_mask(0, 9);
        assert_eq!(ChannelLayout::Discrete, nine.channel_layout());
        assert_eq!(9, nine.channels());
    }

    #[test]
    fn basic_constructor() {
        assert_eq!(
            ChannelLayoutConfig::default(),
            ChannelLayoutConfig::new(ChannelLayout::None, 0)
        );
        assert_eq!(
            ChannelLayoutConfig::mono(),
            ChannelLayoutConfig::new(ChannelLayout::Mono, 1)
        );
        assert_eq!(
            ChannelLayoutConfig::stereo(),
            ChannelLayoutConfig::new(ChannelLayout::Stereo, 2)
        );
        let wide_layout = ChannelLayoutConfig::new(ChannelLayout::SevenOneWide, 8);
        assert_eq!(ChannelLayout::SevenOneWide, wide_layout.channel_layout());
        assert_eq!(8, wide_layout.channels());
        assert_eq!(
            1,
            ChannelLayoutConfig::new(ChannelLayout::Discrete, 1).channels()
        );
        assert_eq!(
            15,
            ChannelLayoutConfig::new(ChannelLayout::Discrete, 15).channels()
        );
        let discrete_max = ChannelLayoutConfig::new(ChannelLayout::Discrete, limits::MAX_CHANNELS);
        assert_eq!(limits::MAX_CHANNELS, discrete_max.channels());
        let bitstream = ChannelLayoutConfig::new(ChannelLayout::Bitstream, 0);
        assert_eq!(ChannelLayout::Bitstream, bitstream.channel_layout());
        assert_eq!(0, bitstream.channels());
        let downmix = ChannelLayoutConfig::new(ChannelLayout::FiveOneFourDownmix, 6);
        assert_eq!(ChannelLayout::FiveOneFourDownmix, downmix.channel_layout());
        assert_eq!(6, downmix.channels());
    }

    #[test]
    fn from_layout() {
        assert_eq!(
            ChannelLayoutConfig::mono(),
            ChannelLayoutConfig::from_layout(ChannelLayout::Mono)
        );
        assert_eq!(
            ChannelLayoutConfig::stereo(),
            ChannelLayoutConfig::from_layout(ChannelLayout::Stereo)
        );
        let quad = ChannelLayoutConfig::from_layout(ChannelLayout::Quad);
        assert_eq!(ChannelLayout::Quad, quad.channel_layout());
        assert_eq!(4, quad.channels());
        assert_eq!(
            ChannelLayoutConfig::default(),
            ChannelLayoutConfig::from_layout(ChannelLayout::None)
        );
        let unsupported = ChannelLayoutConfig::from_layout(ChannelLayout::Unsupported);
        assert_eq!(ChannelLayout::Unsupported, unsupported.channel_layout());
        assert_eq!(0, unsupported.channels());
        let bitstream = ChannelLayoutConfig::from_layout(ChannelLayout::Bitstream);
        assert_eq!(ChannelLayout::Bitstream, bitstream.channel_layout());
        assert_eq!(0, bitstream.channels());
        let downmix = ChannelLayoutConfig::from_layout(ChannelLayout::FiveOneFourDownmix);
        assert_eq!(ChannelLayout::FiveOneFourDownmix, downmix.channel_layout());
        assert_eq!(6, downmix.channels());
    }

    #[test]
    fn guess_channel_layout_high_channel_count() {
        assert_eq!(ChannelLayout::Discrete, guess_channel_layout(9));
        assert_eq!(ChannelLayout::FiveOneFour, guess_channel_layout(10));
        assert_eq!(ChannelLayout::Discrete, guess_channel_layout(11));
        assert_eq!(ChannelLayout::SevenOneFour, guess_channel_layout(12));
    }

    #[test]
    #[should_panic]
    fn discrete_with_no_channels_crashes() {
        let _ = ChannelLayoutConfig::new(ChannelLayout::Discrete, 0);
    }

    #[test]
    #[should_panic]
    fn mono_with_two_channels_crashes() {
        let _ = ChannelLayoutConfig::new(ChannelLayout::Mono, 2);
    }

    #[test]
    #[should_panic]
    fn stereo_with_one_channel_crashes() {
        let _ = ChannelLayoutConfig::new(ChannelLayout::Stereo, 1);
    }

    #[test]
    #[should_panic]
    fn bitstream_with_one_channel_crashes() {
        let _ = ChannelLayoutConfig::new(ChannelLayout::Bitstream, 1);
    }

    #[test]
    #[should_panic]
    fn downmix_with_three_channels_crashes() {
        let _ = ChannelLayoutConfig::new(ChannelLayout::FiveOneFourDownmix, 3);
    }

    #[test]
    fn to_string_and_order() {
        assert_eq!("5.1", channel_layout_to_string(ChannelLayout::FiveOne));
        assert_eq!(0, channel_order(ChannelLayout::Stereo, Channels::Left));
        assert_eq!(-1, channel_order(ChannelLayout::Stereo, Channels::Center));
        assert_eq!(
            12,
            channel_layout_to_channel_count(ChannelLayout::SevenOneFour)
        );
    }
}
