// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `dec3` box, the E-AC-3 configuration, after `media/formats/mp4/eac3.{h,cc}`.

use crate::channel_layout::ChannelLayout;
use crate::media_log::MediaLog;
use media_formats_mp4_1::bit_reader::BitReader;

/// The largest channel count the parser accepts. The C++ `limits::kMaxChannels`.
const MAX_CHANNELS: u32 = 32;

/// The number of coding modes in the AC-3 table (`acmod`, 3 bits).
const AC3_AUDIO_CODING_MODE_SIZE: usize = 8;

/// The AC-3 coding mode table, indexed by `[lfeon][acmod]`. The C++
/// `kAC3AudioCodingModeTable`. The C++ table is in `ac3_constants.cc`, which
/// is part of the `media-formats-mp4-1` slice, and its layouts are not all in
/// that crate's enum, so the table is copied here.
const AC3_AUDIO_CODING_MODE_TABLE: [[ChannelLayout; AC3_AUDIO_CODING_MODE_SIZE]; 2] = [
    [
        // Ch1, Ch2 (aka. Dual Mono)
        ChannelLayout::Stereo,
        // C
        ChannelLayout::Mono,
        // L, R
        ChannelLayout::Stereo,
        // L, C, R
        ChannelLayout::Surround,
        // L, R, S
        ChannelLayout::TwoOne,
        // L, C, R, S
        ChannelLayout::FourZero,
        // L, R, Ls, Rs
        ChannelLayout::TwoTwo,
        // L, C, R, Ls, Rs
        ChannelLayout::FiveZero,
    ],
    [
        // Ch1, Ch2, LFE
        ChannelLayout::TwoPointOne,
        // C, LFE
        ChannelLayout::OneOne,
        // L, R, LFE
        ChannelLayout::TwoPointOne,
        // L, C, R, LFE
        ChannelLayout::ThreeOne,
        // L, R, S, LFE
        ChannelLayout::ThreeOneBack,
        // L, C, R, S, LFE
        ChannelLayout::FourOne,
        // L, R, Ls, Rs, LFE
        ChannelLayout::FourOneQuadSide,
        // L, C, R, Ls, Rs, LFE
        ChannelLayout::FiveOne,
    ],
];

/// The channel locations of a dependent substream, in the `chan_loc` field.
/// The C++ `EC3DependentSubstreamChannelLocation`.
const EC3_CHAN_LOC_LC_RC: u16 = 1;
const EC3_CHAN_LOC_LRS_RRS: u16 = 2;
const EC3_CHAN_LOC_CS: u16 = 4;

/// The E-AC-3 channel count and layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Eac3 {
    // The channel count stored in the compressed audio stream.
    channel_count: u32,
    channel_layout: ChannelLayout,
}

impl Default for Eac3 {
    fn default() -> Self {
        Self {
            channel_count: 0,
            channel_layout: ChannelLayout::Unsupported,
        }
    }
}

impl Eac3 {
    /// Parses the `dec3` box body in `data`. Returns false on error.
    ///
    /// On failure, the fields may already have been changed, as in the C++.
    pub fn parse(&mut self, data: &[u8], _media_log: &dyn MediaLog) -> bool {
        if data.is_empty() {
            return false;
        }
        // The EC3SpecificBox is in ETSI TS 102 366, clause F.6. The fixed
        // part is data_rate (13 bits) and num_ind_sub (3 bits), then one
        // independent substream of 2+5+1+1+3+3+1+3+4+1 bits or more. At least
        // one independent substream is always present.
        if data.len() * 8 < 13 + 3 + (2 + 5 + 1 + 1 + 3 + 3 + 1 + 3 + 4 + 1) {
            return false;
        }

        let mut reader = BitReader::new(data);
        // data_rate is not needed.
        if !reader.skip_bits(13) {
            return false;
        }
        let Some(num_ind_sub) = reader.read_bits(3) else {
            return false;
        };

        let mut max_channel_layout = ChannelLayout::Unsupported;
        let mut max_channel_count: u32 = 0;
        // num_ind_sub is the number of substreams minus one.
        for _ in 0..=num_ind_sub {
            // fscod, bsid, reserved, asvc and bsmod are not needed.
            if !reader.skip_bits(2 + 5 + 1 + 1 + 3) {
                return false;
            }
            let Some(acmod) = reader.read_bits(3) else {
                return false;
            };
            let Some(lfeon) = reader.read_bits(1) else {
                return false;
            };
            // acmod is 3 bits, so it always indexes the table.
            let Some(mut channel_layout) = AC3_AUDIO_CODING_MODE_TABLE
                .get(lfeon as usize)
                .and_then(|row| row.get(acmod as usize))
                .copied()
            else {
                return false;
            };
            let mut channel_count = channel_layout.channel_count();

            // Use the layout with the most channels when possible.
            if channel_count > max_channel_count {
                max_channel_layout = channel_layout;
                max_channel_count = channel_count;
            }

            // reserved
            if !reader.skip_bits(3) {
                return false;
            }
            let Some(num_dep_sub) = reader.read_bits(4) else {
                return false;
            };
            if num_dep_sub == 0 {
                // reserved
                if !reader.skip_bits(1) {
                    return false;
                }
                continue;
            }
            let Some(chan_loc) = reader.read_bits(9) else {
                return false;
            };
            if chan_loc == 0 {
                // No extra channel location information.
                continue;
            }

            // When chan_loc is set, acmod must be the largest value.
            if acmod != (AC3_AUDIO_CODING_MODE_SIZE - 1) as u64 {
                return false;
            }
            let lfe = lfeon == 1;
            // A location that is not known is ignored, so the independent
            // substream's layout is kept.
            if chan_loc == u64::from(EC3_CHAN_LOC_LRS_RRS) {
                channel_layout = if lfe {
                    ChannelLayout::SevenOne
                } else {
                    ChannelLayout::SevenZero
                };
            } else if chan_loc == u64::from(EC3_CHAN_LOC_LC_RC) {
                channel_layout = if lfe {
                    ChannelLayout::SevenOneWide
                } else {
                    ChannelLayout::SevenZeroFront
                };
            } else if chan_loc == u64::from(EC3_CHAN_LOC_CS) {
                channel_layout = if lfe {
                    ChannelLayout::SixOne
                } else {
                    ChannelLayout::SixZero
                };
            }
            channel_count = channel_layout.channel_count();

            if channel_count > max_channel_count {
                max_channel_layout = channel_layout;
                max_channel_count = channel_count;
            }
        }

        self.channel_layout = max_channel_layout;
        // A layout must have been found. The check is on the C++ enum order,
        // and `Unsupported` is the value that is never a real layout.
        if self.channel_layout <= ChannelLayout::Unsupported {
            return false;
        }
        self.channel_count = max_channel_count;
        if !(1..=MAX_CHANNELS).contains(&self.channel_count) {
            return false;
        }
        true
    }

    /// The channel count.
    pub fn channel_count(&self) -> u32 {
        self.channel_count
    }

    /// The channel layout.
    pub fn channel_layout(&self) -> ChannelLayout {
        self.channel_layout
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::media_log::NullMediaLog;

    fn parse(data: &[u8]) -> (bool, Eac3) {
        let mut eac3 = Eac3::default();
        let ok = eac3.parse(data, &NullMediaLog);
        (ok, eac3)
    }

    #[test]
    fn no_input() {
        let (ok, _) = parse(&[]);
        assert!(!ok);
    }

    #[test]
    fn short_invalid_input() {
        let (ok, _) = parse(&[0x06, 0xC8]);
        assert!(!ok);
    }

    #[test]
    fn normal_input() {
        let (ok, eac3) = parse(&[0x06, 0xC8, 0x60, 0x04, 0x00]);
        assert!(ok);
        assert_eq!(eac3.channel_count(), 2);
    }

    #[test]
    fn channel_layout_mono() {
        let (ok, eac3) = parse(&[0x03, 0x00, 0x20, 0x02, 0x00]);
        assert!(ok);
        assert_eq!(eac3.channel_count(), 1);
        assert_eq!(eac3.channel_layout(), ChannelLayout::Mono);
    }

    #[test]
    fn channel_layout_stereo() {
        let (ok, eac3) = parse(&[0x06, 0x00, 0x20, 0x04, 0x00]);
        assert!(ok);
        assert_eq!(eac3.channel_count(), 2);
        assert_eq!(eac3.channel_layout(), ChannelLayout::Stereo);
    }

    #[test]
    fn channel_layout_surround() {
        let (ok, eac3) = parse(&[0x0a, 0x00, 0x20, 0x06, 0x00]);
        assert!(ok);
        assert_eq!(eac3.channel_count(), 3);
        assert_eq!(eac3.channel_layout(), ChannelLayout::Surround);
    }

    #[test]
    fn channel_layout_2point1() {
        let (ok, eac3) = parse(&[0x06, 0x00, 0x20, 0x05, 0x00]);
        assert!(ok);
        assert_eq!(eac3.channel_count(), 3);
        assert_eq!(eac3.channel_layout(), ChannelLayout::TwoPointOne);
    }

    #[test]
    fn channel_layout_2_2() {
        let (ok, eac3) = parse(&[0x0c, 0x00, 0x20, 0x0c, 0x00]);
        assert!(ok);
        assert_eq!(eac3.channel_count(), 4);
        assert_eq!(eac3.channel_layout(), ChannelLayout::TwoTwo);
    }

    #[test]
    fn channel_layout_4_0() {
        let (ok, eac3) = parse(&[0x0c, 0x00, 0x20, 0x0a, 0x00]);
        assert!(ok);
        assert_eq!(eac3.channel_count(), 4);
        assert_eq!(eac3.channel_layout(), ChannelLayout::FourZero);
    }

    #[test]
    fn channel_layout_5_0() {
        let (ok, eac3) = parse(&[0x0e, 0x00, 0x20, 0x0e, 0x00]);
        assert!(ok);
        assert_eq!(eac3.channel_count(), 5);
        assert_eq!(eac3.channel_layout(), ChannelLayout::FiveZero);
    }

    #[test]
    fn channel_layout_5_1() {
        let (ok, eac3) = parse(&[0x0e, 0x00, 0x20, 0x0f, 0x00]);
        assert!(ok);
        assert_eq!(eac3.channel_count(), 6);
        assert_eq!(eac3.channel_layout(), ChannelLayout::FiveOne);
    }

    #[test]
    fn channel_layout_7_1() {
        let (ok, eac3) = parse(&[0x08, 0xa8, 0x20, 0x0f, 0x02, 0x02]);
        assert!(ok);
        assert_eq!(eac3.channel_count(), 8);
        assert_eq!(eac3.channel_layout(), ChannelLayout::SevenOne);
    }
}
