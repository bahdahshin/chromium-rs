// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Bit-granularity reader for H.264 RBSP data.
//!
//! Ported from `media/parsers/h264_bit_reader.{h,cc}`. The state machine is
//! kept the same as the C++ so that results match on malformed input,
//! including the emulation-prevention handling and the state left behind by
//! a failed read.

/// Reads bits from an H.264 NAL unit payload, skipping emulation-prevention
/// bytes (`0x000003` sequences) as they are encountered.
#[derive(Debug, Clone)]
pub struct H264BitReader<'a> {
    /// The next unread bytes of the stream.
    data: &'a [u8],
    /// Contents of the current byte. The first unread bit is at position
    /// `num_remaining_bits_in_curr_byte - 1` from the LSB.
    curr_byte: u32,
    num_remaining_bits_in_curr_byte: usize,
    /// Last two bytes loaded, used to detect emulation-prevention bytes.
    /// Starts at `0xffff` so that any initial two-byte sequence is accepted.
    prev_two_bytes: u32,
    /// Number of emulation-prevention bytes skipped so far.
    emulation_prevention_bytes: usize,
}

impl Default for H264BitReader<'_> {
    /// A reader with no data. Every read fails until `new` is used instead.
    fn default() -> Self {
        Self {
            data: &[],
            curr_byte: 0,
            num_remaining_bits_in_curr_byte: 0,
            prev_two_bytes: 0,
            emulation_prevention_bytes: 0,
        }
    }
}

impl<'a> H264BitReader<'a> {
    /// Creates a reader positioned at the start of `data`.
    ///
    /// Returns `None` if `data` is empty.
    pub fn new(data: &'a [u8]) -> Option<Self> {
        if data.is_empty() {
            return None;
        }
        Some(Self {
            data,
            curr_byte: 0,
            num_remaining_bits_in_curr_byte: 0,
            prev_two_bytes: 0xffff,
            emulation_prevention_bytes: 0,
        })
    }

    /// Loads the next byte into `curr_byte`, skipping an emulation-prevention
    /// byte if one is found. Returns `false` at the end of the data.
    fn update_curr_byte(&mut self) -> bool {
        let Some((&first, rest)) = self.data.split_first() else {
            return false;
        };
        // If a sequence of 0x000003 is found, skip (ignore) the last byte.
        let (byte, rest) = if first == 0x03 && (self.prev_two_bytes & 0xffff) == 0 {
            self.emulation_prevention_bytes += 1;
            // Another full three bytes are needed before the sequence can be
            // detected again.
            self.prev_two_bytes = 0xffff;
            match rest.split_first() {
                Some((&next, after)) => (next, after),
                None => {
                    self.data = rest;
                    return false;
                }
            }
        } else {
            (first, rest)
        };
        self.data = rest;
        self.curr_byte = u32::from(byte);
        self.num_remaining_bits_in_curr_byte = 8;
        self.prev_two_bytes = ((self.prev_two_bytes & 0xff) << 8) | self.curr_byte;
        true
    }

    /// Reads the next `num_bits` bits, with the first bit read ending up as
    /// the most significant bit of the result.
    ///
    /// `num_bits` may be 0 to 31 inclusive. Returns `None` if `num_bits` is
    /// larger than 31 or if the stream does not have enough bits.
    ///
    /// When a read fails partway through, the bits already taken from the
    /// current byte are not marked as consumed, matching the C++. Callers
    /// treat any failure as a fatal parse error, so this does not matter for
    /// the parser.
    pub fn read_bits(&mut self, num_bits: usize) -> Option<u32> {
        if num_bits > 31 {
            return None;
        }
        let mut out: u32 = 0;
        let mut bits_left = num_bits;
        while self.num_remaining_bits_in_curr_byte < bits_left {
            // Take everything left in the current byte and make room for the
            // rest.
            let mask = (1u32 << self.num_remaining_bits_in_curr_byte) - 1;
            out |= (self.curr_byte & mask) << (bits_left - self.num_remaining_bits_in_curr_byte);
            bits_left -= self.num_remaining_bits_in_curr_byte;
            if !self.update_curr_byte() {
                return None;
            }
        }
        out |= self.curr_byte >> (self.num_remaining_bits_in_curr_byte - bits_left);
        out &= (1u32 << num_bits) - 1;
        self.num_remaining_bits_in_curr_byte -= bits_left;
        Some(out)
    }

    /// Returns the number of bits left in the stream, including those in the
    /// current byte. Emulation-prevention bytes that are not yet skipped are
    /// counted.
    pub fn num_bits_left(&self) -> usize {
        self.num_remaining_bits_in_curr_byte
            .saturating_add(self.data.len().saturating_mul(8))
    }

    /// Returns true if there is more RBSP data, as defined by
    /// `more_rbsp_data()` in the spec.
    ///
    /// If the rest of the stream is all zero bytes, the remaining data is
    /// discarded and `false` is returned.
    pub fn has_more_rbsp_data(&mut self) -> bool {
        // If the current byte is used up and no byte can be loaded, there is
        // no more data.
        if self.num_remaining_bits_in_curr_byte == 0 && !self.update_curr_byte() {
            return false;
        }
        // The current byte holds the stop bit and zero padding if there is no
        // more data. Look for any other set bit below the stop bit. Some
        // streams have trailing zero bytes even though the spec forbids them,
        // so treat an all-zero tail the same way.
        let bits_below_stop_bit = self.num_remaining_bits_in_curr_byte.saturating_sub(1);
        let mask = (1u32 << bits_below_stop_bit) - 1;
        if self.curr_byte & mask != 0 {
            return true;
        }
        // Emulation-prevention bytes are not handled here. The C++ does not
        // use this function while parsing slices, where cabac_zero_words are
        // allowed.
        let all_zeros = self.data.iter().all(|&b| b == 0);
        if all_zeros {
            self.data = &[];
        }
        !all_zeros
    }

    /// Returns the number of emulation-prevention bytes skipped so far.
    pub fn num_emulation_prevention_bytes_read(&self) -> usize {
        self.emulation_prevention_bytes
    }

    /// Reads an unsigned Exp-Golomb code `ue(v)`.
    ///
    /// Returns the value and the number of bits used to code it. Returns
    /// `None` on a read error, or if the code has more than 31 leading zeros
    /// or a value that does not fit.
    pub(crate) fn read_ue_with_bit_count(&mut self) -> Option<(u32, usize)> {
        let mut leading_zeros: usize = 0;
        while self.read_bits(1)? == 0 {
            leading_zeros += 1;
        }
        if leading_zeros > 31 {
            return None;
        }
        let bits_used = 1 + 2 * leading_zeros;
        // (2^k - 1) with k in 0..=31 always fits in u32.
        let mut value: u32 = (1u32 << leading_zeros) - 1;
        if leading_zeros == 31 {
            // The only code that fits: 2^31 - 1, whose suffix must be zero.
            return if self.read_bits(31)? == 0 {
                Some((value, bits_used))
            } else {
                None
            };
        }
        if leading_zeros > 0 {
            value += self.read_bits(leading_zeros)?;
        }
        Some((value, bits_used))
    }

    /// Reads an unsigned Exp-Golomb code `ue(v)`.
    pub(crate) fn read_ue(&mut self) -> Option<u32> {
        self.read_ue_with_bit_count().map(|(value, _)| value)
    }

    /// Reads a signed Exp-Golomb code `se(v)`.
    pub(crate) fn read_se(&mut self) -> Option<i32> {
        let code = self.read_ue()?;
        let magnitude = i32::try_from(code / 2).ok()?;
        if code % 2 == 0 {
            Some(-magnitude)
        } else {
            magnitude.checked_add(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Port of media/parsers/h264_bit_reader_unittest.cc.

    #[test]
    fn read_stream_without_escape_and_trailing_zero_bytes() {
        static RBSP: [u8; 6] = [0x01, 0x23, 0x45, 0x67, 0x89, 0xa0];
        let mut reader = H264BitReader::new(&RBSP).expect("non-empty");

        assert_eq!(reader.read_bits(1), Some(0x00));
        assert_eq!(reader.num_bits_left(), 47);
        assert!(reader.has_more_rbsp_data());

        assert_eq!(reader.read_bits(8), Some(0x02));
        assert_eq!(reader.num_bits_left(), 39);
        assert!(reader.has_more_rbsp_data());

        assert_eq!(reader.read_bits(31), Some(0x23456789));
        assert_eq!(reader.num_bits_left(), 8);
        assert!(reader.has_more_rbsp_data());

        assert_eq!(reader.read_bits(1), Some(1));
        assert_eq!(reader.num_bits_left(), 7);
        assert!(reader.has_more_rbsp_data());

        assert_eq!(reader.read_bits(1), Some(0));
        assert_eq!(reader.num_bits_left(), 6);
        assert!(!reader.has_more_rbsp_data());
    }

    #[test]
    fn single_byte_stream() {
        static RBSP: [u8; 1] = [0x18];
        let mut reader = H264BitReader::new(&RBSP).expect("non-empty");

        assert_eq!(reader.num_bits_left(), 8);
        assert!(reader.has_more_rbsp_data());

        assert_eq!(reader.read_bits(4), Some(0x01));
        assert_eq!(reader.num_bits_left(), 4);
        assert!(!reader.has_more_rbsp_data());
    }

    #[test]
    fn stop_bit_occupying_full_byte() {
        static RBSP: [u8; 2] = [0xab, 0x80];
        let mut reader = H264BitReader::new(&RBSP).expect("non-empty");

        assert_eq!(reader.num_bits_left(), 16);
        assert!(reader.has_more_rbsp_data());

        assert_eq!(reader.read_bits(8), Some(0xab));
        assert_eq!(reader.num_bits_left(), 8);
        assert!(!reader.has_more_rbsp_data());
    }

    #[test]
    fn empty_input_is_rejected() {
        assert!(H264BitReader::new(&[]).is_none());
        let mut reader = H264BitReader::default();
        assert_eq!(reader.read_bits(1), None);
        assert!(!reader.has_more_rbsp_data());
    }

    #[test]
    fn emulation_prevention_bytes_are_skipped() {
        // 00 00 03 01 is coded as 00 00 01 once the 03 is removed.
        static RBSP: [u8; 4] = [0x00, 0x00, 0x03, 0x01];
        let mut reader = H264BitReader::new(&RBSP).expect("non-empty");

        assert_eq!(reader.read_bits(24), Some(0x000001));
        assert_eq!(reader.num_emulation_prevention_bytes_read(), 1);
        assert_eq!(reader.num_bits_left(), 0);
    }

    #[test]
    fn exp_golomb_codes() {
        // Bit string: 1 | 010 | 011 | 00100 | 00101 -> ue 0, 1, 2, 3, 4.
        // Packed: 1010 0110 0100 0010 1000 0000.
        static RBSP: [u8; 3] = [0xa6, 0x42, 0x80];
        let mut reader = H264BitReader::new(&RBSP).expect("non-empty");
        assert_eq!(reader.read_ue(), Some(0));
        assert_eq!(reader.read_ue(), Some(1));
        assert_eq!(reader.read_ue(), Some(2));
        assert_eq!(reader.read_ue(), Some(3));
        assert_eq!(reader.read_ue(), Some(4));
    }

    #[test]
    fn signed_exp_golomb_mapping() {
        // se(v) maps codeNum 1, 2, 3, 4 to +1, -1, +2, -2.
        // Bit string: 010 011 00100 00101.
        static RBSP: [u8; 2] = [0x4c, 0x85];
        let mut reader = H264BitReader::new(&RBSP).expect("non-empty");
        assert_eq!(reader.read_se(), Some(1));
        assert_eq!(reader.read_se(), Some(-1));
        assert_eq!(reader.read_se(), Some(2));
        assert_eq!(reader.read_se(), Some(-2));
    }

    #[test]
    fn exp_golomb_with_too_many_leading_zeros_is_rejected() {
        // 32 zero bits followed by a one bit is not a valid ue(v).
        static RBSP: [u8; 5] = [0x00, 0x00, 0x00, 0x00, 0x80];
        let mut reader = H264BitReader::new(&RBSP).expect("non-empty");
        assert_eq!(reader.read_ue(), None);
    }

    #[test]
    fn exp_golomb_maximum_value() {
        // 31 zeros, a one, then 31 zero bits: codeNum 2^31 - 1.
        // The one is the last bit of the fourth byte.
        static RBSP: [u8; 8] = [0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00];
        let mut reader = H264BitReader::new(&RBSP).expect("non-empty");
        assert_eq!(reader.read_ue(), Some(i32::MAX as u32));
    }

    #[test]
    fn read_bits_rejects_widths_over_31() {
        static RBSP: [u8; 8] = [0xff; 8];
        let mut reader = H264BitReader::new(&RBSP).expect("non-empty");
        assert_eq!(reader.read_bits(32), None);
    }
}
