// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/patch_utils.h`.
//!
//! The C++ structs are written to the patch as their memory image, packed and
//! in native byte order. `PatchHeader::to_ne_bytes` and `from_ne_bytes` give
//! that image. The varint functions write into a `Vec<u8>` and read from a
//! byte slice instead of iterators.

use components_segmentation_platform_s2::zucchini::version_info::INVALID_VERSION;
use components_signin_s1::image_utils::{ExecutableType, OffsetT};

/// `PatchHeader`: header for a Zucchini patch, at the start of an ensemble
/// patch. Its image is 24 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchHeader {
    pub magic: u32,
    pub major_version: u16,
    pub minor_version: u16,
    pub old_size: u32,
    pub old_crc: u32,
    pub new_size: u32,
    pub new_crc: u32,
}

impl PatchHeader {
    /// `kMagic`: the signature at the start of a Zucchini patch, "Zucc".
    pub const MAGIC: u32 =
        (b'Z' as u32) | ((b'u' as u32) << 8) | ((b'c' as u32) << 16) | ((b'c' as u32) << 24);

    /// The size of the memory image, `sizeof(PatchHeader)`.
    pub const SIZE: usize = 24;

    /// A header with the default field values of the C++ struct.
    pub fn new() -> Self {
        PatchHeader {
            magic: 0,
            major_version: INVALID_VERSION,
            minor_version: INVALID_VERSION,
            old_size: 0,
            old_crc: 0,
            new_size: 0,
            new_crc: 0,
        }
    }

    /// The memory image of the header, in native byte order.
    pub fn to_ne_bytes(&self) -> [u8; Self::SIZE] {
        let mut out = [0u8; Self::SIZE];
        let fields: [&[u8]; 7] = [
            &self.magic.to_ne_bytes(),
            &self.major_version.to_ne_bytes(),
            &self.minor_version.to_ne_bytes(),
            &self.old_size.to_ne_bytes(),
            &self.old_crc.to_ne_bytes(),
            &self.new_size.to_ne_bytes(),
            &self.new_crc.to_ne_bytes(),
        ];
        let mut pos = 0;
        for field in fields {
            out[pos..pos + field.len()].copy_from_slice(field);
            pos += field.len();
        }
        out
    }

    /// Reads a header from its memory image, in native byte order.
    pub fn from_ne_bytes(bytes: &[u8; Self::SIZE]) -> Self {
        let u32_at = |pos: usize| {
            u32::from_ne_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
        };
        let u16_at = |pos: usize| u16::from_ne_bytes([bytes[pos], bytes[pos + 1]]);
        PatchHeader {
            magic: u32_at(0),
            major_version: u16_at(4),
            minor_version: u16_at(6),
            old_size: u32_at(8),
            old_crc: u32_at(12),
            new_size: u32_at(16),
            new_crc: u32_at(20),
        }
    }
}

impl Default for PatchHeader {
    fn default() -> Self {
        PatchHeader::new()
    }
}

/// `PatchElementHeader`: header for a patch element. Its image is 22 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchElementHeader {
    pub old_offset: u32,
    pub old_length: u32,
    pub new_offset: u32,
    pub new_length: u32,
    /// `ExecutableType`, stored as its `u32` value.
    pub exe_type: u32,
    pub version: u16,
}

impl PatchElementHeader {
    /// The size of the memory image, `sizeof(PatchElementHeader)`.
    pub const SIZE: usize = 22;

    /// A header with the default field values of the C++ struct.
    pub fn new() -> Self {
        PatchElementHeader {
            old_offset: 0,
            old_length: 0,
            new_offset: 0,
            new_length: 0,
            exe_type: 0,
            version: INVALID_VERSION,
        }
    }

    /// The `exe_type` field as an `ExecutableType`.
    pub fn executable_type(&self) -> ExecutableType {
        components_signin_s1::image_utils::cast_to_executable_type(self.exe_type)
    }

    /// The memory image of the header, in native byte order.
    pub fn to_ne_bytes(&self) -> [u8; Self::SIZE] {
        let mut out = [0u8; Self::SIZE];
        let fields: [&[u8]; 6] = [
            &self.old_offset.to_ne_bytes(),
            &self.old_length.to_ne_bytes(),
            &self.new_offset.to_ne_bytes(),
            &self.new_length.to_ne_bytes(),
            &self.exe_type.to_ne_bytes(),
            &self.version.to_ne_bytes(),
        ];
        let mut pos = 0;
        for field in fields {
            out[pos..pos + field.len()].copy_from_slice(field);
            pos += field.len();
        }
        out
    }

    /// Reads a header from its memory image, in native byte order.
    pub fn from_ne_bytes(bytes: &[u8; Self::SIZE]) -> Self {
        let u32_at = |pos: usize| {
            u32::from_ne_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
        };
        PatchElementHeader {
            old_offset: u32_at(0),
            old_length: u32_at(4),
            new_offset: u32_at(8),
            new_length: u32_at(12),
            exe_type: u32_at(16),
            version: u16::from_ne_bytes([bytes[20], bytes[21]]),
        }
    }
}

impl Default for PatchElementHeader {
    fn default() -> Self {
        PatchElementHeader::new()
    }
}

/// `RawDeltaUnit`: one raw FIX operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawDeltaUnit {
    /// Offset in the copy regions.
    pub copy_offset: OffsetT,
    /// Bytewise difference.
    pub diff: i8,
}

/// An unsigned integer that can be written as a varint.
pub trait VarUnsigned: Copy + Eq {
    /// The width of the type in bits.
    const BITS: u32;

    /// The value as a `u64`.
    fn to_u64(self) -> u64;

    /// The low `BITS` bits of `value`.
    fn from_u64_truncated(value: u64) -> Self;
}

macro_rules! impl_var_unsigned {
    ($($t:ty),* $(,)?) => {
        $(
            impl VarUnsigned for $t {
                const BITS: u32 = <$t>::BITS;

                fn to_u64(self) -> u64 {
                    u64::from(self)
                }

                fn from_u64_truncated(value: u64) -> Self {
                    value as $t
                }
            }
        )*
    };
}

impl_var_unsigned!(u8, u16, u32, u64);

/// A signed integer that can be written as a varint, with its unsigned type.
pub trait VarSigned: Copy {
    /// The unsigned type of the same width.
    type Unsigned: VarUnsigned;

    /// The value as an `i64`.
    fn to_i64(self) -> i64;

    /// Converts from the decoded magnitude, with the same bits as the C++ cast.
    fn from_unsigned_zigzag(tmp: Self::Unsigned) -> Self;
}

macro_rules! impl_var_signed {
    ($($s:ty => $u:ty),* $(,)?) => {
        $(
            impl VarSigned for $s {
                type Unsigned = $u;

                fn to_i64(self) -> i64 {
                    i64::from(self)
                }

                fn from_unsigned_zigzag(tmp: $u) -> Self {
                    if tmp & 1 != 0 {
                        !((tmp >> 1) as $s)
                    } else {
                        (tmp >> 1) as $s
                    }
                }
            }
        )*
    };
}

impl_var_signed!(i8 => u8, i16 => u16, i32 => u32, i64 => u64);

/// `EncodeVarUInt`: writes `value` as a varint at the end of `dst`.
pub fn encode_var_uint<T: VarUnsigned>(value: T, dst: &mut Vec<u8>) {
    let mut value = value.to_u64();
    while value >= 0x80 {
        dst.push((value as u8) | 0x80);
        value >>= 7;
    }
    dst.push(value as u8);
}

/// `EncodeVarInt`: writes `value` as a zigzag varint at the end of `dst`.
pub fn encode_var_int<T: VarSigned>(value: T, dst: &mut Vec<u8>) {
    let value = value.to_i64();
    // For a negative value, `!value` is the magnitude-minus-one as a
    // non-negative number, and fits in the unsigned type of the same width.
    let zigzag = if value < 0 {
        ((!value) as u64) << 1 | 1
    } else {
        (value as u64) << 1
    };
    encode_var_uint(
        <T::Unsigned as VarUnsigned>::from_u64_truncated(zigzag),
        dst,
    );
}

/// `DecodeVarUInt`: reads a varint from the start of `src`. On success returns
/// the value and the number of bytes read. Returns `None` if the input ends
/// first, or if the varint is too long for `T` (C++ returns 0 bytes read).
pub fn decode_var_uint<T: VarUnsigned>(src: &[u8]) -> Option<(T, usize)> {
    let mut sh: u32 = 0;
    let mut val: u64 = 0;
    for (index, byte) in src.iter().enumerate() {
        val |= u64::from(byte & 0x7F) << sh;
        if *byte < 0x80 {
            return Some((T::from_u64_truncated(val), index + 1));
        }
        sh += 7;
        if sh >= T::BITS {
            // Overflow.
            return None;
        }
    }
    None
}

/// `DecodeVarInt`: reads a zigzag varint from the start of `src`. Returns the
/// value and the number of bytes read, or `None` as `decode_var_uint` does.
pub fn decode_var_int<T: VarSigned>(src: &[u8]) -> Option<(T, usize)> {
    let (tmp, len) = decode_var_uint::<T::Unsigned>(src)?;
    Some((T::from_unsigned_zigzag(tmp), len))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS: i64 = 4;

    /// Encodes the neighborhood of each center, and decodes it back. `$centers`
    /// is a block that gives the centers, as `TestEncodeDecodeImpl` gets them.
    macro_rules! encode_decode_test {
        ($name:ident, $t:ty, $encode:ident, $decode:ident, $centers:block) => {
            #[test]
            fn $name() {
                let centers: Vec<$t> = $centers;
                let mut buffer = Vec::new();
                let mut values: Vec<$t> = Vec::new();
                for center in centers {
                    // Test the neighborhood of the center.
                    let start = center.wrapping_sub(RADIUS as $t);
                    for inc in 0..=(RADIUS * 2) {
                        let value = start.wrapping_add(inc as $t);
                        $encode(value, &mut buffer);
                        values.push(value);
                    }
                }
                let mut pos = 0;
                for expected in values {
                    let (value, len) = $decode::<$t>(&buffer[pos..]).expect("decodes");
                    assert_ne!(0, len);
                    assert_eq!(expected, value);
                    pos += len;
                }
                assert_eq!(pos, buffer.len());
                assert_eq!(None, $decode::<$t>(&buffer[pos..]));
            }
        };
    }

    encode_decode_test!(
        encode_decode_var_uint32,
        u32,
        encode_var_uint,
        decode_var_uint,
        {
            // `PushPowersOf2AndNegations(3, 30, UINT32_MAX)`, then the others.
            let mut c: Vec<u32> = vec![4, u32::MAX - 4];
            for bit in 3..=30u32 {
                let v = 1u32 << bit;
                c.push(v);
                c.push(u32::MAX - v);
            }
            c.push(u32::MAX >> 1);
            c
        }
    );

    encode_decode_test!(
        encode_decode_var_int32,
        i32,
        encode_var_int,
        decode_var_int,
        {
            // `PushPowersOf2AndNegations(3, 30, 0)`, then the others.
            let mut c: Vec<i32> = vec![4, -1 - 4];
            for bit in 3..=30u32 {
                let v = 1i32 << bit;
                c.push(v);
                c.push(0 - v);
            }
            c.push(i32::MIN + 4);
            c.push(i32::MAX - 4);
            c
        }
    );

    encode_decode_test!(
        encode_decode_var_uint64,
        u64,
        encode_var_uint,
        decode_var_uint,
        {
            // `PushPowersOf2AndNegations(3, 62, UINT64_MAX)`, then the others.
            let mut c: Vec<u64> = vec![4, u64::MAX - 4];
            for bit in 3..=62u32 {
                let v = 1u64 << bit;
                c.push(v);
                c.push(u64::MAX - v);
            }
            c.push(u64::MAX >> 1);
            c
        }
    );

    encode_decode_test!(
        encode_decode_var_int64,
        i64,
        encode_var_int,
        decode_var_int,
        {
            // `PushPowersOf2AndNegations(3, 62, 0)`, then the others.
            let mut c: Vec<i64> = vec![4, -1 - 4];
            for bit in 3..=62u32 {
                let v = 1i64 << bit;
                c.push(v);
                c.push(0 - v);
            }
            c.push(i64::MIN + 4);
            c.push(i64::MAX - 4);
            c
        }
    );

    #[test]
    fn decode_var_uint32_malformed() {
        // Exhausted.
        assert_eq!(None, decode_var_uint::<u32>(&[]));
        assert_eq!(None, decode_var_uint::<u32>(&[128; 4]));
        // Overflow.
        assert_eq!(None, decode_var_uint::<u32>(&[128; 6]));
        assert_eq!(None, decode_var_uint::<u32>(&[128, 128, 128, 128, 128, 42]));
        // Pathological cases that are not handled for simplicity: decoding is
        // expected to be successful.
        assert_eq!(
            Some((0, 5)),
            decode_var_uint::<u32>(&[128, 128, 128, 128, 16])
        );
        assert_eq!(
            Some((0, 5)),
            decode_var_uint::<u32>(&[128, 128, 128, 128, 32])
        );
        assert_eq!(
            Some((0, 5)),
            decode_var_uint::<u32>(&[128, 128, 128, 128, 64])
        );
    }

    #[test]
    fn decode_var_uint64_malformed() {
        // Exhausted.
        assert_eq!(None, decode_var_uint::<u64>(&[]));
        assert_eq!(None, decode_var_uint::<u64>(&[128; 9]));
        // Overflow.
        assert_eq!(None, decode_var_uint::<u64>(&[128; 10]));
        assert_eq!(
            None,
            decode_var_uint::<u64>(&[128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 42])
        );
    }
}
