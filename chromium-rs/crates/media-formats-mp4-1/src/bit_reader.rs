// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A big-endian bit reader over a byte slice.
//!
//! This is the part of Chromium's `media::BitReader` that the MP4 parsers
//! use. Reads are bounded by the slice: a read that needs more bits than are
//! left fails and returns `None` or `false`.

/// Reads bits from a byte slice, most significant bit first.
#[derive(Clone, Debug)]
pub struct BitReader<'a> {
    data: &'a [u8],
    bits_read: usize,
}

impl<'a> BitReader<'a> {
    /// Creates a reader at the start of `data`.
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, bits_read: 0 }
    }

    /// The number of bits not yet read.
    pub fn bits_available(&self) -> usize {
        (self.data.len() * 8).saturating_sub(self.bits_read)
    }

    /// The number of bits read so far.
    pub fn bits_read(&self) -> usize {
        self.bits_read
    }

    /// Reads `num_bits` bits as an unsigned value. Zero bits read as 0.
    ///
    /// Returns `None` when `num_bits` is more than 64 or more bits are
    /// needed than are left. A failed read does not move the position.
    pub fn read_bits(&mut self, num_bits: usize) -> Option<u64> {
        if num_bits > 64 || num_bits > self.bits_available() {
            return None;
        }
        let mut value: u64 = 0;
        for _ in 0..num_bits {
            let byte = *self.data.get(self.bits_read / 8)?;
            let bit = (byte >> (7 - self.bits_read % 8)) & 1;
            value = (value << 1) | u64::from(bit);
            self.bits_read += 1;
        }
        Some(value)
    }

    /// Reads `num_bits` bits into a `u8`. `None` if the value does not fit.
    pub fn read_u8(&mut self, num_bits: usize) -> Option<u8> {
        u8::try_from(self.read_bits(num_bits)?).ok()
    }

    /// Reads `num_bits` bits into a `u16`. `None` if the value does not fit.
    pub fn read_u16(&mut self, num_bits: usize) -> Option<u16> {
        u16::try_from(self.read_bits(num_bits)?).ok()
    }

    /// Reads `num_bits` bits into a `u32`. `None` if the value does not fit.
    pub fn read_u32(&mut self, num_bits: usize) -> Option<u32> {
        u32::try_from(self.read_bits(num_bits)?).ok()
    }

    /// Reads `num_bits` bits into a `usize`. `None` if the value does not fit.
    pub fn read_usize(&mut self, num_bits: usize) -> Option<usize> {
        usize::try_from(self.read_bits(num_bits)?).ok()
    }

    /// Skips `num_bits` bits. Returns `false`, and does not move, if fewer
    /// bits are left.
    pub fn skip_bits(&mut self, num_bits: usize) -> bool {
        if num_bits > self.bits_available() {
            return false;
        }
        self.bits_read += num_bits;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_big_endian_fields() {
        let data = [0b1011_0010, 0xff];
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bits(3), Some(0b101));
        assert_eq!(reader.read_bits(5), Some(0b1_0010));
        assert_eq!(reader.bits_read(), 8);
        assert_eq!(reader.bits_available(), 8);
    }

    #[test]
    fn short_read_fails_without_moving() {
        let data = [0x12];
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bits(9), None);
        assert_eq!(reader.bits_read(), 0);
        assert!(!reader.skip_bits(9));
        assert_eq!(reader.read_bits(8), Some(0x12));
    }

    #[test]
    fn zero_bit_read_is_zero() {
        let data: [u8; 0] = [];
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bits(0), Some(0));
        assert_eq!(reader.read_bits(1), None);
    }
}
