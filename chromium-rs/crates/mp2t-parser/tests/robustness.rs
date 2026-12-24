// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Deterministic robustness test. It feeds pseudo-random and truncated inputs
//! through the public entry points. The checks are that nothing panics and
//! that the results keep their basic invariants.

use mp2t_parser::{
    BitReader, CatTable, Descriptors, PatTable, PmtTable, TimestampUnroller, TsPacket, TsSection,
    TsSectionPsi, PACKET_SIZE,
};

/// A xorshift64 generator with a fixed seed, so runs are reproducible.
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

    /// Returns a value in `0..n`, or 0 when `n` is 0.
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        usize::try_from(self.next_u64() % (n as u64)).unwrap_or(0)
    }

    fn next_byte(&mut self) -> u8 {
        (self.next_u64() >> 24) as u8
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next_byte()).collect()
    }
}

/// Random bytes with sync bytes placed at packet boundaries, so that some
/// inputs reach the header and adaptation field code.
fn random_packet_stream(rng: &mut XorShift64, len: usize) -> Vec<u8> {
    let mut buf = rng.bytes(len);
    let mut offset = rng.below(PACKET_SIZE);
    while offset < buf.len() {
        if rng.below(4) != 0 {
            buf[offset] = 0x47;
        }
        offset += PACKET_SIZE;
    }
    buf
}

/// Random bytes shaped like a PSI section header: table ID, syntax indicator
/// and a section length from 0 to 1023. Some inputs have a valid table ID.
fn section_like(rng: &mut XorShift64, len: usize) -> Vec<u8> {
    let mut buf = rng.bytes(len);
    if buf.len() >= 3 {
        buf[0] = [0x00, 0x01, 0x02, 0x03][rng.below(4)];
        buf[1] = 0xb0 | (buf[1] & 0x0f);
        buf[2] = rng.next_byte();
    }
    buf
}

#[test]
fn sync_and_packet_parsing_never_panic() {
    let mut rng = XorShift64(0x9e37_79b9_7f4a_7c15);
    for _ in 0..5_000 {
        let len = rng.below(3 * PACKET_SIZE + 8);
        let buf = random_packet_stream(&mut rng, len);

        let skip = TsPacket::sync(&buf);
        assert!(skip <= buf.len());

        // Every prefix of a packet, from empty to the full packet size.
        let packet_len = rng.below(PACKET_SIZE + 1);
        let packet = &buf[..packet_len.min(buf.len())];
        for end in 0..=packet.len() {
            let parsed = TsPacket::parse(&packet[..end]);
            if end < PACKET_SIZE {
                assert!(parsed.is_none());
            }
            if let Some(parsed) = parsed {
                assert!(parsed.pid() <= 0x1fff);
                assert!(parsed.continuity_counter() <= 0x0f);
                assert!(parsed.payload().len() <= PACKET_SIZE - 4);
            }
        }
    }
}

#[test]
fn psi_parsers_never_panic() {
    let mut rng = XorShift64(0x0123_4567_89ab_cdef);
    let mut pat_calls = 0usize;
    let mut pmt_calls = 0usize;
    let mut cat_calls = 0usize;
    let mut pat = TsSectionPsi::new(PatTable::new(|_, _| pat_calls += 1));
    let mut pmt = TsSectionPsi::new(PmtTable::new(|_, _, _: &Descriptors| pmt_calls += 1));
    let mut cat = TsSectionPsi::new(CatTable::new(|_, _| cat_calls += 1, |_| {}));

    for _ in 0..5_000 {
        let len = rng.below(PACKET_SIZE);
        let payload = section_like(&mut rng, len);
        let pusi = rng.below(3) == 0;
        pat.parse(pusi, &payload);
        pmt.parse(pusi, &payload);
        cat.parse(pusi, &payload);
        if rng.below(50) == 0 {
            pat.reset();
            pmt.reset();
            cat.reset();
        }
    }
    drop(pat);
    drop(pmt);
    drop(cat);
    // The counts are only checked for being reachable without panicking.
    assert!(pat_calls + pmt_calls + cat_calls < 5_000 * 16);
}

#[test]
fn descriptors_and_bit_reader_never_panic() {
    let mut rng = XorShift64(0xdead_beef_cafe_f00d);
    for _ in 0..5_000 {
        let len = rng.below(300);
        let bytes = rng.bytes(len);
        let size = rng.below(len + 4);

        let mut reader = BitReader::new(&bytes);
        let mut list = Descriptors::default();
        let _ = list.read(&mut reader, size);
        let _ = list.registration();
        let _ = list.ca();
        let _ = list.cenc_ca();
        let _ = list.has_private_data_indicator(rng.next_u64() as u32);

        let mut reader = BitReader::new(&bytes);
        let count = rng.below(40);
        for _ in 0..count {
            let width = rng.below(70);
            let _ = reader.read_bits(width);
            let _ = reader.skip_bits(rng.below(64));
        }
        assert!(reader.bits_read() <= bytes.len() * 8);
    }
}

#[test]
fn timestamp_unroller_keeps_33_bit_residue() {
    let mut rng = XorShift64(0x1357_9bdf_2468_ace0);
    let mut unroller = TimestampUnroller::new();
    let period = 1i64 << 33;
    for _ in 0..20_000 {
        let ts = (rng.next_u64() as i64) & (period - 1);
        let out = unroller.get_unrolled_timestamp(ts);
        assert_eq!(out.rem_euclid(period), ts);
    }
    // Inputs outside 33 bits must not panic. Their results are not checked.
    for _ in 0..5_000 {
        let _ = unroller.get_unrolled_timestamp(rng.next_u64() as i64);
    }
}
