// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! AC-3 configuration from the `dac3` box. Port of `media/formats/mp4/ac3.{h,cc}`.

use crate::ac3_constants::{AC3_AUDIO_CODING_MODE_SIZE, AC3_AUDIO_CODING_MODE_TABLE};
use crate::bit_reader::BitReader;
use crate::channel_layout::{ChannelLayout, ChannelLayoutConfig};

/// `limits::kMaxChannels` from `media/base/limits.h`, which is not part of
/// this slice.
const MAX_CHANNELS: u32 = 32;

/// Parses the AC3SpecificBox (`dac3`) of an AC-3 track.
#[derive(Clone, Copy, Debug)]
pub struct Ac3 {
    /// The channel count from the compressed audio stream.
    channel_count: u32,
    channel_layout: ChannelLayout,
}

impl Default for Ac3 {
    fn default() -> Self {
        Self {
            channel_count: 0,
            channel_layout: ChannelLayout::Unsupported,
        }
    }
}

/// Returns `false` from the enclosing function when the check fails.
macro_rules! rcheck {
    ($cond:expr) => {
        if !($cond) {
            return false;
        }
    };
}

impl Ac3 {
    /// Creates a parser with no configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses the `dac3` payload in `data` (ETSI TS 102 366 F.4).
    ///
    /// The C++ also takes a `MediaLog`. It never writes to it, so it is not
    /// taken here.
    pub fn parse(&mut self, data: &[u8]) -> bool {
        if data.is_empty() {
            return false;
        }

        // AC3SpecificBox, as in ETSI TS 102 366 F.4:
        //   fscod           2 bits
        //   bsid            5 bits
        //   bsmod           3 bits
        //   acmod           3 bits
        //   lfeon           1 bits
        //   bit_rate_code   5 bits
        //   reserved        5 bits
        if data.len() * 8 < 2 + 5 + 3 + 3 + 1 + 5 + 5 {
            return false;
        }

        let mut reader = BitReader::new(data);

        // Skip fscod, bsid, bsmod.
        rcheck!(reader.skip_bits(2 + 5 + 3));

        let Some(acmod) = reader.read_u8(3) else {
            return false;
        };
        if usize::from(acmod) >= AC3_AUDIO_CODING_MODE_SIZE {
            return false;
        }

        let Some(lfeon) = reader.read_u8(1) else {
            return false;
        };

        let Some(&layout) = AC3_AUDIO_CODING_MODE_TABLE
            .get(usize::from(lfeon))
            .and_then(|row| row.get(usize::from(acmod)))
        else {
            return false;
        };
        self.channel_layout = layout;
        rcheck!(self.channel_layout > ChannelLayout::Unsupported);
        self.channel_count = self.channel_layout.channel_count();
        rcheck!((1..=MAX_CHANNELS).contains(&self.channel_count));

        // Skip bit_rate_code, reserved.
        rcheck!(reader.skip_bits(5 + 5));
        true
    }

    /// The channel count.
    pub fn channel_count(&self) -> u32 {
        self.channel_count
    }

    /// The channel layout.
    pub fn channel_layout(&self) -> ChannelLayoutConfig {
        ChannelLayoutConfig::from_layout(self.channel_layout)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn no_input_test() {
        let mut ac3 = Ac3::new();
        assert!(!ac3.parse(&[]));
    }

    #[test]
    fn short_invalid_input_test() {
        let mut ac3 = Ac3::new();
        assert!(!ac3.parse(&[0x50, 0x11]));
    }

    #[test]
    fn normal_input_test() {
        let mut ac3 = Ac3::new();
        assert!(ac3.parse(&[0x50, 0x11, 0x40]));
        assert_eq!(ac3.channel_count(), 2);
    }

    #[test]
    fn channel_layout_mono_test() {
        let mut ac3 = Ac3::new();
        assert!(ac3.parse(&[0x10, 0x08, 0xc0]));
        assert_eq!(ac3.channel_count(), 1);
        assert_eq!(ac3.channel_layout(), ChannelLayoutConfig::mono());
    }

    #[test]
    fn channel_layout_stereo_test() {
        let mut ac3 = Ac3::new();
        assert!(ac3.parse(&[0x10, 0x11, 0x40]));
        assert_eq!(ac3.channel_count(), 2);
        assert_eq!(ac3.channel_layout(), ChannelLayoutConfig::stereo());
    }

    #[test]
    fn channel_layout_surround_test() {
        let mut ac3 = Ac3::new();
        assert!(ac3.parse(&[0x10, 0x19, 0xa0]));
        assert_eq!(ac3.channel_count(), 3);
        assert_eq!(
            ac3.channel_layout(),
            ChannelLayoutConfig::from_layout(ChannelLayout::Surround)
        );
    }

    #[test]
    fn channel_layout_2point1_test() {
        let mut ac3 = Ac3::new();
        assert!(ac3.parse(&[0x10, 0x15, 0x40]));
        assert_eq!(ac3.channel_count(), 3);
        assert_eq!(
            ac3.channel_layout(),
            ChannelLayoutConfig::from_layout(ChannelLayout::TwoPointOne)
        );
    }

    #[test]
    fn channel_layout_2_2_test() {
        let mut ac3 = Ac3::new();
        assert!(ac3.parse(&[0x10, 0x31, 0xc0]));
        assert_eq!(ac3.channel_count(), 4);
        assert_eq!(
            ac3.channel_layout(),
            ChannelLayoutConfig::from_layout(ChannelLayout::TwoTwo)
        );
    }

    #[test]
    fn channel_layout_4_0_test() {
        let mut ac3 = Ac3::new();
        assert!(ac3.parse(&[0x10, 0x29, 0xc0]));
        assert_eq!(ac3.channel_count(), 4);
        assert_eq!(
            ac3.channel_layout(),
            ChannelLayoutConfig::from_layout(ChannelLayout::FourZero)
        );
    }

    #[test]
    fn channel_layout_5_0_test() {
        let mut ac3 = Ac3::new();
        assert!(ac3.parse(&[0x10, 0x39, 0xe0]));
        assert_eq!(ac3.channel_count(), 5);
        assert_eq!(
            ac3.channel_layout(),
            ChannelLayoutConfig::from_layout(ChannelLayout::FiveZero)
        );
    }

    #[test]
    fn channel_layout_5_1_test() {
        let mut ac3 = Ac3::new();
        assert!(ac3.parse(&[0x10, 0x3d, 0xc0]));
        assert_eq!(ac3.channel_count(), 6);
        assert_eq!(
            ac3.channel_layout(),
            ChannelLayoutConfig::from_layout(ChannelLayout::FiveOne)
        );
    }
}
