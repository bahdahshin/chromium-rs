// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/mpeg/adts_constants.h`: the sizes, sample rates and
//! channel layouts of ADTS (AAC) frames.

use media_base_s1::channel_layout::ChannelLayout;

/// `kADTSHeaderMinSize`.
pub const ADTS_HEADER_MIN_SIZE: usize = 7;
/// `kADTSHeaderSizeNoCrc`.
pub const ADTS_HEADER_SIZE_NO_CRC: usize = 7;
/// `kADTSHeaderSizeWithCrc`.
pub const ADTS_HEADER_SIZE_WITH_CRC: usize = 9;
/// `kSamplesPerAACFrame`.
pub const SAMPLES_PER_AAC_FRAME: i32 = 1024;

/// `kADTSFrequencyTable`: the sample rates, indexed by the frequency index of
/// the header.
pub const ADTS_FREQUENCY_TABLE: [i32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

/// `kADTSChannelLayoutTable`: the channel layouts, indexed by the channel
/// configuration of the header.
pub const ADTS_CHANNEL_LAYOUT_TABLE: [ChannelLayout; 8] = [
    ChannelLayout::None,
    ChannelLayout::Mono,
    ChannelLayout::Stereo,
    ChannelLayout::Surround,
    ChannelLayout::FourZero,
    ChannelLayout::FiveZeroBack,
    ChannelLayout::FiveOneBack,
    ChannelLayout::SevenOne,
];
