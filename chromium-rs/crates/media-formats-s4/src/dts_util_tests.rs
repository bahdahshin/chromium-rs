// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `dts_util`.
//!
//! The C++ tests read `dts.bin` and `dtsx.bin`, which are not in the source
//! tree. The frames here are built by `dts_frame`, with the same header fields
//! that the C++ parser reads, and the same expected values.

use super::*;

/// Writes `value` into `buf` starting at bit `pos`, most significant bit first.
fn put_bits(buf: &mut [u8], pos: usize, value: u32, num_bits: usize) {
    for i in 0..num_bits {
        let bit = (value >> (num_bits - 1 - i)) & 1;
        let at = pos + i;
        if bit != 0 {
            buf[at / 8] |= 0x80 >> (at % 8);
        }
    }
}

/// Builds one DTS core frame of `fsize + 1` bytes. `nblks` is the number of
/// blocks, `sfreq` the sample rate code, and `ext_audio_id` and `ext_audio`
/// the extended audio fields.
fn dts_frame(nblks: u32, fsize: u32, sfreq: u32, ext_audio_id: u32, ext_audio: u32) -> Vec<u8> {
    let mut buf = vec![0u8; fsize as usize + 1];
    put_bits(&mut buf, 0, 0x7ffe_8001, 32);
    // FTYPE(1) + SHORT(5) + CPF(1) are skipped: 7 zero bits.
    put_bits(&mut buf, 32 + 7, nblks, 7);
    put_bits(&mut buf, 32 + 14, fsize, 14);
    // AMODE(6) is skipped.
    put_bits(&mut buf, 32 + 14 + 14 + 6, sfreq, 4);
    // RATE, FixedBit, DNYF, TIMEF, AUSX, HDCD: 10 bits are skipped.
    put_bits(&mut buf, 32 + 14 + 14 + 6 + 4 + 10, ext_audio_id, 3);
    put_bits(&mut buf, 32 + 14 + 14 + 6 + 4 + 10 + 3, ext_audio, 1);
    buf
}

/// A valid frame: 512 samples, 96 bytes long, 48 kHz.
fn valid_frame() -> Vec<u8> {
    dts_frame(15, 95, 13, 0, 0)
}

#[test]
fn no_input_test() {
    let empty: Vec<u8> = Vec::new();
    assert_eq!(0, parse_total_sample_count(&empty, AudioCodec::Dts));
    assert_eq!(0, parse_total_sample_count(&empty, AudioCodec::Dtse));
    assert_eq!(0, parse_total_sample_count(&empty, AudioCodec::DtsXp2));
}

#[test]
fn incomplete_input_test_dts() {
    // A frame with its last byte missing is incomplete.
    let frame = valid_frame();
    let data = &frame[..frame.len() - 1];
    assert_eq!(0, parse_total_sample_count(data, AudioCodec::Dts));
}

#[test]
fn incomplete_input_test_dtsx() {
    let frame = valid_frame();
    let data = &frame[..frame.len() - 1];
    assert_eq!(0, parse_total_sample_count(data, AudioCodec::DtsXp2));
}

#[test]
fn normal_input_test_dts() {
    let frame = valid_frame();
    assert_eq!(512, parse_total_sample_count(&frame, AudioCodec::Dts));

    // Three complete frames.
    let mut stream = Vec::new();
    for _ in 0..3 {
        stream.extend_from_slice(&frame);
    }
    assert_eq!(3 * 512, parse_total_sample_count(&stream, AudioCodec::Dts));
}

#[test]
fn skips_leading_garbage_and_extended_audio_x96() {
    // Leading bytes that are not a sync word are skipped.
    let mut stream = vec![0x7f, 0x00, 0x11];
    stream.extend_from_slice(&valid_frame());
    assert_eq!(512, parse_total_sample_count(&stream, AudioCodec::Dts));

    // Extended audio ID 2 with the extension flag doubles the sample count.
    let x96 = dts_frame(15, 95, 13, 2, 1);
    assert_eq!(1024, parse_total_sample_count(&x96, AudioCodec::Dts));
}

#[test]
fn invalid_header_fields_are_skipped() {
    // FSIZE below 95 is invalid.
    assert_eq!(
        0,
        parse_total_sample_count(&dts_frame(15, 94, 13, 0, 0), AudioCodec::Dts)
    );
    // nblks below 5 is invalid.
    assert_eq!(
        0,
        parse_total_sample_count(&dts_frame(4, 95, 13, 0, 0), AudioCodec::Dts)
    );
    // An SFREQ code with a table value of 0 is invalid.
    assert_eq!(
        0,
        parse_total_sample_count(&dts_frame(15, 95, 4, 0, 0), AudioCodec::Dts)
    );
}

#[test]
fn get_dts_samples_per_frame_test() {
    assert_eq!(512, get_dts_samples_per_frame(AudioCodec::Dts));
    assert_eq!(1024, get_dts_samples_per_frame(AudioCodec::DtsXp2));
    assert_eq!(0, get_dts_samples_per_frame(AudioCodec::Dtse));
}

#[test]
fn wrap_dts_with_iec61937_incorrect_input_test() {
    let short_input = vec![0u8; 2048 - 7];
    let long_input = vec![0u8; 2048 + 3];
    let mut output_data = vec![0u8; 2048];

    assert_eq!(
        0,
        wrap_dts_with_iec61937(&short_input, &mut output_data, AudioCodec::Dts)
    );
    assert_eq!(
        0,
        wrap_dts_with_iec61937(&long_input, &mut output_data, AudioCodec::Dts)
    );
}

#[test]
fn wrap_dts_with_iec61937_normal_input_test() {
    let header: [u8; 8] = [0x72, 0xF8, 0x1F, 0x4E, 0x0B, 0x00, 0x00, 0x20];
    let payload: [u8; 4] = [1, 2, 3, 4];
    let swapped_payload: [u8; 4] = [2, 1, 4, 3];

    let mut input = vec![0u8; 512];
    input[..4].copy_from_slice(&payload);
    let mut output_data = vec![0u8; 2048];

    assert_eq!(
        2048,
        wrap_dts_with_iec61937(&input, &mut output_data, AudioCodec::Dts)
    );

    let mut expected = [0u8; 2048];
    expected[..8].copy_from_slice(&header);
    expected[8..12].copy_from_slice(&swapped_payload);
    assert_eq!(&expected[..], &output_data[..]);
}

#[test]
fn wrap_dts_with_iec61937_odd_input_drops_last_byte() {
    // An odd-sized input: the last byte is dropped, and the header is followed
    // by an alignment byte.
    let input = [1u8, 2, 3];
    let mut output = vec![0xAAu8; 2048];
    assert_eq!(
        2048,
        wrap_dts_with_iec61937(&input, &mut output, AudioCodec::Dts)
    );
    assert_eq!(&output[8..10], &[2, 1]);
    // The rest, from the end of the swapped pair, is zero.
    assert!(output[10..].iter().all(|&b| b == 0));
}

#[test]
fn wrap_dts_with_iec61937_unsupported_codec_returns_zero() {
    let input = [1u8, 2, 3, 4];
    let mut output = vec![0u8; 2048];
    assert_eq!(
        0,
        wrap_dts_with_iec61937(&input, &mut output, AudioCodec::DtsXp2)
    );
}
