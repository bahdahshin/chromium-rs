// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! An RSA private key. Ports `remoting/base/rsa_key_pair.{h,cc}`.
//!
//! The key library (BoringSSL in C++) is a trait that the caller supplies, as
//! `crypto::keypair::KeyLibrary`. The signature primitives are a second trait.
//! `GenerateCertificate` is not ported; see `missing` in PORTED.tsv.

use std::rc::Rc;

use chromium_base::strings::{base64_decode, base64_encode};
use crypto_obsolete_s1::primitives::SignPrimitives;
use crypto_obsolete_s1::sign::{sign, SignatureKind};
use crypto_s2::keypair::{KeyLibrary, PrivateKey};

/// An RSA key pair. The library is shared, since the key needs it for
/// every operation.
pub struct RsaKeyPair<L: KeyLibrary> {
    lib: Rc<L>,
    key: PrivateKey<L::Key>,
}

impl<L: KeyLibrary> RsaKeyPair<L> {
    /// Generates a new random private key.
    pub fn generate(lib: Rc<L>) -> Rc<Self> {
        let key = PrivateKey::generate_rsa_2048(&*lib);
        Rc::new(Self { lib, key })
    }

    /// Loads a private key from a base64-encoded string. Returns `None` if
    /// the string is not base64 or the key is not valid.
    pub fn from_string(lib: Rc<L>, key_base64: &str) -> Option<Rc<Self>> {
        let key_bytes = base64_decode(key_base64)?;
        let key = PrivateKey::from_private_key_info(&*lib, &key_bytes)?;
        Some(Rc::new(Self { lib, key }))
    }

    /// The base64-encoded private key.
    pub fn to_base64_string(&self) -> String {
        base64_encode(&self.key.to_private_key_info(&*self.lib))
    }

    /// The base64-encoded public key.
    pub fn get_public_key(&self) -> String {
        base64_encode(&self.key.to_subject_public_key_info(&*self.lib))
    }

    /// Signs `data` with RSA-PSS and SHA-256. The primitives are supplied by
    /// the caller, and must work with the key library of this pair.
    ///
    /// # Panics
    ///
    /// Panics if the primitive fails (`CHECK` in C++).
    pub fn sign<P: SignPrimitives<PrivateKey = L::Key>>(
        &self,
        primitives: &P,
        data: &[u8],
    ) -> Vec<u8> {
        sign(
            primitives,
            SignatureKind::RsaPssSha256,
            self.key.key(),
            data,
        )
    }

    /// The underlying key.
    pub fn private_key(&self) -> &L::Key {
        self.key.key()
    }
}
