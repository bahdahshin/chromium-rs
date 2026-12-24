// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Boolean entropy decoder for VP8 (RFC 6386, section 7).
//!
//! Ported from `media/parsers/vp8_bool_decoder.{h,cc}`, which is derived from
//! `dboolhuff` in libvpx. See the crate documentation for differences.

use crate::Error;

/// Width of the value window in bits. Matches `sizeof(size_t) * CHAR_BIT` on
/// 64-bit platforms.
const VALUE_BITS: i64 = 64;

/// Large positive count added once the input is exhausted. The decoder has
/// run out of data when the count is below this value and above
/// [`VALUE_BITS`].
const LOTS_OF_BITS: i64 = 0x4000_0000;

/// Probability used by the "literal" and sign reads, 0x80 / 256 = 1/2.
const DEFAULT_PROBABILITY: u8 = 0x80;

/// Decodes boolean values from a VP8 boolean-coded partition.
#[derive(Debug)]
pub struct BoolDecoder<'a> {
    /// Input that [`fill`](Self::fill) has not consumed yet.
    user_buffer: &'a [u8],
    /// Length of the input passed to [`new`](Self::new), for `bit_offset`.
    initial_buffer_size: usize,
    /// Bits of the coded value. The top byte takes part in the decoding.
    value: u64,
    /// Number of buffered bits in `value`, minus 8.
    count: i64,
    /// Current range, always in `128..=255` between reads.
    range: u64,
}

impl<'a> BoolDecoder<'a> {
    /// Starts decoding `data`. Fails if `data` is empty.
    pub fn new(data: &'a [u8]) -> Result<Self, Error> {
        if data.is_empty() {
            return Err(Error::EndOfData);
        }
        Ok(Self {
            user_buffer: data,
            initial_buffer_size: data.len(),
            value: 0,
            count: -8,
            range: 255,
        })
    }

    /// Reads a boolean that is true with probability `probability / 256`.
    pub fn read_bool(&mut self, probability: u8) -> Result<bool, Error> {
        let bit = self.read_bit(probability);
        self.check_not_exhausted()?;
        Ok(bit)
    }

    /// Reads a boolean with probability 1/2.
    pub fn read_flag(&mut self) -> Result<bool, Error> {
        self.read_bool(DEFAULT_PROBABILITY)
    }

    /// Reads a `num_bits`-wide unsigned value, most significant bit first.
    /// Each bit has probability 1/2. `num_bits` may be at most 32.
    pub fn read_literal(&mut self, num_bits: u32) -> Result<u32, Error> {
        if num_bits > 32 {
            return Err(Error::InvalidBitCount);
        }
        let value = self.read_literal_unchecked(num_bits);
        self.check_not_exhausted()?;
        Ok(value)
    }

    /// Reads a `num_bits`-wide magnitude followed by a sign bit. This differs
    /// from `read_signed_literal` in RFC 6386: the sign is a separate bit after
    /// the magnitude. `num_bits` may be at most 31.
    pub fn read_literal_with_sign(&mut self, num_bits: u32) -> Result<i32, Error> {
        if num_bits > 31 {
            return Err(Error::InvalidBitCount);
        }
        let magnitude = self.read_literal_unchecked(num_bits);
        let negative = self.read_bit(DEFAULT_PROBABILITY);
        self.check_not_exhausted()?;
        // `magnitude` is below 2^31, so the conversion cannot wrap.
        let value = magnitude as i32;
        Ok(if negative { -value } else { value })
    }

    /// Returns the bit position of the coded stream. This is the number of bits
    /// written in the matching encoder state (`n` in RFC 6386).
    pub fn bit_offset(&self) -> usize {
        let mut bit_count = self.count + 8;
        if bit_count > VALUE_BITS {
            // Capped at 0 to ignore buffer underrun.
            bit_count = std::cmp::max(0, bit_count - LOTS_OF_BITS);
        }
        let consumed_bits = (self.initial_buffer_size - self.user_buffer.len()).wrapping_mul(8);
        consumed_bits.wrapping_sub(bit_count as usize)
    }

    /// Returns the "bottom" byte of the current coded value.
    pub fn bottom(&mut self) -> u8 {
        if self.count < 0 {
            self.fill();
        }
        (self.value >> (VALUE_BITS - 8)) as u8
    }

    /// Returns the current range of the coded value.
    pub fn range(&self) -> u8 {
        // The range is always at most 255 (see `range` in the struct).
        self.range as u8
    }

    fn read_literal_unchecked(&mut self, num_bits: u32) -> u32 {
        let mut out: u32 = 0;
        for _ in 0..num_bits {
            out = (out << 1) | u32::from(self.read_bit(DEFAULT_PROBABILITY));
        }
        out
    }

    /// Reads one bit whose probability of being true is `probability / 256`.
    fn read_bit(&mut self, probability: u8) -> bool {
        // The range is in 128..=255 between reads, so `range - 1` cannot
        // underflow.
        let split: u64 = 1 + (((self.range - 1) * u64::from(probability)) >> 8);
        if self.count < 0 {
            self.fill();
        }
        let bigsplit = split << (VALUE_BITS - 8);

        let bit = if self.value >= bigsplit {
            self.range -= split;
            self.value -= bigsplit;
            true
        } else {
            self.range = split;
            false
        };

        // Renormalize so that the range is back in 128..=255.
        let shift = (self.range as u8).leading_zeros();
        self.range <<= shift;
        self.value <<= shift;
        self.count -= i64::from(shift);

        bit
    }

    /// Moves more input bytes into `value`. Keeps at least 8 bits of the
    /// current input in `value`.
    ///
    /// The arithmetic mirrors the C++ code, which computes `x` as a 32-bit
    /// `int` derived from a `size_t` difference.
    fn fill(&mut self) {
        let mut shift: i64 = VALUE_BITS - 8 - (self.count + 8);
        let bits_left: u64 = (self.user_buffer.len() as u64).wrapping_mul(8);
        let x = ((shift + 8) as u64).wrapping_sub(bits_left) as u32 as i32;
        let mut loop_end: i64 = 0;

        if x >= 0 {
            self.count += LOTS_OF_BITS;
            loop_end = i64::from(x);
        }

        if x < 0 || bits_left != 0 {
            while shift >= loop_end {
                let Some((&byte, rest)) = self.user_buffer.split_first() else {
                    break;
                };
                self.user_buffer = rest;
                self.count += 8;
                let Some(shifted) = u64::from(byte).checked_shl(shift as u32) else {
                    break;
                };
                self.value |= shifted;
                shift -= 8;
            }
        }
    }

    /// Returns an error once the decoder has read past the end of its input.
    fn check_not_exhausted(&self) -> Result<(), Error> {
        // Once the input is used up, `fill` adds LOTS_OF_BITS to `count`. The
        // count then drops below LOTS_OF_BITS as bits are consumed, so a count
        // between VALUE_BITS and LOTS_OF_BITS means reads went past the input.
        if self.count > VALUE_BITS && self.count < LOTS_OF_BITS {
            Err(Error::EndOfData)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 100 zeros with probability of 0x80.
    const DATA_ZEROS_AND_EVEN_PROBABILITIES: [u8; 14] = [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];

    // 100 ones with probability of 0x80.
    const DATA_ONES_AND_EVEN_PROBABILITIES: [u8; 14] = [
        0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xf0, 0x20,
    ];

    // [0, 1, 0, 1, ..., 1] with probability [0, 1, 2, 3, ..., 99].
    const DATA_PARITIES_AND_INCREASING_PROBABILITIES: [u8; 21] = [
        0x00, 0x02, 0x08, 0x31, 0x8e, 0xca, 0xab, 0xe2, 0xc8, 0x31, 0x12, 0xb3, 0x2c, 0x19, 0x90,
        0xc6, 0x6a, 0xeb, 0x17, 0x52, 0x30,
    ];

    const NUM_BITS_TO_TEST: usize = 100;

    #[test]
    fn decode_bools_with_zeros_and_even_probabilities() {
        let mut bd = BoolDecoder::new(&DATA_ZEROS_AND_EVEN_PROBABILITIES).unwrap();
        assert_eq!(bd.bit_offset(), 0);
        for i in 0..NUM_BITS_TO_TEST {
            assert!(!bd.read_bool(0x80).unwrap());
            assert_eq!(bd.bit_offset(), i);
        }
    }

    #[test]
    fn decode_literals_with_zeros_and_even_probabilities() {
        let mut bd = BoolDecoder::new(&DATA_ZEROS_AND_EVEN_PROBABILITIES).unwrap();

        assert_eq!(bd.read_literal(1).unwrap(), 0);
        assert_eq!(bd.read_literal(32).unwrap(), 0);
        assert_eq!(bd.read_literal_with_sign(1).unwrap(), 0);
        assert_eq!(bd.read_literal_with_sign(31).unwrap(), 0);
    }

    #[test]
    fn decode_bools_with_ones_and_even_probabilities() {
        let mut bd = BoolDecoder::new(&DATA_ONES_AND_EVEN_PROBABILITIES).unwrap();

        assert_eq!(bd.bit_offset(), 0);
        for i in 0..NUM_BITS_TO_TEST {
            assert!(bd.read_bool(0x80).unwrap());
            assert_eq!(bd.bit_offset(), i + 1);
        }
    }

    #[test]
    fn decode_literals_with_ones_and_even_probabilities() {
        let mut bd = BoolDecoder::new(&DATA_ONES_AND_EVEN_PROBABILITIES).unwrap();

        assert_eq!(bd.read_literal(1).unwrap(), 1);
        assert_eq!(bd.read_literal(31).unwrap(), 0x7FFF_FFFF);
        assert_eq!(bd.read_literal_with_sign(1).unwrap(), -1);
        assert_eq!(bd.read_literal_with_sign(31).unwrap(), -0x7FFF_FFFF);
    }

    #[test]
    fn decode_bools_with_parities_and_increasing_probabilities() {
        let mut bd = BoolDecoder::new(&DATA_PARITIES_AND_INCREASING_PROBABILITIES).unwrap();

        for i in 0..NUM_BITS_TO_TEST {
            let out = bd.read_bool(i as u8).unwrap();
            assert_eq!(out, i & 1 == 1);
        }
    }

    #[test]
    fn initialize_with_empty_data_fails() {
        assert_eq!(BoolDecoder::new(&[]).unwrap_err(), Error::EndOfData);
    }

    #[test]
    fn read_bool_fails_after_end_of_data() {
        const DATA: [u8; 1] = [0x00];
        let mut bd = BoolDecoder::new(&DATA).unwrap();
        let mut success = true;
        for _ in 0..NUM_BITS_TO_TEST {
            success = bd.read_flag().is_ok();
            if !success {
                break;
            }
        }
        assert!(!success);
    }

    #[test]
    fn literal_bit_counts_are_limited() {
        const DATA: [u8; 8] = [0x00; 8];
        let mut bd = BoolDecoder::new(&DATA).unwrap();
        assert_eq!(bd.read_literal(33).unwrap_err(), Error::InvalidBitCount);
        assert_eq!(
            bd.read_literal_with_sign(32).unwrap_err(),
            Error::InvalidBitCount
        );
    }
}
