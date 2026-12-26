// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `components/metrics` and
//! `components/trusted_vault` in this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//!   in no crate. Only the interface [`recovery_key_store_connection`] is here.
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
//! All six TEST of `cloned_install_detector_unittest.cc` are ported, with the
//! same names in snake case.
//!
//! All 33 TEST_F of `recovery_key_store_certificate_unittest.cc` are ported,
//! with the same names in snake case. Their inputs and expected values are
//! those of the C++ tests. The platform that answers the BoringSSL questions
//! is the test-only `FixedPlatform`, which answers as BoringSSL does for the
//! certificates of the C++ test: the chain of the test data is valid from
//! 2023-09-05 21:51:00 UTC to 2025-04-09 UTC (the endpoints start two seconds
//! earlier, which the stand-in does not model), and the signature of the
//! signing certificate is valid for `kCertXml` only. The key types and the
//! SubjectPublicKeyInfo are read from the DER. The tests use `TestCrypto`,
//! whose public key is the X9.62 point. It checks the length and the leading
//! 0x04 of a point, not that the point is on the curve. Because the verdicts
//! of the platform are a stand-in, the tests show the logic of this crate
//! between the XML and the platform answer, not BoringSSL's answer.
//!
//! The seven TEST_F of `recovery_key_store_connection_unittest.cc` are not
//! ported. All of them create `RecoveryKeyStoreConnectionImpl`, which is in
//! `components/trusted_vault/recovery_key_store_connection_impl.cc`. That file
//! is in no crate. It calls `VaultServiceClient`, which no crate has, and the
//! tests use `MockVaultServiceClient` and the network test loader, which are
//! not ported either. This crate has only the interface
//! [`recovery_key_store_connection`]. The tests are
//! `ShouldUpdateRecoveryKeyStoreAndHandleSuccess`,
//! `ShouldHandleErrorsDuringUpdateRecoveryKeyStore`, `ShouldListVaults`,
//! `ShouldHandleErrorsDuringListVaults`, `ShouldHandleNetworkErrorDuringFetch`,
//! `ShouldHandleParseErrorDuringFetchCerts` and `ShouldFetchAndParseCertificates`.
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
//! - The XML documents and the base64 strings of the certificate functions are
//!   `&str`, so the caller must give UTF-8. The C++ takes `std::string_view`,
//!   which may hold any bytes.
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
