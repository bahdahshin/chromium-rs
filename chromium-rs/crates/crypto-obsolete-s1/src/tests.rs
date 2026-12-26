// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of this crate.
//!
//! The fakes do not hash or sign. [`FakeObsolete`] answers each hash or MAC
//! from a table of known answers, which the test fills in. [`FakeSignPrimitives`]
//! makes a signature that is the key tag followed by the signed message. Both
//! check that the port calls the primitives with the right inputs and uses the
//! answers in the right way.

use crate::primitives::{DigestContext, KeyType, ObsoletePrimitives, SignPrimitives};
use crypto_s1::primitives::{HashState, HmacState};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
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

/// The known answers that [`FakeObsolete`] returns.
#[derive(Default)]
pub struct Tables {
    /// `(input, digest)` for SHA-1.
    pub sha1: Vec<(Vec<u8>, Vec<u8>)>,
    /// `(input, digest)` for MD5.
    pub md5: Vec<(Vec<u8>, Vec<u8>)>,
    /// `(key, data, tag)` for HMAC-SHA1.
    pub hmac: Vec<(Vec<u8>, Vec<u8>, Vec<u8>)>,
}

/// A fake of [`ObsoletePrimitives`]. An input that is not in the tables gives an
/// empty answer, which the port rejects.
pub struct FakeObsolete {
    tables: Rc<Tables>,
}

impl FakeObsolete {
    /// Makes the fake, with the tables that `build` fills in.
    pub fn new(build: impl FnOnce(&mut Tables)) -> Self {
        let mut tables = Tables::default();
        build(&mut tables);
        Self {
            tables: Rc::new(tables),
        }
    }
}

#[derive(Clone, Copy)]
enum HashAlgorithm {
    Sha1,
    Md5,
}

struct FakeHash {
    tables: Rc<Tables>,
    algorithm: HashAlgorithm,
    data: Vec<u8>,
}

impl HashState for FakeHash {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        let table = match self.algorithm {
            HashAlgorithm::Sha1 => &self.tables.sha1,
            HashAlgorithm::Md5 => &self.tables.md5,
        };
        table
            .iter()
            .find(|(input, _)| *input == self.data)
            .map(|(_, digest)| digest.clone())
            .unwrap_or_default()
    }

    fn digest_size(&self) -> usize {
        match self.algorithm {
            HashAlgorithm::Sha1 => 20,
            HashAlgorithm::Md5 => 16,
        }
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(FakeHash {
            tables: Rc::clone(&self.tables),
            algorithm: self.algorithm,
            data: self.data.clone(),
        })
    }
}

struct FakeHmac {
    tables: Rc<Tables>,
    key: Vec<u8>,
    data: Vec<u8>,
}

impl HmacState for FakeHmac {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        self.tables
            .hmac
            .iter()
            .find(|(key, data, _)| *key == self.key && *data == self.data)
            .map(|(_, _, tag)| tag.clone())
            .unwrap_or_default()
    }
}

impl ObsoletePrimitives for FakeObsolete {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(FakeHash {
            tables: Rc::clone(&self.tables),
            algorithm: HashAlgorithm::Sha1,
            data: Vec::new(),
        })
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        Box::new(FakeHash {
            tables: Rc::clone(&self.tables),
            algorithm: HashAlgorithm::Md5,
            data: Vec::new(),
        })
    }

    fn hmac_sha1_start(&self, key: &[u8]) -> Box<dyn HmacState> {
        Box::new(FakeHmac {
            tables: Rc::clone(&self.tables),
            key: key.to_vec(),
            data: Vec::new(),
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

    fn set_rsa_pss(&mut self, _mgf1_md: HashKind) -> bool {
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
