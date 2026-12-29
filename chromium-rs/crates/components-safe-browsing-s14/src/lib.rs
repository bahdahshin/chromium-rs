// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/safe_browsing/core/browser/db`
//! and from `components/metrics`, `components/signin` and
//! `components/safe_browsing/core/browser/password_protection`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/safe_browsing/core/browser/db/v5_store.{h,cc}`: [`v5_store`],
//!   with the V5 store, its factory and the migration from V4. The C++ unit
//!   tests in `v5_store_unittest.cc` are ported under `v5_store::tests`.
//! - `components/metrics/cpu_metrics_provider.{h,cc}`: [`cpu_metrics_provider`].
//! - `components/metrics/dwa/dwa_recorder_factory_impl.{h,cc}`: [`dwa_recorder_factory_impl`].
//! - `components/metrics/expired_histogram_util.{h,cc}`: [`expired_histogram_util`].
//! - `components/metrics/gms_metrics_provider.{h,cc}`: [`gms_metrics_provider`].
//! - `components/metrics/persistent_synthetic_trial_observer.{h,cc}`:
//!   [`persistent_synthetic_trial_observer`].
//! - `components/metrics/sampling_metrics_provider.{h,cc}`: [`sampling_metrics_provider`].
//! - `components/safe_browsing/core/browser/password_protection/stub_password_reuse_detection_manager_client.{h,cc}`:
//!   [`stub_password_reuse_detection_manager_client`].
//! - `components/signin/public/browser/account_investigator.{h,cc}`: [`account_investigator`].
//!
//! ## Tests not ported
//!
//! No test of `components/safe_browsing/core/browser/db/v5_store_unittest.cc`
//! is left out. Its 92 tests are in `v5_store::tests` and its submodules.
//!
//! ## Differences from the C++
//!
//! - `V5Store` (in [`v5_store`]):
//!   - The primitives used for the SHA-256 checksums are passed in as an
//!     `Rc<dyn Primitives>`, and the feature list as a `FeatureList`.
//!   - `DeleteFile` removes a regular file, or an empty directory, and reports
//!     success when the path does not exist, as the C++ function does.
//!   - `ApplyUpdate` posts its callback to the task runner, as in C++. The
//!     store is also returned as a concrete `V5Store` by
//!     `V5Store::apply_update_to_new_store`, so that tests can inspect it.
//!   - The migration time is measured with `std::time::Instant`, not the C++
//!     `ElapsedTimer`.
//!   - The histogram of the number of additions and removals hashes does not
//!     model the exclusive-maximum buckets of the C++ `UMA_HISTOGRAM_COUNTS`.
//! - UMA histograms are recorded into a [`chromium_base::metrics::Histograms`]
//!   that the caller passes in. The C++ `base::HistogramBase` flags are not
//!   modelled.
//! - `base::CPU`, `base::SysInfo`, `base::android::device_info`,
//!   `base::StatisticsRecorder` and BoringSSL's SHA-1 are traits that the
//!   caller implements (`CpuInfo`, `SysInfo`, `DeviceInfo`,
//!   `RecordCheckerSink`, `ObsoletePrimitives`).
//! - The feature list is passed explicitly, as in the rest of the port.
//! - `DwaRecorderFactoryImpl::create` returns the `Receiver` for the caller to
//!   keep, where C++ uses a self-owned receiver. The factory keeps the
//!   receivers of the recorder interfaces that it binds for its own lifetime.
//! - `AccountInvestigator` is generic over an [`account_investigator::IdentityManagerForAccountInvestigator`]
//!   trait, which the real `IdentityManager` implements. Its `Clock` is the
//!   task queue that it is created with, and the periodic timer is the
//!   `PersistentRepeatingTimer` of `components-metrics-s2`.
//! - The `ExpectSharedReportHistograms` helper of the C++ tests does not
//!   check its `is_shared` argument, which the C++ helper does not use.
//!   `GetTotalCountsForPrefix` is replaced by a count over the histogram names
//!   that the cookie jar code can record, since [`chromium_base::metrics::Histograms`]
//!   has no prefix query.
//! - The `persistent_synthetic_trial_observer` test reads the profile through a
//!   local persistent memory allocator fake in `test_support`.

pub mod account_investigator;
pub mod cpu_metrics_provider;
pub mod dwa_recorder_factory_impl;
pub mod expired_histogram_util;
pub mod gms_metrics_provider;
pub mod persistent_synthetic_trial_observer;
pub mod sampling_metrics_provider;
pub mod stub_password_reuse_detection_manager_client;
pub mod v5_store;

#[cfg(test)]
mod test_support;
