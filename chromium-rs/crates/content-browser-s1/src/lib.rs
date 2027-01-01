// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `content/browser`, and of `gin/gin_features`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `content/browser/bad_message.{h,cc}`, in [`bad_message`].
//! - `content/browser/bluetooth/bluetooth_metrics.{h,cc}`, in
//!   [`bluetooth_metrics`].
//! - `content/browser/cache_storage/cache_storage_scheduler_types.h`, in
//!   [`cache_storage_scheduler_types`].
//! - `content/browser/cache_storage/cache_storage_histogram_utils.{h,cc}`, in
//!   [`cache_storage_histogram_utils`].
//! - `content/browser/cache_storage/cache_storage_trace_utils.{h,cc}`, in
//!   [`cache_storage_trace_utils`].
//! - `content/browser/cross_origin_storage/cross_origin_storage_types.{h,cc}`,
//!   in [`cross_origin_storage_types`].
//! - `content/browser/preloading/prerender/prerender_final_status.{h,cc}`, in
//!   [`prerender_final_status`].
//! - `content/browser/service_worker/service_worker_consts.h`, in
//!   [`service_worker_consts`].
//! - `gin/gin_features.{h,cc}`, in [`gin_features`].
//!
//! ## Not ported
//!
//! - `content/browser/bad_message.cc`: the crash key that `GetRequestedSiteInfoKey`
//!   returns is allocated through the [`bad_message::CrashKeys`] trait, which the
//!   caller supplies. Crash keys themselves are not ported.
//! - `content/browser/bluetooth/bluetooth_metrics.h`: the declarations
//!   `RecordGetCharacteristicsOutcome` (both overloads) and
//!   `RecordGetDescriptorsOutcome`. They have no definition in the source tree,
//!   so there is no behaviour to port.
//! - `gin/gin_features.h`: `kV8MemoryReducerStartDelay`, which is declared but
//!   has no definition in the source tree, so its default is not known.
//! - Logging, `DumpWithoutCrashing` and crash keys in `bad_message.cc`.
//! - The mojom types `blink::mojom::WebBluetoothRequestDeviceOptions`,
//!   `WebBluetoothScanFilter`, `WebBluetoothGATTQueryQuantity` and
//!   `CrossOriginStorageOrigins`, and `CrossOriginStorageAlgorithm`. They are not
//!   in `chromium-mojom`. [`bluetooth_metrics`] and [`cross_origin_storage_types`]
//!   define the parts that the code reads, with the names of the mojom types.
//! - The trace events of `cache_storage_trace_utils`. The values are built, as
//!   [`cache_storage_trace_utils::TracedValue`], and no trace event is recorded.
//! - The generated `operator<<` of the mojom enums, which is not in the source
//!   tree. [`cache_storage_trace_utils`] prints the Rust variant name instead.
//!
//! ## Tests not ported
//!
//! - `content/browser/cross_origin_storage/cross_origin_storage_registry_unittest.cc`:
//!   the other 17 tests drive two other classes. Ten need
//!   `CrossOriginStorageRegistry`, from `cross_origin_storage_registry.cc`,
//!   which no crate has. The seven of `CrossOriginStorageStagingWriter` are in
//!   the crate `content-public-s6`. The three `CrossOriginStorageTypesTest` tests of the file are ported
//!   as `cross_origin_storage_types::tests::hash_create_validation`,
//!   `hash_matches_digest` and `access_spec_from_mojo`.
//! - `content/browser/cross_origin_storage/cross_origin_storage_unittest.cc`: the
//!   `CrossOriginStorageTypesTest.ParseCrossOriginStorageAllowOrigin` test is
//!   ported as `cross_origin_storage_types::tests::parse_allow_origin`. The other
//!   tests drive `CrossOriginStorageManagerImpl` and its binder, which are in no
//!   crate of this slice.
//! - The other C++ files of this slice have no unit test.
//! - `bad_message.cc` has no unit test in the C++ tree. This crate has no test of
//!   the paths that shut down a renderer process (`received_bad_message_host`,
//!   `received_bad_message_on_ui_thread` and the UI-thread path of
//!   `received_bad_message_with_id`).

//! ## Differences from the C++
//!
//! - The UMA histograms are recorded with a [`chromium_base::metrics::Histograms`]
//!   argument. Times are recorded in milliseconds, as the UMA time macros do.
//! - Thread state (`BrowserThread::CurrentlyOn`) is passed in as a
//!   [`content_public_s1::browser_thread::BrowserThreadRuntime`]. The task that
//!   C++ posts to the UI thread is posted to a
//!   [`chromium_base::task::RemotePoster`], which must be the UI thread's queue.
//!   The posted task does not repeat the `CHECK` of the UI thread, because the
//!   poster already guarantees it.
//! - `CHECK` and `NOTREACHED` are `assert!` and panics. The
//!   `base::NotFatalUntil` argument of a `CHECK` is not ported, so the check
//!   always panics.
//! - `bad_message`: `LogBadMessage` does not write a trace event or `LOG(ERROR)`,
//!   and `ReceivedBadMessage` does not generate a crash dump.
//! - `bluetooth_metrics::record_request_device_options` visits the distinct UUIDs
//!   in sorted order, where C++ uses a hash set. The samples are the same, only
//!   their order differs.
//! - `to_preloading_failure_reason` returns the integer value. The
//!   `PreloadingFailureReason` enum of `content-public-s1` lists only its named
//!   values, so it cannot hold the other values.
//! - The `ServiceWorkerConsts` messages keep their `%s` and `%d` placeholders for
//!   the caller to fill in.
//! - `cache_storage_trace_utils`: `TracedValue` is a small dictionary of the
//!   values that these helpers set. A mojom enum gives the Rust variant name, as
//!   its `Debug` text (see the list of missing items above). The `std::u16string`
//!   arguments are `String` here, so the UTF-16 to UTF-8 conversion of
//!   `base::UTF16ToUTF8` is the caller's.
//! - `bad_message::get_requested_site_info_key`: the C++ static is the `OnceLock`
//!   slot that the caller keeps.
//! - `cross_origin_storage_types`: a parsed header gives its origins sorted and
//!   without duplicates, as a `base::flat_set` keeps them. The trustworthiness
//!   check (`net::IsOriginPotentiallyTrustworthy`) is passed in as a closure,
//!   because it needs the public suffix list and IDNA of `net-base-s6`.
//! - The Bluetooth and Cross-Origin Storage mojom types that are not in
//!   `chromium-mojom` are defined in their modules, with the same fields.

pub mod bad_message;
pub mod bluetooth_metrics;
pub mod cache_storage_histogram_utils;
pub mod cache_storage_scheduler_types;
pub mod cache_storage_trace_utils;
pub mod cross_origin_storage_types;
pub mod gin_features;
pub mod prerender_final_status;
pub mod service_worker_consts;
