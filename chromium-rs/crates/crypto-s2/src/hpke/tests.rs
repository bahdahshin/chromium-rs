// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the failure-path tests of `crypto/hpke_unittest.cc`.
//!
//! The HPKE functions here are the library's: [`FakeKeyLibrary`] implements
//! [`HpkeLibrary`] with a stand-in that is not HPKE. Its context is the identity
//! function, so these tests check only what this crate does before and around
//! the library calls: the key types, the mode checks, the length checks and the
//! order of the calls. The tests count the calls to the library's context setup,
//! so that a rejection made before the library is reached is visible.

use super::*;
use crate::keypair::{PrivateKey, PublicKey};
use crate::test_support::FakeKeyLibrary;
use std::cell::Cell;

thread_local! {
    /// The number of context setups the stand-in library has done on this thread.
    static SETUP_CALLS: Cell<usize> = const { Cell::new(0) };
}

fn record_setup() {
    SETUP_CALLS.with(|calls| calls.set(calls.get() + 1));
}

fn setup_calls() -> usize {
    SETUP_CALLS.with(Cell::get)
}

/// The HPKE algorithms of the stand-in: the KEM and AEAD handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FakeKem {
    X25519,
    MlKem768,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FakeAead {
    ChaCha20Poly1305,
    Aes128Gcm,
    Aes256Gcm,
}

/// The stand-in `EVP_HPKE_KEY`: the raw private key, which is checked for size.
#[derive(Debug)]
pub(crate) struct FakeHpkeKey {
    raw_len: usize,
}

/// The encapsulated secret size of each KEM.
fn enc_len(kem: FakeKem) -> usize {
    match kem {
        FakeKem::X25519 => 32,
        FakeKem::MlKem768 => 1088,
    }
}

/// The raw private key size of each KEM: the scalar, or the ML-KEM seed.
fn private_len(kem: FakeKem) -> usize {
    match kem {
        FakeKem::X25519 => 32,
        FakeKem::MlKem768 => 64,
    }
}

impl HpkeLibrary for FakeKeyLibrary {
    type Kem = FakeKem;
    type Aead = FakeAead;
    type HpkeKey = FakeHpkeKey;
    type Context = ();

    fn kem_x25519_hkdf_sha256(&self) -> FakeKem {
        FakeKem::X25519
    }

    fn kem_mlkem768(&self) -> FakeKem {
        FakeKem::MlKem768
    }

    fn aead_chacha20_poly1305(&self) -> FakeAead {
        FakeAead::ChaCha20Poly1305
    }

    fn aead_aes_128_gcm(&self) -> FakeAead {
        FakeAead::Aes128Gcm
    }

    fn aead_aes_256_gcm(&self) -> FakeAead {
        FakeAead::Aes256Gcm
    }

    fn kem_enc_len(&self, kem: FakeKem) -> usize {
        enc_len(kem)
    }

    fn key_init(&self, kem: FakeKem, raw_private_key: &[u8]) -> Option<FakeHpkeKey> {
        (raw_private_key.len() == private_len(kem)).then_some(FakeHpkeKey {
            raw_len: raw_private_key.len(),
        })
    }

    /// The stand-in encapsulated secret is constant bytes of the real size.
    fn setup_sender(
        &self,
        kem: FakeKem,
        _aead: FakeAead,
        _peer_public_key: &[u8],
        _info: &[u8],
    ) -> Option<(Vec<u8>, ())> {
        record_setup();
        Some((vec![0xee; enc_len(kem)], ()))
    }

    fn setup_auth_sender(
        &self,
        sender_key: &FakeHpkeKey,
        _aead: FakeAead,
        _peer_public_key: &[u8],
        _info: &[u8],
    ) -> Option<(Vec<u8>, ())> {
        record_setup();
        (sender_key.raw_len == private_len(FakeKem::X25519))
            .then(|| (vec![0xee; enc_len(FakeKem::X25519)], ()))
    }

    fn setup_recipient(
        &self,
        _key: &FakeHpkeKey,
        _aead: FakeAead,
        _enc: &[u8],
        _info: &[u8],
    ) -> Option<()> {
        record_setup();
        Some(())
    }

    fn setup_auth_recipient(
        &self,
        _key: &FakeHpkeKey,
        _aead: FakeAead,
        _enc: &[u8],
        _info: &[u8],
        _peer_public_key: &[u8],
    ) -> Option<()> {
        record_setup();
        Some(())
    }

    fn ctx_seal(&self, _ctx: &mut (), plaintext: &[u8], _ad: &[u8]) -> Option<Vec<u8>> {
        Some(plaintext.to_vec())
    }

    fn ctx_open(&self, _ctx: &mut (), ciphertext: &[u8], _ad: &[u8]) -> Option<Vec<u8>> {
        Some(ciphertext.to_vec())
    }
}

fn x25519_params() -> HpkeParams {
    HpkeParams {
        kem: KemType::X25519HkdfSha256,
        kdf: KdfType::HkdfSha256,
        aead: AeadType::ChaCha20Poly1305,
    }
}

fn mlkem_params() -> HpkeParams {
    HpkeParams {
        kem: KemType::Mlkem768,
        kdf: KdfType::HkdfSha256,
        aead: AeadType::ChaCha20Poly1305,
    }
}

#[test]
fn auth_open_too_short_encrypted_data() {
    let lib = FakeKeyLibrary;
    let recipient_key = PrivateKey::generate_x25519(&lib);
    let sender_key = PrivateKey::generate_x25519(&lib);
    let sender_pub = PublicKey::from_private_key(&lib, &sender_key);
    let too_short_data = [1, 2, 3];
    let before = setup_calls();
    let decrypted = auth_open(
        &lib,
        &x25519_params(),
        &recipient_key,
        &sender_pub,
        &too_short_data,
        &[],
        &[],
    );
    assert!(decrypted.is_none());
    assert_eq!(setup_calls(), before, "rejected before any context setup");
}

#[test]
fn open_too_short_encrypted_data_mlkem768() {
    let lib = FakeKeyLibrary;
    let recipient_key = PrivateKey::generate_mlkem768(&lib);
    let too_short_data = vec![0; 1087];
    let before = setup_calls();
    let decrypted = open(
        &lib,
        &mlkem_params(),
        &recipient_key,
        &too_short_data,
        &[],
        &[],
    );
    assert!(decrypted.is_none());
    assert_eq!(setup_calls(), before, "rejected before any context setup");
}

#[test]
fn auth_mode_unsupported_mlkem768() {
    let lib = FakeKeyLibrary;
    let params = mlkem_params();
    let sender_key = PrivateKey::generate_mlkem768(&lib);
    let sender_pub = PublicKey::from_private_key(&lib, &sender_key);
    let recipient_key = PrivateKey::generate_mlkem768(&lib);
    let recipient_pub = PublicKey::from_private_key(&lib, &recipient_key);
    let plaintext = [1, 2, 3, 4, 5];
    let info = [6, 7, 8];

    // ML-KEM does not support Auth mode for HPKE.
    let before = setup_calls();
    assert!(auth_seal(
        &lib,
        &params,
        &sender_key,
        &recipient_pub,
        &plaintext,
        &info,
        &[]
    )
    .is_none());
    assert_eq!(setup_calls(), before, "rejected before any context setup");

    // A base-mode sealed payload has the valid length (at least 1088 bytes), so
    // AuthOpen rejects ML-KEM because of its mode, not because of the length.
    let base_encrypted = seal(&lib, &params, &recipient_pub, &plaintext, &info, &[])
        .expect("base-mode seal with ML-KEM");
    assert!(base_encrypted.len() >= 1088);
    let before = setup_calls();
    assert!(auth_open(
        &lib,
        &params,
        &recipient_key,
        &sender_pub,
        &base_encrypted,
        &info,
        &[]
    )
    .is_none());
    assert_eq!(setup_calls(), before, "rejected before any context setup");
}

#[test]
fn mismatched_key_types() {
    let lib = FakeKeyLibrary;
    let x25519_params = x25519_params();
    let mlkem_params = mlkem_params();
    let x25519_priv = PrivateKey::generate_x25519(&lib);
    let x25519_pub = PublicKey::from_private_key(&lib, &x25519_priv);
    let mlkem_priv = PrivateKey::generate_mlkem768(&lib);
    let mlkem_pub = PublicKey::from_private_key(&lib, &mlkem_priv);
    let plaintext = [1, 2, 3, 4, 5];
    let dummy_ciphertext = vec![0; 2000];

    let before = setup_calls();
    // Base mode with mismatched key types.
    assert!(seal(&lib, &x25519_params, &mlkem_pub, &plaintext, &[], &[]).is_none());
    assert!(seal(&lib, &mlkem_params, &x25519_pub, &plaintext, &[], &[]).is_none());
    assert!(open(
        &lib,
        &x25519_params,
        &mlkem_priv,
        &dummy_ciphertext,
        &[],
        &[]
    )
    .is_none());
    assert!(open(
        &lib,
        &mlkem_params,
        &x25519_priv,
        &dummy_ciphertext,
        &[],
        &[]
    )
    .is_none());
    // Auth mode with X25519 params but ML-KEM keys.
    assert!(auth_seal(
        &lib,
        &x25519_params,
        &mlkem_priv,
        &x25519_pub,
        &plaintext,
        &[],
        &[]
    )
    .is_none());
    assert!(auth_seal(
        &lib,
        &x25519_params,
        &x25519_priv,
        &mlkem_pub,
        &plaintext,
        &[],
        &[]
    )
    .is_none());
    assert!(auth_open(
        &lib,
        &x25519_params,
        &mlkem_priv,
        &x25519_pub,
        &dummy_ciphertext,
        &[],
        &[]
    )
    .is_none());
    assert!(auth_open(
        &lib,
        &x25519_params,
        &x25519_priv,
        &mlkem_pub,
        &dummy_ciphertext,
        &[],
        &[]
    )
    .is_none());
    assert_eq!(setup_calls(), before, "rejected before any context setup");
}
