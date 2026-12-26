// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the second part of Chromium's `crypto/` directory: keypairs,
//! HPKE, AEAD, key agreement, ECDSA signature encoding, RSA-OAEP and ML-KEM.
//!
//! The C++ files are `crypto/keypair.h`, `crypto/keypair.cc`, `crypto/hpke.h`,
//! `crypto/hpke.cc`, `crypto/aead.h`, `crypto/aead.cc`, `crypto/kex.h`,
//! `crypto/kex.cc`, `crypto/ecdsa_utils.h`, `crypto/ecdsa_utils.cc`,
//! `crypto/encrypt.h`, `crypto/encrypt.cc`, `crypto/kem.h`, `crypto/kem.cc` and
//! `crypto/scoped_cng_types.h`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `crypto/scoped_cng_types.h`: the Windows CNG handle traits
//!   (`NCryptObjectTraits`, `ScopedNCryptProvider`, `ScopedNCryptKey`). Only the
//!   Windows `_win` files include it (`net/ssl/ssl_platform_key_win.h` and
//!   `crypto/unexportable_key_win.h`), so it is excluded for Linux.
//! - `crypto/keypair.cc`: the `LOG(WARNING)` messages of `FromPrivateKeyInfo`
//!   and `FromSubjectPublicKeyInfo`. Logging is left out.
//! - `crypto/ecdsa_utils.cc`, `crypto/encrypt.cc`, `crypto/keypair.cc` and
//!   `crypto/kem.cc`: the `OpenSSLErrStackTracer` objects. They only clear the
//!   library's error queue when they end, and the library owns that queue here.
//!
//! ## Tests not ported
//!
//! 23 of the 62 C++ tests are ported in full. Six more are ported in part, listed
//! below: three keypair tests and three encrypt tests use a generated or fake key
//! where the C++ uses a fixed key of `crypto/test_support`. The ported ones are in
//! `src/aead/tests.rs`, `src/encrypt/tests.rs`, `src/kem/tests.rs`,
//! `src/keypair/tests.rs`, `src/hpke/tests.rs` and `ecdsa_utils.rs`. The tests of `src/aead`, `src/encrypt`,
//! `src/kem`, `src/keypair` and `src/hpke` use `test_support::FakeKeyLibrary`, which
//! is not BoringSSL. Its RSA-OAEP, ML-KEM, HPKE and raw-key functions are stand-ins
//! that check the sizes, key types and call order of this crate. Their expected
//! values are the C++ sizes and failure results, not outputs of the stand-in. The
//! raw key accessors return constant bytes, so only the export code runs.
//!
//! The ported HPKE tests check only the failures that this crate makes before the
//! library's HPKE is reached, and they count the context setups of the stand-in.
//!
//! Ported in part, with the substitution:
//!
//! - `crypto/encrypt_unittest.cc`: `EncryptTest.RsaOaepSha1`, `TooLargeMessage`
//!   and `GetSizes` use a generated or fake RSA key of the same size instead of
//!   the fixed RSA-2048 and RSA-4096 keys of `crypto/test_support`. The sizes and
//!   the failure results are the C++ values.
//! - `crypto/keypair_unittest.cc`: `Keypair.PrivateKeyPredicates` checks RSA with a
//!   generated RSA-2048 key, not `FixedRsa2048PrivateKeyForTesting`.
//!   `Keypair.PublicKeyPredicates` does not check RSA at all, because its RSA
//!   assertion uses `FixedRsa2048PublicKeyForTesting`. The other predicates are
//!   checked as in the C++.
//! - `Keypair.IsRsa2048OrGreater` is ported, except for its fixed-key assertions:
//!   `FixedRsa2048PrivateKeyForTesting`, `FixedRsa4096PrivateKeyForTesting`,
//!   `FixedRsa2048PublicKeyForTesting`, `FixedRsa4096PublicKeyForTesting` and the
//!   fixed EC P-256, Ed25519 and ML-DSA-44 public keys. Those keys are DER data in
//!   `crypto/test_support.cc`, and the fake cannot parse them. The predicate itself
//!   is tested with generated keys, and with the modulus sizes of the C++ test.
//!
//! Not ported, with the reason:
//!
//! - `crypto/encrypt_unittest.cc`: `EncryptTest.RsaOaepSha1KnownAnswer`. It
//!   decrypts a fixed ciphertext with the fixed RSA-2048 key of
//!   `crypto/test_support`. Only BoringSSL's RSA arithmetic is tested.
//! - `crypto/kem_unittest.cc`: `KemTest.Mlkem768KnownAnswer`,
//!   `Mlkem768CorruptedCiphertext` and `Mlkem768WrongPrivateKey`. The first
//!   checks a Wycheproof vector of ML-KEM. The other two test ML-KEM's implicit
//!   rejection. The library decides each result, and this crate only passes the
//!   bytes on.
//! - `crypto/kex_unittest.cc`: all six tests (`Kex.EcdhP256KnownAnswer`,
//!   `EcdhP384KnownAnswer`, `EcdhP384Roundtrip`, `X25519Roundtrip`,
//!   `X25519KnownAnswer`, `X25519LowOrderPoint`). The known answers check ECDH and
//!   X25519 against RFC vectors, and the low-order test checks the library's
//!   rejection. The library decides each result. The two roundtrip tests also need
//!   real key generation and SPKI encoding, which the fake does not have.
//! - `crypto/hpke_unittest.cc`: eight tests (`HpkeTest.AuthSealOpenRoundTrip`,
//!   `AuthOpenCorruptedCiphertext`, `AuthOpenWrongInfo`, `AuthOpenKnownAnswer`,
//!   `OpenKnownAnswerAesGcm`, `SealOpenRoundTripMlkem768`,
//!   `OpenCorruptedCiphertextMlkem768` and `OpenKnownAnswerMlkem768`). The known
//!   answers check RFC 9180 and ML-KEM vectors. The corrupted-ciphertext and
//!   wrong-info tests check that the AEAD and the key schedule reject changed input.
//!   In each case the library decides the result, and this crate passes the input
//!   on. The roundtrip tests need real X25519 or ML-KEM keys.
//! - `crypto/keypair_unittest.cc`: fifteen tests not ported (`Keypair.GenerateAndRoundtripPrivateKey`,
//!   `RoundtripEd25519Key`, `RoundtripX25519Key`, `RoundtripMlkem768Key`,
//!   `InvalidMlkem768PublicKey`, `RoundtripMldsa44Key`, `RoundtripMldsa65Key`,
//!   `RoundtripMldsa87Key`, `ExportPublicKey`, `ImportWithTrailingJunkFails`,
//!   `RsaPublicComponents`, `RoundtripRSAPrivateKey`, `RoundtripEcP256PrivateKey`,
//!   `HardcodedEcP256PrivateKeys` and `HardcodedRSAPrivateKey`). They need real key
//!   generation, real PKCS#8, SPKI, raw and marshalled encodings, and the fixed keys
//!   of `crypto/test_support`. The fake has none of these. A fake encoding would
//!   only test itself, so these tests are not ported.
//! - `Keypair.X962UncompressedForm` and `Keypair.ImportUncompressed` are ported.
//!   The fake keeps one uncompressed point per curve, so only that encoding is
//!   accepted on import. The check of the P-521 import of a P-256 point covers the
//!   length check. The fake's EC keys of one curve share one point, so the SPKI
//!   comparison shows only that the import keeps the curve. It does not show that
//!   the point is the key's own point.
//!
//! The tests of `crypto/ecdsa_utils_unittest.cc` are ported in `ecdsa_utils.rs`,
//! with a fake library that parses and writes the DER signature and knows one
//! P-256 key and one RSA key.
//!
//! ## Differences from the C++
//!
//! - The BoringSSL calls are the methods of [`keypair::KeyLibrary`],
//!   [`hpke::HpkeLibrary`] and [`aead::AeadLibrary`]. The caller supplies them.
//!   Keys are `PrivateKey<K>` and `PublicKey<K>`, where `K` is the library's key
//!   handle. Methods that use the library take it as their first argument, and
//!   the constructors that the C++ makes from `EVP_PKEY` take a
//!   `crypto_s1::subtle_passkey::SubtlePassKey`.
//! - `CHECK` is an `assert!` or a [`check`] call, and the functions say so in
//!   `# Panics`. A library call that returns null is a failed `CHECK` where the
//!   C++ code CHECKs it.
//! - Fixed-size keys and seeds are arrays (`[u8; 32]`, `[u8; 64]`, `[u8; 1184]`),
//!   as the C++ `base::span<const uint8_t, N>` arguments are.
//! - `std::vector` and `std::optional` results are `Vec<u8>` and `Option`.
//!   Byte buffers are `&[u8]`, so the non-UTF-8 data of the C++ strings is kept.
//! - `aead::Aead` keeps an `EVP_AEAD_CTX` that is always initialized. This is a
//!   deliberate choice. The C++ `CHECK_EQ` on the key size is non-fatal until
//!   M164: when the sizes differ, `aead.cc` skips `EVP_AEAD_CTX_init`, and later
//!   calls return an error or an empty result, or hit a null algorithm. Here
//!   `Aead::new` panics on a wrong key size, so no context without a key can
//!   exist, and the guards for that state in `aead.cc` have no counterpart.
//! - `PublicKey::from_rsa_public_key_components`: the C++ code CHECKs that
//!   `EVP_PKEY_set1_RSA` succeeds. The library call here returns `None` when it
//!   fails, and the caller sees a missing key. The C++ failure cannot happen with
//!   a valid `RSA` object, so the two differ only in a case that the C++ code
//!   treats as impossible.
//! - `encrypt::decrypt` CHECKs that the key is RSA, as the C++ CHECK of
//!   `EVP_PKEY_decrypt_init` does. The library returns only success or failure,
//!   so this check is made here.
//! - The legacy `std::string` overloads of `Aead::Seal` and `Aead::Open` are
//!   `seal_legacy` and `open_legacy`. They return `Option<Vec<u8>>` where the C++
//!   returns `bool` and writes to an output string.
//! - `hpke::seal_internal` takes the encapsulated secret as the start of the
//!   output, which the C++ code gets by resizing its buffer.
//! - `encrypt::get_max_plaintext_size_*` wraps on underflow, as the C++ `size_t`
//!   arithmetic does.
//! - `ConvertEcdsaDerSignatureToRaw` and the other ECDSA conversions take the
//!   curve as `Option<Curve>`, where the C++ takes `const EC_GROUP*`. A null
//!   group is `None`.
//! - The `EC_GROUP_order_bits` and `EVP_pkey_*` tables are library calls here:
//!   [`keypair::KeyLibrary::ec_order_bits`] and the `Algorithm` argument.

pub mod aead;
pub mod ecdsa_utils;
pub mod encrypt;
pub mod hpke;
pub mod kem;
pub mod kex;
pub mod keypair;
#[cfg(test)]
mod test_support;

/// A C++ `CHECK` on a library result: the call must have succeeded.
///
/// # Panics
///
/// Panics if `value` is `None`.
#[track_caller]
pub(crate) fn check<T>(value: Option<T>, what: &str) -> T {
    match value {
        Some(value) => value,
        None => panic!("CHECK failed: {what}"),
    }
}

/// A C++ `CHECK` on a boolean library result.
///
/// # Panics
///
/// Panics if `ok` is false.
#[track_caller]
pub(crate) fn check_bool(ok: bool, what: &str) {
    assert!(ok, "CHECK failed: {what}");
}
