// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/evdev/event_device_util.h`: bit helpers for the evdev
//! capability bitmaps, which hold `unsigned long` words or `uint64_t` words.
//!
//! The C++ helpers index a `base::span`, which CHECKs the bounds. Here the
//! index is checked with `assert!`, so a bad bit panics with the same effect.

use std::ffi::c_ulong;

/// `EVDEV_LONG_BITS`: the number of bits in an `unsigned long`.
pub const EVDEV_LONG_BITS: usize = 8 * std::mem::size_of::<c_ulong>();

/// `EVDEV_INT64_BITS`: the number of bits in a `uint64_t`.
pub const EVDEV_INT64_BITS: usize = 8 * std::mem::size_of::<u64>();

/// `EVDEV_BITS_TO_LONGS(x)`: the number of `unsigned long` words for `x` bits.
pub fn evdev_bits_to_longs(x: usize) -> usize {
    x.div_ceil(EVDEV_LONG_BITS)
}

/// `EVDEV_BITS_TO_INT64(x)`: the number of `uint64_t` words for `x` bits.
pub fn evdev_bits_to_int64(x: usize) -> usize {
    x.div_ceil(EVDEV_INT64_BITS)
}

/// Splits `bit` into a word index and a bit index within the word.
///
/// # Panics
///
/// Panics if `bit` is negative, which the C++ index computation does not allow.
fn split_bit(bit: i32, bits_per_word: usize) -> (usize, u32) {
    let bit = usize::try_from(bit).unwrap_or_else(|_| panic!("negative bit {bit}"));
    (bit / bits_per_word, (bit % bits_per_word) as u32)
}

/// `EvdevBitIsSet`: true if `bit` is set in `data`.
///
/// # Panics
///
/// Panics if `bit` is negative or its word is outside `data`.
pub fn evdev_bit_is_set(data: &[c_ulong], bit: i32) -> bool {
    let (word, shift) = split_bit(bit, EVDEV_LONG_BITS);
    let value = data
        .get(word)
        .unwrap_or_else(|| panic!("bit {bit} is outside the bitmap"));
    value & (1 << shift) != 0
}

/// `EvdevBitUint64IsSet`: true if `bit` is set in `data`.
///
/// # Panics
///
/// Panics if `bit` is negative or its word is outside `data`.
pub fn evdev_bit_uint64_is_set(data: &[u64], bit: i32) -> bool {
    let (word, shift) = split_bit(bit, EVDEV_INT64_BITS);
    let value = data
        .get(word)
        .unwrap_or_else(|| panic!("bit {bit} is outside the bitmap"));
    value & (1u64 << shift) != 0
}

/// `EvdevSetBit`: sets `bit` in `data`.
///
/// # Panics
///
/// Panics if `bit` is negative or its word is outside `data`.
pub fn evdev_set_bit(data: &mut [c_ulong], bit: i32) {
    let (word, shift) = split_bit(bit, EVDEV_LONG_BITS);
    let value = data
        .get_mut(word)
        .unwrap_or_else(|| panic!("bit {bit} is outside the bitmap"));
    *value |= 1 << shift;
}

/// `EvdevSetUint64Bit`: sets `bit` in `data`.
///
/// # Panics
///
/// Panics if `bit` is negative or its word is outside `data`.
pub fn evdev_set_uint64_bit(data: &mut [u64], bit: i32) {
    let (word, shift) = split_bit(bit, EVDEV_INT64_BITS);
    let value = data
        .get_mut(word)
        .unwrap_or_else(|| panic!("bit {bit} is outside the bitmap"));
    *value |= 1u64 << shift;
}

/// `EvdevClearBit`: clears `bit` in `data`.
///
/// # Panics
///
/// Panics if `bit` is negative or its word is outside `data`.
pub fn evdev_clear_bit(data: &mut [c_ulong], bit: i32) {
    let (word, shift) = split_bit(bit, EVDEV_LONG_BITS);
    let value = data
        .get_mut(word)
        .unwrap_or_else(|| panic!("bit {bit} is outside the bitmap"));
    *value &= !(1 << shift);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_to_words() {
        assert_eq!(evdev_bits_to_longs(0), 0);
        assert_eq!(evdev_bits_to_longs(1), 1);
        assert_eq!(evdev_bits_to_longs(EVDEV_LONG_BITS), 1);
        assert_eq!(evdev_bits_to_longs(EVDEV_LONG_BITS + 1), 2);
        assert_eq!(evdev_bits_to_int64(EVDEV_INT64_BITS + 1), 2);
    }

    #[test]
    fn set_test_and_clear_long_bits() {
        let mut data = [0 as c_ulong; 2];
        evdev_set_bit(&mut data, 0);
        evdev_set_bit(&mut data, EVDEV_LONG_BITS as i32 + 3);
        assert!(evdev_bit_is_set(&data, 0));
        assert!(evdev_bit_is_set(&data, EVDEV_LONG_BITS as i32 + 3));
        assert!(!evdev_bit_is_set(&data, 1));
        evdev_clear_bit(&mut data, 0);
        assert!(!evdev_bit_is_set(&data, 0));
    }

    #[test]
    fn set_test_uint64_bits() {
        let mut data = [0u64; 2];
        evdev_set_uint64_bit(&mut data, 63);
        evdev_set_uint64_bit(&mut data, 64);
        assert_eq!(data, [1u64 << 63, 1]);
        assert!(evdev_bit_uint64_is_set(&data, 63));
        assert!(evdev_bit_uint64_is_set(&data, 64));
        assert!(!evdev_bit_uint64_is_set(&data, 62));
    }

    #[test]
    #[should_panic]
    fn bit_outside_bitmap_panics() {
        let data = [0 as c_ulong; 1];
        evdev_bit_is_set(&data, EVDEV_LONG_BITS as i32);
    }
}
