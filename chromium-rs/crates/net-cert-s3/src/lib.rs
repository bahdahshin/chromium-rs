// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `net/cert/x509_util` and of the `net/ssl` client certificate
//! files: `client_cert_identity`, `client_cert_store`, `ech_mode_getter` and
//! `ssl_handshake_details`.
//!
//! ## C++ files covered
//!
//! - `net/cert/x509_util.h` and `net/cert/x509_util.cc`, except the functions
//!   listed under "Not ported".
//! - `net/ssl/client_cert_identity.h` and `net/ssl/client_cert_identity.cc`.
//! - `net/ssl/client_cert_store.h`.
//! - `net/ssl/ech_mode_getter.h`.
//! - `net/ssl/ssl_handshake_details.h`.
//!
//! ## Not ported
//!
//! - `ExtractMtcTrustAnchorIdFromDERCert`. It parses a certificate with
//!   `bssl::ParsedCertificate::Create` and reads `mtc_ca_info`, which needs the
//!   BoringSSL `pki` parser. No crate has it.
//! - `GetBufferPool`, `CreateCryptoBuffer` (both overloads, and the declared-only
//!   `const char*` one) and `CreateCryptoBufferFromStaticDataUnsafe`. They need
//!   the `CRYPTO_BUFFER` pool, which is a BoringSSL object, and the trait
//!   `CryptoBuffer` has no constructor.
//! - `CreateSignatureVerifierWithCertificate`. It needs the BoringSSL extension
//!   parser and `crypto::keypair::PublicKey`, which are not ported here.
//!
//! ## Tests not ported
//!
//! Of the TESTs in `x509_util_unittest.cc`, these are not ported:
//!
//! - `CreateKeyAndSelfSigned`, `CreateSelfSigned`: they parse the output with
//!   BoringSSL's `pki` library, which this crate does not have.
//! - `CreateChannelBindings_SHA1`, `_SHA256`, `_SHA384`, `_SHA512` and
//!   `_Unsupported_MD4`: they need real DER certificates parsed by a
//!   `CertificateSignatureParser`, and no crate in the tree implements that trait.
//! - `CreateSignatureVerifierWithCertificate`, `HasRsaPkcs1Sha1Signature`: they
//!   need real DER certificates and the same parser, which is not implemented here.
//! - `ExtractMtcTrustAnchorIdFromDERCert`: it needs `EncodeMtcCaCertificate` and
//!   the `pki` parser.
//! - `CreateParsedCertificateHistograms`,
//!   `CreateParsedCertificateRdnAttributeOrderHistogram`: they need
//!   `ParsedCertificate::Create`.
//!
//! The OID and trust anchor ID tests are ported in `x509_util.rs`, as
//! `LastOidComponentFromBase`, `SplitLastOidComponent`, `ParseTlsTrustAnchorIDs`
//! and `TrustAnchorIDsToString`. They use the same inputs and expected values.
//!
//! The tests of `client_cert_identity_unittest.cc` are ported in
//! `client_cert_identity.rs`, with fake certificates (see there).
//!
//! ## Differences from the C++
//!
//! - BoringSSL's `CBB` builder is replaced by plain byte functions that return
//!   the DER. Functions that wrote into a `CBB` now return `Option<Vec<u8>>`.
//! - The `bssl` parser and the key operations are traits that the caller
//!   supplies: [`x509_util::CertificateSignatureParser`],
//!   [`x509_util::Pkcs7Parser`], [`x509_util::CertSigningKey`] and
//!   `chromium_base`'s `Clock`. Histograms go to a `Histograms` value that the
//!   caller passes in.
//! - `DefaultParseCertificateOptions` and `CreateParsedCertificate` take the
//!   `FeatureList` to read, not a global one.
//! - The `LOG(ERROR)` calls in `AddName` are left out.
//! - `CreateUnusableCert` takes the key from the caller, where the C++ generates
//!   a P-256 key. It returns `None` where the C++ CHECK-fails.
//! - Byte strings that come from certificates are `&[u8]`, and are not checked
//!   for UTF-8.
//! - `ClientCertIdentitySorter` takes the time from a `Clock` in its
//!   constructor.
//! - `ClientCertIdentity` is a trait with the data in `ClientCertIdentityData`.
//!   `SelfOwningAcquirePrivateKey` takes an `Arc`.
//! - `GetTLSServerEndPointChannelBinding` returns the token. It is `None` where
//!   the C++ returns false.

pub mod client_cert_identity;
pub mod client_cert_store;
pub mod ech_mode_getter;
pub mod ssl_handshake_details;
pub mod x509_util;
