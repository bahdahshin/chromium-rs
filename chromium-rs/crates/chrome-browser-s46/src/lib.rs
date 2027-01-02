// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of Chromium's `chrome/browser/` tree in this slice: ash
//! login, signin, mahi, network diagnostics, policy, printing, scanning,
//! settings and system logs, autofill actor, chromeos extensions and
//! contextual tasks.
//!
//! ## State
//!
//! This crate has not been accepted, because most of its files and ten C++
//! unit tests are not ported.
//!
//! ## Files ported
//! - `chrome/browser/ash/login/oobe_quick_start/connectivity/account_transfer_client_data.{h,cc}`
//!   with its unit test, in `account_transfer_client_data`.
//! - `chrome/browser/chromeos/extensions/echo_private/echo_private_api_util.{h,cc}`
//!   in `echo_private_api_util`. The C++ has no unit test for it.
//! - `chrome/browser/ash/net/network_diagnostics/udp_prober.{h,cc}` with its unit
//!   test, in `udp_prober`. The test fakes are in `udp_prober/`.
//! - The STUN part of `chrome/browser/ash/net/network_diagnostics/network_diagnostics_util.{h,cc}`
//!   in `network_diagnostics_util`: `GetStunHeader()`, `GetStunNetworkAnnotationTag()`
//!   and `kStunHeaderSize`. The rest of that file is not ported yet.
//!
//! ## Not ported
//! These files are not ported yet. Their rows in PORTED.tsv say `missing`.
//! - `chrome/browser/ash/login/signin/token_handle_checker.{h,cc}`
//! - `chrome/browser/ash/login/signin/token_handle_fetcher.{h,cc}`
//! - `chrome/browser/ash/login/signin_partition_manager.{h,cc}`
//! - `chrome/browser/ash/mahi/mahi_cache_manager.{h,cc}`
//! - `chrome/browser/ash/mahi/media_app/mahi_media_app_events_proxy_impl.{h,cc}`
//! - `chrome/browser/ash/net/network_diagnostics/http_request_manager.{h,cc}`
//! - `chrome/browser/ash/policy/enrollment/tpm_enrollment_key_signing_service.{h,cc}`
//! - `chrome/browser/ash/policy/skyvault/local_user_files_policy_observer.{h,cc}`
//! - `chrome/browser/ash/policy/status_collector/enterprise_activity_storage.{h,cc}`
//! - `chrome/browser/ash/printing/history/print_job_history_service.{h,cc}`
//! - `chrome/browser/ash/scanning/lorgnette_scanner_manager_util.{h,cc}`
//! - `chrome/browser/ash/settings/shutdown_policy_handler.{h,cc}`
//! - `chrome/browser/ash/system_logs/shill_log_pii_identifiers.{h,cc}`
//! - `chrome/browser/autofill/actor/one_time_tokens/actor_login_context.{h,cc}`
//! - `chrome/browser/contextual_tasks/ai_mode_context_library_converter.{h,cc}`
//! - `chrome/browser/contextual_tasks/task_info_delegate.h`
//!
//! ## Tests not ported
//! Every test of these C++ unit test files is not ported yet:
//! - `chrome/browser/ash/login/signin/token_handle_checker_unittest.cc`
//! - `chrome/browser/ash/login/signin/token_handle_fetcher_unittest.cc`
//! - `chrome/browser/ash/login/signin_partition_manager_unittest.cc`
//! - `chrome/browser/ash/mahi/mahi_cache_manager_unittest.cc`
//! - `chrome/browser/ash/net/network_diagnostics/http_request_manager_unittest.cc`
//! - `chrome/browser/ash/policy/enrollment/tpm_enrollment_key_signing_service_unittest.cc`
//! - `chrome/browser/ash/policy/status_collector/enterprise_activity_storage_unittest.cc`
//! - `chrome/browser/ash/scanning/lorgnette_scanner_manager_util_unittest.cc`
//! - `chrome/browser/ash/settings/shutdown_policy_handler_unittest.cc`
//! - `chrome/browser/contextual_tasks/ai_mode_context_library_converter_unittest.cc`
//!
//! ## Differences from the C++
//! - `AccountTransferClientData::create_hash` takes the SHA-256 implementation
//!   as a `Primitives` argument.
//! - `AccountTransferClientData::create_json` returns an empty string for a
//!   challenge that is not UTF-8, since the JSON value holds text.

pub mod account_transfer_client_data;
pub mod echo_private_api_util;
pub mod network_diagnostics_util;
pub mod udp_prober;
