// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Deterministic robustness test. It feeds pseudo-random, truncated and
//! mutated inputs to every parser. The test passes if no input causes a panic
//! or a hang.

use vp8_parser::{parse_webp_image, BoolDecoder, IvfParser, Vp8Parser};

const WEBP: &[u8] = include_bytes!("data/red_green_gradient_lossy.webp");

/// Xorshift64 generator. Gives the same sequence on every run.
struct XorShift64(u64);

impl XorShift64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_byte(&mut self) -> u8 {
        (self.next_u64() >> 32) as u8
    }

    /// Returns a value in `0..n`. `n` must be non-zero.
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next_byte()).collect()
    }
}

/// Returns the VP8 payload of the test WebP image.
fn webp_payload() -> &'static [u8] {
    let size = u32::from_le_bytes([WEBP[16], WEBP[17], WEBP[18], WEBP[19]]) as usize;
    &WEBP[20..20 + size]
}

#[test]
fn random_and_truncated_inputs_do_not_panic() {
    let start = std::time::Instant::now();
    let mut rng = XorShift64(0x9e37_79b9_7f4a_7c15);
    let payload = webp_payload();

    // One parser is reused, so state carried between frames is also tested.
    let mut parser = Vp8Parser::new();
    let mut keyframes_parsed = 0usize;

    // The unmutated frame must still parse.
    assert!(parser.parse_frame(payload).is_ok());

    for _ in 0..2000 {
        // Fully random frames.
        let len = rng.below(300);
        let frame = rng.bytes(len);
        let _ = parser.parse_frame(&frame);

        // Random data behind a valid key frame prefix, with a plausible first
        // partition size, so the bool decoder and partition code run on random
        // input.
        let len = rng.below(400) + 100;
        let mut keyframe = rng.bytes(len);
        let first_part_size = 64 + rng.below(len - 10 - 64 + 1);
        let tag = ((first_part_size as u32) << 5) | (u32::from(rng.next_byte()) & 0x1e);
        keyframe[0..3].copy_from_slice(&tag.to_le_bytes()[..3]); // Bit 0 clear: key frame.
        keyframe[3..6].copy_from_slice(&[0x9d, 0x01, 0x2a]);
        if parser.parse_frame(&keyframe).is_ok() {
            keyframes_parsed += 1;
        }

        // Truncations of a real frame.
        let cut = rng.below(payload.len() + 1);
        let _ = parser.parse_frame(&payload[..cut]);

        // Mutations of a real frame.
        let mut mutated = payload.to_vec();
        for _ in 0..=rng.below(8) {
            let pos = rng.below(mutated.len());
            mutated[pos] = rng.next_byte();
        }
        let _ = Vp8Parser::new().parse_frame(&mutated);

        // Truncations and mutations of a real WebP file.
        let cut = rng.below(WEBP.len() + 1);
        let _ = parse_webp_image(&WEBP[..cut]);
        let mut webp = WEBP.to_vec();
        for _ in 0..=rng.below(4) {
            let pos = rng.below(webp.len());
            webp[pos] = rng.next_byte();
        }
        let _ = parse_webp_image(&webp);

        // Random IVF data, with the file header prepended in half of the cases.
        let mut ivf = if rng.below(2) == 0 {
            let mut header = b"DKIF".to_vec();
            header.extend_from_slice(&[0, 0, 32, 0]);
            header.extend(rng.bytes(24));
            header
        } else {
            Vec::new()
        };
        let ivf_body_len = rng.below(200);
        ivf.extend(rng.bytes(ivf_body_len));
        if let Ok(mut reader) = IvfParser::new(&ivf) {
            // Each frame consumes at least a 12-byte header, so this loop ends.
            let mut frames = 0;
            while reader.next_frame().is_some() && frames < 1000 {
                frames += 1;
            }
        }

        // Random reads with random probabilities.
        let data_len = rng.below(64) + 1;
        let data = rng.bytes(data_len);
        if let Ok(mut bd) = BoolDecoder::new(&data) {
            for _ in 0..512 {
                let probability = rng.next_byte();
                let result = match rng.below(3) {
                    0 => bd.read_bool(probability).map(|_| ()),
                    1 => bd.read_literal(rng.below(40) as u32).map(|_| ()),
                    _ => bd.read_literal_with_sign(rng.below(40) as u32).map(|_| ()),
                };
                if result.is_err() {
                    break;
                }
                let _ = bd.bit_offset();
                let _ = bd.bottom();
            }
        }
    }

    // Some keyframes built from random bytes should parse, so the deep paths
    // are exercised.
    assert!(keyframes_parsed > 0);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(2),
        "robustness test took {:?}",
        start.elapsed()
    );
}
