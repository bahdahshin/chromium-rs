// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `ac3_util`.
//!
//! The C++ tests read `bear.ac3` and `bear.eac3`, which are not in the source
//! tree. The streams here are made of frames with the same header fields as
//! those files, and the same frame sizes (834 and 870 bytes), so the expected
//! sample counts are the same.

use super::*;

/// The sample count of one frame: 6 audio blocks of 256 samples.
const PCM_FRAME_COUNT: usize = 1536;

/// Bytes of one AC-3 frame: 44.1 kHz, frame size code 20, 417 words.
const AC3_FRAME_SIZE: usize = 834;

/// Bytes of one E-AC-3 frame: `frmsiz` 434, so 2 * (434 + 1) bytes.
const EAC3_FRAME_SIZE: usize = 870;

/// Writes `value` into `buf` at bit `pos`, most significant bit first.
fn put_bits(buf: &mut [u8], pos: usize, value: u32, num_bits: usize) {
    for i in 0..num_bits {
        let bit = (value >> (num_bits - 1 - i)) & 1;
        let at = pos + i;
        if bit != 0 {
            buf[at / 8] |= 0x80 >> (at % 8);
        }
    }
}

/// One AC-3 frame: sync word 0x0B77, `fscod` 1 (44.1 kHz) and `frmsizecod` 20.
fn ac3_frame() -> Vec<u8> {
    let mut buf = vec![0u8; AC3_FRAME_SIZE];
    put_bits(&mut buf, 0, 0x0B77, 16);
    // bsid, bsmod, acmod and the others are skipped: 5 bits after the sync word.
    put_bits(&mut buf, 21, 0, 11); // frmsiz, unused by AC-3
    put_bits(&mut buf, 32, 1, 2); // fscod: 44.1 kHz
    put_bits(&mut buf, 34, 20, 6); // frmsizecod
    buf
}

/// One E-AC-3 frame: sync word 0x0B77, `frmsiz` 434, `fscod` 0 and
/// `numblkscod` 3 (six blocks).
fn eac3_frame() -> Vec<u8> {
    let mut buf = vec![0u8; EAC3_FRAME_SIZE];
    put_bits(&mut buf, 0, 0x0B77, 16);
    put_bits(&mut buf, 21, 434, 11); // frmsiz
    put_bits(&mut buf, 32, 0, 2); // fscod: 48 kHz
    put_bits(&mut buf, 34, 3 << 4, 6); // numblkscod in the top two bits
    buf
}

fn stream(frame: &[u8], count: usize) -> Vec<u8> {
    let mut data = Vec::new();
    for _ in 0..count {
        data.extend_from_slice(frame);
    }
    data
}

#[test]
fn parse_total_ac3_sample_count() {
    for count in 1..=3 {
        let data = stream(&ac3_frame(), count);
        assert_eq!(
            count * PCM_FRAME_COUNT,
            Ac3Util::parse_total_ac3_sample_count(&data)
        );
    }
}

#[test]
fn parse_total_eac3_sample_count() {
    for count in 1..=3 {
        let data = stream(&eac3_frame(), count);
        assert_eq!(
            count * PCM_FRAME_COUNT,
            Ac3Util::parse_total_eac3_sample_count(&data)
        );
    }
}

#[test]
fn parse_total_eac3_sample_count_missing_data() {
    for count in 1..=3 {
        let valid_file = stream(&eac3_frame(), count);
        // Remove 1 byte from the end of the file.
        let missing_frame_file = &valid_file[..valid_file.len() - 1];

        // The last frame should not be included in the total if the data is
        // insufficient.
        let expected_partial_frame_count = (count - 1) * PCM_FRAME_COUNT;
        assert_eq!(
            expected_partial_frame_count,
            Ac3Util::parse_total_eac3_sample_count(missing_frame_file)
        );

        // The first frame is skipped if its header is invalid.
        let bad_first_header_file = &valid_file[1..];
        assert_eq!(
            expected_partial_frame_count,
            Ac3Util::parse_total_eac3_sample_count(bad_first_header_file)
        );
    }
}

#[test]
fn parse_total_ac3_sample_count_missing_data() {
    for count in 1..=3 {
        let valid_file = stream(&ac3_frame(), count);
        // Remove 1 byte from the end of the file.
        let missing_frame_file = &valid_file[..valid_file.len() - 1];

        let expected_partial_frame_count = (count - 1) * PCM_FRAME_COUNT;
        assert_eq!(
            expected_partial_frame_count,
            Ac3Util::parse_total_ac3_sample_count(missing_frame_file)
        );

        // The first frame is skipped if its header is invalid.
        let bad_first_header_file = &valid_file[1..];
        assert_eq!(
            expected_partial_frame_count,
            Ac3Util::parse_total_ac3_sample_count(bad_first_header_file)
        );
    }
}

#[test]
fn parse_total_ac3_sample_count_no_data() {
    let buffer: Vec<u8> = Vec::new();
    assert_eq!(0, Ac3Util::parse_total_ac3_sample_count(&buffer));
}

#[test]
fn parse_total_eac3_sample_count_no_data() {
    let buffer: Vec<u8> = Vec::new();
    assert_eq!(0, Ac3Util::parse_total_eac3_sample_count(&buffer));
}

#[test]
fn ac3_frame_size_table_values() {
    // 44.1 kHz frame size code 20 is 417 words, which is 834 bytes.
    let header = Ac3Header::new(&ac3_frame());
    assert_eq!(Some(AC3_FRAME_SIZE), parse_ac3_sync_frame_size(&header));

    // Invalid sample rate code 3 for AC-3.
    let mut invalid = ac3_frame();
    put_bits(&mut invalid, 32, 3, 2);
    let header = Ac3Header::new(&invalid);
    assert_eq!(None, parse_ac3_sync_frame_size(&header));
}

#[test]
fn eac3_frame_size_and_sample_count() {
    let header = Ac3Header::new(&eac3_frame());
    assert_eq!(EAC3_FRAME_SIZE, parse_eac3_sync_frame_size(&header));
    assert_eq!(PCM_FRAME_COUNT, parse_eac3_sync_frame_sample_count(&header));
}
