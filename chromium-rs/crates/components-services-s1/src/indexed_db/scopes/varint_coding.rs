// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/services/storage/indexed_db/scopes/varint_coding.{h,cc}`.

/// Appends `from` to `into` as a VarInt. The top bit of each byte says whether
/// more bytes follow.
///
/// # Panics
///
/// Panics if `from` is negative. In C++ this is a `CHECK_GE`.
pub fn encode_var_int(from: i64, into: &mut Vec<u8>) {
    assert!(from >= 0, "EncodeVarInt: {from} is negative");
    let mut n = from as u64;
    loop {
        let mut c = (n & 0x7f) as u8;
        n >>= 7;
        if n != 0 {
            c |= 0x80;
        }
        into.push(c);
        if n == 0 {
            break;
        }
    }
}

/// Reads a VarInt from the front of `from` into `into`. On success `from` is
/// advanced past the VarInt. On failure `from` and `into` are unchanged.
///
/// Fails if the input ends early, if a byte after the first is zero, or if the
/// value does not fit in 64 bits. It does not check the value against
/// `i64::MAX` beyond the bit count, as in C++.
#[must_use]
pub fn decode_var_int(from: &mut &[u8], into: &mut i64) -> bool {
    let mut index = 0usize;
    let mut shift: u32 = 0;
    let mut ret: u64 = 0;
    loop {
        // Shifting 64 or more bits is undefined behavior in C++.
        let Some(&c) = from.get(index) else {
            return false;
        };
        if shift >= 64 {
            return false;
        }
        if shift != 0 && c == 0 {
            // EncodeVarInt() would have cleared the top bit of the previous byte
            // and stopped, so a zero byte here is not valid input.
            return false;
        }
        let pre_shift = u64::from(c & 0x7f);
        let shifted = pre_shift << shift;
        // No bits may be shifted off the left.
        if (shifted >> shift) != pre_shift {
            return false;
        }
        ret |= shifted;
        shift += 7;
        index += 1;
        if c & 0x80 == 0 {
            break;
        }
    }
    *into = ret as i64;
    *from = &from[index..];
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(value: i64) -> Vec<u8> {
        let mut buffer = Vec::new();
        encode_var_int(value, &mut buffer);
        buffer
    }

    #[test]
    fn encode() {
        assert_eq!(1, encoded(0).len());
        assert_eq!(1, encoded(1).len());
        assert_eq!(2, encoded(255).len());
        assert_eq!(2, encoded(256).len());
        assert_eq!(5, encoded(0xffff_ffff).len());
        assert_eq!(8, encoded(0xf_ffff_ffff_ffff).len());
        assert_eq!(9, encoded(0x7fff_ffff_ffff_ffff).len());
    }

    #[test]
    fn decode() {
        let test_cases: [i64; 8] = [
            0,
            1,
            255,
            256,
            65535,
            655_536,
            7_711_192_431_755_665_792,
            0x7fff_ffff_ffff_ffff,
        ];
        for n in test_cases {
            let mut v = encoded(n);
            assert!(!v.is_empty());
            let mut slice: &[u8] = &v;
            let mut res = 0i64;
            assert!(decode_var_int(&mut slice, &mut res));
            assert_eq!(n, res);
            assert!(slice.is_empty());

            // A truncated input fails.
            let mut slice: &[u8] = &v[..v.len() - 1];
            assert!(!decode_var_int(&mut slice, &mut res));
            let mut slice: &[u8] = &[];
            assert!(!decode_var_int(&mut slice, &mut res));

            // Decoding at an offset.
            v.insert(0, 0);
            let mut slice: &[u8] = &v[1..];
            assert!(decode_var_int(&mut slice, &mut res));
            assert_eq!(n, res);
            assert!(slice.is_empty());
        }
    }

    #[test]
    fn single_byte_cases() {
        for n in [0u8, 1, 127] {
            let a = [n];
            let b = encoded(i64::from(n));
            assert_eq!(a.len(), b.len());
            assert_eq!(a[0], b[0]);
        }
    }

    #[test]
    fn embedded_zero_byte() {
        let input = [0x81u8, 0x00, 0x07];
        let mut slice: &[u8] = &input;
        let mut ignored = 0i64;
        assert!(!decode_var_int(&mut slice, &mut ignored));
    }

    // When using the maximum of 10 bytes, the top byte must be exactly 1.
    #[test]
    fn junk_bits_in_top_byte() {
        let input = [0x80u8, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x05];
        let mut slice: &[u8] = &input;
        let mut ignored = 0i64;
        assert!(!decode_var_int(&mut slice, &mut ignored));
    }

    #[test]
    #[should_panic(expected = "negative")]
    fn encode_negative_panics() {
        let _ = encoded(-1);
    }
}
