// Copyright 2005 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/wtf/text/convert_to_8bit_hash_reader.h`.
//!
//! The reader takes 16-bit characters that are all Latin-1 and packs them into
//! bytes, so that the hash of the 16-bit text equals the hash of the 8-bit
//! text. The C++ reads the bytes in native order. This port reads them in
//! little-endian order, the native order of the platforms it targets.
//!
//! Each `u16` unit must be at most 0xFF. The C++ checks that with `DCHECK`, and
//! the port checks it with `debug_assert!`. In a release build a larger unit
//! is truncated to its low byte.

/// `ConvertTo8BitHashReader`, a struct with only static members in C++.
pub struct ConvertTo8BitHashReader;

impl ConvertTo8BitHashReader {
    /// `kCompressionFactor`.
    pub const COMPRESSION_FACTOR: usize = 2;
    /// `kExpansionFactor`.
    pub const EXPANSION_FACTOR: usize = 1;

    /// Reads the 16 bytes as eight 16-bit Latin-1 units, and returns them
    /// packed into eight bytes, the first unit in the lowest byte. The C++
    /// `Read64(base::span<const uint8_t, 16>)`.
    pub fn read64(bytes: &[u8; 16]) -> u64 {
        let mut result = 0u64;
        for i in 0..8 {
            let unit = u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]);
            debug_assert!(unit <= 0xff);
            result |= u64::from(unit as u8) << (8 * i);
        }
        result
    }

    /// Reads the first 16 bytes of `ptr`, as [`ConvertTo8BitHashReader::read64`].
    /// Returns `None` if `ptr` has fewer than 16 bytes. The C++ overload takes
    /// a raw pointer, and the caller promises 16 readable bytes.
    pub fn read64_from_slice(ptr: &[u8]) -> Option<u64> {
        let bytes: &[u8; 16] = ptr.get(..16)?.try_into().ok()?;
        Some(Self::read64(bytes))
    }

    /// Reads the 8 bytes as four 16-bit Latin-1 units, and returns them packed
    /// into the low four bytes. The C++ `Read32(base::span<const uint8_t, 8>)`.
    pub fn read32(bytes: &[u8; 8]) -> u64 {
        let mut result = 0u64;
        for i in 0..4 {
            let unit = u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]);
            debug_assert!(unit <= 0xff);
            result |= u64::from(unit as u8) << (8 * i);
        }
        result
    }

    /// Reads the first 8 bytes of `ptr`, as [`ConvertTo8BitHashReader::read32`].
    /// Returns `None` if `ptr` has fewer than 8 bytes.
    pub fn read32_from_slice(ptr: &[u8]) -> Option<u64> {
        let bytes: &[u8; 8] = ptr.get(..8)?.try_into().ok()?;
        Some(Self::read32(bytes))
    }

    /// The C++ `ReadSmall(const uint8_t* ptr, size_t k)`. `units` holds the
    /// 16-bit units that `ptr` points to. The result is the first unit in the
    /// top byte, the middle unit `units[k >> 1]` in bits 32 to 39, and the last
    /// unit `units[k - 1]` in the low byte.
    ///
    /// Returns `None` if `k` is zero or `units` has fewer than `k` units. The
    /// C++ reads past the end in that case.
    pub fn read_small(units: &[u16], k: usize) -> Option<u64> {
        if k == 0 {
            return None;
        }
        let first = *units.first()?;
        let middle = *units.get(k >> 1)?;
        let last = *units.get(k - 1)?;
        debug_assert!(first <= 0xff && middle <= 0xff && last <= 0xff);
        Some(
            (u64::from(first as u8) << 56)
                | (u64::from(middle as u8) << 32)
                | u64::from(last as u8),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants() {
        assert_eq!(ConvertTo8BitHashReader::COMPRESSION_FACTOR, 2);
        assert_eq!(ConvertTo8BitHashReader::EXPANSION_FACTOR, 1);
    }

    #[test]
    fn read64_packs_units_in_order() {
        // Units 0x01, 0x03, ..., 0x0F: the bytes are the odd numbers.
        let bytes: [u8; 16] = [1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0, 8, 0];
        assert_eq!(
            ConvertTo8BitHashReader::read64(&bytes),
            0x0807_0605_0403_0201
        );
        assert_eq!(
            ConvertTo8BitHashReader::read64_from_slice(&bytes),
            Some(0x0807_0605_0403_0201)
        );
        assert_eq!(
            ConvertTo8BitHashReader::read64_from_slice(&bytes[..15]),
            None
        );
    }

    #[test]
    fn read32_packs_four_units() {
        let bytes: [u8; 8] = [0x10, 0, 0x20, 0, 0x30, 0, 0x40, 0];
        assert_eq!(ConvertTo8BitHashReader::read32(&bytes), 0x4030_2010);
        assert_eq!(
            ConvertTo8BitHashReader::read32_from_slice(&bytes[..8]),
            Some(0x4030_2010)
        );
        assert_eq!(
            ConvertTo8BitHashReader::read32_from_slice(&bytes[..7]),
            None
        );
    }

    #[test]
    fn read_small_uses_first_middle_and_last_unit() {
        let units = [0x41u16, 0x42, 0x43, 0x44];
        assert_eq!(
            ConvertTo8BitHashReader::read_small(&units, 4),
            Some(0x4100_0043_0000_0044)
        );
        assert_eq!(
            ConvertTo8BitHashReader::read_small(&units, 1),
            Some(0x4100_0041_0000_0041)
        );
        assert_eq!(ConvertTo8BitHashReader::read_small(&units, 0), None);
        assert_eq!(ConvertTo8BitHashReader::read_small(&units, 5), None);
    }
}
