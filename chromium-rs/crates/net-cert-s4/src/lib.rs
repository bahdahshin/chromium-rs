// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `net/cert` and `net/ssl` files for Linux and ChromeOS,
//! in part: the caching certificate verifier, the Certificate Transparency
//! policy, the Signed Tree Head, the platform trust store, the compiled-in Chrome
//! Root Store, the cipher suite names and the OpenSSL error glue.
//!
//! ## State
//!
//! This crate has not been accepted, because the verification in the caching
//! certificate verifier and eight of its C++ tests are not ported.
//!
//! ## C++ files covered
//!
//! - `net/cert/cert_type.h` as [`cert_type`]
//! - `net/cert/ct_policy_enforcer.h` and `net/cert/ct_policy_enforcer.cc` as
//!   [`ct_policy_enforcer`]
//! - `net/cert/signed_tree_head.h` and `net/cert/signed_tree_head.cc` as
//!   [`signed_tree_head`]
//! - `net/cert/internal/platform_trust_store.h` and
//!   `net/cert/internal/platform_trust_store.cc` as [`platform_trust_store`]
//! - `net/cert/internal/chrome_root_store_data.h` as [`chrome_root_store_data`]
//! - `net/cert/chrome_root_store_mtc_ca_certificate.h` as
//!   [`chrome_root_store_mtc_ca_certificate`]
//! - `net/ssl/ssl_cipher_suite_names.h` and `net/ssl/ssl_cipher_suite_names.cc`
//!   as [`ssl_cipher_suite_names`]
//! - `net/ssl/openssl_ssl_util.h` and `net/ssl/openssl_ssl_util.cc` as
//!   [`openssl_ssl_util`]
//! - `net/cert/caching_cert_verifier.h` and `net/cert/caching_cert_verifier.cc`
//!   as [`caching_cert_verifier`], in part (see below)
//!
//! ## Not ported
//!
//! - `CachingCertVerifier::Verify` and `CachingCertVerifier::OnRequestFinished`.
//!   When the inner verifier completes later, the result must go into the
//!   caller's storage and into the cache. The `CertVerifier::verify` trait in
//!   `net_cert_s1` does not give the result back on completion. So the
//!   asynchronous path, and the `CertVerifier` trait implementation that needs
//!   it, are missing. The synchronous parts are ported, see
//!   [`caching_cert_verifier`].
//! - The BoringSSL calls: `SSL_get_cipher_by_value` and the `SSL_CIPHER`
//!   accessors, the error queue, the `SSL` connection state and the
//!   `SSL_CREDENTIAL` calls. They are traits, and the caller supplies them:
//!   [`ssl_cipher_suite_names::SslCipherTable`], [`openssl_ssl_util`]'s
//!   `OpenSslErrorQueue`, `SslErrorCodes`, `SslConnection` and
//!   `SslCredentialApi`.
//! - `bssl::TrustStore`, the base of `PlatformTrustStore`, and the
//!   `bssl::CertificateTrust` type. [`platform_trust_store::PlatformTrustStore`]
//!   takes the trust type as an associated type.
//! - `bssl::EncodeMtcCaCertificate`. It is the trait
//!   [`chrome_root_store_mtc_ca_certificate::MtcCaCertificateEncoder`].
//! - The compiled-in Chrome Root Store data and its functions, which are in
//!   generated files. [`chrome_root_store_data::CompiledChromeRootStore`] is the
//!   trait that the data implements.
//! - Logging: `PLOG(ERROR)`, `LOG(WARNING)`, `DVLOG` and the `DCHECK`s of the
//!   C++ files, except where the Rust states a `debug_assert!`.
//! - The `OpenSSLErrStackTracer` argument of `MapOpenSSLError`. It is only there
//!   to make the caller clear the stack, so it is not needed.
//!
//! ## Tests not ported
//!
//! - `caching_cert_verifier_unittest.cc`: `ObserverIsForwarded` is ported in
//!   [`caching_cert_verifier`]. The other eight tests are not: six TEST_F tests,
//!   and the TEST_P tests `CacheClearedSyncVerification` and
//!   `CacheClearedAsyncVerification`. Each one calls
//!   `CachingCertVerifier::Verify`, which is missing (see above), to fill or
//!   read the cache. `CacheClearedAsyncVerification` also needs the missing
//!   `OnRequestFinished` path.
//! - The `ssl_cipher_suite_names_unittest.cc` tests are ported in
//!   [`ssl_cipher_suite_names`]. Their cipher table is a test table with the
//!   properties of the suites that the tests name, since BoringSSL's table is
//!   not in the tree. The expected values are the ones of the C++ tests.
//!
//! ## Differences from the C++
//!
//! - The enums keep the C++ values as their discriminants, for example
//!   [`cert_type::CertType`].
//! - [`signed_tree_head::SignedTreeHead::default`] gives zero for each scalar
//!   field. The C++ leaves them uninitialized.
//! - [`signed_tree_head::SignedTreeHead::print_to`] returns the text. It writes
//!   the timestamp in the same format as `operator<<(Time)`.
//! - The C++ `SSLVersionToString` leaves its output unchanged for an unknown
//!   version. [`ssl_cipher_suite_names::ssl_version_to_string`] returns `None`.
//! - `GetNetSSLVersion` returns `SSL_CONNECTION_VERSION_UNKNOWN` (0) for a
//!   version that is not one of the four TLS versions. The C++ has `NOTREACHED`
//!   there, and then returns an undefined value.
//! - `CachingCertVerifier` takes the `FeatureList` and the `Histograms` as
//!   arguments, and holds them. The C++ reads the global feature list and the
//!   global histograms.
//! - `CachingCertVerifier` locks its state with a mutex, since its observers
//!   must be `Send + Sync`. A poisoned lock is used as it is.
//! - `CachingCertVerifier` registers two separate observer objects, one with
//!   the inner verifier and one with the certificate database. Both forward to
//!   the same state. The C++ class is itself the observer.
//! - The `config_id` counter wraps around at `u32::MAX`, as the C++ `uint32_t`.
//! - `ConfigureSSLCredential` gets the buffers of the OCSP response and of the
//!   SCT list as bytes, and the trait does the `CRYPTO_BUFFER` allocation.
//! - `OpenSSLPutNetError` passes the value on as the C++ does, even when it is
//!   out of the 12-bit range that OpenSSL reserves.
//! - The `SSL_R_*` reasons are named by the caller's
//!   `SslErrorCodes::classify_ssl_reason`, since BoringSSL's constants are not in
//!   the tree.

pub mod caching_cert_verifier;
pub mod cert_type;
pub mod chrome_root_store_data;
pub mod chrome_root_store_mtc_ca_certificate;
pub mod ct_policy_enforcer;
pub mod openssl_ssl_util;
pub mod platform_trust_store;
pub mod signed_tree_head;
pub mod ssl_cipher_suite_names;
