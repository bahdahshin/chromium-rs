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
//! This crate has not been accepted, because 40 of its 62 C++ tests are not
//! ported, and most of its files were not compared with the C++ line by line.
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
//! 40 of the 62 C++ tests are not ported. The ported ones are in `src/aead/tests.rs`,
//! `src/encrypt/tests.rs`, `src/kem/tests.rs`, `src/keypair/tests.rs` and
//! `ecdsa_utils.rs`. The tests of `src/aead`, `src/encrypt`, `src/kem` and
//! `src/keypair` use `test_support::FakeKeyLibrary`, which is not BoringSSL: its
//! RSA-OAEP and ML-KEM are stand-ins that check the sizes, key types and call
//! order of this crate. Their expected values are the C++ sizes, not outputs of
//! the stand-in.
//!
//! Not ported, with the reason:
//!
//! - `crypto/encrypt_unittest.cc`: `EncryptTest.RsaOaepSha1KnownAnswer`. It
//!   decrypts a fixed ciphertext with the fixed RSA-2048 key of
//!   `crypto/test_support`. Only BoringSSL's RSA arithmetic is tested.
//! - `crypto/kem_unittest.cc`: `KemTest.Mlkem768KnownAnswer`,
//!   `Mlkem768CorruptedCiphertext` and `Mlkem768WrongPrivateKey`. The first
//!   checks a Wycheproof vector of ML-KEM. The other two test ML-KEM's implicit
//!   rejection. Only BoringSSL's ML-KEM arithmetic is tested.
//! - `crypto/kex_unittest.cc`: all six tests (`Kex.EcdhP256KnownAnswer`,
//!   `EcdhP384KnownAnswer`, `EcdhP384Roundtrip`, `X25519Roundtrip`,
//!   `X25519KnownAnswer`, `X25519LowOrderPoint`). They check ECDH and X25519
//!   results against RFC vectors, the symmetry of the shared secret, and the
//!   low-order point rejection. Only BoringSSL's curve arithmetic is tested.
//! - `crypto/keypair_unittest.cc`, not ported yet: `Keypair.GenerateAndRoundtripPrivateKey`,
//!   `RoundtripEd25519Key`, `RoundtripX25519Key`, `RoundtripMlkem768Key`,
//!   `InvalidMlkem768PublicKey`, `RoundtripMldsa44Key`, `RoundtripMldsa65Key`,
//!   `RoundtripMldsa87Key`, `ExportPublicKey`, `ImportWithTrailingJunkFails`,
//!   `X962UncompressedForm`, `ImportUncompressed`, `RsaPublicComponents`,
//!   `IsRsa2048OrGreater`, `RoundtripRSAPrivateKey`, `RoundtripEcP256PrivateKey`,
//!   `HardcodedEcP256PrivateKeys` and `HardcodedRSAPrivateKey`. They need the
//!   key encodings (PKCS#8, SPKI, raw and marshalled forms) in the fake library.
//! - `crypto/hpke_unittest.cc`, not ported yet: all twelve tests
//!   (`HpkeTest.AuthSealOpenRoundTrip`, `AuthOpenCorruptedCiphertext`,
//!   `AuthOpenWrongInfo`, `AuthOpenTooShortEncryptedData`, `AuthOpenKnownAnswer`,
//!   `OpenKnownAnswerAesGcm`, `SealOpenRoundTripMlkem768`,
//!   `OpenCorruptedCiphertextMlkem768`, `OpenKnownAnswerMlkem768`,
//!   `AuthModeUnsupportedMlkem768`, `OpenTooShortEncryptedDataMlkem768`,
//!   `MismatchedKeyTypes`). They need an [`hpke::HpkeLibrary`] fake.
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
