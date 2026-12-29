// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/simple_util.h` and `simple_util.cc`, and of
//! `simple_util_posix.cc`, which defines `SimpleCacheDeleteFile`.
//!
//! The SHA-1 of the entry key comes from the caller, as an
//! [`ObsoletePrimitives`] implementation, because the C++ uses BoringSSL.
//! The CRC-32 is the same checksum as zlib's `crc32()`, computed with a
//! table here.

use std::path::Path;

use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::{Sha1, SHA1_SIZE};
use net_disk_cache_s2::simple_entry_format::{SimpleFileEOF, SimpleFileHeader};

use crate::simple_file_tracker::EntryFileKey;

/// The length of an entry hash key as hex: `2 * sizeof(uint64_t)`.
const ENTRY_HASH_KEY_AS_HEX_STRING_SIZE: usize = 2 * std::mem::size_of::<u64>();

/// `ConvertEntryHashKeyToHexString`: 16 lower-case hex digits.
pub fn convert_entry_hash_key_to_hex_string(hash_key: u64) -> String {
    format!("{hash_key:016x}")
}

/// `GetEntryHashKeyAsHexString`.
pub fn get_entry_hash_key_as_hex_string(primitives: &dyn ObsoletePrimitives, key: &[u8]) -> String {
    convert_entry_hash_key_to_hex_string(get_entry_hash_key(primitives, key))
}

/// `GetEntryHashKeyFromHexString`. Returns `None` if `hash_key` is not exactly
/// 16 bytes long. The C++ reports the value through `hash_key_out`.
///
/// As in `base::HexStringToUInt64`, a `0x` or `0X` prefix is skipped, so the
/// 16 bytes may hold 14 digits after it. Each digit is checked one by one, so
/// a sign such as `+` is refused, which `u64::from_str_radix` would accept.
pub fn get_entry_hash_key_from_hex_string(hash_key: &[u8]) -> Option<u64> {
    if hash_key.len() != ENTRY_HASH_KEY_AS_HEX_STRING_SIZE {
        return None;
    }
    let digits = hash_key
        .strip_prefix(b"0x")
        .or_else(|| hash_key.strip_prefix(b"0X"))
        .unwrap_or(hash_key);
    let mut value: u64 = 0;
    for &byte in digits {
        let digit = char::from(byte).to_digit(16)?;
        value = value.checked_mul(16)?.checked_add(u64::from(digit))?;
    }
    Some(value)
}

/// `Sha1ForEntryHashKey`.
pub fn sha1_for_entry_hash_key(primitives: &dyn ObsoletePrimitives, key: &[u8]) -> [u8; SHA1_SIZE] {
    Sha1::hash(primitives, key)
}

/// `GetEntryHashKey`: the first 8 bytes of the SHA-1 of `key`, as a
/// little-endian integer.
pub fn get_entry_hash_key(primitives: &dyn ObsoletePrimitives, key: &[u8]) -> u64 {
    let sha_hash = sha1_for_entry_hash_key(primitives, key);
    let mut first = [0u8; 8];
    first.copy_from_slice(&sha_hash[..8]);
    u64::from_le_bytes(first)
}

/// `GetFilenameFromEntryFileKeyAndFileIndex`.
pub fn get_filename_from_entry_file_key_and_file_index(
    key: &EntryFileKey,
    file_index: i32,
) -> String {
    if key.doom_generation == 0 {
        format!("{:016x}_{}", key.entry_hash, file_index)
    } else {
        format!(
            "todelete_{:016x}_{}_{}",
            key.entry_hash, file_index, key.doom_generation
        )
    }
}

/// `GetSparseFilenameFromEntryFileKey`.
pub fn get_sparse_filename_from_entry_file_key(key: &EntryFileKey) -> String {
    if key.doom_generation == 0 {
        format!("{:016x}_s", key.entry_hash)
    } else {
        format!("todelete_{:016x}_s_{}", key.entry_hash, key.doom_generation)
    }
}

/// `GetFilenameFromKeyAndFileIndex`: the hex hash key, then `_` and the index.
pub fn get_filename_from_key_and_file_index(
    primitives: &dyn ObsoletePrimitives,
    key: &[u8],
    file_index: i32,
) -> String {
    format!(
        "{}_{}",
        get_entry_hash_key_as_hex_string(primitives, key),
        file_index
    )
}

/// `GetHeaderSize`: the size of the header and of the key.
pub fn get_header_size(key_length: usize) -> usize {
    std::mem::size_of::<SimpleFileHeader>() + key_length
}

/// `GetDataSizeFromFileSize`. The result can be negative for a file that is
/// too short; the C++ does not check this.
///
/// The C++ computes in `uint64_t` (the `size_t` operands make the whole
/// expression unsigned), so an overflow wraps. The same wrapping is done here.
pub fn get_data_size_from_file_size(key_length: usize, file_size: i64) -> i64 {
    file_size
        .wrapping_sub(key_length as i64)
        .wrapping_sub(std::mem::size_of::<SimpleFileHeader>() as i64)
        .wrapping_sub(std::mem::size_of::<SimpleFileEOF>() as i64)
}

/// `GetFileSizeFromDataSize`. Overflow wraps, as in
/// [`get_data_size_from_file_size`].
pub fn get_file_size_from_data_size(key_length: usize, data_size: i64) -> i64 {
    data_size
        .wrapping_add(key_length as i64)
        .wrapping_add(std::mem::size_of::<SimpleFileHeader>() as i64)
        .wrapping_add(std::mem::size_of::<SimpleFileEOF>() as i64)
}

/// `GetFileIndexFromStreamIndex`: stream 2 is in file 1, others in file 0.
pub fn get_file_index_from_stream_index(stream_index: i32) -> i32 {
    if stream_index == 2 {
        1
    } else {
        0
    }
}

/// `SimpleCacheDeleteFile` (`simple_util_posix.cc`). As `base::DeleteFile`,
/// a path that does not exist counts as deleted. A directory is removed only
/// if it is empty.
pub fn simple_cache_delete_file(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => true,
        Err(_) => false,
        Ok(metadata) if metadata.is_dir() => std::fs::remove_dir(path).is_ok(),
        Ok(_) => std::fs::remove_file(path).is_ok(),
    }
}

/// The table for CRC-32 with the reflected IEEE polynomial, as in zlib.
const CRC_TABLE: [u32; 256] = make_crc_table();

const fn make_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
}

/// `Crc32`: the CRC-32 of `data`. The CRC of empty data is 0.
pub fn crc32(data: &[u8]) -> u32 {
    incremental_crc32(0, data)
}

/// `IncrementalCrc32`: continues the CRC `previous_crc` over `data`.
pub fn incremental_crc32(previous_crc: u32, data: &[u8]) -> u32 {
    let mut c = !previous_crc;
    for &byte in data {
        let index = ((c ^ u32::from(byte)) & 0xFF) as usize;
        c = CRC_TABLE[index] ^ (c >> 8);
    }
    !c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};

    /// The SHA-1 of the reference implementation.
    #[derive(Clone, Default)]
    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }

        fn digest_size(&self) -> usize {
            SHA1_SIZE
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    /// Only SHA-1 is used by these tests.
    struct ReferenceObsolete;

    impl ObsoletePrimitives for ReferenceObsolete {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1::default())
        }

        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }

        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    #[test]
    fn test_convert_entry_hash_key_to_hex_string() {
        assert_eq!(
            "0000000005f5e0ff",
            convert_entry_hash_key_to_hex_string(99_999_999)
        );
        assert_eq!(
            "7fffffffffffffff",
            convert_entry_hash_key_to_hex_string(9_223_372_036_854_775_807)
        );
        assert_eq!(
            "8000000000000000",
            convert_entry_hash_key_to_hex_string(9_223_372_036_854_775_808)
        );
        assert_eq!(
            "ffffffffffffffff",
            convert_entry_hash_key_to_hex_string(18_446_744_073_709_551_615)
        );
    }

    #[test]
    fn test_get_entry_hash_key() {
        let p = ReferenceObsolete;
        assert_eq!(
            "7ac408c1dff9c84b",
            get_entry_hash_key_as_hex_string(&p, b"http://www.amazon.com/")
        );
        assert_eq!(
            0x7ac4_08c1_dff9_c84b,
            super::get_entry_hash_key(&p, b"http://www.amazon.com/")
        );
        assert_eq!(
            "9fe947998c2ccf47",
            get_entry_hash_key_as_hex_string(&p, b"www.amazon.com")
        );
        assert_eq!(
            0x9fe9_4799_8c2c_cf47,
            super::get_entry_hash_key(&p, b"www.amazon.com")
        );
        assert_eq!(
            "0d4b6b5eeea339da",
            get_entry_hash_key_as_hex_string(&p, b"")
        );
        assert_eq!(0x0d4b_6b5e_eea3_39da, super::get_entry_hash_key(&p, b""));

        assert_eq!(
            "a68ac2ecc87dfd04",
            get_entry_hash_key_as_hex_string(
                &p,
                b"http://www.domain.com/uoQ76Kb2QL5hzaVOSAKWeX0W9LfDLqphmRXpsfHN8tgF5lCsfTxlOVWY8vFwzhsRzoNYKhUIOTc5TnUlT0vpdQflPyk2nh7vurXOj60cDnkG3nsrXMhFCsPjhcZAic2jKpF9F9TYRYQwJo81IMi6gY01RK3ZcNl8WGfqcvoZ702UIdetvR7kiaqo1czwSJCMjRFdG6EgMzgXrwE8DYMz4fWqoa1F1c1qwTCBk3yOcmGTbxsPSJK5QRyNea9IFLrBTjfE7ZlN2vZiI7adcDYJef.htm"
            )
        );
        assert_eq!(
            0xa68a_c2ec_c87d_fd04,
            super::get_entry_hash_key(
                &p,
                b"http://www.domain.com/uoQ76Kb2QL5hzaVOSAKWeX0W9LfDLqphmRXpsfHN8tgF5lCsfTxlOVWY8vFwzhsRzoNYKhUIOTc5TnUlT0vpdQflPyk2nh7vurXOj60cDnkG3nsrXMhFCsPjhcZAic2jKpF9F9TYRYQwJo81IMi6gY01RK3ZcNl8WGfqcvoZ702UIdetvR7kiaqo1czwSJCMjRFdG6EgMzgXrwE8DYMz4fWqoa1F1c1qwTCBk3yOcmGTbxsPSJK5QRyNea9IFLrBTjfE7ZlN2vZiI7adcDYJef.htm"
            )
        );
    }

    #[test]
    fn test_get_entry_hash_key_from_hex_string() {
        assert_eq!(
            Some(99_999_999),
            get_entry_hash_key_from_hex_string(b"0000000005f5e0ff")
        );
        assert_eq!(
            Some(9_223_372_036_854_775_807),
            get_entry_hash_key_from_hex_string(b"7ffffffffffffffF")
        );
        assert_eq!(
            Some(9_223_372_036_854_775_808),
            get_entry_hash_key_from_hex_string(b"8000000000000000")
        );
        assert_eq!(
            Some(18_446_744_073_709_551_615),
            get_entry_hash_key_from_hex_string(b"FFFFFFFFFFFFFFFF")
        );
        // Wrong hash string size.
        assert_eq!(None, get_entry_hash_key_from_hex_string(b"FFFFFFFFFFFFFFF"));
        // Wrong hash string size.
        assert_eq!(
            None,
            get_entry_hash_key_from_hex_string(b"FFFFFFFFFFFFFFFFF")
        );
        assert_eq!(
            None,
            get_entry_hash_key_from_hex_string(b"iwr8wglhg8*(&1231((")
        );
        // A sign is not a digit, though it parses in a 16 byte string.
        assert_eq!(
            None,
            get_entry_hash_key_from_hex_string(b"+000000005f5e0ff")
        );
        // A 0x prefix is skipped, as base::HexStringToUInt64 does. The 16
        // bytes then hold 14 digits.
        assert_eq!(
            Some(99_999_999),
            get_entry_hash_key_from_hex_string(b"0x00000005f5e0ff")
        );
        assert_eq!(
            Some(0xff),
            get_entry_hash_key_from_hex_string(b"0X000000000000ff")
        );
        assert_eq!(None, get_entry_hash_key_from_hex_string(b"0x00000005f5e0f"));
        // Not a byte string of hex digits.
        assert_eq!(
            None,
            get_entry_hash_key_from_hex_string("0000000005f5e0\u{e9}".as_bytes())
        );
    }

    #[test]
    fn test_sizes_and_offsets() {
        let key = b"This is an example key";
        let data_size = 1000;
        let file_size = get_file_size_from_data_size(key.len(), data_size);
        assert_eq!(
            data_size,
            get_data_size_from_file_size(key.len(), file_size)
        );
    }

    #[test]
    fn test_crc32_check_value() {
        // The standard check value of CRC-32/ISO-HDLC.
        assert_eq!(0xCBF4_3926, crc32(b"123456789"));
        assert_eq!(0, crc32(b""));
        let whole = crc32(b"hello world");
        let split = incremental_crc32(crc32(b"hello "), b"world");
        assert_eq!(whole, split);
    }

    #[test]
    fn test_filenames() {
        let key = EntryFileKey {
            entry_hash: 0xabc,
            doom_generation: 0,
        };
        assert_eq!(
            "0000000000000abc_1",
            get_filename_from_entry_file_key_and_file_index(&key, 1)
        );
        assert_eq!(
            "0000000000000abc_s",
            get_sparse_filename_from_entry_file_key(&key)
        );
        let doomed = EntryFileKey {
            entry_hash: 0xabc,
            doom_generation: 7,
        };
        assert_eq!(
            "todelete_0000000000000abc_0_7",
            get_filename_from_entry_file_key_and_file_index(&doomed, 0)
        );
        assert_eq!(
            "todelete_0000000000000abc_s_7",
            get_sparse_filename_from_entry_file_key(&doomed)
        );
        assert_eq!(1, get_file_index_from_stream_index(2));
        assert_eq!(0, get_file_index_from_stream_index(0));
    }
}
