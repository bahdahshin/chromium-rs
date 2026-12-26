// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `components/metrics` and
//! `components/trusted_vault` in this slice.
//!
//! ## State
//!
//! This crate has not been accepted, because 13 C++ tests of the recovery key
//! store certificates are not ported.
//!
//! ## C++ files covered
//!
//! - `components/metrics/machine_id_provider.h`: [`machine_id_provider`].
//! - `components/metrics/cloned_install_detector.{h,cc}`:
//!   [`cloned_install_detector`].
//! - `components/metrics/content/extensions_helper.h`:
//!   [`extensions_helper`].
//! - `components/metrics/early_safe_metrics_provider.h`:
//!   [`early_safe_metrics_provider`].
//! - `components/metrics/mapping/metrics_mapping_features.{h,cc}`:
//!   [`mapping::metrics_mapping_features`].
//! - `components/metrics/metrics_upload_scheduler.{h,cc}`:
//!   [`metrics_upload_scheduler`].
//! - `components/metrics/structured/histogram_util.{h,cc}`:
//!   [`structured::histogram_util`].
//! - `components/metrics/structured/lib/resource_info.{h,cc}`:
//!   [`structured::lib::resource_info`].
//! - `components/metrics/structured/lib/event_buffer.h`:
//!   [`structured::lib::event_buffer`].
//! - `components/metrics/structured/storage_manager.{h,cc}`:
//!   [`structured::storage_manager`].
//! - `components/metrics/structured/structured_metrics_scheduler.{h,cc}`:
//!   [`structured::structured_metrics_scheduler`].
//! - `components/trusted_vault/local_recovery_factor.h`:
//!   [`local_recovery_factor`].
//! - `components/trusted_vault/recovery_key_store_certificate.{h,cc}`:
//!   [`recovery_key_store_certificate`].
//! - `components/trusted_vault/recovery_key_store_connection.h`:
//!   [`recovery_key_store_connection`].
//!
//! The C++ `components/signin/public/identity_manager/account_info.h` is
//! partly ported, in [`core_account_info`], for the `CoreAccountInfo` data
//! only. `components/trusted_vault/trusted_vault_histograms.h` is partly
//! ported, in [`trusted_vault_histograms`], for the one enum that
//! `LocalRecoveryFactor` uses.
//!
//! ## Not ported
//!
//! - `ParseSerialNumberForTesting` of `MachineIdProvider` is for Windows only.
//! - `kICloudKeychain` of `LocalRecoveryFactorType` is only on macOS.
//! - `MetricsUploadScheduler::RestartWithUnsentLogsInterval` is missing. It
//!   needs `MetricsScheduler::SetInterval`, which is private in
//!   `components-metrics-s2`.
//! - `StructuredMetricsScheduler::LogMetricsInitSequence` is missing. The
//!   override needs a hook in `MetricsRotationScheduler`, whose gate in
//!   `components-metrics-s2` always records `UMA.InitSequence`.
//! - `RecoveryKeyStoreConnectionImpl` is in
//!   `components/trusted_vault/recovery_key_store_connection_impl.cc`, which is
//!   in no slice. Only the interface [`recovery_key_store_connection`] is here.
//! - The `EventStorage` base of `metrics::structured::StorageManager` is not
//!   ported. The base is in `components-metrics-s3`. This slice has only the
//!   delegate part of `StorageManager`.
//! - `CHECK_IS_TEST()` is not ported. Rust has no test-build check to make.
//! - `base::HashMetricName` is not in `chromium-base`. The caller gives it
//!   as a `MetricNameHasher` from `components-metrics-s3`.
//!
//! ## Tests not ported
//!
//! The C++ test files are `components/metrics/cloned_install_detector_unittest.cc`,
//! `components/trusted_vault/recovery_key_store_certificate_unittest.cc` and
//! `components/trusted_vault/recovery_key_store_connection_unittest.cc`.
//!
//! The seven TEST_F of `recovery_key_store_connection_unittest.cc` are not
//! ported. All of them create `RecoveryKeyStoreConnectionImpl`, which is in
//! `components/trusted_vault/recovery_key_store_connection_impl.cc`. That file
//! is in no slice and no crate. It calls `VaultServiceClient` and
//! `TrustedVaultRequest`, which no crate in the tree has yet
//! (`TrustedVaultRequest` is planned in `components-trusted-vault-s3`). The
//! tests also need the network test loader. This slice has only the interface
//! [`recovery_key_store_connection`]. The tests are
//! `ShouldUpdateRecoveryKeyStoreAndHandleSuccess`,
//! `ShouldHandleErrorsDuringUpdateRecoveryKeyStore`, `ShouldListVaults`,
//! `ShouldHandleErrorsDuringListVaults`, `ShouldHandleNetworkErrorDuringFetch`,
//! `ShouldHandleParseErrorDuringFetchCerts` and `ShouldFetchAndParseCertificates`.
//!
//! The 13 TEST_F of `recovery_key_store_certificate_unittest.cc` that are not
//! ported are named here with the step whose result the test checks. Each of
//! those steps is decided by BoringSSL or by a signature check, which the crate
//! takes as the [`CertificatePlatform`] trait. A test platform that answers
//! those steps with the C++ test's own expected results would only check that
//! the stand-in returns what the test expects, so none is written. The crate's
//! logic in these tests is covered by the tests of this crate named in the
//! paragraph after this list.
//!
//! - `Internals_VerifySignatureChainSuccess`: the result of `build_path`.
//! - `Internals_VerifySignatureChainSkipsNotB64Intermediates`: the result of
//!   `build_path`. The skipped intermediate is checked by
//!   `verify_signature_chain_passes_only_valid_intermediates`.
//! - `Internals_VerifySignatureChainExpired`: the result of `build_path` for
//!   a time after the validity period. The time is checked by
//!   `verify_signature_chain_passes_time_to_path_builder`.
//! - `Internals_VerifySignatureChainNotYetValid`: the result of `build_path`
//!   for a time before the validity period. The time is checked by the same
//!   test.
//! - `Internals_VerifySignature`: the result of the signature check.
//! - `Internals_VerifySignatureNotValid`: the result of the signature check.
//! - `Internals_VerifySignatureNotBase64`: its first assertion is the result
//!   of `build_path`. Its second step, the base64 check, is ported as
//!   `verify_signature_rejects_not_base64_signature`, which is not the whole
//!   test.
//! - `Internals_ExtractEndpointPKs`: the result of `build_path` for each
//!   endpoint, and the key type and SPKI of the endpoints, which need a DER
//!   parser.
//! - `Internals_ExtractEndpointIgnoresBadCerts`: the result of `build_path` for
//!   the three valid endpoints.
//! - `Internals_ExtractEndpointIgnoresBadBase64`: the result of `build_path`
//!   for the three valid endpoints.
//! - `ParseSuccess`: the chain and the signature check of `sig.xml`.
//! - `Parse_BadCertXml`: `Parse` checks the chain and the signature of sig.xml
//!   before it parses cert.xml, so the false result depends on the platform.
//! - `Parse_BadSignature`: the result of the signature check.
//!
//! `Parse_BadSigXml` and `Parse_BadChain` are ported as `parse_bad_sig_xml`
//! and `parse_bad_chain`. Both fail before the platform is asked for a
//! verdict. The test-only crypto `UnreachableCrypto` is the `C` parameter
//! of `Parse`, and none of its functions is called.
//!
//! `Internals_VerifySignatureChainCertificateNotB64` is ported with a platform
//! that accepts nothing. Its result is decided by the base64 check before any
//! certificate is parsed.
//!
//! The extra tests `verify_signature_chain_passes_only_valid_intermediates`,
//! `verify_signature_chain_passes_time_to_path_builder` and
//! `verify_signature_passes_kind_and_bytes_to_platform` are not C++ tests.
//! They use a platform that records its inputs and answers with a fixed
//! verdict, and they check only the inputs.
//!
//! ## Differences from the C++
//!
//! - Histograms are recorded into a [`Histograms`] that the caller passes.
//!   The UMA macros record into global state in C++. The bucket layout of each
//!   macro is not modeled, only the histogram name and the sample.
//! - `ClonedInstallDetector::new` takes the task queue, the histograms, a
//!   clock, a metric name hasher and the default machine id provider. The C++
//!   code uses the global time, `base::HashMetricName` and a `MachineIdProvider`
//!   built on each call.
//! - The machine id lookup runs on the task queue given to the detector, not
//!   on a thread pool. The reply runs later on the same queue. A reply does
//!   nothing when the detector has been dropped, as the C++ `WeakPtr` does.
//! - The test override of the machine id provider is per thread.
//! - The libxml reader is the trait [`XmlReader`]. The parse functions take
//!   an [`XmlParser`] that loads the document. The tests use a small reader
//!   that handles elements, empty elements and text. It is not an XML parser.
//! - BoringSSL's X.509 parser, trust store, path builder and signature verifier
//!   are the trait [`CertificatePlatform`]. `ConstructTrustedCertStore` is
//!   ported on top of it: it adds the root certificate of `root_ca.rs` as the
//!   only trust anchor, and panics if that root does not parse, as the C++
//!   `CHECK` does. The time encoding `EncodeTimeAsGeneralizedTime` is done by
//!   the implementation of `build_path`.
//! - `ExtractEndpointPublicKeys` skips an endpoint whose public key is
//!   empty, so there is no first byte to remove.
//! - `RecoveryKeyStoreCertificate` is generic over the `SecureBoxCrypto`
//!   of `components-trusted-vault-s2`, as `SecureBoxPublicKey` is.
//! - `StorageManager` keeps its delegate as a `Weak`. The C++ keeps a raw
//!   pointer, and the delegate's `on_flushed` takes `&self`.
//! - `EventBuffer` is a trait. Its C++ base constructor only stores the
//!   [`ResourceInfo`], so each implementation keeps it.
//! - `ResourceInfo` adds with wrapping arithmetic, as the C++ unsigned
//!   arithmetic wraps.
//! - `BackOffUploadInterval` computes the doubled interval in floating point
//!   and converts it with a saturating cast, as `static_cast<int64_t>` does for
//!   values in range.
//! - Feature names drop the `k` prefix, as in the other ported crates:
//!   `kWebiumMetricsMapping` is `WebiumMetricsMapping`.

pub mod cloned_install_detector;
pub mod core_account_info;
pub mod early_safe_metrics_provider;
pub mod extensions_helper;
pub mod local_recovery_factor;
pub mod machine_id_provider;
pub mod mapping;
pub mod metrics_upload_scheduler;
pub mod recovery_key_store_certificate;
pub mod recovery_key_store_connection;
mod root_ca;
pub mod structured;
#[cfg(test)]
mod test_certs;
pub mod trusted_vault_histograms;

pub use chromium_base::metrics::Histograms;
pub use recovery_key_store_certificate::{CertificatePlatform, XmlParser, XmlReader};
pub use structured::lib::resource_info::ResourceInfo;
