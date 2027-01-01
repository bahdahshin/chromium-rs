// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of a slice of Chromium's C++ code, from `chrome/app`,
//! `chrome/browser`, `chrome/common`, `chrome/renderer`, `chrome/enterprise_companion`,
//! `extensions/common` and `extensions/browser/api/proxy`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! Complete, with their unit tests where the C++ has them:
//!
//! - `extensions/common/stack_frame.{h,cc}`: [`stack_frame`]
//! - `extensions/common/view_type_util.{h,cc}`: [`view_type_util`]
//! - `extensions/browser/api/proxy/proxy_api_constants.{h,cc}`: [`proxy_api_constants`]
//! - `extensions/common/extension_resource_path_normalizer.{h,cc}`: [`extension_resource_path_normalizer`]
//! - `extensions/common/features/json_feature_provider_source.{h,cc}`: [`json_feature_provider_source`]
//! - `extensions/common/api/web_request/web_request_filter.{h,cc}`: [`web_request_filter`]
//! - `chrome/app/llvm_profile_util.{h,cc}`: [`llvm_profile_util`]
//! - `chrome/common/request_header_integrity/platform_runtime_headers.{h,cc}`:
//!   [`platform_runtime_headers`]
//! - `chrome/browser/web_applications/scheduler/fetch_install_info_from_install_url_result.{h,cc}`:
//!   [`fetch_install_info_from_install_url_result`]
//! - `chrome/browser/web_applications/scheduler/navigate_and_trigger_install_dialog_result.{h,cc}`:
//!   [`navigate_and_trigger_install_dialog_result`]
//! - `chrome/browser/webauthn/device_authorization_storage_desktop.{h,cc}`:
//!   [`device_authorization_storage_desktop`], with its unit test
//! - `chrome/browser/ui/webui/metrics_reporter/metrics_reporter.{h,cc}`:
//!   [`metrics_reporter`], with its unit test except the trace test
//! - `chrome/browser/ui/webui/webui_toolbar/webui_toolbar_drag_state.{h,cc}`:
//!   [`webui_toolbar_drag_state`]
//! - `chrome/browser/web_applications/chrome_pwa_launcher/last_browser_file_util.{h,cc}`:
//!   [`last_browser_file_util`], with its unit test
//! - `chrome/browser/webshare/prepare_subdirectory_task.{h,cc}`:
//!   [`prepare_subdirectory_task`]
//! - `chrome/browser/webshare/store_files_task.{h,cc}`: [`store_files_task`]
//! - `chrome/enterprise_companion/ipc_support.{h,cc}`: [`ipc_support`]
//! - `chrome/enterprise_companion/telemetry_logger/telemetry_logger.h`: [`telemetry_logger`],
//!   with its unit test
//! - `chrome/renderer/accessibility/read_anything/read_aloud_app_model.{h,cc}`:
//!   [`read_aloud_app_model`], with its unit test
//!
//! ## Not ported
//!
//! No C++ file in this crate is left unported. `telemetry_logger.h` has no `.cc`,
//! and its class is ported in full.
//!
//! ## Tests not ported
//!
//! - `chrome/browser/ui/webui/metrics_reporter/metrics_reporter_unittest.cc`,
//!   `TEST_TRACE_PROCESSOR`: it checks trace output, and tracing is not ported.
//! - `chrome/app/llvm_profile_util_unittest.cc`: the expectations under `BUILDFLAG(IS_WIN)`
//!   (backslash paths) are not ported, as they are compiled only for Windows.
//!
//! ## Differences from the C++
//!
//! - `base::FilePath` is not in any crate. [`extension_resource_path_normalizer::FilePath`]
//!   stands in for it with the Linux behaviour of the members that the file uses.
//! - `extensions::mojom::ViewType` is generated. Its enum is ported by hand in
//!   [`view_type_util::ViewType`] with all values of the `.mojom` file, since no
//!   crate has it. `GetViewTypeFromString` returns an `Option` instead of a bool
//!   with an out parameter.
//! - `StackFrame::CreateFromText` matches the two RE2 patterns by hand, with the same
//!   results. Line and column numbers are parsed as 64-bit values, and truncated to
//!   32 bits, as the C++ does.
//! - `llvm_profile_util`: the LLVM runtime functions are reached through
//!   [`llvm_profile_util::LlvmProfileRuntime`]. Without a runtime the function does
//!   nothing, as in a build without `CLANG_PGO_PROFILING`. The names are bytes.
//! - `json_feature_provider_source`: `ui::ResourceBundle` is the
//!   [`json_feature_provider_source::DataResourceLoader`] trait. `CHECK` and
//!   `LOG(FATAL)` are panics.
//! - `web_request_filter`: `InitFromValue` returns `Result`. A user error carries the
//!   message, and any other error is `InitFromValueError::Internal`.
//! - `platform_runtime_headers`: the process instance is a `static`
//!   ([`platform_runtime_headers::PlatformRuntimeHeaders::get_instance`]). The tests use
//!   their own instances, so that they do not affect each other in parallel runs.
//!   `apply` takes an `Option`, where the C++ takes a pointer that may be null.
//! - The `WebAppInstallInfo` payload is not in any crate, so
//!   [`fetch_install_info_from_install_url_result::FetchInstallInfoFromInstallUrlCallback`]
//!   is generic over it.
//! - `operator<<` of the result enums is a `Display` implementation.
//! - `device_authorization_storage_desktop`: the sequence-bound storage is owned by the
//!   caller, and the encrypted file is written to a temporary file of its own that is
//!   renamed over the file, rather than by `ImportantFileWriter`. The `.proto` messages
//!   are written by hand in [`device_authorization_protos`], since the protos are not in
//!   `chromium-proto`. The tests use a stand-in cipher, which is not real cryptography.
//! - `metrics_reporter`: the Mojo page is held as a `Weak` reference, and calls that come
//!   before the page is set wait and are replayed in order. Tracing is not ported.
//! - `webui_toolbar_drag_state`: `WebContentsUserData` is the trait in
//!   `content-public-s3`, and the state is stored behind `Cell` and `RefCell`.
//! - `last_browser_file_util`: the path is written as UTF-16LE on every platform, which
//!   matches the Windows bytes. A file larger than `MAX_PATH` UTF-16 units reads as an
//!   empty path. `FILE_EXE` is `std::env::current_exe`.
//! - `prepare_subdirectory_task` and `store_files_task`: the thread pool and the UI
//!   thread are replaced by the calling thread, so the callbacks run before `start`
//!   returns. `StoreFilesTask::new` takes a factory for the pipe watchers, which are
//!   Mojo objects.
//! - `ipc_support`: there is no Mojo core in the workspace, so [`ipc_support::MojoCore`]
//!   stands in for it. The IPC thread is a `TaskQueue`, which the caller pumps.
//! - `telemetry_logger`: the owning sequence is a `TaskQueue`, not a thread pool, and the
//!   methods must run on its thread. The callback of `flush` runs on that queue, not on
//!   the caller's sequence. VLOG is not ported. The tests bound their waits on
//!   the mock server with loops of `fast_forward_by` instead of real sleeps.
//! - `read_aloud_app_model`: `HighlightGranularity` is written by hand, since its mojom
//!   enum is not in `chromium-mojom`. The clock and the metrics are injected traits.
//!   [`read_aloud_app_model::HistogramMetrics`] records the samples as they are, and
//!   does not apply the bounds and bucket count of a custom counts metric.

pub mod device_authorization_protos;
pub mod device_authorization_storage_desktop;
pub mod extension_resource_path_normalizer;
pub mod fetch_install_info_from_install_url_result;
pub mod json_feature_provider_source;
pub mod llvm_profile_util;
pub mod metrics_reporter;
pub mod navigate_and_trigger_install_dialog_result;
pub mod platform_runtime_headers;
pub mod proxy_api_constants;
pub mod read_aloud_app_model;
pub mod stack_frame;
pub mod telemetry_logger;
pub mod view_type_util;
pub mod web_request_filter;

pub mod ipc_support;
pub mod last_browser_file_util;
pub mod prepare_subdirectory_task;
pub mod store_files_task;
pub mod webui_toolbar_drag_state;
