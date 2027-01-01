// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `components/enterprise/client_certificates/core/constants.{h,cc}`:
//!   [`client_certificates_constants`].
//! - `components/enterprise/client_certificates/core/store_error.{h,cc}`:
//!   [`client_certificates_store_error`].
//! - `components/enterprise/client_certificates/core/upload_client_error.{h,cc}`:
//!   [`client_certificates_upload_client_error`].
//! - `components/enterprise/connectors/core/content_analysis_info_base.h`:
//!   [`connectors_content_analysis_info_base`].
//! - `components/enterprise/connectors/core/reporting_event_mappings.{h,cc}`:
//!   [`connectors_reporting_event_mappings`].
//! - `components/enterprise/data_controls/core/browser/data_controls_dialog.{h,cc}`:
//!   [`data_controls_dialog`].
//! - `components/enterprise/device_trust/core/device_trust_constants.{h,cc}`:
//!   [`device_trust_constants`].
//! - `components/enterprise/device_trust/core/common_types.{h,cc}`:
//!   [`device_trust_common_types`].
//! - `components/enterprise/device_trust/core/metrics_utils.{h,cc}`:
//!   [`device_trust_metrics_utils`].
//! - `components/enterprise/idle/metrics.{h,cc}`: [`idle_metrics`].
//! - `components/enterprise/net/core/enterprise_proxy_error_data.{h,cc}`:
//!   [`enterprise_proxy_error_data`].
//! - `components/tracing/common/preset_tracing_config.h`:
//!   [`preset_tracing_config`].
//! - `components/offline_items_collection/core/fail_state.{h,cc}`:
//!   [`fail_state`].
//! - `components/affiliations/core/browser/affiliation_fetcher_interface.{h,cc}`:
//!   [`affiliations_affiliation_fetcher_interface`].
//! - `components/error_page/common/error.{h,cc}`: [`error_page_error`].
//! - `components/device_signals/core/system_signals/platform_delegate.{h,cc}`:
//!   [`device_signals_platform_delegate`].
//! - `components/breadcrumbs/core/breadcrumb_manager_browser_agent.{h,cc}`:
//!   [`breadcrumbs_breadcrumb_manager_browser_agent`].
//! - `components/soda/pref_names.h`: [`soda_pref_names`].
//! - `components/cross_device/logging/log_buffer.{h,cc}`:
//!   [`cross_device_log_buffer`].
//! - `components/background_task_scheduler/task_ids.h`:
//!   [`background_task_task_ids`].
//! - `components/background_task_scheduler/task_info.{h,cc}`:
//!   [`background_task_task_info`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The `VLOG` and `LOG` lines of the C++ files are not written. Nothing in
//!   this crate has a logger.
//! - `components/tracing/common/preset_tracing_config.h`: the Windows string
//!   of `kDefaultPresetTracingConfig` is not ported, since it is only compiled
//!   for Windows. The Linux and ChromeOS string is
//!   [`preset_tracing_config::DEFAULT_PRESET_TRACING_CONFIG`].
//! - `components/device_signals/core/system_signals/platform_delegate.cc`: the
//!   Windows and Apple branch of `CustomFilePathComparator` is not ported.
//! - `components/enterprise/device_trust/core/metrics_utils.cc`: the ChromeOS
//!   functions `LogOrigin` and `LogEnrollmentStatus` are ported on every
//!   system, so that they can be tested here.
//!
//! ## Tests not ported
//!
//! None of the listed C++ test files is left out. The tests of
//! `common_types_unittest.cc` are `device_trust_common_types::tests`, and those
//! of `metrics_unittest.cc` are `idle_metrics::tests`.
//!
//! ## Differences from the C++
//!
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`] that
//!   the caller passes in. Times are recorded in milliseconds. Booleans are
//!   recorded as 0 or 1. Only the sample is recorded: the bucket layout that the
//!   C++ passes to `UmaHistogramCustomCounts` and `UmaHistogramMediumTimes` is
//!   not part of this crate.
//! - `operator<<` of `FailState` is a `Display` implementation with the same
//!   names.
//! - The `base::TimeTicks::Now()` calls read a [`chromium_base::time::Clock`].
//! - `base::EnumSet` is a `BTreeSet`.
//! - `FetchResult::network_status` starts at 0.
//! - `breadcrumbs::BreadcrumbManagerBrowserAgent::log_active_tab_changed` writes
//!   `to TabN` without `at I` when the index is missing. A debug build asserts
//!   that the index is set.
//! - `CrossDeviceLogBuffer::GetInstance()` is a thread-local value that
//!   [`cross_device_log_buffer::with_instance`] passes to a closure.
//! - `ContentAnalysisInfoBase` has associated types for the classes that no
//!   crate has, and the strings are `Vec<u8>`.
//! - `EventCase` in [`connectors_reporting_event_mappings`] is a local enum,
//!   since the proto `oneof` is not in `chromium-proto` under that name.
//! - `soda_pref_names`: the constants are `&str` values with the names in
//!   upper snake case.
//! - `base::FilePath` is [`device_signals_platform_delegate::FilePath`], which
//!   holds the bytes of the path. Its order is the byte order, as on Linux.

pub mod affiliations_affiliation_fetcher_interface;
pub mod background_task_task_ids;
pub mod background_task_task_info;
pub mod breadcrumbs_breadcrumb_manager_browser_agent;
pub mod client_certificates_constants;
pub mod client_certificates_store_error;
pub mod client_certificates_upload_client_error;
pub mod connectors_content_analysis_info_base;
pub mod connectors_reporting_event_mappings;
pub mod cross_device_log_buffer;
pub mod data_controls_dialog;
pub mod device_signals_platform_delegate;
pub mod device_trust_common_types;
pub mod device_trust_constants;
pub mod device_trust_metrics_utils;
pub mod enterprise_proxy_error_data;
pub mod error_page_error;
pub mod fail_state;
pub mod idle_metrics;
pub mod preset_tracing_config;
pub mod soda_pref_names;
