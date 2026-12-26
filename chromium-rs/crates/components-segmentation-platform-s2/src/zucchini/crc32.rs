// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/crc32.{h,cc}`: a minimal CRC-32.

const CRC32_POLY: u32 = 0xEDB8_8320;

/// `MakeCrc32Table`: the table of CRC-32 values of the 256 bytes.
const fn make_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut r = i as u32;
        let mut j = 0;
        while j < 8 {
            // C++: `r = (r >> 1) ^ (kCrc32Poly & ~((r & 1) - 1))`. The mask is
            // the polynomial when the low bit is set, and zero otherwise.
            let mask = if r & 1 == 1 { CRC32_POLY } else { 0 };
            r = (r >> 1) ^ mask;
            j += 1;
        }
        table[i] = r;
        i += 1;
    }
    table
}

const CRC32_TABLE: [u32; 256] = make_crc32_table();

/// `CalculateCrc32`: the CRC-32 of `data`. An empty slice gives zero.
pub fn calculate_crc32(data: &[u8]) -> u32 {
    let mut ret: u32 = 0xFFFF_FFFF;
    for &byte in data {
        // The index is always below 256, because it is masked.
        let index = usize::try_from((ret ^ u32::from(byte)) & 0xFF).unwrap_or(0);
        ret = CRC32_TABLE.get(index).copied().unwrap_or(0) ^ (ret >> 8);
    }
    ret ^ 0xFFFF_FFFF
}

#[cfg(test)]
mod tests {
    use super::*;

    const BYTES: [u8; 10] = [0x10, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE, 0x10, 0x00];

    #[test]
    fn all() {
        // Results can be verified with any CRC-32 calculator found online.
        let data: &[u8] = &BYTES;
        // Empty region.
        assert_eq!(0x0000_0000, calculate_crc32(data.get(..0).unwrap_or(&[])));
        // Single byte.
        assert_eq!(0xCFB5_FFE9, calculate_crc32(data.get(..1).unwrap_or(&[])));
        // Same byte (0x10) appearing at different location.
        assert_eq!(0xCFB5_FFE9, calculate_crc32(data.get(8..9).unwrap_or(&[])));
        // Single byte of 0.
        assert_eq!(0xD202_EF8D, calculate_crc32(data.get(9..).unwrap_or(&[])));
        // Whole region.
        assert_eq!(0xA86F_D7D6, calculate_crc32(data));
        // Whole region excluding 0 at end.
        assert_eq!(0x0762_F38B, calculate_crc32(data.get(..9).unwrap_or(&[])));
    }
}
