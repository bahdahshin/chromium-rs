// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/v4l2/vp9/vp9_bool_decoder.h` and `vp9_bool_decoder.cc`.
//!
//! The boolean decoder of VP9 (spec 9.2). The bit reader is
//! [`media_base_s6::bit_reader::BitReader`]. The `DVLOG` messages of the C++
//! are not ported.

use media_base_s6::bit_reader::BitReader;

/// `BigBool`: the size of the prefill buffer, a `size_t`.
type BigBool = usize;

/// `kBoolSize`: the size of the "bool value" of the spec.
const BOOL_SIZE: i32 = 8;
/// `kBigBoolBitSize`.
const BIG_BOOL_BIT_SIZE: i32 = (std::mem::size_of::<BigBool>() * 8) as i32;

/// `kCountToShiftTo128`: how many bits to shift `bool_range` left to get it
/// to at least 128, for each value of `bool_range`.
const COUNT_TO_SHIFT_TO_128: [i32; 256] = [
    0, 7, 6, 6, 5, 5, 5, 5, 4, 4, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// `Vp9BoolDecoder`. The reader borrows the data that [`Vp9BoolDecoder::initialize`]
/// is given, so the decoder has a lifetime.
#[derive(Debug)]
pub struct Vp9BoolDecoder<'a> {
    reader: Option<BitReader<'a>>,
    // Indicates if none of the reads since the last Initialize() call has gone
    // beyond the end of available data.
    valid: bool,
    // The highest 8 bits of BigBool is the actual "bool value". The remaining
    // bits are an optimization of the prefill buffer.
    bool_value: BigBool,
    // Need to fill at least `count_to_fill` bits. A negative value means extra
    // bits are pre-filled.
    count_to_fill: i32,
    bool_range: u32,
}

impl Default for Vp9BoolDecoder<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> Vp9BoolDecoder<'a> {
    /// `Vp9BoolDecoder()`. The decoder is valid until a read goes beyond the
    /// end of the data.
    pub fn new() -> Self {
        Self {
            reader: None,
            valid: true,
            bool_value: 0,
            count_to_fill: 0,
            bool_range: 0,
        }
    }

    /// 9.2.1 Initialization process for Boolean decoder. `data` is the input
    /// buffer. Returns true if the first marker bit is read successfully.
    pub fn initialize(&mut self, data: &'a [u8]) -> bool {
        if data.is_empty() {
            // The input size of the bool decoder shall be at least 1.
            self.valid = false;
            return false;
        }

        self.reader = Some(BitReader::new(data));
        self.valid = true;

        self.bool_value = 0;
        self.count_to_fill = 8;
        self.bool_range = 255;
        if self.read_literal(1) != 0 {
            // The marker bit should be 0.
            self.valid = false;
            return false;
        }
        true
    }

    /// Returns true if none of the reads since the last `initialize` call has
    /// gone beyond the end of the available data.
    pub fn is_valid(&self) -> bool {
        self.valid
    }

    /// Fills at least `count_to_fill` bits and prefills the remaining bits of
    /// `bool_value` if the data is enough.
    fn fill(&mut self) -> bool {
        debug_assert!(self.count_to_fill >= 0);
        let Some(reader) = self.reader.as_mut() else {
            self.valid = false;
            return false;
        };

        let bits_left = reader.bits_available() as i64;
        if bits_left < i64::from(self.count_to_fill) {
            self.valid = false;
            return false;
        }

        debug_assert!(self.count_to_fill <= BOOL_SIZE);
        let max_bits_to_read = i64::from(BIG_BOOL_BIT_SIZE - BOOL_SIZE + self.count_to_fill);
        let bits_to_read = max_bits_to_read.min(bits_left);

        let mut data: BigBool = 0;
        if !reader.read_bits(bits_to_read as usize, &mut data) {
            self.valid = false;
            return false;
        }
        let shift = (max_bits_to_read - bits_to_read) as u32;
        self.bool_value |= data << shift;
        self.count_to_fill -= bits_to_read as i32;

        true
    }

    /// 9.2.2 Boolean decoding process. Reads one bit with probability `prob`.
    /// If the read goes beyond the end of the buffer, the return value is
    /// undefined in C++; this port returns false.
    pub fn read_bool(&mut self, prob: i32) -> bool {
        debug_assert!(self.reader.is_some());
        if self.reader.is_none() {
            return false;
        }

        if self.count_to_fill > 0 && !self.fill() {
            return false;
        }

        // The C++ computes this in unsigned arithmetic, so it wraps.
        let prob = prob as u32;
        let split = self
            .bool_range
            .wrapping_mul(prob)
            .wrapping_add(256u32.wrapping_sub(prob))
            >> BOOL_SIZE;
        let big_split = (split as BigBool) << (BIG_BOOL_BIT_SIZE - BOOL_SIZE);

        let bit;
        if self.bool_value < big_split {
            self.bool_range = split;
            bit = false;
        } else {
            self.bool_range = self.bool_range.wrapping_sub(split);
            self.bool_value -= big_split;
            bit = true;
        }

        // Fill `count` bits next time to make `bool_range` at least 128.
        debug_assert!((self.bool_range as usize) < COUNT_TO_SHIFT_TO_128.len());
        debug_assert!(self.bool_range > 0);
        let count = COUNT_TO_SHIFT_TO_128
            .get(self.bool_range as usize)
            .copied()
            .unwrap_or(0);
        self.bool_range <<= count;
        self.bool_value <<= count;
        self.count_to_fill += count;

        bit
    }

    /// 9.2.4 Parsing process for read_literal. Reads `bits` bits, most
    /// significant first.
    pub fn read_literal(&mut self, bits: i32) -> u8 {
        debug_assert!(bits < 8);
        debug_assert!(self.reader.is_some());

        let mut x: u8 = 0;
        for _ in 0..bits {
            x = x
                .wrapping_mul(2)
                .wrapping_add(u8::from(self.read_bool(128)));
        }
        x
    }

    /// Consumes the padding bits up to the end of the data. Returns true if
    /// there are no padding bits, or they are all zero.
    pub fn consume_padding_bits(&mut self) -> bool {
        let Some(reader) = self.reader.as_mut() else {
            return false;
        };

        let bits_available = reader.bits_available();
        if i64::from(self.count_to_fill) > bits_available as i64 {
            // The spec says the bitstream should have enough bits to fill the
            // bool range. The value is not used, so this does not fail.
            return false;
        }

        if self.bool_value != 0 {
            // The prefilled padding bits are not zero.
            return false;
        }
        while reader.bits_available() > 0 {
            let mut data: u32 = 0;
            let size_to_read = reader.bits_available().min(std::mem::size_of::<u32>() * 8);
            if !reader.read_bits(size_to_read, &mut data) {
                return false;
            }
            if data != 0 {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_decoder_is_valid_like_new() {
        assert!(Vp9BoolDecoder::default().is_valid());
        assert!(Vp9BoolDecoder::new().is_valid());
    }

    #[test]
    fn empty_input_is_invalid() {
        let mut decoder = Vp9BoolDecoder::new();
        assert!(!decoder.initialize(&[]));
        assert!(!decoder.is_valid());
    }

    #[test]
    fn nonzero_marker_bit_is_rejected() {
        // The first bool reads the top bit of 0x80, which is the marker bit.
        let mut decoder = Vp9BoolDecoder::new();
        assert!(!decoder.initialize(&[0x80, 0x00]));
        assert!(!decoder.is_valid());
    }

    #[test]
    fn zero_marker_bit_is_accepted() {
        let mut decoder = Vp9BoolDecoder::new();
        assert!(decoder.initialize(&[0x00]));
        assert!(decoder.is_valid());
    }

    #[test]
    fn reading_past_the_end_makes_the_decoder_invalid() {
        let mut decoder = Vp9BoolDecoder::new();
        assert!(decoder.initialize(&[0x00]));
        // This read needs no new bits: the bool range goes from 128 to 64 and
        // is shifted back up, which leaves one bit to fill.
        assert!(!decoder.read_bool(128));
        assert!(decoder.is_valid());
        // The next read must fill that bit, and the byte has no bits left.
        assert!(!decoder.read_bool(128));
        assert!(!decoder.is_valid());
    }

    #[test]
    fn padding_bits_must_be_zero() {
        let mut decoder = Vp9BoolDecoder::new();
        assert!(decoder.initialize(&[0x00, 0x01]));
        assert!(decoder.is_valid());
        // The prefilled bits hold the 1 from the second byte.
        assert!(!decoder.consume_padding_bits());
    }

    #[test]
    fn zero_padding_is_consumed() {
        let mut decoder = Vp9BoolDecoder::new();
        assert!(decoder.initialize(&[0x00]));
        assert!(decoder.consume_padding_bits());
    }
}
