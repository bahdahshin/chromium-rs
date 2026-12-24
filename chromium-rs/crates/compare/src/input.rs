// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Encoding, decoding and generation of inputs.

/// Reads the fields of an input. Reading past the end gives zeros. This must
/// match the `In` class in `tools/cpp-compare/drivers/driver.h`.
pub struct In<'a> {
    data: &'a [u8],
}

impl<'a> In<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn u8(&mut self) -> u8 {
        self.bytes(1).first().copied().unwrap_or(0)
    }

    pub fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }

    pub fn u32(&mut self) -> u32 {
        u32::from(self.u16()) | (u32::from(self.u16()) << 16)
    }

    pub fn u64(&mut self) -> u64 {
        u64::from(self.u32()) | (u64::from(self.u32()) << 32)
    }

    pub fn bytes(&mut self, count: usize) -> &'a [u8] {
        let (head, tail) = self.data.split_at(count.min(self.data.len()));
        self.data = tail;
        head
    }

    /// A 16-bit length followed by that many bytes.
    pub fn block(&mut self) -> &'a [u8] {
        let size = self.u16();
        self.bytes(size.into())
    }

    pub fn rest(&mut self) -> &'a [u8] {
        self.bytes(self.data.len())
    }
}

/// Appends a block that `In::block` reads back. Longer data is cut.
pub fn put_block(out: &mut Vec<u8>, data: &[u8]) {
    let size = data.len().min(usize::from(u16::MAX));
    out.extend_from_slice(&(size as u16).to_le_bytes());
    out.extend_from_slice(&data[..size]);
}

/// Splits `data` into blocks at random points, so that parsers which take data
/// in pieces are tested at many boundaries.
pub fn put_split(rng: &mut Rng, out: &mut Vec<u8>, data: &[u8]) {
    let mut rest = data;
    let max = *rng.pick(&[1, 3, 16, 200, usize::from(u16::MAX)]);
    while !rest.is_empty() {
        let (head, tail) = rest.split_at(rng.range(1, max).min(rest.len()));
        put_block(out, head);
        rest = tail;
    }
}

/// Xorshift64 generator. Gives the same sequence on every run.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        // Mixes the seed, so that nearby seeds give unrelated sequences.
        let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Self((z ^ (z >> 31)) | 1)
    }

    pub fn u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn u8(&mut self) -> u8 {
        (self.u64() >> 56) as u8
    }

    /// A value in `low..=high`.
    pub fn range(&mut self, low: usize, high: usize) -> usize {
        low + ((self.u64() >> 8) % (high - low + 1) as u64) as usize
    }

    /// True once in `n` calls on average.
    pub fn one_in(&mut self, n: usize) -> bool {
        self.range(1, n) == 1
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.range(0, items.len() - 1)]
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.u8()).collect()
    }

    /// An integer that is often at or next to a power of two.
    pub fn edge(&mut self) -> u64 {
        let base = match self.range(0, 3) {
            0 => return self.range(0, 9) as u64,
            1 => return self.u64() >> self.range(0, 63),
            _ => 1u64 << self.range(0, 63),
        };
        base.wrapping_add(self.range(0, 2) as u64).wrapping_sub(1)
    }

    /// Changes `data` in a few places: flips, overwrites, removals, repeats
    /// and cuts.
    pub fn mutate(&mut self, data: &mut Vec<u8>) {
        for _ in 0..self.range(1, 4) {
            if data.is_empty() {
                data.push(self.u8());
                continue;
            }
            // Headers matter most, so half of the changes are near the start.
            let last = data.len() - 1;
            let limit = if self.one_in(2) { last.min(40) } else { last };
            let at = self.range(0, limit);
            match self.range(0, 7) {
                0..=2 => data[at] ^= 1 << self.range(0, 7),
                3 => data[at] = self.u8(),
                4 => data[at] = *self.pick(&[0, 1, 3, 0x7f, 0x80, 0xff]),
                5 => {
                    let end = (at + self.range(1, 8)).min(data.len());
                    data.drain(at..end);
                }
                6 => {
                    let end = (at + self.range(1, 8)).min(data.len());
                    let copy = data[at..end].to_vec();
                    data.splice(at..at, copy);
                }
                _ => data.truncate(self.range(at, last + 1)),
            }
        }
    }

    /// Text made mostly of `words`, with some random characters.
    pub fn text(&mut self, words: &[&str], max_words: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..self.range(0, max_words) {
            match self.range(0, 19) {
                0 => out.push(self.u8()),
                1 => out.push(self.range(0x20, 0x7e) as u8),
                2 => out.extend_from_slice(self.edge().to_string().as_bytes()),
                _ => out.extend_from_slice(self.pick(words).as_bytes()),
            }
        }
        if self.one_in(8) {
            self.mutate(&mut out);
        }
        out
    }
}

/// Writes values bit by bit, most significant bit first.
#[derive(Default)]
pub struct BitWriter {
    bytes: Vec<u8>,
    used: u32,
}

impl BitWriter {
    pub fn bits(&mut self, count: u32, value: u64) {
        for shift in (0..count).rev() {
            if self.used == 0 {
                self.bytes.push(0);
            }
            if let Some(last) = self.bytes.last_mut() {
                let bit = value.checked_shr(shift).unwrap_or(0) as u8 & 1;
                *last |= bit << (7 - self.used);
            }
            self.used = (self.used + 1) % 8;
        }
    }

    /// Unsigned Exp-Golomb code, as used by H.264.
    pub fn ue(&mut self, value: u64) {
        let code = value.saturating_add(1);
        let length = 64 - code.leading_zeros();
        self.bits(length - 1, 0);
        self.bits(length, code);
    }

    /// Signed Exp-Golomb code, as used by H.264.
    pub fn se(&mut self, value: i64) {
        let magnitude = value.unsigned_abs() * 2;
        self.ue(if value > 0 { magnitude - 1 } else { magnitude });
    }

    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }
}
