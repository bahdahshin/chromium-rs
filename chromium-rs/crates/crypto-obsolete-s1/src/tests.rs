// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of this crate.
//!
//! [`FakeObsolete`] computes SHA-1, MD5 and HMAC-SHA1 with the [`reference`]
//! functions, which the known answers of the C++ tests check. The fakes do not
//! sign: [`FakeSignPrimitives`] makes a signature that is the key tag followed by
//! the signed message. Both check that the port calls the primitives with the
//! right inputs and uses the answers in the right way.

use crate::primitives::{DigestContext, KeyType, ObsoletePrimitives, SignPrimitives};
use crypto_s1::primitives::{HashState, HmacState};
use std::panic::{catch_unwind, AssertUnwindSafe};
use third_party_api::crypto::HashKind;

/// Decodes a hex string. Test helper.
pub fn hex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("valid hex"))
        .collect()
}

/// True if `f` panics. Test helper for the `CHECK` failures of C++.
pub fn panics<F: FnOnce()>(f: F) -> bool {
    catch_unwind(AssertUnwindSafe(f)).is_err()
}

/// Reference SHA-1, MD5 and HMAC-SHA1, written for these tests only. They are
/// checked against the known answers of the C++ tests, so the fake hashes are
/// real hashes.
pub mod reference {
    /// SHA-1 of `data` (FIPS 180-4).
    pub fn sha1(data: &[u8]) -> Vec<u8> {
        let mut h: [u32; 5] = [
            0x6745_2301,
            0xEFCD_AB89,
            0x98BA_DCFE,
            0x1032_5476,
            0xC3D2_E1F0,
        ];
        for block in padded(data, false).chunks_exact(64) {
            let mut w = [0u32; 80];
            for (i, word) in block.chunks_exact(4).enumerate().take(16) {
                w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
            for i in 16..80 {
                w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
            }
            let [mut a, mut b, mut c, mut d, mut e] = h;
            for (i, wi) in w.iter().enumerate() {
                let (f, k) = match i {
                    0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                    20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                    40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                    _ => (b ^ c ^ d, 0xCA62_C1D6),
                };
                let t = a
                    .rotate_left(5)
                    .wrapping_add(f)
                    .wrapping_add(e)
                    .wrapping_add(k)
                    .wrapping_add(*wi);
                e = d;
                d = c;
                c = b.rotate_left(30);
                b = a;
                a = t;
            }
            for (slot, value) in h.iter_mut().zip([a, b, c, d, e]) {
                *slot = slot.wrapping_add(value);
            }
        }
        h.iter().flat_map(|word| word.to_be_bytes()).collect()
    }

    /// MD5 of `data` (RFC 1321).
    pub fn md5(data: &[u8]) -> Vec<u8> {
        const SHIFTS: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
        let mut h: [u32; 4] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476];
        for block in padded(data, true).chunks_exact(64) {
            let mut m = [0u32; 16];
            for (i, word) in block.chunks_exact(4).enumerate().take(16) {
                m[i] = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
            }
            let [mut a, mut b, mut c, mut d] = h;
            for i in 0..64usize {
                let (f, g) = match i / 16 {
                    0 => ((b & c) | (!b & d), i),
                    1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                    2 => (b ^ c ^ d, (3 * i + 5) % 16),
                    _ => (c ^ (b | !d), (7 * i) % 16),
                };
                // K[i] = floor(2^32 * abs(sin(i + 1))), from RFC 1321.
                let k = (((i + 1) as f64).sin().abs() * 4_294_967_296.0) as u32;
                let f = f.wrapping_add(a).wrapping_add(k).wrapping_add(m[g]);
                a = d;
                d = c;
                c = b;
                b = b.wrapping_add(f.rotate_left(SHIFTS[(i / 16) * 4 + i % 4]));
            }
            for (slot, value) in h.iter_mut().zip([a, b, c, d]) {
                *slot = slot.wrapping_add(value);
            }
        }
        h.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    /// HMAC-SHA1 of `data` under `key` (RFC 2104).
    pub fn hmac_sha1(key: &[u8], data: &[u8]) -> Vec<u8> {
        let mut block_key = if key.len() > 64 {
            sha1(key)
        } else {
            key.to_vec()
        };
        block_key.resize(64, 0);
        let inner: Vec<u8> = block_key
            .iter()
            .map(|b| b ^ 0x36)
            .chain(data.iter().copied())
            .collect();
        let inner_digest = sha1(&inner);
        let outer: Vec<u8> = block_key
            .iter()
            .map(|b| b ^ 0x5c)
            .chain(inner_digest)
            .collect();
        sha1(&outer)
    }

    /// Message padding for a 64-byte block: a 0x80 byte, zeros, then the
    /// length in bits, big-endian for SHA-1 and little-endian for MD5.
    fn padded(data: &[u8], little_endian: bool) -> Vec<u8> {
        let bit_len = (data.len() as u64).wrapping_mul(8);
        let mut message = data.to_vec();
        message.push(0x80);
        while message.len() % 64 != 56 {
            message.push(0);
        }
        let length = if little_endian {
            bit_len.to_le_bytes()
        } else {
            bit_len.to_be_bytes()
        };
        message.extend_from_slice(&length);
        message
    }
}

/// A fake of [`ObsoletePrimitives`] whose hashes are the [`reference`] ones.
/// With [`FakeObsolete::with_wrong_digest_size`] every digest is three bytes
/// long, which the port must reject.
pub struct FakeObsolete {
    wrong_digest_size: bool,
}

impl FakeObsolete {
    /// The fake with the real hashes.
    pub fn new() -> Self {
        Self {
            wrong_digest_size: false,
        }
    }

    /// The fake whose digests have the wrong size.
    pub fn with_wrong_digest_size() -> Self {
        Self {
            wrong_digest_size: true,
        }
    }
}

#[derive(Clone, Copy)]
enum HashAlgorithm {
    Sha1,
    Md5,
}

#[derive(Clone)]
struct FakeHash {
    algorithm: HashAlgorithm,
    wrong_digest_size: bool,
    data: Vec<u8>,
}

impl HashState for FakeHash {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        if self.wrong_digest_size {
            return vec![1, 2, 3];
        }
        match self.algorithm {
            HashAlgorithm::Sha1 => reference::sha1(&self.data),
            HashAlgorithm::Md5 => reference::md5(&self.data),
        }
    }

    fn digest_size(&self) -> usize {
        match self.algorithm {
            HashAlgorithm::Sha1 => 20,
            HashAlgorithm::Md5 => 16,
        }
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(self.clone())
    }
}

struct FakeHmac {
    key: Vec<u8>,
    data: Vec<u8>,
    wrong_digest_size: bool,
}

impl HmacState for FakeHmac {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        if self.wrong_digest_size {
            return vec![1, 2, 3];
        }
        reference::hmac_sha1(&self.key, &self.data)
    }
}

impl ObsoletePrimitives for FakeObsolete {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(FakeHash {
            algorithm: HashAlgorithm::Sha1,
            wrong_digest_size: self.wrong_digest_size,
            data: Vec::new(),
        })
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        Box::new(FakeHash {
            algorithm: HashAlgorithm::Md5,
            wrong_digest_size: self.wrong_digest_size,
            data: Vec::new(),
        })
    }

    fn hmac_sha1_start(&self, key: &[u8]) -> Box<dyn HmacState> {
        Box::new(FakeHmac {
            key: key.to_vec(),
            data: Vec::new(),
            wrong_digest_size: self.wrong_digest_size,
        })
    }
}

/// A key of the fake signer. The key type decides what it can be used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FakeKey {
    pub key_type: KeyType,
}

/// An RSA key.
pub const FAKE_RSA: FakeKey = FakeKey {
    key_type: KeyType::Rsa,
};
/// An EC key.
pub const FAKE_EC: FakeKey = FakeKey {
    key_type: KeyType::Ec,
};
/// An Ed25519 key.
pub const FAKE_ED25519: FakeKey = FakeKey {
    key_type: KeyType::Ed25519,
};
/// An ML-DSA-44 key.
pub const FAKE_MLDSA44: FakeKey = FakeKey {
    key_type: KeyType::MlDsa44,
};
/// An ML-DSA-65 key.
pub const FAKE_MLDSA65: FakeKey = FakeKey {
    key_type: KeyType::MlDsa65,
};
/// An ML-DSA-87 key.
pub const FAKE_MLDSA87: FakeKey = FakeKey {
    key_type: KeyType::MlDsa87,
};

thread_local! {
    /// The MGF1 digests that `set_rsa_pss` was called with on this thread.
    static PSS_CALLS: std::cell::RefCell<Vec<HashKind>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Returns the MGF1 digests of the `set_rsa_pss` calls on this thread since the
/// last call, and clears them.
pub fn take_pss_calls() -> Vec<HashKind> {
    PSS_CALLS.with(|calls| std::mem::take(&mut *calls.borrow_mut()))
}

/// The tag that starts each fake signature.
fn key_tag(key_type: KeyType) -> u8 {
    match key_type {
        KeyType::Rsa => 1,
        KeyType::Ec => 2,
        KeyType::Ed25519 => 3,
        KeyType::MlDsa44 => 4,
        KeyType::MlDsa65 => 5,
        KeyType::MlDsa87 => 6,
        KeyType::Other => 7,
    }
}

/// A fake of [`SignPrimitives`] whose signature is the key tag followed by the
/// message.
pub struct FakeSignPrimitives;

/// The context of [`FakeSignPrimitives`].
struct FakeDigest {
    tag: u8,
    message: Vec<u8>,
}

impl FakeDigest {
    fn expected(&self, message: &[u8]) -> Vec<u8> {
        let mut signature = Vec::with_capacity(message.len() + 1);
        signature.push(self.tag);
        signature.extend_from_slice(message);
        signature
    }
}

impl DigestContext for FakeDigest {
    fn update(&mut self, data: &[u8]) -> bool {
        self.message.extend_from_slice(data);
        true
    }

    fn sign_final(&mut self) -> Option<Vec<u8>> {
        Some(self.expected(&self.message))
    }

    fn verify_final(&mut self, signature: &[u8]) -> bool {
        signature == self.expected(&self.message)
    }

    fn sign_oneshot(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        Some(self.expected(data))
    }

    fn verify_oneshot(&mut self, signature: &[u8], data: &[u8]) -> bool {
        signature == self.expected(data)
    }

    fn set_rsa_pss(&mut self, mgf1_md: HashKind) -> bool {
        PSS_CALLS.with(|calls| calls.borrow_mut().push(mgf1_md));
        true
    }
}

impl SignPrimitives for FakeSignPrimitives {
    type PrivateKey = FakeKey;
    type PublicKey = FakeKey;

    fn private_key_type(&self, key: &FakeKey) -> KeyType {
        key.key_type
    }

    fn public_key_type(&self, key: &FakeKey) -> KeyType {
        key.key_type
    }

    fn digest_sign_init(
        &self,
        key: &FakeKey,
        _md: Option<HashKind>,
    ) -> Option<Box<dyn DigestContext>> {
        Some(Box::new(FakeDigest {
            tag: key_tag(key.key_type),
            message: Vec::new(),
        }))
    }

    fn digest_verify_init(
        &self,
        key: &FakeKey,
        _md: Option<HashKind>,
    ) -> Option<Box<dyn DigestContext>> {
        Some(Box::new(FakeDigest {
            tag: key_tag(key.key_type),
            message: Vec::new(),
        }))
    }
}
