// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the first part of Chromium's `crypto/` directory: hashes, MACs,
//! key derivation, AES, PEM and key parsing, the NSS setup and the process-bound
//! string.
//!
//! ## State
//!
//! This crate has not been accepted, because its review was not finished, and
//! some C++ tests of PEM reading and file hashing are not ported.
//!
//! ## Not ported
//!
//! - `crypto/hash.cc` and `crypto/hash.h`: `EVPMDForHashKind` and
//!   `HashKindForEVPMD` convert to and from BoringSSL `EVP_MD` pointers. The port
//!   passes [`hash::HashKind`] to [`primitives::Primitives`] instead, so these two
//!   functions have no counterpart.
//! - `crypto/nss_util.h` and `crypto/nss_util_internal.h`: the ChromeOS
//!   declarations (TPM token, user slots, `GetSoftwareNSSDBPath`) are defined in
//!   other files that are not in this slice.
//! - `crypto/openssl_util.cc`: `OpenSSLErrorCallback` only logs the error queue,
//!   which is left out.
//! - `crypto/process_bound_string.cc`: the Windows branch (`CryptProtectMemory`).
//!   The Linux branch is ported.
//! - `crypto/pem.cc` and `crypto/aes_*.cc` and `crypto/evp.cc` call BoringSSL.
//!   The calls are in the traits [`pem::PemDecoder`], [`primitives::Primitives`]
//!   and [`evp::KeyCodec`], which the caller implements.
//!
//! ## Tests not ported
//!
//! - `crypto/evp_unittest.cc`: both tests need the RSA 2048 key fixtures from
//!   `crypto/test`, which are not in this slice.
//! - `crypto/pem_unittest.cc`: `SingleMessage`, `MultipleMessages` and `NoMessages`
//!   read `crypto/test/data` files, which are not in this slice. `MissingFile` is
//!   ported in `pem.rs`.
//! - `crypto/hash_unittest.cc`: `HashKindEVPMDConversions` depends on the
//!   `EVP_MD` pointers. `HashFileSuccess` and `HashFileFailure` read
//!   `crypto/test/data`.
//! - `crypto/aes_ctr_unittest.cc`: `InPlaceAndOverlappingBuffers` checks that
//!   overlapping buffers die. Rust's borrow rules make such a call impossible to
//!   write, so only the in-place part is ported (with a copy of the input).
//! - `crypto/process_bound_string_unittest.cc`: the Windows-only tests
//!   `ProcessBoundEncryptionTest.Encryption` and `EmptyString` are not run on
//!   Linux.
//!
//! The NSS tests are ported with a fake [`platform::Platform`]. `PRTimeConversion`
//! uses the value that `PR_ImplodeTime` gives for the test's time, 1323485539342000
//! microseconds since 1970, written as a constant.
//!
//! ## Differences from the C++
//!
//! - The primitives are supplied by the caller. Every function that hashes,
//!   derives keys or encrypts takes a `&dyn Primitives`, or a
//!   `&dyn third_party_api::crypto::SecureRandom` for random bytes. The C++
//!   functions use BoringSSL directly.
//! - `CHECK` is an `assert!`, and the functions say so in `# Panics`.
//!   `DCHECK` is left out only where the Rust type system already rules it out.
//! - The AES-CTR functions take separate input and output slices. The C++
//!   in-place case is written as a copy by the caller, because Rust does not allow
//!   a shared and an exclusive borrow of one buffer. The overlap `CHECK` is
//!   therefore not needed.
//! - `crypto::SHA256HashString` returns the raw digest bytes as a `Vec<u8>`,
//!   because the digest is not UTF-8.
//! - Global singletons (`NSSInitSingleton`, `NSPRInitSingleton`) are held by an
//!   [`nss_util::NssContext`] that the caller keeps.
//! - `crypto::SecureAllocator` is not a Rust allocator. [`process_bound_string::SecureBuffer`]
//!   zeroes its items when it is dropped, then calls its observer. The
//!   allocate and deallocate steps are part of `with_capacity` and `Drop`.
//! - `SubtlePassKey` is a plain token. Its C++ friend list is not enforced here.
//! - The `HmacSigner::Finish(span)` in C++ writes the MAC before it checks the
//!   size. The port checks the size first.

pub mod aes_cbc;
pub mod aes_ctr;
pub mod crypto_export;
pub mod evp;
pub mod hash;
pub mod hmac;
pub mod kdf;
pub mod nss_api;
pub mod nss_crypto_module_delegate;
pub mod nss_util;
pub mod nss_util_internal;
pub mod openssl_util;
pub mod pem;
pub mod platform;
pub mod primitives;
pub mod process_bound_string;
pub mod random;
pub mod scoped_nss_types;
pub mod secure_hash;
pub mod secure_util;
pub mod sha2;
pub mod subtle_passkey;

#[cfg(test)]
mod tests;
