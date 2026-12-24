// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Deterministic robustness test. It feeds pseudo-random, truncated and
//! mutated inputs to the parser, and checks that none of them panic. Results
//! are not checked. The generator is xorshift64, so every run uses the same
//! inputs.

use std::time::{Duration, Instant};

use vp9_parser::{extract_frames, Vp9Parser};

const EXCERPT: &[u8] = include_bytes!("data/test-25fps.vp9.first2.ivf");

/// Simple xorshift64 generator with a fixed seed.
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

    /// Returns a value in `0..bound`. `bound` must be non-zero.
    fn below(&mut self, bound: usize) -> usize {
        (self.next_u64() % bound as u64) as usize
    }

    fn byte(&mut self) -> u8 {
        self.next_u64() as u8
    }
}

/// Returns the payloads of the IVF excerpt: the key frame and the superframe.
fn excerpt_frames() -> Vec<&'static [u8]> {
    let mut frames = Vec::new();
    let mut offset = 32usize;
    while let Some(header) = EXCERPT.get(offset..offset + 12) {
        let size = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let start = offset + 12;
        let Some(payload) = EXCERPT.get(start..start + size) else {
            break;
        };
        frames.push(payload);
        offset = start + size;
    }
    frames
}

/// Feeds `stream` to a fresh parser and drains its frames. Stops at the
/// first error or after a fixed number of calls, so a bad input cannot loop
/// forever.
fn drain(stream: &[u8]) {
    let mut parser = Vp9Parser::new();
    parser.set_stream(stream);
    for _ in 0..16 {
        match parser.parse_next_frame() {
            Ok(Some(_)) => continue,
            Ok(None) | Err(_) => break,
        }
    }
}

#[test]
fn random_and_mutated_inputs_do_not_panic() {
    let start = Instant::now();
    let mut rng = XorShift64(0x9e37_79b9_7f4a_7c15);

    // Pure random bytes.
    for _ in 0..20_000 {
        let len = rng.below(65);
        let buf: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        let _ = extract_frames(&buf);
        drain(&buf);
    }

    // Random bytes that look like a frame marker (0b10) or a superframe
    // marker (0b110) at the end, so superframe paths run more often.
    for _ in 0..10_000 {
        let len = 1 + rng.below(256);
        let mut buf: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        if let Some(first) = buf.first_mut() {
            *first = 0x80 | (rng.byte() & 0x3f);
        }
        if let Some(last) = buf.last_mut() {
            *last = 0xc0 | (rng.byte() & 0x3f);
        }
        let _ = extract_frames(&buf);
        drain(&buf);
    }

    let frames = excerpt_frames();
    assert_eq!(frames.len(), 2);

    // Every prefix of the key frame header region, and of the superframe.
    for frame in &frames {
        for len in 0..=frame.len().min(256) {
            drain(&frame[..len]);
        }
    }
    for _ in 0..200 {
        let frame = frames[rng.below(frames.len())];
        let len = rng.below(frame.len() + 1);
        drain(&frame[..len]);
    }

    // The excerpt frames in sequence, with one parser keeping its state.
    // The frames are 'static, so one parser can hold them all.
    let mut sequence = Vp9Parser::new();
    for frame in &frames {
        sequence.set_stream(frame);
        for _ in 0..4 {
            match sequence.parse_next_frame() {
                Ok(Some(_)) => continue,
                Ok(None) | Err(_) => break,
            }
        }
    }

    // Single-byte and multi-byte corruption of the real frames. The
    // corrupted buffers are reused across iterations.
    let mut buf = Vec::new();
    for _ in 0..4_000 {
        let frame = frames[rng.below(frames.len())];
        buf.clear();
        buf.extend_from_slice(frame);
        let flips = 1 + rng.below(4);
        for _ in 0..flips {
            let pos = rng.below(buf.len().min(192));
            if let Some(b) = buf.get_mut(pos) {
                *b ^= 1 << rng.below(8);
            }
        }
        drain(&buf);
    }

    // SVC splitting with random layer sizes.
    let stream: Vec<u8> = frames.iter().flat_map(|f| f.iter().copied()).collect();
    for _ in 0..2_000 {
        let sizes = [
            rng.next_u64() as u32 % 16_384,
            rng.next_u64() as u32 % 16_384,
        ];
        let mut svc = Vp9Parser::new();
        svc.set_stream_with_spatial_layers(&stream, &sizes);
        for _ in 0..4 {
            match svc.parse_next_frame() {
                Ok(Some(_)) => continue,
                Ok(None) | Err(_) => break,
            }
        }
    }

    // The test must stay well under two seconds, even in debug builds.
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "robustness test took {:?}",
        start.elapsed()
    );
}
