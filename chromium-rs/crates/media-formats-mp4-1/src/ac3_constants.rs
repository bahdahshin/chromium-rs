// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants for AC-3 and E-AC-3 in MP4. Port of
//! `media/formats/mp4/ac3_constants.{h,cc}`.

use crate::channel_layout::ChannelLayout;

/// The channel locations that dependent substreams carry beyond the standard
/// 5.1 channels (ETSI TS 102 366 F.6.2.13, Table F.6.1). The values are bit
/// flags, as in the C++ enum.
pub const EC3_CHAN_LOC_LC_RC: u16 = 1; // Lc/Rc pair.
pub const EC3_CHAN_LOC_LRS_RRS: u16 = 2; // Lrs/Rrs pair.
pub const EC3_CHAN_LOC_CS: u16 = 4; // Cs.
pub const EC3_CHAN_LOC_TS: u16 = 8; // Ts.
pub const EC3_CHAN_LOC_LSD_RSD: u16 = 16; // Lsd/Rsd pair.
pub const EC3_CHAN_LOC_LW_RW: u16 = 32; // Lw/Rw pair.
pub const EC3_CHAN_LOC_LVH_RVH: u16 = 64; // Lvh/Rvh pair.
pub const EC3_CHAN_LOC_CVH: u16 = 128; // Cvh.
pub const EC3_CHAN_LOC_LFE2: u16 = 256; // LFE2.

/// The size of the `lfeon` field: one bit, so two values (F.4.2.6).
pub const AC3_LFE_SIZE: usize = 2;

/// The size of the `acmod` field: three bits, so eight values (4.4.2.3).
pub const AC3_AUDIO_CODING_MODE_SIZE: usize = 8;

/// Channel layout for each `(lfeon, acmod)` pair. The first index is
/// `lfeon`, the second is `acmod`.
///
/// For example, 5.1 has an LFE channel, so `lfeon` is 1, and the five other
/// channels are L, C, R, Ls and Rs with `acmod` 7. So the entry at `[1][7]`
/// is `FiveOne`.
pub const AC3_AUDIO_CODING_MODE_TABLE: [[ChannelLayout; AC3_AUDIO_CODING_MODE_SIZE]; AC3_LFE_SIZE] = [
    [
        ChannelLayout::Stereo,   // Ch1, Ch2 (aka. Dual Mono).
        ChannelLayout::Mono,     // C.
        ChannelLayout::Stereo,   // L, R.
        ChannelLayout::Surround, // L, C, R.
        ChannelLayout::TwoOne,   // L, R, S.
        ChannelLayout::FourZero, // L, C, R, S.
        ChannelLayout::TwoTwo,   // L, R, Ls, Rs.
        ChannelLayout::FiveZero, // L, C, R, Ls, Rs.
    ],
    [
        ChannelLayout::TwoPointOne,     // Ch1, Ch2, LFE.
        ChannelLayout::OneOne,          // C, LFE.
        ChannelLayout::TwoPointOne,     // L, R, LFE.
        ChannelLayout::ThreeOne,        // L, C, R, LFE.
        ChannelLayout::ThreeOneBack,    // L, R, S, LFE.
        ChannelLayout::FourOne,         // L, C, R, S, LFE.
        ChannelLayout::FourOneQuadSide, // L, R, Ls, Rs, LFE.
        ChannelLayout::FiveOne,         // L, C, R, Ls, Rs, LFE.
    ],
];
