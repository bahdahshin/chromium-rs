// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `chrome/browser/` (ash, bookmarks,
//! browser_actuator).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! Each C++ file is in the module of the same name, with its `.h` and `.cc`.
//!
//! - `chrome/browser/ash/floating_sso/cookie_sync_conversions.{h,cc}`: [`cookie_sync_conversions`].
//! - `chrome/browser/ash/input_method/text_utils.{h,cc}`: [`text_utils`].
//! - `chrome/browser/ash/kerberos/data_pipe_utils.{h,cc}`: [`data_pipe_utils`].
//! - `chrome/browser/ash/login/oobe_apps_service/oobe_apps_types.{h,cc}`: [`oobe_apps_types`].
//! - `chrome/browser/ash/login/oobe_quick_start/connectivity/advertising_id.{h,cc}`: [`advertising_id`].
//! - `chrome/browser/ash/login/saml/saml_metric_utils.{h,cc}`: [`saml_metric_utils`].
//! - `chrome/browser/ash/login/smart_lock/smart_lock_metrics.{h,cc}`: [`smart_lock_metrics`].
//! - `chrome/browser/ash/login/error_screens_histogram_helper.{h,cc}`: [`error_screens_histogram_helper`].
//! - `chrome/browser/ash/net/network_diagnostics/network_diagnostics_routine.{h,cc}`: [`network_diagnostics_routine`].
//! - `chrome/browser/ash/performance/pausable_timer.{h,cc}`: [`pausable_timer`].
//! - `chrome/browser/ash/policy/dlp/dlp_file_destination.{h,cc}`: [`dlp_file_destination`].
//! - `chrome/browser/ash/policy/remote_commands/crd/public/shared_crd_session.{h,cc}`: [`shared_crd_session`].
//! - `chrome/browser/ash/policy/skyvault/waitable_scoped_temp_dir.{h,cc}`: [`waitable_scoped_temp_dir`].
//! - `chrome/browser/ash/power/auto_screen_brightness/brightness_monitor.h`: [`brightness_monitor`].
//! - `chrome/browser/ash/power/ml/boot_clock.{h,cc}`: [`boot_clock`].
//! - `chrome/browser/ash/power/ml/recent_events_counter.{h,cc}`: [`recent_events_counter`].
//! - `chrome/browser/ash/power/ml/smart_dim/ml_agent_util.{h,cc}`: [`smart_dim_ml_agent_util`].
//! - `chrome/browser/ash/printing/history/print_job_database.h`: [`print_job_database`].
//! - `chrome/browser/ash/secure_channel/nearby_endpoint_finder.{h,cc}`: [`nearby_endpoint_finder`].
//! - `chrome/browser/bookmarks/bookmark_merged_surface_service_observer.h`: [`bookmark_merged_surface_service_observer`].
//! - `chrome/browser/browser_actuator/colocation/colocation_proof_signer.{h,cc}`: [`colocation_proof_signer`].
//!
//! The messages of `chrome/browser/ash/printing/history/print_job_info.proto`
//! and of `chrome/browser/ash/login/oobe_apps_service/proto/oobe.proto`, and
//! the part of `chromeos/services/network_health/public/mojom/network_diagnostics.mojom`
//! that the routine uses, are in [`print_job_info`], in [`oobe_apps_types`]
//! and in [`network_diagnostics_mojom`]. None of these is a generated module
//! of `chromium-proto` or `chromium-mojom`.
//!
//! ## Not ported
//!
//! Nothing of the files above is left out. Parts that other crates provide:
//!
//! - `net::X509Certificate::CreateCertificateListFromBytes` is the trait
//!   [`saml_metric_utils::CertificateListParser`].
//! - `chromeos.network_diagnostics.mojom.NetworkDiagnosticsRoutines` (the
//!   interface) is not in this crate: no file of the slice uses it.
//! - `BookmarkParentFolder` has no crate yet. The observer takes it as the
//!   associated type `ParentFolder`.
//! - `base::ThreadPool` is a [`waitable_scoped_temp_dir::BackgroundRunner`].
//!
//! ## Tests not ported
//!
//! The unit tests of the files above are ported, in their modules, except
//! these. Each tests a class whose implementation is in another slice, or has
//! no port yet:
//!
//! - `chrome/browser/ash/power/auto_screen_brightness/brightness_monitor_impl_unittest.cc`:
//!   `BrightnessMonitorImpl`, in `brightness_monitor_impl.cc`.
//! - `chrome/browser/ash/printing/history/print_job_database_impl_unittest.cc`:
//!   `PrintJobDatabaseImpl`, in `print_job_database_impl.cc` (slice `chrome-browser-s24`).
//! - `chrome/browser/ash/secure_channel/nearby_endpoint_finder_impl_unittest.cc`:
//!   `NearbyEndpointFinderImpl`, in `nearby_endpoint_finder_impl.cc`.
//! - `chrome/browser/ash/policy/remote_commands/crd/shared_crd_session_impl_unittest.cc`:
//!   `SharedCrdSessionImpl`, in `shared_crd_session_impl.cc`.
//!
//! `chrome/browser/ash/power/ml/smart_dim/ml_agent_util_unittest.cc` reads two
//! JSON files from the test data, which are not in the source tree. Their
//! content is written into the test, with the values that the test checks.
//!
//! ## Differences from the C++
//!
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`]
//!   handle that the caller passes in, not into the global UMA store.
//! - Functions that take the operating system or a thread pool take a trait
//!   or a [`waitable_scoped_temp_dir::BackgroundRunner`]; see each module.

pub mod advertising_id;
pub mod bookmark_merged_surface_service_observer;
pub mod boot_clock;
pub mod brightness_monitor;
pub mod colocation_proof_signer;
pub mod cookie_sync_conversions;
pub mod data_pipe_utils;
pub mod dlp_file_destination;
pub mod error_screens_histogram_helper;
pub mod nearby_endpoint_finder;
pub mod network_diagnostics_mojom;
pub mod network_diagnostics_routine;
pub mod oobe_apps_types;
pub mod pausable_timer;
pub mod print_job_database;
pub mod print_job_info;
pub mod recent_events_counter;
pub mod saml_metric_utils;
pub mod shared_crd_session;
pub mod smart_dim_ml_agent_util;
pub mod smart_lock_metrics;
pub mod text_utils;
pub mod waitable_scoped_temp_dir;
