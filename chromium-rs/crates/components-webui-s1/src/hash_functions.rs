// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Hash functions of Blink's WTF, `third_party/blink/renderer/platform/wtf/
//! hash_functions.h`.
//!
//! `HashInt` is an overload set in C++, one per integer width. Here it is the
//! trait [`HashInt`], implemented for every integer type of the same width,
//! plus the two functions that the header defines for 32-bit and 64-bit keys.
//! The C++ `internal::IntTypes` table (the unsigned type of the same size) is
//! the `as` casts in the implementations.

/// `blink::internal::HashInt(uint32_t)`: Thomas Wang's 32-bit integer hash.
pub const fn hash_int_u32(mut key: u32) -> u32 {
    key = key.wrapping_add(!(key << 15));
    key ^= key >> 10;
    key = key.wrapping_add(key << 3);
    key ^= key >> 6;
    key = key.wrapping_add(!(key << 11));
    key ^= key >> 16;
    key
}

/// `blink::internal::HashInt(uint64_t)`: the 64-bit integer hash, reduced to
/// 32 bits.
pub const fn hash_int_u64(mut key: u64) -> u32 {
    key = key.wrapping_add(!(key << 32));
    key ^= key >> 22;
    key = key.wrapping_add(!(key << 13));
    key ^= key >> 8;
    key = key.wrapping_add(key << 3);
    key ^= key >> 15;
    key = key.wrapping_add(!(key << 27));
    key ^= key >> 31;
    key as u32
}

/// `blink::HashInt` for integer and enum keys. Keys narrower than 32 bits are
/// zero-extended, as the C++ overloads do. A C++ `char` is an integral type of
/// one byte: use `u8` or `i8` for it. An enum is converted to its integer
/// value by the caller first.
pub trait HashInt {
    /// The hash of this key.
    fn hash_int(self) -> u32;
}

macro_rules! impl_hash_int_narrow {
    ($($t:ty),*) => {$(
        impl HashInt for $t {
            fn hash_int(self) -> u32 {
                // Two's complement reinterpretation, then zero extension.
                hash_int_u32(self as u8 as u32)
            }
        }
    )*};
}
impl_hash_int_narrow!(u8, i8, bool);

macro_rules! impl_hash_int_16 {
    ($($t:ty),*) => {$(
        impl HashInt for $t {
            fn hash_int(self) -> u32 {
                hash_int_u32(self as u16 as u32)
            }
        }
    )*};
}
impl_hash_int_16!(u16, i16);

macro_rules! impl_hash_int_32 {
    ($($t:ty),*) => {$(
        impl HashInt for $t {
            fn hash_int(self) -> u32 {
                hash_int_u32(self as u32)
            }
        }
    )*};
}
impl_hash_int_32!(u32, i32);

macro_rules! impl_hash_int_64 {
    ($($t:ty),*) => {$(
        impl HashInt for $t {
            fn hash_int(self) -> u32 {
                hash_int_u64(self as u64)
            }
        }
    )*};
}
impl_hash_int_64!(u64, i64, usize, isize);

/// `blink::HashInts`: hashes two 32-bit keys with 64-bit multiplication, which
/// wraps.
pub const fn hash_ints(key1: u32, key2: u32) -> u32 {
    let short_random1: u32 = 277_951_225; // A random 32-bit value.
    let short_random2: u32 = 95_187_966; // A random 32-bit value.
    let long_random: u64 = 19_248_658_165_952_623; // A random, odd 64-bit value.
    let product = long_random
        .wrapping_mul(short_random1 as u64)
        .wrapping_mul(key1 as u64)
        .wrapping_add(
            long_random
                .wrapping_mul(short_random2 as u64)
                .wrapping_mul(key2 as u64),
        );
    (product >> 32) as u32
}

/// `blink::NormalizeSign`: turns -0.0 into 0.0 so that both hash the same.
/// Other values, NaN payloads included, are unchanged.
pub fn normalize_sign_f32(number: f32) -> f32 {
    number + 0.0
}

/// `blink::NormalizeSign` for `double`.
pub fn normalize_sign_f64(number: f64) -> f64 {
    number + 0.0
}

/// `blink::HashFloat(float)`.
pub fn hash_float_f32(key: f32) -> u32 {
    hash_int_u32(normalize_sign_f32(key).to_bits())
}

/// `blink::HashFloat(double)`.
pub fn hash_float_f64(key: f64) -> u32 {
    hash_int_u64(normalize_sign_f64(key).to_bits())
}

/// `blink::FloatEqualForHash(float, float)`: equal bit patterns after
/// normalising the sign. NaN equals a NaN with the same bits.
pub fn float_equal_for_hash_f32(a: f32, b: f32) -> bool {
    normalize_sign_f32(a).to_bits() == normalize_sign_f32(b).to_bits()
}

/// `blink::FloatEqualForHash(double, double)`.
pub fn float_equal_for_hash_f64(a: f64, b: f64) -> bool {
    normalize_sign_f64(a).to_bits() == normalize_sign_f64(b).to_bits()
}

/// `blink::HashPointer`: hashes the address. The pointer is not dereferenced.
pub fn hash_pointer<T: ?Sized>(key: *const T) -> u32 {
    hash_int_u64((key as *const () as usize) as u64)
}

/// `blink::AddIntToHash`: one step of the djb2 hash.
pub fn add_int_to_hash(hash: &mut u32, key: u32) {
    *hash = (hash.wrapping_shl(5).wrapping_add(*hash)).wrapping_add(key);
}

/// `blink::AddFloatToHash(uint32_t&, float)`.
pub fn add_float_to_hash(hash: &mut u32, value: f32) {
    add_int_to_hash(hash, hash_float_f32(value));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_int_u32_matches_the_formula() {
        // Values computed with an independent Python reference of the six
        // steps of HashInt(uint32_t), in 32-bit wrapping arithmetic.
        assert_eq!(hash_int_u32(0), 0x4636_b9c9);
        assert_eq!(hash_int_u32(1), 0x62ba_f5a0);
        assert_eq!(hash_int_u32(2), 0xff4d_1170);
        assert_eq!(hash_int_u32(0xFFFF_FFFF), 0xdc8b_039a);
    }

    #[test]
    fn hash_int_u64_matches_the_formula() {
        assert_eq!(hash_int_u64(0), 0x9c35_2659);
        assert_eq!(hash_int_u64(1), 0xb09b_c659);
    }

    #[test]
    fn hash_ints_matches_the_formula() {
        assert_eq!(hash_ints(1, 0), 0x476a_d3e5);
        assert_eq!(hash_ints(0, 1), 0xf686_23c7);
    }

    #[test]
    fn hash_int_u32_is_deterministic_and_spreads() {
        assert_eq!(hash_int_u32(1), hash_int_u32(1));
        assert_ne!(hash_int_u32(1), hash_int_u32(2));
    }

    #[test]
    fn narrow_keys_zero_extend() {
        assert_eq!((-1i8).hash_int(), hash_int_u32(0xFF));
        assert_eq!((-1i16).hash_int(), hash_int_u32(0xFFFF));
        assert_eq!(true.hash_int(), hash_int_u32(1));
        assert_eq!((-1i32).hash_int(), hash_int_u32(0xFFFF_FFFF));
    }

    #[test]
    fn negative_zero_hashes_as_zero() {
        assert_eq!(hash_float_f64(-0.0), hash_float_f64(0.0));
        assert!(float_equal_for_hash_f32(-0.0, 0.0));
        assert!(!float_equal_for_hash_f32(1.0, 2.0));
    }

    #[test]
    fn add_int_to_hash_is_djb2() {
        let mut hash = 5381u32;
        add_int_to_hash(&mut hash, 7);
        assert_eq!(hash, 5381 * 33 + 7);
    }

    #[test]
    fn hash_ints_wraps_like_uint64() {
        // With key1 = key2 = 0 the product is 0.
        assert_eq!(hash_ints(0, 0), 0);
        assert_ne!(hash_ints(1, 0), hash_ints(0, 1));
    }
}
