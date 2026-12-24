// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `udts` box, the DTS:X configuration, after `media/formats/mp4/dtsx.{h,cc}`.

use crate::media_log::MediaLog;
use media_formats_mp4_1::bit_reader::BitReader;

/// Channel bits in the DTS:X channel mask. Each bit is one speaker position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum DtsxChannelMask {
    C = 0x0000_0001,
    L = 0x0000_0002,
    R = 0x0000_0004,
    LS = 0x0000_0008,
    RS = 0x0000_0010,
    LFE1 = 0x0000_0020,
    CS = 0x0000_0040,
    LSR = 0x0000_0080,
    RSR = 0x0000_0100,
    LSS = 0x0000_0200,
    RSS = 0x0000_0400,
    LC = 0x0000_0800,
    RC = 0x0000_1000,
    LH = 0x0000_2000,
    CH = 0x0000_4000,
    RH = 0x0000_8000,
    LFE2 = 0x0001_0000,
    LW = 0x0002_0000,
    RW = 0x0004_0000,
    OH = 0x0008_0000,
    LHS = 0x0010_0000,
    RHS = 0x0020_0000,
    CHR = 0x0040_0000,
    LHR = 0x0080_0000,
    RHR = 0x0100_0000,
    CB = 0x0200_0000,
    LB = 0x0400_0000,
    RB = 0x0800_0000,
    LTF = 0x1000_0000,
    RTF = 0x2000_0000,
    LTR = 0x4000_0000,
    RTR = 0x8000_0000,
}

/// The DTS:X fields of the `udts` box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dtsx {
    // The DTS-UHD decoder profile needed to decode the stream.
    decoder_profile_code: u8,
    // The frame duration in samples, relative to the base sampling frequency.
    frame_duration: i32,
    // The largest audio payload, including headers and preambles. Not the
    // largest frame. Zero when the code is 7 or unknown.
    max_payload: i32,
    // The number of audio presentations in the stream.
    num_presentations: u32,
    // The channel layout of the default presentation, as a `DtsxChannelMask`
    // bit set.
    channel_mask: u32,
    // The sampling frequency of the stored samples, in Hz.
    sampling_frequency: i32,
}

impl Dtsx {
    /// Parses the `udts` box body in `data`. Returns false on error.
    pub fn parse(&mut self, data: &[u8], _media_log: &dyn MediaLog) -> bool {
        if data.is_empty() {
            return false;
        }
        // 2 + 3 + 5 + 32 + 1 + 2 + 8 bits of fixed fields, rounded up to bytes.
        if data.len() < (2 + 3 + 5 + 32 + 1 + 2 + 8) / 8 {
            return false;
        }

        let mut reader = BitReader::new(data);
        let Some(decoder_profile_code) = reader.read_bits(6) else {
            return false;
        };
        self.decoder_profile_code = decoder_profile_code as u8;

        let Some(frame_duration_code) = reader.read_bits(2) else {
            return false;
        };
        self.frame_duration = match frame_duration_code {
            0 => 512,
            1 => 1024,
            2 => 2048,
            3 => 4096,
            _ => 0,
        };

        let Some(max_payload_code) = reader.read_bits(3) else {
            return false;
        };
        self.max_payload = match max_payload_code {
            0 => 2048,
            1 => 4096,
            2 => 8192,
            3 => 16384,
            4 => 32768,
            5 => 65536,
            6 => 131072,
            // Code 7 and anything else mean no limit is given.
            _ => 0,
        };

        let Some(num_presentations) = reader.read_bits(5) else {
            return false;
        };
        self.num_presentations = num_presentations as u32;

        let Some(channel_mask) = reader.read_bits(32) else {
            return false;
        };
        self.channel_mask = channel_mask as u32;

        // The base frequency is 48000 Hz when the bit is set, else 44100 Hz.
        let Some(base_sampling_frequency_code) = reader.read_bits(1) else {
            return false;
        };
        let base_sampling_frequency = if base_sampling_frequency_code == 1 {
            48000
        } else {
            44100
        };

        let Some(sample_rate_mod_code) = reader.read_bits(2) else {
            return false;
        };
        // The modifier doubles the rate for each step: 1x, 2x, 4x or 8x.
        self.sampling_frequency = base_sampling_frequency * (1 << sample_rate_mod_code);
        true
    }

    /// The DTS-UHD decoder profile code.
    pub fn decoder_profile_code(&self) -> u8 {
        self.decoder_profile_code
    }

    /// The frame duration in samples, or zero for an unknown code.
    pub fn frame_duration(&self) -> i32 {
        self.frame_duration
    }

    /// The largest audio payload in bytes, or zero if no limit is given.
    pub fn max_payload(&self) -> i32 {
        self.max_payload
    }

    /// The number of audio presentations.
    pub fn num_presentations(&self) -> u32 {
        self.num_presentations
    }

    /// The channel mask of the default presentation.
    pub fn channel_mask(&self) -> u32 {
        self.channel_mask
    }

    /// The sampling frequency in Hz.
    pub fn sampling_frequency(&self) -> i32 {
        self.sampling_frequency
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::media_log::NullMediaLog;

    fn parse(data: &[u8]) -> (bool, Dtsx) {
        let mut dtsx = Dtsx::default();
        let ok = dtsx.parse(data, &NullMediaLog);
        (ok, dtsx)
    }

    #[test]
    fn no_input() {
        let (ok, _) = parse(&[]);
        assert!(!ok);
    }

    #[test]
    fn short_invalid_input() {
        let (ok, _) = parse(&[0x32, 0x44]);
        assert!(!ok);
    }

    #[test]
    fn normal_input() {
        let (ok, dtsx) = parse(&[0x01, 0x20, 0x00, 0x00, 0x00, 0x3f, 0x80, 0x00]);
        assert!(ok);
        assert_eq!(dtsx.decoder_profile_code(), 0);
        assert_eq!(dtsx.frame_duration(), 1024);
        assert_eq!(dtsx.max_payload(), 4096);
        assert_eq!(dtsx.num_presentations(), 0);
        assert_eq!(dtsx.channel_mask(), 63);
        assert_eq!(dtsx.sampling_frequency(), 48000);
    }

    #[test]
    fn sample_rate_mod() {
        // Bit 7 of byte 6 selects the 48000 Hz base. Bits 6 and 5 are the
        // modifier, so 1 gives 2x, 2 gives 4x and 3 gives 8x of 44100 Hz.
        let (ok, dtsx) = parse(&[0x01, 0x20, 0x00, 0x00, 0x00, 0x3f, 0xa0, 0x00]);
        assert!(ok);
        assert_eq!(dtsx.sampling_frequency(), 96000);

        let (ok, dtsx) = parse(&[0x01, 0x20, 0x00, 0x00, 0x00, 0x3f, 0xc0, 0x00]);
        assert!(ok);
        assert_eq!(dtsx.sampling_frequency(), 192000);

        let (ok, dtsx) = parse(&[0x01, 0x20, 0x00, 0x00, 0x00, 0x3f, 0x60, 0x00]);
        assert!(ok);
        assert_eq!(dtsx.sampling_frequency(), 352800);
    }

    #[test]
    fn channel_mask_bits_match_the_enum() {
        assert_eq!(DtsxChannelMask::C as u32 | DtsxChannelMask::L as u32, 0b11);
        assert_eq!(DtsxChannelMask::RTR as u32, 0x8000_0000);
    }
}
