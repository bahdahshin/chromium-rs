// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/ac3/ac3_util.h` and `ac3_util.cc`.
//!
//! The C++ `CHECK`s are `assert!`s here. The C++ logging calls (`DVLOG`) are
//! not ported.

use media_base_s6::bit_reader::BitReader;

/// `kHeaderSizeInByte`: the number of bytes that a sync frame header needs.
const HEADER_SIZE_IN_BYTE: usize = 8;
const AUDIO_SAMPLES_PER_AUDIO_BLOCK: usize = 256;
const AUDIO_SAMPLE_PER_AC3_SYNC_FRAME: usize = 6 * AUDIO_SAMPLES_PER_AUDIO_BLOCK;

/// `kBlocksPerSyncFrame`: the number of audio blocks for each E-AC-3 code.
const BLOCKS_PER_SYNC_FRAME: [usize; 4] = [1, 2, 3, 6];

/// `kSampleRate`: the sample rate of each `fscod` code.
const SAMPLE_RATE: [i32; 3] = [48000, 44100, 32000];

/// `kBitrate`: the bit rate in kbit/s of each frame size code divided by 2.
const BITRATE: [i32; 19] = [
    32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640,
];

/// `kSyncFrameSizeInWordsFor44kHz`: the frame size in 16-bit words of each
/// frame size code at 44.1 kHz.
const SYNC_FRAME_SIZE_IN_WORDS_FOR_44KHZ: [usize; 38] = [
    69, 70, 87, 88, 104, 105, 121, 122, 139, 140, 174, 175, 208, 209, 243, 244, 278, 279, 348, 349,
    417, 418, 487, 488, 557, 558, 696, 697, 835, 836, 975, 976, 1114, 1115, 1253, 1254, 1393, 1394,
];

/// The fields of an AC-3 or E-AC-3 sync frame header.
struct Ac3Header {
    /// bit[5:15] for E-AC-3.
    eac3_frame_size_code: u32,
    /// bit[16:17] for (E-)AC-3.
    sample_rate_code: u32,
    /// bit[18:23] for AC-3.
    ac3_frame_size_code: u32,
    /// bit[18:19] for E-AC-3.
    eac3_number_of_audio_block_code: u32,
    parsing_succeeded: bool,
}

impl Ac3Header {
    /// Parses the header at the start of `data`. `data` must hold at least
    /// `HEADER_SIZE_IN_BYTE` bytes, and must start with the sync word 0x0B77.
    ///
    /// # Panics
    ///
    /// Panics if `data` is shorter than 8 bytes or does not start with the
    /// sync word, as the C++ `CHECK`s do.
    fn new(data: &[u8]) -> Self {
        assert!(data.len() >= HEADER_SIZE_IN_BYTE);

        let mut reader = BitReader::new(data);
        let mut parsing_succeeded = true;

        let mut sync_word: u16 = 0;
        parsing_succeeded &= reader.read_bits(16, &mut sync_word);
        assert_eq!(sync_word, 0x0B77);

        let mut eac3_frame_size_code: u32 = 0;
        let mut sample_rate_code: u32 = 0;
        let mut ac3_frame_size_code: u32 = 0;
        parsing_succeeded &= reader.skip_bits(5);
        parsing_succeeded &= reader.read_bits(11, &mut eac3_frame_size_code);
        parsing_succeeded &= reader.read_bits(2, &mut sample_rate_code);
        parsing_succeeded &= reader.read_bits(6, &mut ac3_frame_size_code);

        // The C++ member is not set when parsing fails. It is 0 here.
        let eac3_number_of_audio_block_code = if parsing_succeeded {
            ac3_frame_size_code >> 4
        } else {
            0
        };

        Ac3Header {
            eac3_frame_size_code,
            sample_rate_code,
            ac3_frame_size_code,
            eac3_number_of_audio_block_code,
            parsing_succeeded,
        }
    }

    fn eac3_frame_size_code(&self) -> u32 {
        self.eac3_frame_size_code
    }

    fn sample_rate_code(&self) -> u32 {
        self.sample_rate_code
    }

    /// # Panics
    ///
    /// Panics if the sample rate code is 3, as the C++ `CHECK_NE` does.
    fn eac3_number_of_audio_block_code(&self) -> u32 {
        assert_ne!(self.sample_rate_code, 3);
        self.eac3_number_of_audio_block_code
    }

    fn ac3_frame_size_code(&self) -> u32 {
        self.ac3_frame_size_code
    }

    fn had_parsing_error(&self) -> bool {
        !self.parsing_succeeded
    }
}

/// `FindNextSyncWord`: returns the data from the next 0x0B77 sync word on, or
/// an empty slice if there is none.
fn find_next_sync_word(data: &[u8]) -> &[u8] {
    let mut remaining_data = data;
    while remaining_data.len() >= 2 {
        if remaining_data[0] == 0x0B && remaining_data[1] == 0x77 {
            return remaining_data;
        } else if remaining_data[1] != 0x0B {
            remaining_data = &remaining_data[2..];
        } else {
            remaining_data = &remaining_data[1..];
        }
    }
    &[]
}

/// `ParseEac3SyncFrameSampleCount`.
fn parse_eac3_sync_frame_sample_count(header: &Ac3Header) -> usize {
    assert!(!header.had_parsing_error());
    let blocks = if header.sample_rate_code() == 0x03 {
        6
    } else {
        // The code is two bits, so the lookup is in range.
        BLOCKS_PER_SYNC_FRAME
            .get(header.eac3_number_of_audio_block_code() as usize)
            .copied()
            .unwrap_or(0)
    };
    AUDIO_SAMPLES_PER_AUDIO_BLOCK * blocks
}

/// `ParseEac3SyncFrameSize`.
fn parse_eac3_sync_frame_size(header: &Ac3Header) -> usize {
    assert!(!header.had_parsing_error());
    2 * (header.eac3_frame_size_code() as usize + 1)
}

/// `GetAc3SyncFrameSampleCount`.
const fn get_ac3_sync_frame_sample_count() -> usize {
    AUDIO_SAMPLE_PER_AC3_SYNC_FRAME
}

/// `ParseAc3SyncFrameSize`: the frame size in bytes, or `None` if the header
/// is invalid.
fn parse_ac3_sync_frame_size(header: &Ac3Header) -> Option<usize> {
    assert!(!header.had_parsing_error());

    let sample_rate_code = header.sample_rate_code() as usize;
    let frame_size_code = header.ac3_frame_size_code() as usize;
    if sample_rate_code >= SAMPLE_RATE.len()
        || frame_size_code >= SYNC_FRAME_SIZE_IN_WORDS_FOR_44KHZ.len()
    {
        return None;
    }

    // See http://atsc.org/wp-content/uploads/2015/03/A52-201212-17.pdf table
    // 5.18, frame size code table.
    let sample_rate = SAMPLE_RATE[sample_rate_code];
    if sample_rate == 44100 {
        return Some(2 * SYNC_FRAME_SIZE_IN_WORDS_FOR_44KHZ[frame_size_code]);
    }

    // The bit rate table has one entry for each pair of frame size codes, and
    // the frame size code is below 38, so the lookup is in range.
    let bitrate = BITRATE.get(frame_size_code / 2).copied().unwrap_or(0) as usize;
    if sample_rate == 32000 {
        return Some(6 * bitrate);
    }

    // sample_rate == 48000
    Some(4 * bitrate)
}

/// `ParseTotalSampleCount`: the total number of samples in `data`, for AC-3 or,
/// if `is_eac3` is true, for E-AC-3.
fn parse_total_sample_count(data: &[u8], is_eac3: bool) -> usize {
    if data.len() < HEADER_SIZE_IN_BYTE {
        // Also covers the empty case.
        return 0;
    }

    let mut remaining_data = find_next_sync_word(data);
    let mut total_sample_count: usize = 0;

    while remaining_data.len() > HEADER_SIZE_IN_BYTE {
        let header = Ac3Header::new(remaining_data);
        // The data holds at least `HEADER_SIZE_IN_BYTE` bytes, so this does not
        // fail.
        assert!(!header.had_parsing_error());

        let frame_size = if is_eac3 {
            parse_eac3_sync_frame_size(&header)
        } else {
            parse_ac3_sync_frame_size(&header).unwrap_or(0)
        };
        let sample_count = if is_eac3 {
            parse_eac3_sync_frame_sample_count(&header)
        } else {
            get_ac3_sync_frame_sample_count()
        };

        if frame_size > 0 && sample_count > 0 {
            if remaining_data.len() < frame_size {
                // Incomplete frame.
                break;
            }
            remaining_data = &remaining_data[frame_size..];
            total_sample_count += sample_count;
        } else {
            // Invalid frame: skip 2 bytes to find the next sync word.
            remaining_data = &remaining_data[2..];
        }

        remaining_data = find_next_sync_word(remaining_data);
    }

    total_sample_count
}

/// The AC-3 and E-AC-3 sample counting functions of the C++ `Ac3Util` class.
/// The class has no state, so it is a unit struct here.
pub struct Ac3Util;

impl Ac3Util {
    /// Returns the total number of audio samples in `data`, which contains
    /// several complete AC-3 sync frames.
    pub fn parse_total_ac3_sample_count(data: &[u8]) -> usize {
        parse_total_sample_count(data, false)
    }

    /// Returns the total number of audio samples in `data`, which contains
    /// several complete E-AC-3 sync frames.
    pub fn parse_total_eac3_sample_count(data: &[u8]) -> usize {
        parse_total_sample_count(data, true)
    }
}

#[cfg(test)]
#[path = "ac3_util_tests.rs"]
mod tests;
