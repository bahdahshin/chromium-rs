// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto::sign`: one-shot and streaming signatures, with the key types that
//! each signature kind accepts. The SHA-1 kinds are deprecated.

use crate::primitives::{DigestContext, KeyType, SignPrimitives};
use third_party_api::crypto::HashKind;

/// `crypto::sign::SignatureKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureKind {
    /// Deprecated: do not use SHA-1.
    RsaPkcs1Sha1,
    RsaPkcs1Sha256,
    RsaPkcs1Sha384,
    RsaPkcs1Sha512,
    /// The RSA-PSS kinds use the named hash as both the hash function and the
    /// MGF, and use the default salt length.
    RsaPssSha256,
    RsaPssSha384,
    RsaPssSha512,
    /// Deprecated: do not use SHA-1.
    EcdsaSha1,
    EcdsaSha256,
    EcdsaSha384,
    EcdsaSha512,
    /// Cannot be used in streaming modes. It takes the whole message.
    Ed25519,
    /// Cannot be used in streaming modes. It takes the whole message.
    MlDsa44,
    MlDsa65,
    MlDsa87,
}

/// Whether a key is used in one call or in pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SignatureMode {
    OneShot,
    Streaming,
}

/// `CanUseKeyForSignatureKind`.
fn can_use_key_for_signature_kind(
    kind: SignatureKind,
    key_type: KeyType,
    mode: SignatureMode,
) -> bool {
    match kind {
        SignatureKind::RsaPkcs1Sha1
        | SignatureKind::RsaPkcs1Sha256
        | SignatureKind::RsaPkcs1Sha384
        | SignatureKind::RsaPkcs1Sha512
        | SignatureKind::RsaPssSha256
        | SignatureKind::RsaPssSha384
        | SignatureKind::RsaPssSha512 => key_type == KeyType::Rsa,
        SignatureKind::EcdsaSha1
        | SignatureKind::EcdsaSha256
        | SignatureKind::EcdsaSha384
        | SignatureKind::EcdsaSha512 => key_type == KeyType::Ec,
        SignatureKind::Ed25519 => key_type == KeyType::Ed25519 && mode == SignatureMode::OneShot,
        SignatureKind::MlDsa44 => key_type == KeyType::MlDsa44 && mode == SignatureMode::OneShot,
        SignatureKind::MlDsa65 => key_type == KeyType::MlDsa65 && mode == SignatureMode::OneShot,
        SignatureKind::MlDsa87 => key_type == KeyType::MlDsa87 && mode == SignatureMode::OneShot,
    }
}

/// `DigestForSignatureKind`. `None` for the kinds that take no separate hash
/// function (the C++ `nullptr`).
fn digest_for_signature_kind(kind: SignatureKind) -> Option<HashKind> {
    match kind {
        SignatureKind::RsaPkcs1Sha1 | SignatureKind::EcdsaSha1 => Some(HashKind::Sha1),
        SignatureKind::RsaPkcs1Sha256
        | SignatureKind::RsaPssSha256
        | SignatureKind::EcdsaSha256 => Some(HashKind::Sha256),
        SignatureKind::RsaPkcs1Sha384
        | SignatureKind::RsaPssSha384
        | SignatureKind::EcdsaSha384 => Some(HashKind::Sha384),
        SignatureKind::RsaPkcs1Sha512
        | SignatureKind::RsaPssSha512
        | SignatureKind::EcdsaSha512 => Some(HashKind::Sha512),
        SignatureKind::Ed25519
        | SignatureKind::MlDsa44
        | SignatureKind::MlDsa65
        | SignatureKind::MlDsa87 => None,
    }
}

/// `ConfigurePkeyCtx`: the RSA-PSS kinds set their padding, MGF1 digest and salt
/// length on the context.
///
/// # Panics
///
/// Panics if the primitive cannot set one of them (`CHECK` in C++).
fn configure_pkey_ctx(ctx: &mut dyn DigestContext, kind: SignatureKind) {
    let pss_digest = match kind {
        SignatureKind::RsaPssSha256 => Some(HashKind::Sha256),
        SignatureKind::RsaPssSha384 => Some(HashKind::Sha384),
        SignatureKind::RsaPssSha512 => Some(HashKind::Sha512),
        _ => None,
    };
    if let Some(md) = pss_digest {
        assert!(ctx.set_rsa_pss(md), "RSA-PSS parameters failed");
    }
}

/// `sign`: produces a signature of `data` using `key`.
///
/// # Panics
///
/// Panics if `key` cannot be used for `kind` in one call, or if the primitive
/// fails (`CHECK` in C++).
pub fn sign<P: SignPrimitives>(
    primitives: &P,
    kind: SignatureKind,
    key: &P::PrivateKey,
    data: &[u8],
) -> Vec<u8> {
    assert!(can_use_key_for_signature_kind(
        kind,
        primitives.private_key_type(key),
        SignatureMode::OneShot
    ));
    let Some(mut ctx) = primitives.digest_sign_init(key, digest_for_signature_kind(kind)) else {
        panic!("EVP_DigestSignInit failed");
    };
    configure_pkey_ctx(ctx.as_mut(), kind);
    let Some(signature) = ctx.sign_oneshot(data) else {
        panic!("EVP_DigestSign failed");
    };
    signature
}

/// `verify`: true if `signature` is a valid signature of `data` under `key`.
///
/// # Panics
///
/// Panics if `key` cannot be used for `kind` in one call, or if the primitive
/// fails to start the check (`CHECK` in C++). A bad signature is not a panic.
#[must_use]
pub fn verify<P: SignPrimitives>(
    primitives: &P,
    kind: SignatureKind,
    key: &P::PublicKey,
    data: &[u8],
    signature: &[u8],
) -> bool {
    assert!(can_use_key_for_signature_kind(
        kind,
        primitives.public_key_type(key),
        SignatureMode::OneShot
    ));
    let Some(mut ctx) = primitives.digest_verify_init(key, digest_for_signature_kind(kind)) else {
        panic!("EVP_DigestVerifyInit failed");
    };
    configure_pkey_ctx(ctx.as_mut(), kind);
    ctx.verify_oneshot(signature, data)
}

/// `crypto::sign::Signer`: a streaming signer. [`Signer::finish`] produces the
/// signature, after which the signer cannot be used.
pub struct Signer<'a, P: SignPrimitives> {
    primitives: &'a P,
    key: P::PrivateKey,
    /// `None` after `finish`.
    sign_context: Option<Box<dyn DigestContext>>,
}

impl<'a, P: SignPrimitives> Signer<'a, P> {
    /// `Signer::Signer`.
    ///
    /// # Panics
    ///
    /// Panics if `key` cannot be used for `kind` in pieces, or if the primitive
    /// fails (`CHECK` in C++).
    pub fn new(primitives: &'a P, kind: SignatureKind, key: P::PrivateKey) -> Self {
        assert!(can_use_key_for_signature_kind(
            kind,
            primitives.private_key_type(&key),
            SignatureMode::Streaming
        ));
        let Some(mut ctx) = primitives.digest_sign_init(&key, digest_for_signature_kind(kind))
        else {
            panic!("EVP_DigestSignInit failed");
        };
        configure_pkey_ctx(ctx.as_mut(), kind);
        Self {
            primitives,
            key,
            sign_context: Some(ctx),
        }
    }

    /// The primitives that the signer was made with.
    pub fn primitives(&self) -> &'a P {
        self.primitives
    }

    /// The key that the signer signs with.
    pub fn key(&self) -> &P::PrivateKey {
        &self.key
    }

    /// `Signer::Update`: puts more data into the signature.
    ///
    /// # Panics
    ///
    /// Panics after [`Signer::finish`] (`CHECK` in C++).
    pub fn update(&mut self, data: &[u8]) {
        let Some(ctx) = self.sign_context.as_mut() else {
            panic!("Signer::Update() called after Signer::Finish()");
        };
        assert!(ctx.update(data), "EVP_DigestSignUpdate failed");
    }

    /// `Signer::Finish`: returns the signature. The signer cannot be used again.
    ///
    /// # Panics
    ///
    /// Panics if called twice, or if the primitive fails (`CHECK` in C++).
    pub fn finish(&mut self) -> Vec<u8> {
        let Some(ctx) = self.sign_context.as_mut() else {
            panic!("Signer::Finish() called after Signer::Finish()");
        };
        let Some(signature) = ctx.sign_final() else {
            panic!("EVP_DigestSignFinal failed");
        };
        self.sign_context = None;
        signature
    }
}

/// `crypto::sign::Verifier`: a streaming verifier. [`Verifier::finish`] checks
/// the signature, after which the verifier cannot be used.
pub struct Verifier<'a, P: SignPrimitives> {
    primitives: &'a P,
    key: P::PublicKey,
    signature: Vec<u8>,
    /// `None` after `finish`.
    verify_context: Option<Box<dyn DigestContext>>,
}

impl<'a, P: SignPrimitives> Verifier<'a, P> {
    /// `Verifier::Verifier`: `signature` is copied.
    ///
    /// # Panics
    ///
    /// Panics if `key` cannot be used for `kind` in pieces, or if the primitive
    /// fails (`CHECK` in C++).
    pub fn new(
        primitives: &'a P,
        kind: SignatureKind,
        key: P::PublicKey,
        signature: &[u8],
    ) -> Self {
        assert!(can_use_key_for_signature_kind(
            kind,
            primitives.public_key_type(&key),
            SignatureMode::Streaming
        ));
        let Some(mut ctx) = primitives.digest_verify_init(&key, digest_for_signature_kind(kind))
        else {
            panic!("EVP_DigestVerifyInit failed");
        };
        configure_pkey_ctx(ctx.as_mut(), kind);
        Self {
            primitives,
            key,
            signature: signature.to_vec(),
            verify_context: Some(ctx),
        }
    }

    /// The primitives that the verifier was made with.
    pub fn primitives(&self) -> &'a P {
        self.primitives
    }

    /// The key that the verifier checks with.
    pub fn key(&self) -> &P::PublicKey {
        &self.key
    }

    /// `Verifier::Update`: puts more data into the verification.
    ///
    /// # Panics
    ///
    /// Panics after [`Verifier::finish`] (`CHECK` in C++), or if the primitive
    /// fails.
    pub fn update(&mut self, data: &[u8]) {
        let Some(ctx) = self.verify_context.as_mut() else {
            panic!("Verifier::Update() called after Verifier::Finish()");
        };
        assert!(ctx.update(data), "EVP_DigestVerifyUpdate failed");
    }

    /// `Verifier::Finish`: true if the signature matched. The verifier cannot be
    /// used again.
    ///
    /// # Panics
    ///
    /// Panics if called twice (`CHECK` in C++).
    #[must_use]
    pub fn finish(&mut self) -> bool {
        let Some(mut ctx) = self.verify_context.take() else {
            panic!("Verifier::Finish() called after Verifier::Finish()");
        };
        ctx.verify_final(&self.signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{
        panics, take_pss_calls, FakeKey, FakeSignPrimitives, FAKE_EC, FAKE_ED25519, FAKE_MLDSA44,
        FAKE_MLDSA65, FAKE_MLDSA87, FAKE_RSA,
    };

    const DATA: [u8; 32] = [
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e,
        0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d,
        0x1e, 0x1f,
    ];

    #[test]
    fn round_trip_sign_verify() {
        let prims = FakeSignPrimitives;
        let expect_oneshot_roundtrip = |key: &FakeKey, kind: SignatureKind| {
            let sig = sign(&prims, kind, key, &DATA);
            assert!(verify(&prims, kind, key, &DATA, &sig));
        };
        let expect_roundtrip = |key: &FakeKey, kind: SignatureKind| {
            let oneshot_sig = sign(&prims, kind, key, &DATA);
            assert!(verify(&prims, kind, key, &DATA, &oneshot_sig));
            let mut signer = Signer::new(&prims, kind, *key);
            signer.update(&DATA);
            let stream_sig = signer.finish();
            assert!(verify(&prims, kind, key, &DATA, &stream_sig));
            let mut verifier = Verifier::new(&prims, kind, *key, &oneshot_sig);
            verifier.update(&DATA);
            assert!(verifier.finish());
        };

        expect_roundtrip(&FAKE_RSA, SignatureKind::RsaPkcs1Sha1);
        expect_roundtrip(&FAKE_RSA, SignatureKind::RsaPkcs1Sha256);
        expect_roundtrip(&FAKE_RSA, SignatureKind::RsaPkcs1Sha384);
        expect_roundtrip(&FAKE_RSA, SignatureKind::RsaPkcs1Sha512);
        expect_roundtrip(&FAKE_RSA, SignatureKind::RsaPssSha256);
        expect_roundtrip(&FAKE_RSA, SignatureKind::RsaPssSha384);
        expect_roundtrip(&FAKE_RSA, SignatureKind::RsaPssSha512);

        expect_roundtrip(&FAKE_EC, SignatureKind::EcdsaSha1);
        expect_roundtrip(&FAKE_EC, SignatureKind::EcdsaSha256);
        expect_roundtrip(&FAKE_EC, SignatureKind::EcdsaSha384);

        expect_oneshot_roundtrip(&FAKE_ED25519, SignatureKind::Ed25519);
        expect_oneshot_roundtrip(&FAKE_MLDSA44, SignatureKind::MlDsa44);
        expect_oneshot_roundtrip(&FAKE_MLDSA65, SignatureKind::MlDsa65);
        expect_oneshot_roundtrip(&FAKE_MLDSA87, SignatureKind::MlDsa87);
    }

    #[test]
    fn cant_use_ed25519_for_streaming() {
        let prims = FakeSignPrimitives;
        let sig = [0u8; 64];
        assert!(panics(|| {
            let _ = Signer::new(&prims, SignatureKind::Ed25519, FAKE_ED25519);
        }));
        assert!(panics(|| {
            let _ = Verifier::new(&prims, SignatureKind::Ed25519, FAKE_ED25519, &sig);
        }));
    }

    #[test]
    fn cant_use_mldsa_for_streaming() {
        let prims = FakeSignPrimitives;
        let sig = [0u8; 64];
        for (kind, key) in [
            (SignatureKind::MlDsa44, FAKE_MLDSA44),
            (SignatureKind::MlDsa65, FAKE_MLDSA65),
            (SignatureKind::MlDsa87, FAKE_MLDSA87),
        ] {
            assert!(panics(|| {
                let _ = Signer::new(&prims, kind, key);
            }));
            assert!(panics(|| {
                let _ = Verifier::new(&prims, kind, key, &sig);
            }));
        }
    }

    #[test]
    fn wrong_key_type_panics() {
        let prims = FakeSignPrimitives;
        assert!(panics(|| {
            let _ = sign(&prims, SignatureKind::EcdsaSha256, &FAKE_RSA, &DATA);
        }));
    }

    #[test]
    fn move_signer_and_verifier() {
        let prims = FakeSignPrimitives;
        let data = [1u8, 2, 3, 4];
        let mut signer1 = Signer::new(&prims, SignatureKind::EcdsaSha256, FAKE_EC);
        signer1.update(&data[..2]);
        let mut signer2 = signer1;
        signer2.update(&data[2..]);
        let signature = signer2.finish();

        let mut verifier1 = Verifier::new(&prims, SignatureKind::EcdsaSha256, FAKE_EC, &signature);
        verifier1.update(&data[..2]);
        let mut verifier2 = verifier1;
        verifier2.update(&data[2..]);
        assert!(verifier2.finish());
    }

    #[test]
    fn use_after_finish_panics() {
        let prims = FakeSignPrimitives;
        let data = [1u8, 2, 3, 4];
        let mut signer = Signer::new(&prims, SignatureKind::EcdsaSha256, FAKE_EC);
        signer.update(&data);
        let signature = signer.finish();
        assert!(panics(|| signer.update(&data)));
        assert!(panics(|| {
            let _ = signer.finish();
        }));

        let mut verifier = Verifier::new(&prims, SignatureKind::EcdsaSha256, FAKE_EC, &signature);
        verifier.update(&data);
        assert!(verifier.finish());
        assert!(panics(|| verifier.update(&data)));
        assert!(panics(|| {
            let _ = verifier.finish();
        }));
    }

    #[test]
    fn finish_twice_panics() {
        let prims = FakeSignPrimitives;
        assert!(panics(|| {
            let mut s = Signer::new(&prims, SignatureKind::EcdsaSha256, FAKE_EC);
            let _ = s.finish();
            let _ = s.finish();
        }));
        assert!(panics(|| {
            let mut v = Verifier::new(&prims, SignatureKind::EcdsaSha256, FAKE_EC, &[1]);
            let _ = v.finish();
            let _ = v.finish();
        }));
    }

    #[test]
    fn bad_signatures_are_false_not_panics() {
        // The C++ test also checks that the error queue is empty afterwards. The
        // fake has no error queue, so only the results are checked here.
        let prims = FakeSignPrimitives;
        let data = [1u8, 2, 3, 4];
        let bad_sig = [0u8, 1, 2, 3, 4, 5, 6, 7];
        for (kind, key) in [
            (SignatureKind::RsaPkcs1Sha256, FAKE_RSA),
            (SignatureKind::RsaPssSha256, FAKE_RSA),
            (SignatureKind::EcdsaSha256, FAKE_EC),
            (SignatureKind::Ed25519, FAKE_ED25519),
            (SignatureKind::MlDsa44, FAKE_MLDSA44),
        ] {
            assert!(!verify(&prims, kind, &key, &data, &bad_sig));
            assert!(!verify(&prims, kind, &key, &data, &[]));
        }
        let mut verifier = Verifier::new(&prims, SignatureKind::EcdsaSha256, FAKE_EC, &bad_sig);
        verifier.update(&data);
        assert!(!verifier.finish());
    }

    #[test]
    fn rsa_pss_kinds_set_pss_parameters_with_their_digest() {
        // The padding, MGF1 digest and salt length are set only for the RSA-PSS
        // kinds, and the MGF1 digest is the named hash, as ConfigurePkeyCtx does.
        let prims = FakeSignPrimitives;
        take_pss_calls();

        sign(&prims, SignatureKind::RsaPssSha384, &FAKE_RSA, &DATA);
        assert_eq!(take_pss_calls(), vec![HashKind::Sha384]);

        assert!(!verify(
            &prims,
            SignatureKind::RsaPssSha512,
            &FAKE_RSA,
            &DATA,
            &[]
        ));
        assert_eq!(take_pss_calls(), vec![HashKind::Sha512]);

        let signer = Signer::new(&prims, SignatureKind::RsaPssSha256, FAKE_RSA);
        assert_eq!(take_pss_calls(), vec![HashKind::Sha256]);
        drop(signer);

        let _ = Verifier::new(&prims, SignatureKind::RsaPssSha256, FAKE_RSA, &[]);
        assert_eq!(take_pss_calls(), vec![HashKind::Sha256]);

        sign(&prims, SignatureKind::RsaPkcs1Sha256, &FAKE_RSA, &DATA);
        assert!(!verify(
            &prims,
            SignatureKind::RsaPkcs1Sha256,
            &FAKE_RSA,
            &DATA,
            &[]
        ));
        assert!(take_pss_calls().is_empty());
    }

    #[test]
    fn digest_for_signature_kind_covers_every_kind() {
        assert_eq!(
            digest_for_signature_kind(SignatureKind::EcdsaSha1),
            Some(HashKind::Sha1)
        );
        assert_eq!(
            digest_for_signature_kind(SignatureKind::RsaPssSha512),
            Some(HashKind::Sha512)
        );
        assert_eq!(digest_for_signature_kind(SignatureKind::Ed25519), None);
        assert_eq!(digest_for_signature_kind(SignatureKind::MlDsa87), None);
    }
}
