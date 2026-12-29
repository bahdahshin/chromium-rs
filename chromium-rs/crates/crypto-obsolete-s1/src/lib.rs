// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `crypto/obsolete` directory and of the files
//! `crypto/sign.h`, `crypto/sign.cc`, `crypto/nss_key_util.h`,
//! `crypto/nss_key_util.cc` and `crypto/scoped_capi_types.h`.
//!
//! The files covered are:
//!
//! - `crypto/obsolete/sha1.h` and `crypto/obsolete/sha1.cc`: [`sha1::Sha1`].
//! - `crypto/obsolete/md5.h` and `crypto/obsolete/md5.cc`: [`md5::Md5`].
//! - `crypto/sign.h` and `crypto/sign.cc`: [`sign`].
//! - `crypto/nss_key_util.h` and `crypto/nss_key_util.cc`: [`nss_key_util`].
//! - `crypto/scoped_capi_types.h`: Windows only, see below.
//!
//! BoringSSL and NSS are not ported. [`primitives::ObsoletePrimitives`],
//! [`primitives::SignPrimitives`] and [`nss_key_util::NssKeyLibrary`] are the
//! calls that this crate makes. The caller supplies an implementation of each,
//! and the logic around each call is in this crate.
//!
//! ## State
//!
//! The hash tests check real digests: the test-only reference functions in
//! `tests::reference` are checked against the known answers of the C++ tests.
//! Three C++ signature tests are not ported, for the reasons under "Tests not
//! ported".
//!
//! ## Not ported
//!
//! - `crypto/scoped_capi_types.h`: the whole header is Windows only. It includes
//!   `<windows.h>` and `<wincrypt.h>` without a condition, and defines the
//!   CryptoAPI scoped handles. None of it is ported.
//! - The declarations in `crypto/obsolete/sha1.h` and `crypto/obsolete/md5.h`
//!   that are in other namespaces, such as `Sha1AsHexForTokenHash`,
//!   `ComputeSecWebSocketAccept` and `Md5ForNearby`. Their definitions are in
//!   other .cc files, which are not in this slice. They belong to the crates of
//!   those callers.
//! - `crypto/sign.h` and `crypto/nss_key_util.h` take `crypto::keypair::PrivateKey`
//!   and `PublicKey`. The port is generic over the key types of
//!   [`primitives::SignPrimitives`], so it does not name them.
//! - The LOG(ERROR) messages in `GenerateECKeyPairNSS` and the `DCHECK`s that
//!   test that a pointer is not null. A Rust reference cannot be null.
//!
//! ## Tests not ported
//!
//! - `crypto/sign_unittest.cc`, `Sign.CertificateSignatureKnownAnswer` and
//!   `Sign.VerifyRSAPSSKnownAnswer`: they check that real RSA signatures from
//!   real certificates verify. Whether they verify is the RSA arithmetic of the
//!   library, which this crate takes as [`primitives::DigestContext`]; the port
//!   does not compute RSA. The crate's own part of these tests, the RSA-PSS
//!   parameters and the digest of each kind, is checked by
//!   `sign::tests::rsa_pss_kinds_set_pss_parameters_with_their_digest`.
//! - `crypto/sign_unittest.cc`, `Sign.VerifyFailureClearsErrorStack`: the port
//!   has no BoringSSL error queue, so the empty-error-queue checks are not made.
//!   The bad-signature results are checked in
//!   `sign::tests::bad_signatures_are_false_not_panics`.
//!
//! ## Tests ported with fakes
//!
//! - `crypto/sign_unittest.cc`, `Sign.RoundTripSignVerify`,
//!   `CantUseEd25519ForStreaming`, `CantUseMldsaForStreaming`,
//!   `MoveSignerAndVerifier` and `UseAfterFinishDies`: the same calls run with
//!   fake keys (`sign::tests`). The real keys of `crypto/test_support.h` and
//!   `crypto/keypair.h` are not in this crate, so the signatures are fake too.
//! - `crypto/nss_key_util_unittest.cc`: the three tests use a fake NSS in
//!   `nss_key_util::tests`, not a real NSS database.
//! - `crypto/obsolete/sha1_unittest.cc` and `md5_unittest.cc`: all five SHA-1
//!   tests and the MD5 test are ported, with the same inputs and expected values.
//!   [`tests::FakeObsolete`] computes the digests and MACs with the reference
//!   functions in `tests::reference`. They pass the known answers of these
//!   tests, so the tests check real digests.
//!
//! ## Differences from the C++
//!
//! - Every hash and MAC is started with the primitives passed in, as
//!   `&dyn ObsoletePrimitives`. The C++ calls BoringSSL directly.
//! - `CHECK` is an `assert!`, and each function that has one says so under
//!   `# Panics`. `DCHECK` is `debug_assert!` or is left out where the Rust
//!   type already rules the case out.
//! - `Sha1` and `Md5` are not copied with a copy constructor. [`Clone`] copies
//!   the hash state, as `EVP_MD_CTX_copy_ex` does. The C++ move constructors
//!   also copy the state (`*this = other`), so the source keeps it. In Rust the
//!   source is moved and cannot be used afterwards.
//! - `Sha1::Update` has one function for the `std::string_view` and the span
//!   overloads. A `&[u8]` is accepted, so the caller passes `s.as_bytes()`.
//! - `Sha1::Finish(span)` is [`sha1::Sha1::finish_into`], and `Sha1::Finish()` is
//!   [`sha1::Sha1::finish`].
//! - `GenerateRSAKeyPairNSS`, `GenerateECKeyPairNSS`,
//!   `ImportNSSKeyFromPrivateKeyInfo` and `FindNSSKeyFromPublicKeyInfo` return
//!   `Option` instead of writing through out parameters. The caller's values are
//!   never overwritten.
//! - The signature kinds of `crypto::sign::SignatureKind` are variants of
//!   [`sign::SignatureKind`] with Rust names.
//! - [`sign::Signer`] and [`sign::Verifier`] hold a borrow of their primitives
//!   rather than owning them. Moving one moves its context with it.
//! - `Signer::Finish` and `Verifier::Finish` consume the context. A second call
//!   panics, as the second `CHECK` does in C++.

pub mod md5;
pub mod nss_key_util;
pub mod primitives;
pub mod sha1;
pub mod sign;

#[cfg(test)]
mod tests;
