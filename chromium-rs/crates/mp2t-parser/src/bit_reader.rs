// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Big-endian, most-significant-bit-first bit reader.
//!
//! Ported from the parts of `media/base/bit_reader.{h,cc}` that the MPEG-2 TS
//! code uses. A read or skip that needs more bits than remain fails. After a
//! failure this reader reports `bits_available()` as 0, and every later read
//! fails too. The C++ leaves its bit count alone and only empties its bit
//! register, so its `bits_available()` can still be nonzero after a failure.
//! No caller here reads the count after a failure, so the parse results are
//! the same.

/// Reads bits from a byte slice, most significant bit first.
#[derive(Debug, Clone)]
pub struct BitReader<'a> {
    data: &'a [u8],
    /// Number of bits consumed so far.
    bits_read: usize,
}

impl<'a> BitReader<'a> {
    /// Creates a reader positioned at the first bit of `data`.
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, bits_read: 0 }
    }

    /// Returns the number of bits consumed so far.
    pub fn bits_read(&self) -> usize {
        self.bits_read
    }

    /// Returns the number of bits that can still be read.
    pub fn bits_available(&self) -> usize {
        self.total_bits().saturating_sub(self.bits_read)
    }

    fn total_bits(&self) -> usize {
        self.data.len().saturating_mul(8)
    }

    /// Marks all remaining data as consumed, so later reads fail.
    fn consume_all(&mut self) {
        self.bits_read = self.total_bits();
    }

    /// Returns the bit at absolute bit position `pos`, or 0 past the end.
    fn bit_at(&self, pos: usize) -> u64 {
        self.data
            .get(pos / 8)
            .map_or(0, |&byte| u64::from((byte >> (7 - pos % 8)) & 1))
    }

    /// Reads `num_bits` bits as an unsigned integer. `num_bits` must be at most
    /// 64; larger requests fail without consuming anything.
    pub fn read_bits(&mut self, num_bits: usize) -> Option<u64> {
        if num_bits > 64 {
            return None;
        }
        if num_bits == 0 {
            return Some(0);
        }
        if num_bits > self.bits_available() {
            self.consume_all();
            return None;
        }
        let mut value = 0u64;
        for _ in 0..num_bits {
            value = (value << 1) | self.bit_at(self.bits_read);
            self.bits_read += 1;
        }
        Some(value)
    }

    /// Skips `num_bits` bits.
    pub fn skip_bits(&mut self, num_bits: usize) -> Option<()> {
        if num_bits > self.bits_available() {
            self.consume_all();
            return None;
        }
        self.bits_read += num_bits;
        Some(())
    }

    /// Reads `num_bytes` bytes at the current bit position.
    ///
    /// The allocation is bounded by the data that remains, so a large length
    /// from the input fails before any memory is reserved.
    pub fn read_bytes(&mut self, num_bytes: usize) -> Option<Vec<u8>> {
        let needed_bits = num_bytes.checked_mul(8);
        if needed_bits.is_none_or(|bits| bits > self.bits_available()) {
            self.consume_all();
            return None;
        }
        let mut out = Vec::with_capacity(num_bytes);
        for _ in 0..num_bytes {
            out.push(u8::try_from(self.read_bits(8)?).ok()?);
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_across_byte_boundaries() {
        let data = [0b1010_1100, 0b0101_0011];
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bits(3), Some(0b101));
        assert_eq!(reader.read_bits(7), Some(0b011_0001));
        assert_eq!(reader.bits_available(), 6);
        assert_eq!(reader.read_bits(6), Some(0b010011));
        assert_eq!(reader.bits_available(), 0);
    }

    #[test]
    fn failed_read_consumes_everything() {
        let data = [0xff, 0xff];
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bits(17), None);
        assert_eq!(reader.bits_available(), 0);
        assert_eq!(reader.read_bits(1), None);
        assert_eq!(reader.skip_bits(1), None);
    }

    #[test]
    fn oversized_request_consumes_nothing() {
        let data = [0xff; 16];
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bits(65), None);
        assert_eq!(reader.bits_read(), 0);
    }

    #[test]
    fn read_bytes_is_bounded_by_remaining_data() {
        let data = [1, 2, 3];
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bytes(usize::MAX), None);
        assert_eq!(reader.bits_available(), 0);

        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bytes(3), Some(vec![1, 2, 3]));
    }
}
