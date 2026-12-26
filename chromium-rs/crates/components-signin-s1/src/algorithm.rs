// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/algorithm.h`.
//!
//! The C++ templates over integer types are functions over the [`BitInt`] trait.
//! Each function computes with the bits of its argument, as C++ does: a value is
//! read as its low bits, and its result is truncated to the width of the type.

use std::collections::VecDeque;
use std::fmt::Debug;

/// An integer type of a fixed width, such as `u32` or `i8`.
pub trait BitInt: Copy + Eq + Ord + Debug {
    /// The width in bits.
    const BITS: u32;
    /// The signed type of the same width.
    type Signed: BitInt;
    /// The unsigned type of the same width.
    type Unsigned: BitInt;

    /// The bits of the value, sign-extended to 64 bits. The low bits are the
    /// same as the C++ value's.
    fn raw(self) -> u64;

    /// The value whose low `BITS` bits are the low bits of `raw`.
    fn from_raw(raw: u64) -> Self;
}

/// An unsigned integer type. The C++ templates require it with a `static_assert`.
pub trait UnsignedInt: BitInt {}

macro_rules! impl_unsigned_bit_int {
    ($($u:ty => $s:ty),* $(,)?) => {
        $(
            impl BitInt for $u {
                const BITS: u32 = <$u>::BITS;
                type Signed = $s;
                type Unsigned = $u;

                fn raw(self) -> u64 {
                    self as u64
                }

                fn from_raw(raw: u64) -> Self {
                    raw as $u
                }
            }

            impl UnsignedInt for $u {}
        )*
    };
}

macro_rules! impl_signed_bit_int {
    ($($s:ty => $u:ty),* $(,)?) => {
        $(
            impl BitInt for $s {
                const BITS: u32 = <$s>::BITS;
                type Signed = $s;
                type Unsigned = $u;

                fn raw(self) -> u64 {
                    self as i64 as u64
                }

                fn from_raw(raw: u64) -> Self {
                    raw as $s
                }
            }
        )*
    };
}

impl_unsigned_bit_int!(u8 => i8, u16 => i16, u32 => i32, u64 => i64, usize => isize);
impl_signed_bit_int!(i8 => u8, i16 => u16, i32 => u32, i64 => u64, isize => usize);

/// Returns whether `[begin, begin + size)` lies inside `[0, bound)`.
pub fn range_is_bounded<T: UnsignedInt>(begin: T, size: T, bound: usize) -> bool {
    let (begin, size, bound) = (begin.raw(), size.raw(), bound as u64);
    begin < bound && size <= bound - begin
}

/// Returns whether `value` is in `[begin, begin + size)`.
pub fn range_covers<T: UnsignedInt>(begin: T, size: T, value: T) -> bool {
    let (begin, size, value) = (begin.raw(), size.raw(), value.raw());
    begin <= value && value - begin < size
}

/// Returns `value` limited to `[lo, hi]`.
pub fn inclusive_clamp<T: UnsignedInt>(value: T, lo: T, hi: T) -> T {
    debug_assert!(lo <= hi);
    if value <= lo {
        lo
    } else if value >= hi {
        hi
    } else {
        value
    }
}

/// Truncates `v` to the width of `T`.
fn truncate<T: BitInt>(v: u64) -> u64 {
    T::from_raw(v).raw()
}

/// Returns the smallest multiple of `m` that is at least `x`.
///
/// Sums are computed in `T` as C++ does: narrow types are promoted to `int`, so
/// their sum is exact, and wider types wrap.
///
/// # Panics
///
/// Panics if `m` is 0.
pub fn align_ceil<T: UnsignedInt>(x: T, m: T) -> T {
    let (x, m) = (x.raw(), m.raw());
    let sum = if T::BITS < 32 {
        x + m - 1
    } else {
        truncate::<T>(x.wrapping_add(m).wrapping_sub(1))
    };
    let quotient = truncate::<T>(sum / m);
    T::from_raw(quotient.wrapping_mul(m))
}

/// Returns how much `pos` must grow to be a multiple of 2.
pub fn increment_for_align_ceil2<T: BitInt>(pos: T) -> i32 {
    (pos.raw() & 1) as i32
}

/// Returns how much `pos` must grow to be a multiple of 4.
pub fn increment_for_align_ceil4<T: BitInt>(pos: T) -> i32 {
    (pos.raw().wrapping_neg() & 3) as i32
}

/// Sorts `container` and removes the duplicates.
pub fn sort_and_uniquify<T: Ord>(container: &mut VecDeque<T>) {
    let mut items: Vec<T> = container.drain(..).collect();
    items.sort();
    items.dedup();
    *container = VecDeque::from(items);
    container.shrink_to_fit();
}

/// Returns bit `POS` of `v`, as 0 or 1.
pub fn get_bit<const POS: u32, T: BitInt>(v: T) -> T {
    T::from_raw((v.raw() >> POS) & 1)
}

/// Returns bits `LO` to `HI` of `v`, sign-extended from bit `HI`.
pub fn get_signed_bits<const LO: u32, const HI: u32, T: BitInt>(v: T) -> <T as BitInt>::Signed {
    let value = ((v.raw() << (63 - HI)) as i64) >> (63 - HI + LO);
    <T::Signed as BitInt>::from_raw(value as u64)
}

/// Returns bits `LO` to `HI` of `v`, with zeros above.
pub fn get_unsigned_bits<const LO: u32, const HI: u32, T: BitInt>(v: T) -> <T as BitInt>::Unsigned {
    let value = (v.raw() << (63 - HI)) >> (63 - HI + LO);
    <T::Unsigned as BitInt>::from_raw(value)
}

/// Sign-extends `v` from bit `pos`. This is `SignExtend(int pos, T v)`.
pub fn sign_extend<T: BitInt>(pos: u32, v: T) -> T {
    let shift = 63 - pos;
    T::from_raw((((v.raw() << shift) as i64) >> shift) as u64)
}

/// Sign-extends `v` from bit `POS`. This is `SignExtend<int pos, T>(T v)`.
pub fn sign_extend_fixed<const POS: u32, T: BitInt>(v: T) -> T {
    sign_extend(POS, v)
}

/// Returns whether `v` fits in `digs` signed digits (bits).
///
/// # Panics
///
/// Panics if `digs` is 0.
pub fn signed_fit<T: BitInt>(digs: u32, v: T) -> bool {
    sign_extend(digs - 1, v) == v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a byte as an `i8`, for the constants of the tests.
    fn signed8(v: u8) -> i8 {
        v as i8
    }

    /// Reads a 16-bit value as an `i32` that holds an `i16`.
    fn signed16(v: u16) -> i32 {
        (v as i16) as i32
    }

    #[test]
    fn range_is_bounded_test() {
        // Basic tests.
        assert!(range_is_bounded::<u8>(0, 0, 10));
        assert!(range_is_bounded::<u8>(0, 10, 10));
        assert!(range_is_bounded::<u8>(1, 9, 10));
        assert!(!range_is_bounded::<u8>(1, 10, 10));
        assert!(range_is_bounded::<u8>(8, 1, 10));
        assert!(range_is_bounded::<u8>(8, 2, 10));
        assert!(range_is_bounded::<u8>(9, 0, 10));
        assert!(!range_is_bounded::<u8>(10, 0, 10)); // !
        assert!(!range_is_bounded::<u8>(100, 0, 10));
        assert!(!range_is_bounded::<u8>(100, 1, 10));
        // Test at boundary of overflow.
        assert!(range_is_bounded::<u8>(42, 137, 255));
        assert!(range_is_bounded::<u8>(0, 255, 255));
        assert!(range_is_bounded::<u8>(1, 254, 255));
        assert!(!range_is_bounded::<u8>(1, 255, 255));
        assert!(range_is_bounded::<u8>(254, 0, 255));
        assert!(range_is_bounded::<u8>(254, 1, 255));
        assert!(!range_is_bounded::<u8>(255, 0, 255));
        assert!(!range_is_bounded::<u8>(255, 3, 255));
        // Test with uint32_t.
        assert!(range_is_bounded::<u32>(0, 0x1000, 0x2000));
        assert!(range_is_bounded::<u32>(0x0FFF, 0x1000, 0x2000));
        assert!(range_is_bounded::<u32>(0x1000, 0x1000, 0x2000));
        assert!(!range_is_bounded::<u32>(0x1000, 0x1001, 0x2000));
        assert!(range_is_bounded::<u32>(0x1FFF, 1, 0x2000));
        assert!(!range_is_bounded::<u32>(0x2000, 0, 0x2000)); // !
        assert!(!range_is_bounded::<u32>(0x3000, 0, 0x2000));
        assert!(!range_is_bounded::<u32>(0x3000, 1, 0x2000));
        assert!(range_is_bounded::<u32>(0, 0xFFFF_FFFE, 0xFFFF_FFFF));
        assert!(range_is_bounded::<u32>(0, 0xFFFF_FFFF, 0xFFFF_FFFF));
        assert!(range_is_bounded::<u32>(1, 0xFFFF_FFFE, 0xFFFF_FFFF));
        assert!(!range_is_bounded::<u32>(1, 0xFFFF_FFFF, 0xFFFF_FFFF));
        assert!(range_is_bounded::<u32>(
            0x8000_0000,
            0x7FFF_FFFF,
            0xFFFF_FFFF
        ));
        assert!(!range_is_bounded::<u32>(
            0x8000_0000,
            0x8000_0000,
            0xFFFF_FFFF
        ));
        assert!(range_is_bounded::<u32>(0xFFFF_FFFE, 1, 0xFFFF_FFFF));
        assert!(!range_is_bounded::<u32>(0xFFFF_FFFF, 0, 0xFFFF_FFFF)); // !
        assert!(!range_is_bounded::<u32>(
            0xFFFF_FFFF,
            0xFFFF_FFFF,
            0xFFFF_FFFF
        ));
    }

    #[test]
    fn range_covers_test() {
        // Basic tests.
        assert!(range_covers::<u8>(0, 10, 0));
        assert!(range_covers::<u8>(0, 10, 5));
        assert!(range_covers::<u8>(0, 10, 9));
        assert!(!range_covers::<u8>(0, 10, 10));
        assert!(!range_covers::<u8>(0, 10, 100));
        assert!(!range_covers::<u8>(0, 10, 255));
        assert!(!range_covers::<u8>(42, 137, 0));
        assert!(!range_covers::<u8>(42, 137, 41));
        assert!(range_covers::<u8>(42, 137, 42));
        assert!(range_covers::<u8>(42, 137, 100));
        assert!(range_covers::<u8>(42, 137, 178));
        assert!(!range_covers::<u8>(42, 137, 179));
        assert!(!range_covers::<u8>(42, 137, 255));
        // 0-size ranges.
        assert!(!range_covers::<u8>(42, 0, 41));
        assert!(!range_covers::<u8>(42, 0, 42));
        assert!(!range_covers::<u8>(42, 0, 43));
        // Test at boundary of overflow.
        assert!(range_covers::<u8>(254, 1, 254));
        assert!(!range_covers::<u8>(254, 1, 255));
        assert!(!range_covers::<u8>(255, 0, 255));
        assert!(range_covers::<u8>(255, 1, 255));
        assert!(!range_covers::<u8>(255, 5, 0));
        // Test with unit32_t.
        assert!(!range_covers::<u32>(1234567, 7654321, 0));
        assert!(!range_covers::<u32>(1234567, 7654321, 1234566));
        assert!(range_covers::<u32>(1234567, 7654321, 1234567));
        assert!(range_covers::<u32>(1234567, 7654321, 4444444));
        assert!(range_covers::<u32>(1234567, 7654321, 8888887));
        assert!(!range_covers::<u32>(1234567, 7654321, 8888888));
        assert!(!range_covers::<u32>(1234567, 7654321, 0x8000_0000));
        assert!(!range_covers::<u32>(1234567, 7654321, 0xFFFF_FFFF));
        assert!(!range_covers::<u32>(0xFFFF_FFFF, 0, 0xFFFF_FFFF));
        assert!(range_covers::<u32>(0xFFFF_FFFF, 1, 0xFFFF_FFFF));
        assert!(!range_covers::<u32>(0xFFFF_FFFF, 2, 0));
    }

    #[test]
    fn inclusive_clamp_test() {
        assert_eq!(1, inclusive_clamp::<u32>(0, 1, 9));
        assert_eq!(1, inclusive_clamp::<u32>(1, 1, 9));
        assert_eq!(5, inclusive_clamp::<u32>(5, 1, 9));
        assert_eq!(8, inclusive_clamp::<u32>(8, 1, 9));
        assert_eq!(9, inclusive_clamp::<u32>(9, 1, 9));
        assert_eq!(9, inclusive_clamp::<u32>(10, 1, 9));
        assert_eq!(9, inclusive_clamp::<u32>(0xFFFF_FFFF, 1, 9));
        assert_eq!(42, inclusive_clamp::<u32>(0, 42, 42));
        assert_eq!(42, inclusive_clamp::<u32>(41, 42, 42));
        assert_eq!(42, inclusive_clamp::<u32>(42, 42, 42));
        assert_eq!(42, inclusive_clamp::<u32>(43, 42, 42));
        assert_eq!(0, inclusive_clamp::<u32>(0, 0, 0));
        assert_eq!(
            0xFFFF_FFFF,
            inclusive_clamp::<u32>(0xFFFF_FFFF, 0xFFFF_FFFF, 0xFFFF_FFFF)
        );
    }

    #[test]
    fn align_ceil_test() {
        assert_eq!(0, align_ceil::<u32>(0, 2));
        assert_eq!(2, align_ceil::<u32>(1, 2));
        assert_eq!(2, align_ceil::<u32>(2, 2));
        assert_eq!(4, align_ceil::<u32>(3, 2));
        assert_eq!(4, align_ceil::<u32>(4, 2));
        assert_eq!(11, align_ceil::<u32>(10, 11));
        assert_eq!(11, align_ceil::<u32>(11, 11));
        assert_eq!(22, align_ceil::<u32>(12, 11));
        assert_eq!(22, align_ceil::<u32>(21, 11));
        assert_eq!(22, align_ceil::<u32>(22, 11));
        assert_eq!(33, align_ceil::<u32>(23, 11));
    }

    #[test]
    fn increment_for_align_ceil_test() {
        let test_cases2: [(i32, i32); 18] = [
            (0, 0),
            (1, 1),
            (0, 2),
            (1, 3),
            (0, 4),
            (1, 5),
            (1, 97),
            (0, 98),
            (1, 99),
            (0, 100),
            (1, -1),
            (0, -2),
            (1, -101),
            (0, -100),
            (1, -99),
            (0, -98),
            (1, -97),
            (0, -96),
        ];
        for (exp, pos) in test_cases2 {
            assert_eq!(exp, increment_for_align_ceil2(pos));
            if pos >= 0 {
                assert_eq!(exp, increment_for_align_ceil2(pos as u32));
            }
        }
        let test_cases4: [(i32, i32); 18] = [
            (0, 0),
            (3, 1),
            (2, 2),
            (1, 3),
            (0, 4),
            (3, 5),
            (3, 97),
            (2, 98),
            (1, 99),
            (0, 100),
            (1, -1),
            (2, -2),
            (1, -101),
            (0, -100),
            (3, -99),
            (2, -98),
            (1, -97),
            (0, -96),
        ];
        for (exp, pos) in test_cases4 {
            assert_eq!(exp, increment_for_align_ceil4(pos));
            if pos >= 0 {
                assert_eq!(exp, increment_for_align_ceil4(pos as u32));
            }
        }
    }

    #[test]
    fn get_bit_test() {
        // 0xC5 = 0b1100'0101.
        const VAL: u8 = 0xC5;
        assert_eq!(1, get_bit::<0, u8>(VAL));
        assert_eq!(0, get_bit::<1, i8>(signed8(VAL)));
        assert_eq!(1, get_bit::<2, u8>(VAL));
        assert_eq!(0, get_bit::<3, i8>(signed8(VAL)));
        assert_eq!(0, get_bit::<4, u8>(VAL));
        assert_eq!(0, get_bit::<5, i8>(signed8(VAL)));
        assert_eq!(1, get_bit::<6, u8>(VAL));
        assert_eq!(1, get_bit::<7, i8>(signed8(VAL)));
        assert_eq!(1, get_bit::<3, i16>(0x0008));
        assert_eq!(0, get_bit::<14, u16>(0xB000));
        assert_eq!(1, get_bit::<15, u16>(0xB000));
        assert_eq!(1, get_bit::<0, u32>(0xFFFF_FFFF));
        assert_eq!(1, get_bit::<31, i32>(0xFFFF_FFFFu32 as i32));
        assert_eq!(0, get_bit::<0, u32>(0xFF00_A596));
        assert_eq!(1, get_bit::<1, i32>(0xFF00_A596u32 as i32));
        assert_eq!(1, get_bit::<4, u32>(0xFF00_A596));
        assert_eq!(1, get_bit::<7, i32>(0xFF00_A596u32 as i32));
        assert_eq!(0, get_bit::<9, u32>(0xFF00_A596));
        assert_eq!(0, get_bit::<16, i32>(0xFF00_A596u32 as i32));
        assert_eq!(1, get_bit::<24, u32>(0xFF00_A596));
        assert_eq!(1, get_bit::<31, i32>(0xFF00_A596u32 as i32));
        assert_eq!(0, get_bit::<62, u64>(0xB000_0000_0000_0000));
        assert_eq!(1, get_bit::<63, i64>(0xB000_0000_0000_0000u64 as i64));
    }

    #[test]
    fn get_bits_test() {
        // Zero-extended: Basic cases for various values.
        let test_cases: [u32; 8] = [0, 1, 2, 7, 137, 0x10000, 0x6996_9669, 0xFFFF_FFFF];
        for v in test_cases {
            assert_eq!(v & 0xFF, get_unsigned_bits::<0, 7, u32>(v));
            assert_eq!((v >> 8) & 0xFF, get_unsigned_bits::<8, 15, u32>(v));
            assert_eq!((v >> 16) & 0xFF, get_unsigned_bits::<16, 23, u32>(v));
            assert_eq!((v >> 24) & 0xFF, get_unsigned_bits::<24, 31, u32>(v));
            assert_eq!(v & 0xFFFF, get_unsigned_bits::<0, 15, u32>(v));
            assert_eq!((v >> 1) & 0x3FFF_FFFF, get_unsigned_bits::<1, 30, u32>(v));
            assert_eq!((v >> 2) & 0x0FFF_FFFF, get_unsigned_bits::<2, 29, u32>(v));
            assert_eq!(v, get_unsigned_bits::<0, 31, u32>(v));
        }
        // Zero-extended: Reading off various nibbles.
        assert_eq!(0x4, get_unsigned_bits::<20, 23, u32>(0x0043_2100));
        assert_eq!(0x43, get_unsigned_bits::<16, 23, u32>(0x0043_2100));
        assert_eq!(0x432, get_unsigned_bits::<12, 23, u32>(0x0043_2100));
        assert_eq!(0x4321, get_unsigned_bits::<8, 23, u32>(0x0043_2100));
        assert_eq!(0x321, get_unsigned_bits::<8, 19, u32>(0x0043_2100));
        assert_eq!(0x21, get_unsigned_bits::<8, 15, u32>(0x0043_2100));
        assert_eq!(0x1, get_unsigned_bits::<8, 11, u32>(0x0043_2100));
        // Sign-extended: 0x3CA5 = 0b0011'1100'1010'0101.
        assert_eq!(
            signed16(0xFFFF),
            get_signed_bits::<0, 0, u32>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0x0001),
            get_signed_bits::<0, 1, u16>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0xFFFD),
            get_signed_bits::<0, 2, u32>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0x0005),
            get_signed_bits::<0, 4, u16>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0xFFA5),
            get_signed_bits::<0, 7, u32>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0xFCA5),
            get_signed_bits::<0, 11, u16>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0x0005),
            get_signed_bits::<0, 3, u32>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0xFFFA),
            get_signed_bits::<4, 7, u16>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0xFFFC),
            get_signed_bits::<8, 11, u32>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0x0003),
            get_signed_bits::<12, 15, u16>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0x0000),
            get_signed_bits::<4, 4, u32>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0xFFFF),
            get_signed_bits::<5, 5, u16>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0x0002),
            get_signed_bits::<4, 6, u32>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0x1E52),
            get_signed_bits::<1, 14, u16>(0x3CA5) as i32
        );
        assert_eq!(
            signed16(0xFF29),
            get_signed_bits::<2, 13, u32>(0x3CA5) as i32
        );
        assert_eq!(0x0000_1E52, get_signed_bits::<1, 14, u16>(0x3CA5) as i32);
        assert_eq!(0xFFFF_FF29u32 as i32, get_signed_bits::<2, 13, u32>(0x3CA5));
        // 64-bits: Extract from middle 0x66 = 0b0110'0110.
        assert_eq!(
            0x9u64,
            get_unsigned_bits::<30, 33, i64>(0x2222_2226_6111_1111)
        );
        assert_eq!(
            0xFFFF_FFFF_FFFF_FFF9u64 as i64,
            get_signed_bits::<30, 33, u64>(0x2222_2226_6111_1111)
        );
    }

    #[test]
    fn sign_extend_test() {
        // 0x6A = 0b0110'1010.
        assert_eq!(0x00, sign_extend::<u8>(0, 0x6A));
        assert_eq!(signed8(0xFE), sign_extend::<i8>(1, signed8(0x6A)));
        assert_eq!(0x02, sign_extend::<u8>(2, 0x6A));
        assert_eq!(signed8(0xFA), sign_extend::<i8>(3, signed8(0x6A)));
        assert_eq!(0x0A, sign_extend::<u8>(4, 0x6A));
        assert_eq!(signed8(0xEA), sign_extend::<i8>(5, signed8(0x6A)));
        assert_eq!(0xEA, sign_extend::<u8>(6, 0x6A));
        assert_eq!(signed8(0x6A), sign_extend::<i8>(7, signed8(0x6A)));
        assert_eq!(signed16(0xFFFA) as i16, sign_extend::<i16>(3, 0x6A));
        assert_eq!(0x000A, sign_extend::<u16>(4, 0x6A));
        assert_eq!(0xFFFF_8000u32 as i32, sign_extend::<i32>(15, 0x0000_8000));
        assert_eq!(0x0000_8000, sign_extend::<u32>(16, 0x0000_8000));
        assert_eq!(0xFFFF_FC00u32 as i32, sign_extend::<i32>(10, 0x0000_0400));
        assert_eq!(0xFFFF_FFFF, sign_extend::<u32>(31, 0xFFFF_FFFF));
        assert_eq!(
            0xFFFF_FFFF_FFFF_FE6Au64 as i64,
            sign_extend::<i64>(9, 0x0000_0000_0000_026A)
        );
        assert_eq!(
            0x0000_0000_0000_016A,
            sign_extend::<i64>(9, 0xFFFF_FFFF_FFFF_FD6Au64 as i64)
        );
        assert_eq!(
            0xFFFF_FFFF_FFFF_FE6A,
            sign_extend::<u64>(9, 0x0000_0000_0000_026A)
        );
        assert_eq!(
            0x0000_0000_0000_016A,
            sign_extend::<u64>(9, 0xFFFF_FFFF_FFFF_FD6A)
        );
    }

    #[test]
    fn sign_extend_templated_test() {
        // 0x6A = 0b0110'1010.
        assert_eq!(0x00, sign_extend_fixed::<0, u8>(0x6A));
        assert_eq!(signed8(0xFE), sign_extend_fixed::<1, i8>(signed8(0x6A)));
        assert_eq!(0x02, sign_extend_fixed::<2, u8>(0x6A));
        assert_eq!(signed8(0xFA), sign_extend_fixed::<3, i8>(signed8(0x6A)));
        assert_eq!(0x0A, sign_extend_fixed::<4, u8>(0x6A));
        assert_eq!(signed8(0xEA), sign_extend_fixed::<5, i8>(signed8(0x6A)));
        assert_eq!(0xEA, sign_extend_fixed::<6, u8>(0x6A));
        assert_eq!(signed8(0x6A), sign_extend_fixed::<7, i8>(signed8(0x6A)));
        assert_eq!(signed16(0xFFFA) as i16, sign_extend_fixed::<3, i16>(0x6A));
        assert_eq!(0x000A, sign_extend_fixed::<4, u16>(0x6A));
        assert_eq!(
            0xFFFF_8000u32 as i32,
            sign_extend_fixed::<15, i32>(0x0000_8000)
        );
        assert_eq!(0x0000_8000, sign_extend_fixed::<16, u32>(0x0000_8000));
        assert_eq!(
            0xFFFF_FC00u32 as i32,
            sign_extend_fixed::<10, i32>(0x0000_0400)
        );
        assert_eq!(0xFFFF_FFFF, sign_extend_fixed::<31, u32>(0xFFFF_FFFF));
        assert_eq!(
            0xFFFF_FFFF_FFFF_FE6Au64 as i64,
            sign_extend_fixed::<9, i64>(0x0000_0000_0000_026A)
        );
        assert_eq!(
            0x0000_0000_0000_016A,
            sign_extend_fixed::<9, i64>(0xFFFF_FFFF_FFFF_FD6Au64 as i64)
        );
        assert_eq!(
            0xFFFF_FFFF_FFFF_FE6A,
            sign_extend_fixed::<9, u64>(0x0000_0000_0000_026A)
        );
        assert_eq!(
            0x0000_0000_0000_016A,
            sign_extend_fixed::<9, u64>(0xFFFF_FFFF_FFFF_FD6A)
        );
    }

    #[test]
    fn signed_fit_test() {
        for v in -0x80i32..0x80 {
            assert_eq!((-1..1).contains(&v), signed_fit(1, v as i8));
            assert_eq!((-1..1).contains(&v), signed_fit(1, v as u8));
            assert_eq!((-2..2).contains(&v), signed_fit(2, v as i8));
            assert_eq!((-4..4).contains(&v), signed_fit(3, v as u8));
            assert_eq!((-8..8).contains(&v), signed_fit(4, v as i16));
            assert_eq!((-16..16).contains(&v), signed_fit(5, v as u32));
            assert_eq!((-32..32).contains(&v), signed_fit(6, v));
            assert_eq!((-64..64).contains(&v), signed_fit(7, v as u64));
            assert!(signed_fit(8, v as i8));
            assert!(signed_fit(8, v as u8));
        }
        assert!(signed_fit(16, 0x0000_0000u32));
        assert!(signed_fit(16, 0x0000_7FFFu32));
        assert!(signed_fit(16, 0xFFFF_8000u32));
        assert!(signed_fit(16, 0xFFFF_FFFFu32));
        assert!(signed_fit(16, 0x0000_7FFFi32));
        assert!(signed_fit(16, 0xFFFF_8000u32 as i32));
        assert!(!signed_fit(16, 0x8000_0000u32));
        assert!(!signed_fit(16, 0x7FFF_FFFFu32));
        assert!(!signed_fit(16, 0x0000_8000u32));
        assert!(!signed_fit(16, 0xFFFF_7FFFu32));
        assert!(!signed_fit(16, 0x0000_8000i32));
        assert!(!signed_fit(16, 0xFFFF_7FFFu32 as i32));
        assert!(signed_fit(48, 0x0000_7FFF_FFFF_FFFFi64));
        assert!(signed_fit(48, 0xFFFF_8000_0000_0000u64 as i64));
        assert!(!signed_fit(48, 0x0008_0000_0000_0000i64));
        assert!(!signed_fit(48, 0xFFFF_7FFF_FFFF_FFFFu64 as i64));
    }
}
