// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `ddts` box, the DTS configuration, after `media/formats/mp4/dts.{h,cc}`.

use crate::media_log::MediaLog;
use media_formats_mp4_1::bit_reader::BitReader;

/// The DTS fields of the `ddts` box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dts {
    // The highest sampling frequency in the stream, in Hz.
    dts_sampling_frequency: u32,
    // The peak bit rate in bits per second. Zero if unknown. If the stream is
    // constant bit rate, this equals `avg_bitrate`.
    max_bitrate: u32,
    // The average bit rate in bits per second.
    avg_bitrate: u32,
    // The bit depth of the rendered audio. Usually 24 for DTS.
    pcm_sample_depth: u8,
    // The number of samples in one access unit at `dts_sampling_frequency`.
    frame_duration: i32,
}

impl Dts {
    /// Parses the `ddts` box body in `data`. Returns false on error.
    ///
    /// The C++ has the same check on the length, which is 14 bytes.
    pub fn parse(&mut self, data: &[u8], _media_log: &dyn MediaLog) -> bool {
        if data.is_empty() {
            return false;
        }
        // 32 + 32 + 32 + 8 + 2 bits of fixed fields, then 8 more bits.
        if data.len() < (32 * 3 + 8 + 2 + 8) / 8 {
            return false;
        }

        let mut reader = BitReader::new(data);
        let Some(sampling_frequency) = reader.read_bits(32) else {
            return false;
        };
        self.dts_sampling_frequency = sampling_frequency as u32;
        let Some(max_bitrate) = reader.read_bits(32) else {
            return false;
        };
        self.max_bitrate = max_bitrate as u32;
        let Some(avg_bitrate) = reader.read_bits(32) else {
            return false;
        };
        self.avg_bitrate = avg_bitrate as u32;
        let Some(pcm_sample_depth) = reader.read_bits(8) else {
            return false;
        };
        self.pcm_sample_depth = pcm_sample_depth as u8;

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
        true
    }

    /// The sampling frequency in Hz.
    pub fn sampling_frequency(&self) -> u32 {
        self.dts_sampling_frequency
    }

    /// The peak bit rate in bits per second, or zero if unknown.
    pub fn max_bitrate(&self) -> u32 {
        self.max_bitrate
    }

    /// The average bit rate in bits per second.
    pub fn avg_bitrate(&self) -> u32 {
        self.avg_bitrate
    }

    /// The bit depth of the rendered audio.
    pub fn pcm_sample_depth(&self) -> u8 {
        self.pcm_sample_depth
    }

    /// The number of samples in one access unit. Zero for an unknown code.
    pub fn frame_duration(&self) -> i32 {
        self.frame_duration
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::media_log::NullMediaLog;

    fn parse(data: &[u8]) -> (bool, Dts) {
        let mut dts = Dts::default();
        let ok = dts.parse(data, &NullMediaLog);
        (ok, dts)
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
        let data = [
            0x00, 0x00, 0xbb, 0x80, 0x00, 0x0b, 0xb8, 0x00, 0x00, 0x0b, 0xb8, 0x00, 0x18, 0x03,
            0x24, 0x40,
        ];
        let (ok, dts) = parse(&data);
        assert!(ok);
        assert_eq!(dts.sampling_frequency(), 48000);
        assert_eq!(dts.max_bitrate(), 768000);
        assert_eq!(dts.avg_bitrate(), 768000);
        assert_eq!(dts.pcm_sample_depth(), 24);
        assert_eq!(dts.frame_duration(), 512);
    }
}
