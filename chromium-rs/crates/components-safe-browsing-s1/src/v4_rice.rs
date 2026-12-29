// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Golomb-Rice decoding of the V4 Safe Browsing hash prefix and integer lists.
//!
//! Port of `components/safe_browsing/core/browser/db/v4_rice.h` and `.cc`.
//! The C++ `RepeatedField<int32_t>` output is a `Vec<i32>`. The byte swaps of
//! the C++ `htonl` and `ntohl` are `to_be` and `from_be`, which give the same
//! result on little-endian machines, where the C++ code is written.

use std::fmt;

/// The result of a V4 decode call. `Success` is the only result without an
/// error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum V4DecodeResult {
    /// No error.
    Success = 0,
    /// Exceeded the number of entries to expect.
    NoMoreEntriesFailure = 1,
    /// Requested to decode more than 32 bits.
    RequestedTooManyBitsFailure = 2,
    /// All bits had already been read and interpreted in the encoded string.
    RanOutOfBitsFailure = 3,
    /// The number of entries passed to a decode function was negative.
    NumEntriesNegativeFailure = 4,
    /// The Rice parameter was not positive when the number of encoded entries
    /// was more than zero.
    RiceParameterNonPositiveFailure = 5,
    /// The encoded data was empty when the number of encoded entries was more
    /// than zero.
    EncodedDataUnexpectedEmptyFailure = 6,
    /// A decoded value overflowed the integer type.
    DecodedIntegerOverflowFailure = 7,
}

/// The number of values of [`V4DecodeResult`], which the C++ code uses as the
/// size of its histogram. Its value is the bucket count, as in C++
/// `DECODE_RESULT_MAX`.
pub const DECODE_RESULT_MAX: i32 = 8;

/// Bits in one byte.
const BITS_PER_BYTE: u32 = 8;
/// Bits in the 32-bit word that the decoder reads at a time.
const MAX_BIT_INDEX: u32 = BITS_PER_BYTE * 4;

/// Decodes Rice-encoded lists of integers and hash prefixes.
///
/// Port of the C++ `V4RiceDecoder` class. The C++ class copies the encoded
/// string. This port borrows it.
pub struct V4RiceDecoder<'a> {
    /// The exponent of two that gives the divisor 'M' of the Rice code.
    rice_parameter: u32,
    /// The number of entries that are still to be decoded.
    num_entries: i32,
    /// The Rice-encoded data.
    data: &'a [u8],
    /// The number of bytes read from `data` into `current_word`.
    data_byte_index: usize,
    /// The number of bits already consumed from `current_word`.
    current_word_bit_index: u32,
    /// The 32-bit word that bit reads take their bits from.
    current_word: u32,
}

impl V4RiceDecoder<'_> {
    /// Decodes the Rice-encoded `encoded_data` as a list of integers and
    /// appends them to `out`. `first_value` is the first value of the output
    /// sequence, and `num_entries` is the number of following encoded entries.
    /// Each decoded value is an offset from the previous value.
    ///
    /// For example, the sequence `[3, 7, 25]` has `first_value` 3 and two
    /// entries, which decode from the offsets `[4, 18]`.
    ///
    /// # Panics
    ///
    /// Panics if `first_value` does not fit in an `i32`. The C++ code checks
    /// this with `ValueOrDie()`, which is a CHECK.
    pub fn decode_integers(
        first_value: i64,
        rice_parameter: i32,
        num_entries: i32,
        encoded_data: &[u8],
        out: &mut Vec<i32>,
    ) -> V4DecodeResult {
        let result = Self::validate_input(rice_parameter, num_entries, encoded_data);
        if result != V4DecodeResult::Success {
            return result;
        }

        // The C++ code reserves `num_entries + 1` slots here. This port does
        // not reserve, because `num_entries` comes from the data and must not
        // decide how much memory is used.
        let mut last_value = i32::try_from(first_value)
            .expect("first_value must fit in an int32, as the C++ CHECK requires");
        out.push(last_value);
        if num_entries == 0 {
            return V4DecodeResult::Success;
        }

        let mut decoder = V4RiceDecoder::new(rice_parameter, num_entries, encoded_data);
        while decoder.has_another_value() {
            let offset = match decoder.get_next_value() {
                Ok(offset) => offset,
                Err(result) => return result,
            };
            // `CheckedNumeric<int32_t>` computes the exact sum and requires it
            // to fit in `int32_t`, so a negative value can be added to.
            let Some(next) = last_value.checked_add_unsigned(offset) else {
                return V4DecodeResult::DecodedIntegerOverflowFailure;
            };
            last_value = next;
            out.push(last_value);
        }
        V4DecodeResult::Success
    }

    /// Decodes the Rice-encoded `encoded_data` as a list of 4-byte hash
    /// prefixes and appends them to `out`. The other arguments are the same as
    /// for [`V4RiceDecoder::decode_integers`].
    ///
    /// The decoder works in this order:
    ///
    /// 1. It decodes the values as `u32`.
    /// 2. It swaps the bytes of each value, so that the value holds the bytes
    ///    of the prefix as the server would have sent them.
    /// 3. It sorts the values, because the byte swap destroys the order.
    /// 4. It swaps the bytes back, so that `out` can be read as a list of
    ///    4-byte prefixes.
    ///
    /// The sort and the second swap run over the whole of `out`, including
    /// values that were in it before the call, as the C++ code does.
    ///
    /// # Panics
    ///
    /// Panics if `first_value` does not fit in a `u32`. The C++ code checks
    /// this with `ValueOrDie()`, which is a CHECK.
    pub fn decode_prefixes(
        first_value: i64,
        rice_parameter: i32,
        num_entries: i32,
        encoded_data: &[u8],
        out: &mut Vec<u32>,
    ) -> V4DecodeResult {
        let result = Self::validate_input(rice_parameter, num_entries, encoded_data);
        if result != V4DecodeResult::Success {
            return result;
        }

        // As in `decode_integers`, the C++ code reserves here, and this port
        // does not.
        let mut last_value = u32::try_from(first_value)
            .expect("first_value must fit in a uint32, as the C++ CHECK requires");
        out.push(last_value.to_be());
        if num_entries > 0 {
            let mut decoder = V4RiceDecoder::new(rice_parameter, num_entries, encoded_data);
            while decoder.has_another_value() {
                let offset = match decoder.get_next_value() {
                    Ok(offset) => offset,
                    Err(result) => return result,
                };
                let Some(next) = last_value.checked_add(offset) else {
                    return V4DecodeResult::DecodedIntegerOverflowFailure;
                };
                last_value = next;
                // This swap makes the decoded value read as the 4 bytes of the
                // prefix.
                out.push(last_value.to_be());
            }
        }

        // The swap destroys the sort order, so the values are sorted again.
        out.sort_unstable();
        // The swap back puts the bytes in the order of the prefixes.
        for value in out.iter_mut() {
            *value = u32::from_be(*value);
        }
        V4DecodeResult::Success
    }

    /// Checks the arguments of the decode functions.
    fn validate_input(
        rice_parameter: i32,
        num_entries: i32,
        encoded_data: &[u8],
    ) -> V4DecodeResult {
        if num_entries < 0 {
            return V4DecodeResult::NumEntriesNegativeFailure;
        }
        if num_entries == 0 {
            return V4DecodeResult::Success;
        }
        if rice_parameter <= 0 {
            return V4DecodeResult::RiceParameterNonPositiveFailure;
        }
        if encoded_data.is_empty() {
            return V4DecodeResult::EncodedDataUnexpectedEmptyFailure;
        }
        V4DecodeResult::Success
    }

    /// Makes a decoder over `encoded_data`. `rice_parameter` is the exponent
    /// of two for 'M', and `num_entries` is the number of encoded entries.
    fn new(rice_parameter: i32, num_entries: i32, encoded_data: &[u8]) -> V4RiceDecoder<'_> {
        let rice_parameter = rice_parameter as u32;
        debug_assert!(num_entries >= 0);
        debug_assert!(
            (2..=28).contains(&rice_parameter),
            "the C++ code DCHECKs the Rice parameter to be in 2..=28"
        );
        V4RiceDecoder {
            rice_parameter,
            num_entries,
            data: encoded_data,
            data_byte_index: 0,
            current_word_bit_index: MAX_BIT_INDEX,
            current_word: 0,
        }
    }

    /// Returns true until all entries have been decoded.
    fn has_another_value(&self) -> bool {
        self.num_entries > 0
    }

    /// Decodes the next value: a unary quotient, then the Rice remainder.
    fn get_next_value(&mut self) -> Result<u32, V4DecodeResult> {
        if !self.has_another_value() {
            return Err(V4DecodeResult::NoMoreEntriesFailure);
        }

        let mut q: u32 = 0;
        loop {
            let bit = self.get_next_bits(1)?;
            q = q.wrapping_add(bit);
            if bit == 0 {
                break;
            }
        }

        let r = self.get_next_bits(self.rice_parameter)?;
        let value = q.wrapping_shl(self.rice_parameter).wrapping_add(r);
        self.num_entries -= 1;
        Ok(value)
    }

    /// Reads up to 32 bits from the data into `current_word`, which
    /// `get_next_bits` then reads from. Returns the word.
    fn get_next_word(&mut self) -> Result<u32, V4DecodeResult> {
        if self.data_byte_index >= self.data.len() {
            return Err(V4DecodeResult::RanOutOfBitsFailure);
        }
        let mut word = u32::from(self.data[self.data_byte_index]);
        self.data_byte_index += 1;
        self.current_word_bit_index = 0;

        if self.data_byte_index < self.data.len() {
            word |= u32::from(self.data[self.data_byte_index]) << 8;
            self.data_byte_index += 1;
            if self.data_byte_index < self.data.len() {
                word |= u32::from(self.data[self.data_byte_index]) << 16;
                self.data_byte_index += 1;
                if self.data_byte_index < self.data.len() {
                    word |= u32::from(self.data[self.data_byte_index]) << 24;
                    self.data_byte_index += 1;
                }
            }
        }
        Ok(word)
    }

    /// Reads `num_requested_bits` bits, and loads a new word if the current
    /// one has too few bits left.
    fn get_next_bits(&mut self, num_requested_bits: u32) -> Result<u32, V4DecodeResult> {
        if num_requested_bits > MAX_BIT_INDEX {
            return Err(V4DecodeResult::RequestedTooManyBitsFailure);
        }
        if self.current_word_bit_index == MAX_BIT_INDEX {
            self.current_word = self.get_next_word()?;
        }

        let bits_left_in_word = MAX_BIT_INDEX - self.current_word_bit_index;
        if bits_left_in_word >= num_requested_bits {
            return Ok(self.get_bits_from_current_word(num_requested_bits));
        }

        // The current word has fewer bits than needed. Take the rest of it,
        // then read the remaining bits from the next word.
        let lower = self.get_bits_from_current_word(bits_left_in_word);
        let bits_from_next_word = num_requested_bits - bits_left_in_word;
        let upper = self.get_next_bits(bits_from_next_word)?;
        Ok((upper << bits_left_in_word) | lower)
    }

    /// Takes the lowest `num_requested_bits` bits of `current_word`.
    fn get_bits_from_current_word(&mut self, num_requested_bits: u32) -> u32 {
        let mask = u32::MAX
            .checked_shr(MAX_BIT_INDEX - num_requested_bits)
            .unwrap_or(0);
        let bits = self.current_word & mask;
        self.current_word = self
            .current_word
            .checked_shr(num_requested_bits)
            .unwrap_or(0);
        self.current_word_bit_index += num_requested_bits;
        bits
    }

    /// Describes the decoder state in hexadecimal, for debugging.
    pub fn debug_string(&self) -> String {
        // The bits read, not counting those in `current_word` that
        // `get_next_bits` has not consumed yet. The arithmetic wraps like the
        // C++ `unsigned` arithmetic does.
        let bits_read = (self.data_byte_index as u32)
            .wrapping_sub(4)
            .wrapping_mul(BITS_PER_BYTE)
            .wrapping_add(self.current_word_bit_index);
        format!(
            "bits_read: {:x}; current_word_: {:x}; data_byte_index_; {:x}, \
             current_word_bit_index_: {:x}; rice_parameter_: {:x}",
            bits_read,
            self.current_word,
            self.data_byte_index,
            self.current_word_bit_index,
            self.rice_parameter
        )
    }
}

impl fmt::Display for V4RiceDecoder<'_> {
    /// Corresponds to `operator<<(std::ostream&, const V4RiceDecoder&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.debug_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_get_next_word_with_no_data() {
        let mut decoder = V4RiceDecoder::new(5, 1, &[]);
        assert_eq!(
            decoder.get_next_word(),
            Err(V4DecodeResult::RanOutOfBitsFailure)
        );
    }

    #[test]
    fn decoder_get_next_bits_with_no_data() {
        let mut decoder = V4RiceDecoder::new(5, 1, &[]);
        assert_eq!(
            decoder.get_next_bits(1),
            Err(V4DecodeResult::RanOutOfBitsFailure)
        );
    }

    #[test]
    fn decoder_get_next_value_with_no_data() {
        let mut decoder = V4RiceDecoder::new(5, 1, &[]);
        assert_eq!(
            decoder.get_next_value(),
            Err(V4DecodeResult::RanOutOfBitsFailure)
        );
    }

    #[test]
    fn decoder_get_next_value_with_no_entries() {
        let mut decoder = V4RiceDecoder::new(28, 0, &[0xBF, 0xA8]);
        assert!(!decoder.has_another_value());
        assert_eq!(
            decoder.get_next_value(),
            Err(V4DecodeResult::NoMoreEntriesFailure)
        );
    }

    #[test]
    fn decoder_get_next_value_with_interesting_values() {
        // These values match the unit test values used within Google to test
        // this code in other components, such as the SafeBrowsing service.
        let test_inputs: &[(i32, &[u32], &[u8])] = &[
            (2, &[15, 9], &[0xF7, 0x02]),
            (
                28,
                &[1777762129, 2093280223, 924369848],
                &[
                    0xBF, 0xA8, 0x3F, 0xFB, 0xFC, 0xFB, 0x5E, 0x27, 0xE6, 0xC3, 0x1D, 0xC6, 0x38,
                ],
            ),
            (
                28,
                &[
                    62763050, 1046523781, 192522171, 1800511020, 4442775, 582142548,
                ],
                &[
                    0x54, 0x60, 0x7B, 0xE7, 0x0A, 0x5F, 0xC1, 0xDC, 0xEE, 0x69, 0xDE, 0xFE, 0x58,
                    0x3C, 0xA3, 0xD6, 0xA5, 0xF2, 0x10, 0x8C, 0x4A, 0x59, 0x56, 0x00,
                ],
            ),
            (
                28,
                &[
                    26067715, 344823336, 8420095, 399843890, 95029378, 731622412, 35811335,
                    1047558127, 1117722715, 78698892,
                ],
                &[
                    0x06, 0x86, 0x1B, 0x23, 0x14, 0xCB, 0x46, 0xF2, 0xAF, 0x07, 0x08, 0xC9, 0x88,
                    0x54, 0x1F, 0x41, 0x04, 0xD5, 0x1A, 0x03, 0xEB, 0xE6, 0x3A, 0x80, 0x13, 0x91,
                    0x7B, 0xBF, 0x83, 0xF3, 0xB7, 0x85, 0xF1, 0x29, 0x18, 0xB3, 0x61, 0x09,
                ],
            ),
            (
                27,
                &[
                    225846818, 328287420, 166748623, 29117720, 552397365, 350353215, 558267528,
                    4738273, 567093445, 28563065, 55077698, 73091685, 339246010, 98242620,
                    38060941, 63917830, 206319759, 137700744,
                ],
                &[
                    0x89, 0x98, 0xD8, 0x75, 0xBC, 0x44, 0x91, 0xEB, 0x39, 0x0C, 0x3E, 0x30, 0x9A,
                    0x78, 0xF3, 0x6A, 0xD4, 0xD9, 0xB1, 0x9F, 0xFB, 0x70, 0x3E, 0x44, 0x3E, 0xA3,
                    0x08, 0x67, 0x42, 0xC2, 0x2B, 0x46, 0x69, 0x8E, 0x3C, 0xEB, 0xD9, 0x10, 0x5A,
                    0x43, 0x9A, 0x32, 0xA5, 0x2D, 0x4E, 0x77, 0x0F, 0x87, 0x78, 0x20, 0xB6, 0xAB,
                    0x71, 0x98, 0x48, 0x0C, 0x9E, 0x9E, 0xD7, 0x23, 0x0C, 0x13, 0x43, 0x2C, 0xA9,
                    0x01,
                ],
            ),
            (
                28,
                &[
                    339784008, 263128563, 63871877, 69723256, 826001074, 797300228, 671166008,
                    207712688,
                ],
                &[
                    0x21, 0xC5, 0x02, 0x91, 0xF9, 0x82, 0xD7, 0x57, 0xB8, 0xE9, 0x3C, 0xF0, 0xC8,
                    0x4F, 0xE8, 0x64, 0x8D, 0x77, 0x62, 0x04, 0xD6, 0x85, 0x3F, 0x1C, 0x97, 0x00,
                    0x04, 0x1B, 0x17, 0xC6,
                ],
            ),
            (
                28,
                &[
                    471820069, 196333855, 855579133, 122737976, 203433838, 85354544, 1307949392,
                    165938578, 195134475, 553930435, 49231136,
                ],
                &[
                    0x95, 0x9C, 0x7D, 0xB0, 0x8F, 0xE8, 0xD9, 0xBD, 0xFE, 0x8C, 0x7F, 0x81, 0x53,
                    0x0D, 0x75, 0xDC, 0x4E, 0x40, 0x18, 0x0C, 0x9A, 0x45, 0x3D, 0xA8, 0xDC, 0xFA,
                    0x26, 0x59, 0x40, 0x9E, 0x16, 0x08, 0x43, 0x77, 0xC3, 0x4E, 0x04, 0x01, 0xA4,
                    0xE6, 0x5D, 0x00,
                ],
            ),
            (
                27,
                &[
                    87336845, 129291033, 30906211, 433549264, 30899891, 53207875, 11959529,
                    354827862, 82919275, 489637251, 53561020, 336722992, 408117728, 204506246,
                    188216092, 9047110, 479817359, 230317256,
                ],
                &[
                    0x1A, 0x4F, 0x69, 0x2A, 0x63, 0x9A, 0xF6, 0xC6, 0x2E, 0xAF, 0x73, 0xD0, 0x6F,
                    0xD7, 0x31, 0xEB, 0x77, 0x1D, 0x43, 0xE3, 0x2B, 0x93, 0xCE, 0x67, 0x8B, 0x59,
                    0xF9, 0x98, 0xD4, 0xDA, 0x4F, 0x3C, 0x6F, 0xB0, 0xE8, 0xA5, 0x78, 0x8D, 0x62,
                    0x36, 0x18, 0xFE, 0x08, 0x1E, 0x78, 0xD8, 0x14, 0x32, 0x24, 0x84, 0x61, 0x1C,
                    0xF3, 0x37, 0x63, 0xC4, 0xA0, 0x88, 0x7B, 0x74, 0xCB, 0x64, 0xC8, 0x5C, 0xBA,
                    0x05,
                ],
            ),
            (
                28,
                &[
                    297968956, 19709657, 259702329, 76998112, 1023176123, 29296013, 1602741145,
                    393745181, 177326295, 55225536, 75194472,
                ],
                &[
                    0xF1, 0x94, 0x0A, 0x87, 0x6C, 0x5F, 0x96, 0x90, 0xE3, 0xAB, 0xF7, 0xC0, 0xCB,
                    0x2D, 0xE9, 0x76, 0xDB, 0xF8, 0x59, 0x63, 0xC1, 0x6F, 0x7C, 0x99, 0xE3, 0x87,
                    0x5F, 0xC7, 0x04, 0xDE, 0xB9, 0x46, 0x8E, 0x54, 0xC0, 0xAC, 0x4A, 0x03, 0x0D,
                    0x6C, 0x8F, 0x00,
                ],
            ),
            (
                28,
                &[
                    532220688, 780594691, 436816483, 163436269, 573044456, 1069604, 39629436,
                    211410997, 227714491, 381562898, 75610008, 196754597, 40310339, 15204118,
                    99010842,
                ],
                &[
                    0x41, 0x2C, 0xE4, 0xFE, 0x06, 0xDC, 0x0D, 0xBD, 0x31, 0xA5, 0x04, 0xD5, 0x6E,
                    0xDD, 0x9B, 0x43, 0xB7, 0x3F, 0x11, 0x24, 0x52, 0x10, 0x80, 0x4F, 0x96, 0x4B,
                    0xD4, 0x80, 0x67, 0xB2, 0xDD, 0x52, 0xC9, 0x4E, 0x02, 0xC6, 0xD7, 0x60, 0xDE,
                    0x06, 0x92, 0x52, 0x1E, 0xDD, 0x35, 0x64, 0x71, 0x26, 0x2C, 0xFE, 0xCF, 0x81,
                    0x46, 0xB2, 0x79, 0x01,
                ],
            ),
            (
                28,
                &[
                    219354713, 389598618, 750263679, 554684211, 87381124, 4523497, 287633354,
                    801308671, 424169435, 372520475, 277287849,
                ],
                &[
                    0xB2, 0x2C, 0x26, 0x3A, 0xCD, 0x66, 0x9C, 0xDB, 0x5F, 0x07, 0x2E, 0x6F, 0xE6,
                    0xF9, 0x21, 0x10, 0x52, 0xD5, 0x94, 0xF4, 0x82, 0x22, 0x48, 0xF9, 0x9D, 0x24,
                    0xF6, 0xFF, 0x2F, 0xFC, 0x6D, 0x3F, 0x21, 0x65, 0x1B, 0x36, 0x34, 0x56, 0xEA,
                    0xC4, 0x21, 0x00,
                ],
            ),
        ];
        for (rice_parameter, expected_values, encoded) in test_inputs {
            let num_entries = expected_values.len() as i32;
            let mut decoder = V4RiceDecoder::new(*rice_parameter, num_entries, encoded);
            for expected in expected_values.iter() {
                assert_eq!(decoder.get_next_value(), Ok(*expected));
            }
            assert!(!decoder.has_another_value());
        }
    }

    #[test]
    fn decode_integers_with_no_data() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_integers(3, 5, 1, &[], &mut out),
            V4DecodeResult::EncodedDataUnexpectedEmptyFailure
        );
    }

    #[test]
    fn decode_integers_with_negative_num_entries() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_integers(3, 5, -1, &[], &mut out),
            V4DecodeResult::NumEntriesNegativeFailure
        );
    }

    #[test]
    fn decode_integers_with_non_positive_rice_parameter() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_integers(3, 0, 1, b"a", &mut out),
            V4DecodeResult::RiceParameterNonPositiveFailure
        );
        assert_eq!(
            V4RiceDecoder::decode_integers(3, -1, 1, b"a", &mut out),
            V4DecodeResult::RiceParameterNonPositiveFailure
        );
    }

    #[test]
    fn decode_integers_with_overflow_values() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_integers(
                5,
                28,
                3,
                &[0xBF, 0xA8, 0x3F, 0xFB, 0xFC, 0xFB, 0x5E, 0x27, 0xE6, 0xC3, 0x1D, 0xC6, 0x38,],
                &mut out
            ),
            V4DecodeResult::DecodedIntegerOverflowFailure
        );
    }

    #[test]
    fn decode_integers_from_a_negative_value() {
        // Not in the C++ tests: the sum is exact, also from below zero.
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_integers(-20, 2, 2, &[0xF7, 0x02], &mut out),
            V4DecodeResult::Success
        );
        assert_eq!(out, [-20, -5, 4]);
    }

    #[test]
    fn decode_integers_with_one_value() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_integers(3, 2, 0, &[], &mut out),
            V4DecodeResult::Success
        );
        assert_eq!(out, [3]);
    }

    #[test]
    fn decode_integers_with_multiple_values() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_integers(5, 2, 2, &[0xF7, 0x02], &mut out),
            V4DecodeResult::Success
        );
        assert_eq!(out, [5, 20, 29]);
    }

    #[test]
    fn decode_prefixes_with_no_data() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_prefixes(3, 5, 1, &[], &mut out),
            V4DecodeResult::EncodedDataUnexpectedEmptyFailure
        );
    }

    #[test]
    fn decode_prefixes_with_negative_num_entries() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_prefixes(3, 5, -1, &[], &mut out),
            V4DecodeResult::NumEntriesNegativeFailure
        );
    }

    #[test]
    fn decode_prefixes_with_non_positive_rice_parameter() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_prefixes(3, 0, 1, b"a", &mut out),
            V4DecodeResult::RiceParameterNonPositiveFailure
        );
        assert_eq!(
            V4RiceDecoder::decode_prefixes(3, -1, 1, b"a", &mut out),
            V4DecodeResult::RiceParameterNonPositiveFailure
        );
    }

    #[test]
    fn decode_prefixes_with_one_value() {
        let mut out = Vec::new();
        assert!(out.is_empty());
        assert_eq!(
            V4RiceDecoder::decode_prefixes(0x69F67F51, 2, 0, &[], &mut out),
            V4DecodeResult::Success
        );
        assert_eq!(out, [0x69F67F51]);
    }

    #[test]
    fn decode_prefixes_with_multiple_values() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_prefixes(
                5,
                28,
                3,
                &[0xBF, 0xA8, 0x3F, 0xFB, 0x0F, 0x0F, 0x5E, 0x27, 0xE6, 0xC3, 0x1D, 0xC6, 0x38,],
                &mut out
            ),
            V4DecodeResult::Success
        );
        assert_eq!(out, [5, 0xAD93_4C0C, 0x6FF6_7F56, 0x8131_6FCE]);
    }

    #[test]
    fn decode_prefixes_with_overflow_values() {
        let mut out = Vec::new();
        assert_eq!(
            V4RiceDecoder::decode_prefixes(
                5,
                28,
                3,
                &[0xBF, 0xA8, 0x3F, 0xFB, 0xFC, 0xFB, 0x5E, 0x27, 0xE6, 0xC3, 0x1D, 0xC6, 0x38,],
                &mut out
            ),
            V4DecodeResult::DecodedIntegerOverflowFailure
        );
    }
}
