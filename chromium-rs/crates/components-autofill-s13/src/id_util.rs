// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/crx_file/id_util.h` and `.cc`: extension ids.
//!
//! The hash functions are taken from the crypto crates. SHA-256 and SHA-1
//! come in through [`Primitives`] and [`ObsoletePrimitives`], because this
//! crate does not implement cryptography itself.

use std::path::{Path, PathBuf};

use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;

/// The number of bytes of a hash that make an id (`kIdSize`).
pub const ID_SIZE: usize = 16;

/// Maps one byte of a hexadecimal string to the id alphabet, as
/// `ConvertHexadecimalToIDAlphabet()` does. The alphabet is 'a' to 'p', so an
/// id is never all digits and is never read as an IP address. A byte that is
/// not a hexadecimal digit maps to 'a'.
fn convert_hex_byte_to_id_alphabet(byte: u8) -> u8 {
    let value = match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => return b'a',
    };
    b'a' + value
}

/// Returns one upper-case hexadecimal digit for a value below 16.
fn upper_hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => char::from(b'0' + nibble),
        _ => char::from(b'A' + nibble - 10),
    }
}

/// `base::HexEncode()`: two upper-case digits per byte.
fn hex_encode_upper(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(upper_hex_digit(byte >> 4));
        out.push(upper_hex_digit(byte & 0x0f));
    }
    out
}

/// `GenerateId(std::string_view)` and `GenerateId(base::span<const uint8_t>)`:
/// generates an extension id from the input, as the first [`ID_SIZE`] bytes of
/// its SHA-256 hash.
pub fn generate_id(primitives: &dyn Primitives, input: &[u8]) -> String {
    generate_id_from_hash(&sha256(primitives, input))
}

/// `GenerateIdFromHash()`: generates an id from the first [`ID_SIZE`] bytes
/// of a SHA-256 hash.
///
/// # Panics
///
/// Panics if `hash` has fewer than [`ID_SIZE`] bytes, as the C++ CHECK does.
pub fn generate_id_from_hash(hash: &[u8]) -> String {
    assert!(
        hash.len() >= ID_SIZE,
        "the hash must have at least {ID_SIZE} bytes"
    );
    // This is `HexEncode()` of the first bytes, followed by the alphabet
    // conversion: each nibble becomes 'a' plus its value.
    let mut out = String::with_capacity(ID_SIZE * 2);
    for &byte in hash.iter().take(ID_SIZE) {
        out.push(char::from(b'a' + (byte >> 4)));
        out.push(char::from(b'a' + (byte & 0x0f)));
    }
    out
}

/// `GenerateIdFromHex()`: converts a hexadecimal string to an id. Each byte of
/// the input is mapped on its own, so the output has the input's length in
/// bytes.
pub fn generate_id_from_hex(input: &[u8]) -> String {
    input
        .iter()
        .map(|&byte| char::from(convert_hex_byte_to_id_alphabet(byte)))
        .collect()
}

/// `GenerateIdForPath()`: generates an id for an unpacked extension in the
/// given path, from the path's bytes.
pub fn generate_id_for_path(primitives: &dyn Primitives, path: &Path) -> String {
    let normalized = maybe_normalize_path(path);
    generate_id(primitives, normalized.as_os_str().as_encoded_bytes())
}

/// `HashedIdInHex()`: the SHA-1 hash of the id, in upper-case hexadecimal.
pub fn hashed_id_in_hex(primitives: &dyn ObsoletePrimitives, id: &[u8]) -> String {
    hex_encode_upper(&Sha1::hash(primitives, id))
}

/// `HashedIdInHexSha256()`: the SHA-256 hash of the id, in upper-case
/// hexadecimal.
pub fn hashed_id_in_hex_sha256(primitives: &dyn Primitives, id: &[u8]) -> String {
    hex_encode_upper(&sha256(primitives, id))
}

/// `MaybeNormalizePath()`. On Windows the C++ upper-cases a drive letter; that
/// branch is not ported, since it is only compiled for Windows. On other
/// systems the path is returned as it is.
pub fn maybe_normalize_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// `IdIsValid()`: an id has `2 * ID_SIZE` bytes, and each byte is 'a' to 'p'
/// after ASCII lower-casing.
pub fn id_is_valid(id: &[u8]) -> bool {
    if id.len() != ID_SIZE * 2 {
        return false;
    }
    id.iter()
        .all(|ch| (b'a'..=b'p').contains(&ch.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crypto_obsolete_s1::primitives::ObsoletePrimitives;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg, ReferencePrimitives};

    // The public key info of a test key, as in the C++ test.
    const PUBLIC_KEY_INFO: &[u8] = &[
        0x30, 0x81, 0x9f, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01,
        0x01, 0x05, 0x00, 0x03, 0x81, 0x8d, 0x00, 0x30, 0x81, 0x89, 0x02, 0x81, 0x81, 0x00, 0xb8,
        0x7f, 0x2b, 0x20, 0xdc, 0x7c, 0x9b, 0x0c, 0xdc, 0x51, 0x61, 0x99, 0x0d, 0x36, 0x0f, 0xd4,
        0x66, 0x88, 0x08, 0x55, 0x84, 0xd5, 0x3a, 0xbf, 0x2b, 0xa4, 0x64, 0x85, 0x7b, 0x0c, 0x04,
        0x13, 0x3f, 0x8d, 0xf4, 0xbc, 0x38, 0x0d, 0x49, 0xfe, 0x6b, 0xc4, 0x5a, 0xb0, 0x40, 0x53,
        0x3a, 0xd7, 0x66, 0x09, 0x0f, 0x9e, 0x36, 0x74, 0x30, 0xda, 0x8a, 0x31, 0x4f, 0x1f, 0x14,
        0x50, 0xd7, 0xc7, 0x20, 0x94, 0x17, 0xde, 0x4e, 0xb9, 0x57, 0x5e, 0x7e, 0x0a, 0xe5, 0xb2,
        0x65, 0x7a, 0x89, 0x4e, 0xb6, 0x47, 0xff, 0x1c, 0xbd, 0xb7, 0x38, 0x13, 0xaf, 0x47, 0x85,
        0x84, 0x32, 0x33, 0xf3, 0x17, 0x49, 0xbf, 0xe9, 0x96, 0xd0, 0xd6, 0x14, 0x6f, 0x13, 0x8d,
        0xc5, 0xfc, 0x2c, 0x72, 0xba, 0xac, 0xea, 0x7e, 0x18, 0x53, 0x56, 0xa6, 0x83, 0xa2, 0xce,
        0x93, 0x93, 0xe7, 0x1f, 0x0f, 0xe6, 0x0f, 0x02, 0x03, 0x01, 0x00, 0x01,
    ];

    /// SHA-1 for the tests, from the reference implementation. The hash is
    /// buffered and computed at `finish()`.
    struct BufferedSha1 {
        data: Vec<u8>,
    }

    impl HashState for BufferedSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }

        fn digest_size(&self) -> usize {
            Alg::Sha1.digest_len()
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(BufferedSha1 {
                data: self.data.clone(),
            })
        }
    }

    struct ReferenceObsolete;

    impl ObsoletePrimitives for ReferenceObsolete {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(BufferedSha1 { data: Vec::new() })
        }

        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests");
        }

        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests");
        }
    }

    #[test]
    fn generate_id() {
        let primitives = ReferencePrimitives;
        // Test span-based API.
        assert_eq!(
            "melddjfinppjdikinhbgehiennejpfhp",
            super::generate_id(&primitives, PUBLIC_KEY_INFO)
        );

        // Test string_view-based API.
        assert_eq!(
            "melddjfinppjdikinhbgehiennejpfhp",
            super::generate_id(&primitives, PUBLIC_KEY_INFO)
        );

        assert_eq!(
            "jpignaibiiemhngfjkcpokkamffknabf",
            super::generate_id(&primitives, b"test")
        );
        assert_eq!(
            "ncocknphbhhlhkikpnnlmbcnbgdempcd",
            super::generate_id(&primitives, b"_")
        );

        assert_eq!(
            "jimneklojkjdibfkgiiophfhjhbdgcfi",
            super::generate_id(
                &primitives,
                b"this_string_is_longer_than_a_single_sha256_hash_digest"
            )
        );
    }

    #[test]
    fn generate_id_from_hash() {
        assert_eq!(
            "daibjpdaanagajckigeiigphanababab",
            super::generate_id_from_hash(PUBLIC_KEY_INFO)
        );
    }

    #[test]
    fn generate_id_from_hex() {
        assert_eq!("a", super::generate_id_from_hex(b"_"));
        assert_eq!(
            "bjbdkfoakgmkndalgpadobhgbhhoanhongcmfnghaakjmggnkffgnhmdpfngkeho",
            super::generate_id_from_hex(
                b"1913a5e0a6cad30b6f03e176177e0d7ed62c5d6700a9c66da556d7c3f5d6a47e"
            )
        );
    }

    #[test]
    fn generate_id_for_path() {
        let primitives = ReferencePrimitives;
        let generated = super::generate_id_for_path(&primitives, Path::new("/path/to/file.ext"));
        // The Windows expectation is "jjlkojfgbeklddcpckipekckcmgcbfjn"; this
        // port only runs the non-Windows branch.
        assert_eq!("lnkgfdknojmdambfcanadbhmfjfljobb", generated);
    }

    #[test]
    fn hashed_id_in_hex() {
        let obsolete = ReferenceObsolete;
        let primitives = ReferencePrimitives;
        let extension_id = b"abcdefghijklmnopabcdefghijklmnop";
        assert_eq!(
            "ACD66AF886BA7B085B41B4382BC39D1855BC18FE",
            super::hashed_id_in_hex(&obsolete, extension_id)
        );
        assert_eq!(
            "DF43A9994ADFFA1484525827764397252D90EF618363E5D381A158AC38B11A8A",
            super::hashed_id_in_hex_sha256(&primitives, extension_id)
        );
    }

    #[test]
    fn id_is_valid() {
        assert!(super::id_is_valid(b"melddjfinppjdikinhbgehiennejpfhp"));
        assert!(super::id_is_valid(b"MELDDJFINPPJDIKINHBGEHIENNEJPFHP"));
        assert!(!super::id_is_valid(b"melddjfinppjdikinhbgehiennejpfh"));
        assert!(!super::id_is_valid(b"melddjfinppjdikinhbgehiennejpfhq"));
    }
}
