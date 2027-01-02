// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gwp_asan/common/extreme_lightweight_detector_util.h`.
//!
//! The C++ writes to raw memory. Here `zap()` writes into a caller-supplied
//! byte slice, and the words are written in native byte order, as the C++
//! `uint64_t` stores are.

/// `gwp_asan::internal::ExtremeLightweightDetectorUtil`.
pub struct ExtremeLightweightDetectorUtil;

const MARKER: u64 = 0xEBAF_0000_0000_0000;
const MARKER_MASK: u64 = 0xFFFF_0000_0000_0000;
const OFFSET: u64 = 0x8000;
const REMAINDER_ZAP_VALUE: u8 = 0xED;

impl ExtremeLightweightDetectorUtil {
    /// Returns true if `candidate_address` carries the marker of a crash.
    pub fn is_elud_crash(candidate_address: u64) -> bool {
        (candidate_address & MARKER_MASK) == MARKER
    }

    /// Fills the first `usable_size` bytes of `buffer` with the zap pattern:
    /// whole native-endian `u64` words that encode the sizes, then a byte
    /// pattern for the remainder.
    ///
    /// Sizes above `0xFFFF` are recorded as 0. A non-zero `alignment` sets the
    /// lowest bit of the recorded usable size.
    ///
    /// # Panics
    ///
    /// Panics if `usable_size` is larger than `buffer.len()`.
    pub fn zap(buffer: &mut [u8], object_size: usize, usable_size: usize, alignment: usize) {
        assert!(usable_size <= buffer.len());
        let mut usable_size_metadata = u64::try_from(usable_size).unwrap_or(u64::MAX);
        if usable_size > 0xFFFF {
            usable_size_metadata = 0;
        }
        if alignment != 0 {
            usable_size_metadata |= 1;
        }
        let mut object_size_metadata = u64::try_from(object_size).unwrap_or(u64::MAX);
        if object_size > 0xFFFF {
            object_size_metadata = 0;
        }
        let zap_value = MARKER
            | ((!usable_size_metadata & 0xFFFF) << 32)
            | ((!object_size_metadata & 0xFFFF) << 16)
            | OFFSET;
        let word_bytes = zap_value.to_ne_bytes();
        let count = usable_size / word_bytes.len();
        let words_end = count * word_bytes.len();
        for chunk in buffer[..words_end].chunks_exact_mut(word_bytes.len()) {
            chunk.copy_from_slice(&word_bytes);
        }
        buffer[words_end..usable_size].fill(REMAINDER_ZAP_VALUE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_elud_crash_checks_the_marker_in_the_top_bits() {
        assert!(ExtremeLightweightDetectorUtil::is_elud_crash(
            0xEBAF_0000_0000_0000
        ));
        assert!(ExtremeLightweightDetectorUtil::is_elud_crash(
            0xEBAF_1234_5678_9ABC
        ));
        assert!(!ExtremeLightweightDetectorUtil::is_elud_crash(
            0xEBAE_0000_0000_0000
        ));
        assert!(!ExtremeLightweightDetectorUtil::is_elud_crash(0));
    }

    #[test]
    fn zap_writes_metadata_words_and_remainder() {
        // usable 20: two words and a 4-byte remainder. object 16 and no alignment.
        // ~20 & 0xFFFF = 0xFFEB, ~16 & 0xFFFF = 0xFFEF.
        let mut buffer = [0u8; 20];
        ExtremeLightweightDetectorUtil::zap(&mut buffer, 16, 20, 0);
        let word = 0xEBAF_FFEB_FFEF_8000u64.to_ne_bytes();
        assert_eq!(&buffer[..8], &word);
        assert_eq!(&buffer[8..16], &word);
        assert_eq!(&buffer[16..20], &[0xED; 4]);
    }

    #[test]
    fn zap_records_zero_for_oversized_sizes_and_sets_alignment_bit() {
        // usable 0x10000 does not fit in 16 bits, so it is recorded as 0. The
        // alignment sets bit 0 of the recorded usable size: the buffer is
        // usable_size long, so this test uses an object size over 0xFFFF too.
        let mut buffer = vec![0u8; 0x10000];
        ExtremeLightweightDetectorUtil::zap(&mut buffer, 0x1_0000, 0x10000, 8);
        // Usable metadata: 0 | 1 = 1, inverted and masked: 0xFFFE. Object: 0,
        // inverted and masked: 0xFFFF.
        let word = 0xEBAF_FFFE_FFFF_8000u64.to_ne_bytes();
        assert_eq!(&buffer[..8], &word);
    }

    #[test]
    fn zap_with_zero_usable_size_writes_nothing() {
        let mut buffer = [0xAAu8; 4];
        ExtremeLightweightDetectorUtil::zap(&mut buffer, 0, 0, 0);
        assert_eq!(buffer, [0xAA; 4]);
    }
}
