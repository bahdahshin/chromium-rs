// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/browser_actuator/colocation/colocation_proof_signer.{h,cc}`:
//! the signer of the co-location proofs. A profile has one signing key; its
//! public half is published in the local `DeviceInfo`.
//!
//! The signer is the trait [`ColocationProofSigner`]. Its implementation is
//! elsewhere, as the C++ class is abstract.

/// `browser_actuator::ColocationSignature`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColocationSignature {
    /// Serialized `tink.Keyset` with the signing key's public half, byte for
    /// byte as published in local `DeviceInfo` for that key.
    pub public_keyset: Vec<u8>,
    /// ECDSA-P256-SHA256 signature, DER encoded.
    pub der_signature: Vec<u8>,
}

impl ColocationSignature {
    /// `ColocationSignature(public_keyset, der_signature)`.
    pub fn new(public_keyset: Vec<u8>, der_signature: Vec<u8>) -> Self {
        Self {
            public_keyset,
            der_signature,
        }
    }
}

/// `browser_actuator::ColocationProofSigner`.
pub trait ColocationProofSigner {
    /// Ensures the profile has a co-location key and its public keyset is
    /// published in local `DeviceInfo`. Does nothing if a key is already
    /// published or is being created. A failed attempt leaves `DeviceInfo`
    /// unchanged; call again to retry.
    fn ensure_key_published(&mut self);

    /// Signs `payload` with the profile's existing key, and runs `callback`
    /// with the result, or with `None` if the profile has no key or signing
    /// fails. Call `ensure_key_published` first to create a key. `callback`
    /// may run before `sign` returns, and `sign` may be called again before an
    /// earlier `callback` has run.
    fn sign(&mut self, payload: &[u8], callback: Box<dyn FnOnce(Option<ColocationSignature>)>);

    /// Deletes the profile's co-location key and unpublishes its public
    /// keyset from local `DeviceInfo`, without generating a replacement key.
    /// Implementations are cheap and idempotent when no key exists.
    fn delete_key(&mut self);
}
