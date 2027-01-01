// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's chrome/services/speech/soda,
//! chrome/services/util_win and storage/browser (file system and quota).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `chrome/services/speech/soda/cros_soda_client.{h,cc}` -> [`cros_soda_client`]
//! - `chrome/services/util_win/av_products.{h,cc}` -> [`av_products`]
//! - `chrome/services/util_win/processor_metrics.{h,cc}` -> [`processor_metrics`]
//! - `chrome/services/util_win/tpm_metrics.{h,cc}` -> [`tpm_metrics`]
//! - `storage/browser/file_system/external_mount_points.{h,cc}` -> [`external_mount_points`]
//! - `storage/browser/quota/client_usage_tracker.{h,cc}` -> [`client_usage_tracker`]
//!
//! ## Not ported
//!
//! - The Windows system calls (COM, WMI, kernel32 and the file version API) are
//!   not linked. Each one is a method of a trait that the platform implements.
//!   Their wiring is not checked here.
//! - `processor_metrics.cc` has no COM class factory. `GetClassObject` there
//!   reads one WMI property, and it is ported as `processor_metrics::get_class_object`.
//!
//! ## Tests not ported
//!
//! - `tpm_metrics_unittest.cc` has one test, `DISABLED_TpmTest`, which is
//!   disabled in the C++ too. Its logic is tested with fakes instead.
//! - `av_products_unittest.cc`: `DISABLED_ResultCodeHistogram` is disabled in
//!   the C++ and needs a real Security Center. It is not ported.
//! - `external_mount_points_unittest.cc`: the Windows path-separator cases of
//!   the add, virtual path and cracking tests are Windows-only and are not
//!   ported.
//! - `processor_metrics_unittest.cc`: `TestRecordProcessorMetrics` runs against
//!   the real WMI and kernel32. Its four histogram counts are checked by
//!   `records_every_metric_with_a_wmi_connection` with fakes instead.
//!
//! ## Differences from the C++
//!
//! - `cros_soda_client`: `reset` takes the `ServiceConnection` as a parameter,
//!   where the C++ calls `ServiceConnection::GetInstance()`. Mojo is the
//!   `chromium-mojom` stand-in, and the calls go through its `TaskQueue`.
//!   Sequence checks are replaced by `Rc` ownership. `LOG(DFATAL)` and `DCHECK`
//!   become `debug_assert!`. A null callback is skipped. An out-of-range
//!   language id is dropped, where Mojo would reject the message. A
//!   `LabelCorrectionEvent` is ignored, where the C++ logs an error.
//! - `external_mount_points`: `crack_url` takes the `FileSystemURL` constructor
//!   from a `GURL` as the trait [`external_mount_points::FileSystemUrlFromGurl`],
//!   because `storage-browser-s1` keeps that constructor private. The map keys are bytes (`Vec<u8>`), and
//!   `get_debug_json_for_key` skips names or paths that are not UTF-8. The
//!   system instance is a `OnceLock`, in place of `SystemMountPointsLazyWrapper`.
//!   The `FileSystemBackend` trait is not implemented, so `revoke_file_system`
//!   is an inherent method. The `cracked_id` output of `crack_virtual_path` is
//!   not used.
//! - `client_usage_tracker`: the sums of usage are saturating. In
//!   `get_buckets_usage`, a negative usage reported by the client is clamped to
//!   zero; `get_bucket_usage` passes the reported value on unchanged. The
//!   `UsageTracker*` constructor argument is dropped, as the C++ never uses it.
//!   The `QuotaClient` trait is local: it has the one call of the mojom
//!   interface that this class makes. The observer is the
//!   `SpecialStoragePolicyObserver` of `sql-s1`. `get_bucket_usage` is public
//!   in this port. The C++ has it private and unused.
//! - `processor_metrics`: the WMI, COM and kernel32 calls are the trait
//!   [`processor_metrics::ProcessorPlatform`]. `chrome::mojom::ProcessorMetrics`
//!   is not in `chromium-mojom`, so it is the local trait
//!   [`processor_metrics::ProcessorMetrics`]. The OS values of the enclave types
//!   are left to the platform. `RecordEnclaveAvailabilityInternal` is folded
//!   into `record_enclave_availability`.
//! - `av_products`: the Windows calls are the traits [`av_products::AvPlatform`],
//!   [`av_products::WscProductList`] and [`av_products::WscProduct`]. The
//!   COM apartment check and the blocking-call scope are not modeled. The hashes
//!   use `components-variations-s1`. UTF-16 text is converted with lossy UTF-8.
//! - `tpm_metrics`: the `TpmCoreProvisioning` library is the trait
//!   [`tpm_metrics::TpmCoreProvisioning`]. Reading a wide string follows the
//!   two-call pattern of the C++. A buffer of size 0 gives an empty string.
//! - The constants and types of the headers are in the modules, with the same
//!   names and values, except where a file notes otherwise.

pub mod av_products;
pub mod client_usage_tracker;
pub mod cros_soda_client;
pub mod external_mount_points;
pub mod processor_metrics;
pub mod tpm_metrics;
