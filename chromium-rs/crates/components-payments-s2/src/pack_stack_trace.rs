// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gwp_asan/common/pack_stack_trace.{h,cc}`.
//!
//! A stack trace is stored as its first address, followed by the differences
//! from the previous address. Every value is a variable-length integer after
//! zigzag encoding.
//!
//! The C++ takes a pointer and a length for each buffer. Here each buffer is a
//! slice, and the `*_max_size` or `*_size` argument limits the part that is
//! used. A limit larger than the slice is cut to the slice.

/// Encodes `value` as a variable-length integer into `out`. Returns 0 when the
/// output has no room to finish it, or the length of the encoding.
fn var_int_encode(mut value: usize, out: &mut [u8]) -> usize {
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            return i + 1;
        }
        *byte |= 0x80;
    }
    0
}

/// Decodes a variable-length integer from `input`. Returns `(0, None)` when the
/// read failed, and the length of the integer with its value otherwise.
fn var_int_decode(input: &[u8]) -> Option<(usize, usize)> {
    let mut result: usize = 0;
    let mut shift: u32 = 0;
    for (i, &byte) in input.iter().enumerate() {
        result |= usize::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some((i + 1, result));
        }
        shift += 7;
        // Disallow overflowing the range of the output integer.
        if shift >= usize::BITS {
            return None;
        }
    }
    None
}

fn zigzag_encode(value: usize) -> usize {
    let encoded = value << 1;
    if (value as isize) >= 0 {
        return encoded;
    }
    !encoded
}

fn zigzag_decode(value: usize) -> usize {
    let decoded = value >> 1;
    if value & 1 == 0 {
        return decoded;
    }
    !decoded
}

/// Packs the stack trace `unpacked` into `packed`, which holds at most
/// `packed_max_size` bytes. Returns the number of bytes written.
///
/// The C++ `unpacked_size` is the length of `unpacked`.
pub fn pack(unpacked: &[usize], packed: &mut [u8], packed_max_size: usize) -> usize {
    let packed_max_size = packed_max_size.min(packed.len());
    let mut idx = 0;
    let mut previous = None;
    for &address in unpacked {
        let diff = match previous {
            None => address,
            Some(previous) => address.wrapping_sub(previous),
        };
        previous = Some(address);
        let Some(out) = packed.get_mut(idx..packed_max_size) else {
            break;
        };
        let encoded_len = var_int_encode(zigzag_encode(diff), out);
        if encoded_len == 0 {
            break;
        }
        idx += encoded_len;
    }
    idx
}

/// Unpacks the stack trace in `packed`, of `packed_size` bytes, into
/// `unpacked`. Returns the number of entries written, or 0 on error.
///
/// The C++ `unpacked_max_size` is the length of `unpacked`. A `packed_size`
/// larger than `packed` is cut to its length.
pub fn unpack(packed: &[u8], packed_size: usize, unpacked: &mut [usize]) -> usize {
    let packed_size = packed_size.min(packed.len());
    let unpacked_max_size = unpacked.len();
    let mut cur_depth = 0;
    let mut idx = 0;
    let mut previous = 0usize;
    while cur_depth < unpacked_max_size {
        let Some(input) = packed.get(idx..packed_size) else {
            break;
        };
        let Some((decoded_len, encoded_diff)) = var_int_decode(input) else {
            break;
        };
        idx += decoded_len;
        let mut value = zigzag_decode(encoded_diff);
        if cur_depth > 0 {
            value = value.wrapping_add(previous);
        }
        let Some(slot) = unpacked.get_mut(cur_depth) else {
            break;
        };
        *slot = value;
        previous = value;
        cur_depth += 1;
    }
    if idx != packed_size && cur_depth != unpacked_max_size {
        return 0;
    }
    cur_depth
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trivial_example() {
        let test = [1usize, 2, 3];
        let mut packed = [0u8; 8];
        let mut unpacked = [0usize; 3];
        let max = packed.len();
        let packed_size = pack(&test, &mut packed, max);
        assert_eq!(packed_size, 3);
        // ZigzagEncode(1) == 2
        assert_eq!(packed[0], 2);
        assert_eq!(packed[1], 2);
        assert_eq!(packed[2], 2);
        assert_eq!(unpack(&packed, packed_size, &mut unpacked), 3);
        assert_eq!(unpacked, [1, 2, 3]);
    }

    #[test]
    fn decreasing_sequence() {
        let test = [3usize, 2, 1];
        let mut packed = [0u8; 8];
        let mut unpacked = [0usize; 3];
        let max = packed.len();
        let packed_size = pack(&test, &mut packed, max);
        assert_eq!(packed_size, 3);
        // ZigzagEncode(3) == 6
        // ZigzagEncode(-1) == 1
        assert_eq!(packed[0], 6);
        assert_eq!(packed[1], 1);
        assert_eq!(packed[2], 1);
        assert_eq!(unpack(&packed, packed_size, &mut unpacked), 3);
        assert_eq!(unpacked, [3, 2, 1]);
    }

    #[test]
    fn multibyte_var_ints() {
        let test = [0x40usize];
        let mut packed = [0u8; 8];
        let mut unpacked = [0usize; 1];
        let max = packed.len();
        let packed_size = pack(&test, &mut packed, max);
        assert_eq!(packed_size, 2);
        // ZigzagEncode(0x40) == 0x80
        assert_eq!(packed[0], 0x80);
        assert_eq!(packed[1], 0x01);
        assert_eq!(unpack(&packed, packed_size, &mut unpacked), 1);
        assert_eq!(unpacked[0], 0x40);
    }

    #[test]
    fn unpack_fails_on_out_of_bounds_var_int() {
        let packed = [
            0x80u8, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00,
        ];
        let mut unpacked = [0usize; 1];
        assert_eq!(unpack(&packed, 11, &mut unpacked), 0);
    }

    #[test]
    fn unpack_fails_on_buffer_too_small() {
        let packed = [0x80u8, 0x00];
        let mut unpacked = [0usize; 2];
        // Fail
        assert_eq!(unpack(&packed, 1, &mut unpacked[..1]), 0);
        // Success
        assert_eq!(unpack(&packed, 2, &mut unpacked[..1]), 1);
        assert_eq!(unpack(&packed, 2, &mut unpacked), 1);
    }

    #[test]
    fn pack_fails_on_buffer_too_small() {
        let test = [0x40usize, 0x41];
        let mut packed = [0u8; 4];
        assert_eq!(pack(&test, &mut packed, 1), 0);
        assert_eq!(pack(&test, &mut packed, 2), 2);
        assert_eq!(pack(&test, &mut packed, 3), 3);
        assert_eq!(pack(&test, &mut packed, 4), 3);
    }

    #[test]
    fn zigzag_round_trip() {
        for value in [0usize, 1, 2, 0x40, usize::MAX, usize::MAX - 5] {
            assert_eq!(zigzag_decode(zigzag_encode(value)), value);
        }
    }
}
