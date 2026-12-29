// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto/hpke.h` and `crypto/hpke.cc`: one-shot HPKE (RFC 9180) in Base and
//! Auth modes.
//!
//! Only the modes and parameters that Chromium uses are here. The HPKE
//! primitives come from the caller through [`HpkeLibrary`], which also gives the
//! key handles of [`KeyLibrary`].

use crate::check;
use crate::keypair::{KeyLibrary, PrivateKey, PublicKey};

/// `crypto::hpke::KemType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KemType {
    X25519HkdfSha256,
    /// ML-KEM-768 supports only Base mode, not Auth mode.
    Mlkem768,
}

/// `crypto::hpke::KdfType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KdfType {
    HkdfSha256,
}

/// `crypto::hpke::AeadType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AeadType {
    ChaCha20Poly1305,
    Aes128Gcm,
    Aes256Gcm,
}

/// `crypto::hpke::HpkeParams`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HpkeParams {
    pub kem: KemType,
    pub kdf: KdfType,
    pub aead: AeadType,
}

/// The HPKE functions of the library, and its key and context handles.
///
/// `Kem` and `Aead` are the library's handles for the algorithms, as
/// `EVP_HPKE_KEM` and `EVP_HPKE_AEAD` are. `HpkeKey` is an `EVP_HPKE_KEY`, and
/// `Context` an `EVP_HPKE_CTX`. The KDF is always HKDF-SHA256.
pub trait HpkeLibrary: KeyLibrary {
    /// `EVP_HPKE_KEM`.
    type Kem: Copy;
    /// `EVP_HPKE_AEAD`.
    type Aead: Copy;
    /// `EVP_HPKE_KEY`.
    type HpkeKey;
    /// `EVP_HPKE_CTX`.
    type Context;

    /// `EVP_hpke_x25519_hkdf_sha256`.
    fn kem_x25519_hkdf_sha256(&self) -> Self::Kem;
    /// `EVP_hpke_mlkem768`.
    fn kem_mlkem768(&self) -> Self::Kem;
    /// `EVP_hpke_chacha20_poly1305`.
    fn aead_chacha20_poly1305(&self) -> Self::Aead;
    /// `EVP_hpke_aes_128_gcm`.
    fn aead_aes_128_gcm(&self) -> Self::Aead;
    /// `EVP_hpke_aes_256_gcm`.
    fn aead_aes_256_gcm(&self) -> Self::Aead;
    /// `EVP_HPKE_KEM_enc_len`.
    fn kem_enc_len(&self, kem: Self::Kem) -> usize;
    /// `EVP_HPKE_KEY_init` with a raw private key.
    fn key_init(&self, kem: Self::Kem, raw_private_key: &[u8]) -> Option<Self::HpkeKey>;
    /// `EVP_HPKE_CTX_setup_sender`. Returns the encapsulated secret and the
    /// context.
    fn setup_sender(
        &self,
        kem: Self::Kem,
        aead: Self::Aead,
        peer_public_key: &[u8],
        info: &[u8],
    ) -> Option<(Vec<u8>, Self::Context)>;
    /// `EVP_HPKE_CTX_setup_auth_sender`. Returns the encapsulated secret and the
    /// context.
    fn setup_auth_sender(
        &self,
        sender_key: &Self::HpkeKey,
        aead: Self::Aead,
        peer_public_key: &[u8],
        info: &[u8],
    ) -> Option<(Vec<u8>, Self::Context)>;
    /// `EVP_HPKE_CTX_setup_recipient`.
    fn setup_recipient(
        &self,
        key: &Self::HpkeKey,
        aead: Self::Aead,
        enc: &[u8],
        info: &[u8],
    ) -> Option<Self::Context>;
    /// `EVP_HPKE_CTX_setup_auth_recipient`.
    fn setup_auth_recipient(
        &self,
        key: &Self::HpkeKey,
        aead: Self::Aead,
        enc: &[u8],
        info: &[u8],
        peer_public_key: &[u8],
    ) -> Option<Self::Context>;
    /// `EVP_HPKE_CTX_seal`. Returns the ciphertext with its tag, and advances the
    /// context.
    fn ctx_seal(&self, ctx: &mut Self::Context, plaintext: &[u8], ad: &[u8]) -> Option<Vec<u8>>;
    /// `EVP_HPKE_CTX_open`. Returns the plaintext, and advances the context.
    fn ctx_open(&self, ctx: &mut Self::Context, ciphertext: &[u8], ad: &[u8]) -> Option<Vec<u8>>;
}

/// `ParamsAreSupported`.
fn params_are_supported(params: &HpkeParams) -> bool {
    matches!(params.kem, KemType::X25519HkdfSha256 | KemType::Mlkem768)
        && params.kdf == KdfType::HkdfSha256
        && matches!(
            params.aead,
            AeadType::ChaCha20Poly1305 | AeadType::Aes128Gcm | AeadType::Aes256Gcm
        )
}

/// `GetKem`.
pub fn get_kem<H: HpkeLibrary>(lib: &H, kem: KemType) -> H::Kem {
    match kem {
        KemType::X25519HkdfSha256 => lib.kem_x25519_hkdf_sha256(),
        KemType::Mlkem768 => lib.kem_mlkem768(),
    }
}

/// `GetAead`.
pub fn get_aead<H: HpkeLibrary>(lib: &H, aead: AeadType) -> H::Aead {
    match aead {
        AeadType::ChaCha20Poly1305 => lib.aead_chacha20_poly1305(),
        AeadType::Aes128Gcm => lib.aead_aes_128_gcm(),
        AeadType::Aes256Gcm => lib.aead_aes_256_gcm(),
    }
}

/// `ExportPrivateKeyRaw`. `None` if the key is not of the type of `kem`.
pub fn export_private_key_raw<H: HpkeLibrary>(
    lib: &H,
    kem: KemType,
    key: &PrivateKey<H::Key>,
) -> Option<Vec<u8>> {
    match kem {
        KemType::X25519HkdfSha256 => {
            if !key.is_x25519(lib) {
                return None;
            }
            Some(key.to_x25519_private_key(lib).to_vec())
        }
        KemType::Mlkem768 => {
            if !key.is_mlkem768(lib) {
                return None;
            }
            Some(key.to_mlkem768_private_key(lib).to_vec())
        }
    }
}

/// `ExportPublicKeyRaw`. `None` if the key is not of the type of `kem`.
pub fn export_public_key_raw<H: HpkeLibrary>(
    lib: &H,
    kem: KemType,
    key: &PublicKey<H::Key>,
) -> Option<Vec<u8>> {
    match kem {
        KemType::X25519HkdfSha256 => {
            if !key.is_x25519(lib) {
                return None;
            }
            Some(key.to_x25519_public_key(lib).to_vec())
        }
        KemType::Mlkem768 => {
            if !key.is_mlkem768(lib) {
                return None;
            }
            Some(key.to_mlkem768_public_key(lib).to_vec())
        }
    }
}

/// `SealInternal`. `encrypted_data` holds the encapsulated secret, and the
/// ciphertext is appended to it.
fn seal_internal<H: HpkeLibrary>(
    lib: &H,
    ctx: &mut H::Context,
    mut encrypted_data: Vec<u8>,
    plaintext: &[u8],
    ad: &[u8],
) -> Option<Vec<u8>> {
    let ciphertext = lib.ctx_seal(ctx, plaintext, ad)?;
    encrypted_data.extend_from_slice(&ciphertext);
    Some(encrypted_data)
}

/// `OpenInternal`.
fn open_internal<H: HpkeLibrary>(
    lib: &H,
    ctx: &mut H::Context,
    ciphertext: &[u8],
    ad: &[u8],
) -> Option<Vec<u8>> {
    lib.ctx_open(ctx, ciphertext, ad)
}

/// `AuthSeal`: one-shot encryption in Auth mode. The output is the encapsulated
/// secret followed by the ciphertext. ML-KEM is not supported in Auth mode.
///
/// # Panics
///
/// Panics if `params` is not supported, or if the library fails to load the
/// sender key.
pub fn auth_seal<H: HpkeLibrary>(
    lib: &H,
    params: &HpkeParams,
    sender: &PrivateKey<H::Key>,
    recipient: &PublicKey<H::Key>,
    plaintext: &[u8],
    info: &[u8],
    ad: &[u8],
) -> Option<Vec<u8>> {
    assert!(params_are_supported(params), "CHECK(ParamsAreSupported)");
    // ML-KEM does not support authenticated encapsulation/decapsulation in HPKE.
    if params.kem != KemType::X25519HkdfSha256 {
        return None;
    }
    let kem = get_kem(lib, params.kem);
    let sender_priv_raw = export_private_key_raw(lib, params.kem, sender);
    let recipient_pub_raw = export_public_key_raw(lib, params.kem, recipient);
    let (sender_priv_raw, recipient_pub_raw) = match (sender_priv_raw, recipient_pub_raw) {
        (Some(sender_priv_raw), Some(recipient_pub_raw)) => (sender_priv_raw, recipient_pub_raw),
        _ => return None,
    };
    // Failure here would likely be due to an invalid key or out of memory.
    let sender_key = check(lib.key_init(kem, &sender_priv_raw), "EVP_HPKE_KEY_init");
    let aead = get_aead(lib, params.aead);
    let (encrypted_data, mut ctx) =
        lib.setup_auth_sender(&sender_key, aead, &recipient_pub_raw, info)?;
    seal_internal(lib, &mut ctx, encrypted_data, plaintext, ad)
}

/// `AuthOpen`: one-shot decryption in Auth mode. `encrypted_data` holds the
/// encapsulated secret followed by the ciphertext.
///
/// # Panics
///
/// Panics if `params` is not supported, or if the library fails to load the
/// recipient key.
pub fn auth_open<H: HpkeLibrary>(
    lib: &H,
    params: &HpkeParams,
    recipient: &PrivateKey<H::Key>,
    sender: &PublicKey<H::Key>,
    encrypted_data: &[u8],
    info: &[u8],
    ad: &[u8],
) -> Option<Vec<u8>> {
    assert!(params_are_supported(params), "CHECK(ParamsAreSupported)");
    // ML-KEM does not support authenticated encapsulation/decapsulation in HPKE.
    if params.kem != KemType::X25519HkdfSha256 {
        return None;
    }
    let kem = get_kem(lib, params.kem);
    let enc_len = lib.kem_enc_len(kem);
    if encrypted_data.len() < enc_len {
        return None;
    }
    let recipient_priv_raw = export_private_key_raw(lib, params.kem, recipient);
    let sender_pub_raw = export_public_key_raw(lib, params.kem, sender);
    let (recipient_priv_raw, sender_pub_raw) = match (recipient_priv_raw, sender_pub_raw) {
        (Some(recipient_priv_raw), Some(sender_pub_raw)) => (recipient_priv_raw, sender_pub_raw),
        _ => return None,
    };
    let recipient_key = check(lib.key_init(kem, &recipient_priv_raw), "EVP_HPKE_KEY_init");
    let (enc, ciphertext) = encrypted_data.split_at_checked(enc_len)?;
    let aead = get_aead(lib, params.aead);
    let mut ctx = lib.setup_auth_recipient(&recipient_key, aead, enc, info, &sender_pub_raw)?;
    open_internal(lib, &mut ctx, ciphertext, ad)
}

/// `Seal`: one-shot encryption in Base mode. The output is the encapsulated
/// secret followed by the ciphertext.
///
/// # Panics
///
/// Panics if `params` is not supported.
pub fn seal<H: HpkeLibrary>(
    lib: &H,
    params: &HpkeParams,
    recipient: &PublicKey<H::Key>,
    plaintext: &[u8],
    info: &[u8],
    ad: &[u8],
) -> Option<Vec<u8>> {
    assert!(params_are_supported(params), "CHECK(ParamsAreSupported)");
    let kem = get_kem(lib, params.kem);
    let recipient_pub_raw = export_public_key_raw(lib, params.kem, recipient)?;
    let aead = get_aead(lib, params.aead);
    let (encrypted_data, mut ctx) = lib.setup_sender(kem, aead, &recipient_pub_raw, info)?;
    seal_internal(lib, &mut ctx, encrypted_data, plaintext, ad)
}

/// `Open`: one-shot decryption in Base mode. `encrypted_data` holds the
/// encapsulated secret followed by the ciphertext.
///
/// # Panics
///
/// Panics if `params` is not supported, or if the library fails to load the
/// receiver key.
pub fn open<H: HpkeLibrary>(
    lib: &H,
    params: &HpkeParams,
    receiver: &PrivateKey<H::Key>,
    encrypted_data: &[u8],
    info: &[u8],
    ad: &[u8],
) -> Option<Vec<u8>> {
    assert!(params_are_supported(params), "CHECK(ParamsAreSupported)");
    let kem = get_kem(lib, params.kem);
    let enc_len = lib.kem_enc_len(kem);
    if encrypted_data.len() < enc_len {
        return None;
    }
    let receiver_priv_raw = export_private_key_raw(lib, params.kem, receiver)?;
    let receiver_key = check(lib.key_init(kem, &receiver_priv_raw), "EVP_HPKE_KEY_init");
    let (enc, ciphertext) = encrypted_data.split_at_checked(enc_len)?;
    let aead = get_aead(lib, params.aead);
    let mut ctx = lib.setup_recipient(&receiver_key, aead, enc, info)?;
    open_internal(lib, &mut ctx, ciphertext, ad)
}

#[cfg(test)]
mod tests;
