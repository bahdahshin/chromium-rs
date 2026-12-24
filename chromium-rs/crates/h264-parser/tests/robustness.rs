// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Deterministic robustness test. It feeds pseudo-random and truncated bytes
//! through the public API and checks that nothing panics and every loop ends.

use h264_parser::level_limits::{check_level_limits, find_valid_level};
use h264_parser::types::{H264Profile, H264SliceHeader, H264Sps};
use h264_parser::{parse_nalus, H264BitReader, H264Error, H264Parser, H264Poc};

/// Xorshift64 generator with a fixed seed, so every run sees the same inputs.
struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| (self.next() >> 24) as u8).collect()
    }
}

/// Drives a parser over `stream` until it reports end of stream. Every
/// returned NAL unit is parsed with each parse function that applies to it.
fn exercise_stream(stream: &[u8]) {
    let mut parser = H264Parser::new();
    parser.set_stream(stream);
    // Each advance consumes at least one byte, so this bound cannot be hit
    // unless the parser fails to make progress.
    for _ in 0..=stream.len() {
        match parser.advance_to_next_nalu() {
            Ok(nalu) => {
                let _ = parser.parse_sps();
                let _ = parser.parse_pps();
                let _ = parser.parse_sps_ext();
                let _ = parser.parse_sei();
                let _ = parser.parse_slice_header(&nalu);
            }
            Err(H264Error::EndOfStream) => return,
            Err(_) => {}
        }
    }
    panic!("parser did not reach end of stream");
}

#[test]
fn random_bytes_never_panic_or_hang() {
    let mut rng = XorShift64(0x9e37_79b9_7f4a_7c15);
    for round in 0u32..2000 {
        let len = (rng.next() % 96) as usize;
        let mut data = rng.bytes(len);
        // Put start codes in some of the inputs so the NAL unit paths run.
        if round.is_multiple_of(2) && data.len() > 4 {
            data[0] = 0;
            data[1] = 0;
            data[2] = 1;
        }
        exercise_stream(&data);
        let _ = parse_nalus(&data);
    }
}

#[test]
fn truncated_valid_headers_never_panic() {
    // Bytes shaped like an SPS, a PPS and an SEI NAL unit. They are not
    // checked for validity: every prefix must still be handled without panic.
    let stream: [u8; 26] = [
        0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0xc0, 0x0a, 0xda, 0x01, 0x40, 0x16, 0xe8, 0x00, 0x00,
        0x00, 0x01, 0x68, 0xce, 0x3c, 0x80, 0x00, 0x00, 0x01, 0x06, 0x80,
    ];
    for end in 0..=stream.len() {
        if let Some(prefix) = stream.get(..end) {
            exercise_stream(prefix);
        }
    }
}

#[test]
fn bit_reader_random_reads_never_panic() {
    let mut rng = XorShift64(0x0123_4567_89ab_cdef);
    for _ in 0..1000 {
        let len = 1 + (rng.next() % 64) as usize;
        let data = rng.bytes(len);
        let Some(mut br) = H264BitReader::new(&data) else {
            continue;
        };
        for _ in 0..128 {
            let width = (rng.next() % 40) as usize;
            let _ = br.read_bits(width);
            let _ = br.has_more_rbsp_data();
        }
    }
}

#[test]
fn poc_and_level_limits_random_inputs_never_panic() {
    let mut rng = XorShift64(0xdead_beef_cafe_f00d);
    let mut poc = H264Poc::new();
    for _ in 0..2000 {
        let sps = H264Sps {
            pic_order_cnt_type: (rng.next() % 3) as i32,
            log2_max_frame_num_minus4: (rng.next() % 13) as i32,
            log2_max_pic_order_cnt_lsb_minus4: (rng.next() % 13) as i32,
            offset_for_non_ref_pic: rng.next() as i32,
            offset_for_top_to_bottom_field: rng.next() as i32,
            num_ref_frames_in_pic_order_cnt_cycle: (rng.next() % 256) as i32,
            expected_delta_per_pic_order_cnt_cycle: rng.next() as i32,
            ..Default::default()
        };
        let shdr = H264SliceHeader {
            frame_num: rng.next() as i32,
            idr_pic_flag: rng.next().is_multiple_of(2),
            nal_ref_idc: (rng.next() % 4) as u8,
            pic_order_cnt_lsb: rng.next() as i32,
            delta_pic_order_cnt_bottom: rng.next() as i32,
            delta_pic_order_cnt0: rng.next() as i32,
            delta_pic_order_cnt1: rng.next() as i32,
            ..Default::default()
        };
        let _ = poc.compute_pic_order_cnt(&sps, &shdr);

        let profile = H264Profile::from_profile_idc((rng.next() % 256) as i32);
        let level = (rng.next() % 256) as u8;
        let _ = check_level_limits(
            profile,
            level,
            rng.next() as u32,
            rng.next() as u32,
            rng.next() as u32,
        );
        let _ = find_valid_level(
            profile,
            rng.next() as u32,
            rng.next() as u32,
            rng.next() as u32,
        );
    }
}
