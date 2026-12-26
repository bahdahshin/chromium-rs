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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//!   as [`caching_cert_verifier`], except for the eight unit tests named below
//!
//! ## Not ported
//!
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
//!   [`caching_cert_verifier`]. The other eight tests are not: `CacheHit`,
//!   `CacheHitCTResultsCached`, `DifferentCACerts`, `CacheCertVerificationDisabled`,
//!   `CacheEntryTtlRespected`, `CacheEntryMaxTtlEnforced`, and the TEST_P tests
//!   `CacheClearedSyncVerification` and `CacheClearedAsyncVerification`. Their
//!   inputs are the certificate files `ok_cert.pem`, `salesforce_com_test.pem`,
//!   `verisign_intermediate_ca_2011.pem` and `verisign_intermediate_ca_2016.pem`,
//!   which are not in the source tree. The C++ tests read them with
//!   `ImportCertFromFile`, so the same inputs cannot be made here.
//!   `CacheHitCTResultsCached` also needs the SCT of `ct::GetX509CertSCT`, which
//!   depends on the same certificate.
//!   The tests of [`caching_cert_verifier`] use a fake certificate and a fake
//!   inner verifier. They are not ports of the C++ tests, and they do not use
//!   the same inputs. They check a synchronous cache hit, the time to live from
//!   the feature parameter with its 30-minute limit, a different certificate
//!   that is not a hit, the disabled feature, and a configuration change during
//!   an asynchronous verification. They do not check the CT results. The cache
//!   clearing of the two `TEST_P` tests is checked only by the configuration
//!   change during an asynchronous verification.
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
//! - `CachingCertVerifier` implements `CertVerifier` with the result type
//!   [`caching_cert_verifier::SharedVerifyResult`], a shared handle to a
//!   `CertVerifyResult`. The inner verifier must use the same type. The
//!   asynchronous completion writes into the caller's handle, since a `&mut`
//!   borrow cannot be kept after `verify` returns. `new` takes such an inner
//!   verifier.
//! - The times come from a [`chromium_base::time::Clock`]. [`caching_cert_verifier::CachingCertVerifier::new`]
//!   uses the system clocks, and `with_clock` takes another one. The C++ reads
//!   the global clocks.
//! - The UMA histograms are recorded with [`chromium_base::metrics::Histograms`],
//!   as an integer of milliseconds, or 0 or 1 for the cache hits. The C++
//!   `UMA_HISTOGRAM_CUSTOM_TIMES` bucket layout is not reproduced.
//! - The `config_id` counter wraps around at `u32::MAX`, as the C++ `uint32_t`.
//! - `ConfigureSSLCredential` gets the buffers of the OCSP response and of the
//!   SCT list as bytes, and the trait does the `CRYPTO_BUFFER` allocation.
//! - `OpenSSLPutNetError` passes the value on as the C++ does, even when it is
//!   out of the 12-bit range that OpenSSL reserves.
//! - The `SSL_R_*` reasons are named by the caller's
//!   `SslErrorCodes::classify_ssl_reason`, since BoringSSL's constants are not in
//!   the tree.
//! - `EncodeChromeRootStoreMtcCaCertificate` takes no `CRYPTO_BUFFER_POOL`, and
//!   it returns the DER bytes of the certificate, not a `CRYPTO_BUFFER`. The
//!   caller's [`chrome_root_store_mtc_ca_certificate::MtcCaCertificateEncoder`]
//!   does the encoding.
//! - The BoringSSL values in this crate (`SSL_ERROR_*`, `TLS1_VERSION` to
//!   `TLS1_3_VERSION`, `ERR_LIB_OFFSET`, `ERR_LIB_MASK`, `ERR_REASON_MASK`, the
//!   `SSL_SIGN_*` codepoints and the library number of `ERR_LIB_SSL`) were not
//!   compared with BoringSSL's headers, because those headers are not in the
//!   source tree. The `SSL_CONNECTION_VERSION_*` values were compared with
//!   `net/ssl/ssl_connection_status_flags.h`.

pub mod caching_cert_verifier;
pub mod cert_type;
pub mod chrome_root_store_data;
pub mod chrome_root_store_mtc_ca_certificate;
pub mod ct_policy_enforcer;
pub mod openssl_ssl_util;
pub mod platform_trust_store;
pub mod signed_tree_head;
pub mod ssl_cipher_suite_names;
