// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/hash_value.h` and `net/base/hash_value.cc`.

use chromium_base::strings::{base64_decode, base64_encode};

/// `net::SHA256HashValue`.
pub type SHA256HashValue = [u8; 32];

/// `net::HashValueTag`. SHA-256 is the only hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HashValueTag {
    HashValueSha256,
}

/// The size of a SHA-256 hash, `crypto::hash::kSha256Size`.
const SHA256_SIZE: usize = 32;

const SHA256_PREFIX: &str = "sha256/";

/// `net::HashValue`: a hash of a value, such as a public key, with its tag.
///
/// The derived order compares the tag first and then the bytes, as the C++
/// operators do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HashValue {
    tag: HashValueTag,
    fingerprint: SHA256HashValue,
}

/// `net::HashValueVector`.
pub type HashValueVector = Vec<HashValue>;

impl HashValue {
    /// `net::HashValue::HashValue`. Returns `None` where C++ fails a `CHECK`:
    /// when `hash` is not exactly 32 bytes.
    pub fn new(tag: HashValueTag, hash: &[u8]) -> Option<HashValue> {
        let fingerprint: SHA256HashValue = match tag {
            HashValueTag::HashValueSha256 => {
                if hash.len() != SHA256_SIZE {
                    return None;
                }
                let mut fingerprint = [0u8; SHA256_SIZE];
                fingerprint.copy_from_slice(hash);
                fingerprint
            }
        };
        Some(HashValue { tag, fingerprint })
    }

    /// `net::HashValue::FromString`. Parses `sha256/<base64>`. Returns `None`
    /// if the input is not valid.
    pub fn from_string(input: &str) -> Option<HashValue> {
        let base64_str = input.strip_prefix(SHA256_PREFIX)?;
        let decoded = base64_decode(base64_str)?;
        if decoded.len() != SHA256_SIZE {
            return None;
        }
        HashValue::new(HashValueTag::HashValueSha256, &decoded)
    }

    /// `net::HashValue::ToString`: `sha256/` and the base64 of the hash.
    pub fn to_string_form(&self) -> String {
        let base64_str = base64_encode(self.span());
        match self.tag {
            HashValueTag::HashValueSha256 => format!("{SHA256_PREFIX}{base64_str}"),
        }
    }

    /// `net::HashValue::span`: the bytes of the hash.
    pub fn span(&self) -> &[u8] {
        &self.fingerprint
    }

    /// `net::HashValue::sha256hashvalue`. The tag is always SHA-256, so this
    /// does not fail, unlike the `CHECK` in C++.
    pub fn sha256hashvalue(&self) -> &SHA256HashValue {
        &self.fingerprint
    }

    /// `net::HashValue::tag`.
    pub fn tag(&self) -> HashValueTag {
        self.tag
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAW_HASH: [u8; 32] = [
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
        0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e,
        0x1f, 0x20,
    ];

    const ENCODED_HASH: &str = "sha256/AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA=";

    #[test]
    fn from_and_to_string() {
        let h = HashValue::from_string(ENCODED_HASH);
        assert!(h.is_some());
        let Some(h) = h else { return };
        assert_eq!(h.span(), RAW_HASH);
        let r = h.to_string_form();
        assert_eq!(r, ENCODED_HASH);
        assert!(HashValue::from_string("sha256/foo").is_none());
    }

    #[test]
    fn new_rejects_wrong_size() {
        assert!(HashValue::new(HashValueTag::HashValueSha256, &[0u8; 31]).is_none());
        assert!(HashValue::new(HashValueTag::HashValueSha256, &RAW_HASH).is_some());
    }

    #[test]
    fn ordering_compares_tag_then_bytes() {
        let a = HashValue::new(HashValueTag::HashValueSha256, &[0u8; 32]);
        let b = HashValue::new(HashValueTag::HashValueSha256, &[1u8; 32]);
        assert!(a < b);
        assert!(b >= a);
        assert_eq!(a, a);
    }
}
