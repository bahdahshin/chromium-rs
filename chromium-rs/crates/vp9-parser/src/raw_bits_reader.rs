// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Raw bit reader for the VP9 uncompressed header. Port of
//! `media/parsers/vp9_raw_bits_reader.{h,cc}`.

/// Largest literal that [`RawBitsReader::read_literal`] accepts.
const MAX_LITERAL_BITS: u32 = 32;

/// Reads bits MSB first from a byte slice.
///
/// A read that goes past the end of the data makes the reader invalid. An
/// invalid reader stays invalid, returns 0 or `false` from every read, and
/// consumes no more bits. Callers check [`RawBitsReader::is_valid`] once
/// parsing is done.
#[derive(Debug, Clone)]
pub struct RawBitsReader<'a> {
    data: &'a [u8],
    bits_read: usize,
    valid: bool,
}

impl<'a> RawBitsReader<'a> {
    /// Creates a reader positioned at the first bit of `data`.
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            bits_read: 0,
            valid: true,
        }
    }

    /// Returns false once any read has gone beyond the end of the data.
    pub fn is_valid(&self) -> bool {
        self.valid
    }

    /// Returns the number of bytes touched so far. A partly read byte counts
    /// as a whole byte, so 3 bits read gives 1.
    pub fn bytes_read(&self) -> usize {
        self.bits_read.div_ceil(8)
    }

    /// Reads one bit. Returns `false` if the reader is invalid.
    pub fn read_bool(&mut self) -> bool {
        self.read_literal(1) != 0
    }

    /// Reads an unsigned literal of `bits` bits, most significant bit first.
    ///
    /// Returns 0 if the reader is invalid or the read runs past the end of
    /// the data. A request for more than 32 bits also invalidates the reader.
    pub fn read_literal(&mut self, bits: u32) -> u32 {
        if !self.valid {
            return 0;
        }
        if bits > MAX_LITERAL_BITS {
            self.valid = false;
            return 0;
        }
        let remaining = self
            .data
            .len()
            .saturating_mul(8)
            .saturating_sub(self.bits_read);
        if bits as usize > remaining {
            self.valid = false;
            return 0;
        }
        let mut value = 0u32;
        for _ in 0..bits {
            // The length check above guarantees this byte exists. The `get`
            // keeps the code free of panicking index operations.
            let Some(&byte) = self.data.get(self.bits_read / 8) else {
                self.valid = false;
                return 0;
            };
            let shift = 7 - (self.bits_read % 8) as u32;
            value = (value << 1) | u32::from((byte >> shift) & 1);
            self.bits_read += 1;
        }
        value
    }

    /// Reads a literal of `bits` bits followed by a sign bit. Returns the
    /// negated literal when the sign bit is set.
    ///
    /// `bits` must be at most 31, so the value fits in `i32`. A larger value
    /// invalidates the reader and yields 0.
    pub fn read_signed_literal(&mut self, bits: u32) -> i32 {
        let value = match i32::try_from(self.read_literal(bits)) {
            Ok(value) => value,
            Err(_) => {
                self.valid = false;
                0
            }
        };
        if self.read_bool() {
            -value
        } else {
            value
        }
    }

    /// Skips the bits up to the next byte boundary. Returns true if those
    /// bits are all zero.
    ///
    /// On an invalid reader this returns true without reading anything. The
    /// C++ code behaves the same way, and the caller's validity check catches
    /// the error.
    pub fn consume_trailing_bits(&mut self) -> bool {
        let bits_left = self.bytes_read() * 8 - self.bits_read;
        // bits_left is at most 7, so the conversion cannot truncate.
        self.read_literal(bits_left as u32) == 0
    }
}

#[cfg(test)]
mod tests {
    use super::RawBitsReader;

    #[test]
    fn read_bool() {
        let data = [0xf1u8];
        let mut reader = RawBitsReader::new(&data);
        assert!(reader.is_valid());
        assert_eq!(reader.bytes_read(), 0);
        assert!(reader.read_bool());
        assert_eq!(reader.bytes_read(), 1);
        assert!(reader.read_bool());
        assert!(reader.read_bool());
        assert!(reader.read_bool());
        assert!(!reader.read_bool());
        assert!(!reader.read_bool());
        assert!(!reader.read_bool());
        assert!(reader.read_bool());
        assert!(reader.is_valid());

        // The return value is undefined in C++; here it is false.
        assert!(!reader.read_bool());
        assert!(!reader.is_valid());
        assert_eq!(reader.bytes_read(), 1);
    }

    #[test]
    fn read_literal() {
        let data = [0x3d, 0x67, 0x9a];
        let mut reader = RawBitsReader::new(&data);
        assert!(reader.is_valid());
        assert_eq!(reader.read_literal(4), 0x03);
        assert_eq!(reader.read_literal(16), 0xd679);
        assert!(reader.is_valid());

        // The return value is undefined in C++; here it is 0.
        assert_eq!(reader.read_literal(8), 0);
        assert!(!reader.is_valid());
        assert_eq!(reader.bytes_read(), 3);
    }

    #[test]
    fn read_signed_literal() {
        let data = [0x3d, 0x67, 0x9a];
        let mut reader = RawBitsReader::new(&data);
        assert!(reader.is_valid());
        assert_eq!(reader.read_signed_literal(4), -0x03);
        assert_eq!(reader.read_signed_literal(15), -0x5679);
        assert!(reader.is_valid());

        // The return value is undefined in C++; here it is 0.
        assert_eq!(reader.read_signed_literal(7), 0);
        assert!(!reader.is_valid());
        assert_eq!(reader.bytes_read(), 3);
    }

    #[test]
    fn consume_trailing_bits() {
        // 0x80 leaves 7 zero bits after the first bit, which are all zero.
        let data = [0x80u8, 0x01];
        let mut reader = RawBitsReader::new(&data);
        assert!(reader.read_bool());
        assert!(reader.consume_trailing_bits());
        assert_eq!(reader.bytes_read(), 1);
        assert!(!reader.read_bool());
        assert!(reader.is_valid());

        // A non-zero trailing bit is reported.
        let data = [0x81u8];
        let mut reader = RawBitsReader::new(&data);
        assert!(reader.read_bool());
        assert!(!reader.consume_trailing_bits());
    }

    #[test]
    fn oversized_literal_invalidates_reader() {
        let data = [0xffu8; 8];
        let mut reader = RawBitsReader::new(&data);
        assert_eq!(reader.read_literal(33), 0);
        assert!(!reader.is_valid());
        assert_eq!(reader.bytes_read(), 0);
    }
}
