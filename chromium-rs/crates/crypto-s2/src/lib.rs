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
//! This crate has not been accepted, because 56 of its 62 C++ tests are not
//! ported.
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
//! The C++ tests check known answers and round trips with real BoringSSL keys,
//! ciphertexts and HPKE vectors. This crate has no library of its own, so these
//! tests need the caller's [`keypair::KeyLibrary`], [`aead::AeadLibrary`] and
//! [`hpke::HpkeLibrary`]:
//!
//! - `crypto/aead_unittest.cc`: all tests (`AeadTest.SealOpenString`,
//!   `SealOpenSpan`, `SealOpenWrongKey`, `WrongKeySizeDies`,
//!   `WrongNonceSizeDies`, `OneShotRoundTrips`).
//! - `crypto/encrypt_unittest.cc`: all tests (`EncryptTest.RsaOaepSha1`,
//!   `RsaOaepSha1KnownAnswer`, `TooLargeMessage`, `GetSizes`, `InvalidKeyType`).
//! - `crypto/hpke_unittest.cc`: all tests (`HpkeTest.AuthSealOpenRoundTrip`,
//!   `AuthOpenCorruptedCiphertext`, `AuthOpenWrongInfo`,
//!   `AuthOpenTooShortEncryptedData`, `AuthOpenKnownAnswer`,
//!   `OpenKnownAnswerAesGcm`, `SealOpenRoundTripMlkem768`,
//!   `OpenCorruptedCiphertextMlkem768`, `OpenKnownAnswerMlkem768`,
//!   `AuthModeUnsupportedMlkem768`, `OpenTooShortEncryptedDataMlkem768`,
//!   `MismatchedKeyTypes`).
//! - `crypto/kem_unittest.cc`: all tests (`KemTest.Mlkem768RoundTrip`,
//!   `Mlkem768MultipleEncapsulations`, `Mlkem768KnownAnswer`,
//!   `Mlkem768InvalidCiphertextLength`, `Mlkem768CorruptedCiphertext`,
//!   `Mlkem768WrongPrivateKey`, `WrongKeyTypeDeath`).
//! - `crypto/kex_unittest.cc`: all tests (`Kex.EcdhP256KnownAnswer`,
//!   `EcdhP384Roundtrip`, `X25519Roundtrip`, `X25519KnownAnswer`,
//!   `X25519LowOrderPoint`, `EcdhP384KnownAnswer`).
//! - `crypto/keypair_unittest.cc`: all tests (`Keypair.GenerateAndRoundtripPrivateKey`
//!   through `Keypair.HardcodedRSAPrivateKey`), because they generate or import
//!   real keys.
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
//! - `aead::Aead` keeps an `EVP_AEAD_CTX` that is always initialized. The
//!   key-size `CHECK_EQ` that the C++ code makes non-fatal until M164 is fatal
//!   here, so the "uninitialized context" guards of `aead.cc` are not needed.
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
