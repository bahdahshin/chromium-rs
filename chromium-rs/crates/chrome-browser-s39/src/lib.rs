// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's chrome/browser/ui (several folders).
//!
//! ## State
//!
//! This crate has not been accepted, because some of its files have not been
//! compared with the C++ after a repair.
//!
//! ## Ported
//!
//! - `webui/print_preview/parse_data_path`, with its unit test file (4 tests).
//! - `performance_controls/tab_list_model`, generic over the page context type.
//!   It has no unit test file.
//! - `startup/startup_tab`. It has no unit test file.
//! - `thumbnails/thumbnail_image`, with its unit test file (12 C++ tests).
//! - `webui/ash/enterprise_reporting/history_converter`, with its unit test file
//!   (10 C++ tests).
//! - `views/frame/layout/browser_view_layout_params`, with its unit test file
//!   (5 C++ tests).
//! - `views/web_apps/progress_delay`, with its unit test (1 C++ test).
//! - `safety_hub/safety_hub_result`, with its unit test (1 C++ test).
//! - `toolbar/chrome_labs/chrome_labs_model`, with its unit test file (2 C++
//!   tests), and `chrome_labs_prefs`, which has no unit test file.
//! - `webui/ash/enterprise_reporting/enterprise_reporting_page_handler`, the
//!   mojom structs in `enterprise_reporting_mojom`, and the other small files
//!   listed in PORTED.tsv as fully ported. None of them has a C++ unit test.
//!
//! ## Not ported
//!
//! - `search/omnibox_mojo_utils.h`: the icon resource names are defined in a
//!   `.cc` that is not in the source tree, and the functions need the search
//!   mojom types and `BookmarkModel`.
//! - `side_panel/side_panel_content_proxy`: the `kSidePanelContentProxyKey`
//!   `ui::ClassProperty` is not ported, because the property system is not in
//!   this tree.
//! - The mojo receivers and remotes of the page handlers (`foo_handler`,
//!   `office_fallback_page_handler`, `logs_page_handler`,
//!   `enterprise_reporting_page_handler`). The handler methods are ported, and
//!   the caller's mojo dispatch calls them.
//! - `ClearLogBuffer` of `multidevice_internals_logs_handler`: the C++ declares
//!   it, but `RegisterMessages()` never registers it.
//! - Trace events (`TRACE_EVENT`) are omitted, since tracing is not in this tree.
//! - The rows that PORTED.tsv still marks `missing` in the other files.
//!
//! ## Tests not ported
//!
//! - `CheckFeaturesHaveSupportedTypes` and `CheckFeatureWithParamsVariations`
//!   of `chrome_labs_model_unittest.cc` are ported with a fake flags table in
//!   place of the about_flags registry and `ChromeViewsTestBase`, which are not
//!   in this tree. The product has no labs, so their loops over the labs do
//!   nothing here, in the port as in the C++ of this tree.
//!
//! ## Differences from the C++
//!
//! - `TabListModel` is generic over the page context type instead of using
//!   `resource_attribution::PageContext`. `count()` returns `i32`, saturating
//!   at `i32::MAX`.
//! - `StartupTab::Type` is `StartupTabType`. The `StartupTab(GURL, bool)`
//!   constructor is `StartupTab::with_untrusted_launch`.
//! - `ParseDataPath` test fixtures use fixed tokens, where the C++ tests
//!   create random ones for the round trip.
//! - `ProgressDelay` takes `is_test_type` instead of reading
//!   `CommandLine::ForCurrentProcess()`.
//! - `SafetyHubResult` takes the timestamp from the caller, where the C++
//!   default calls `base::Time::Now()`.
//! - The log times of `multidevice_internals_logs_handler` are UTC, not local.
//! - Thumbnail pending replies and the chrome labs test data are per thread,
//!   because their closures and data are not `Send`.
//! - `ChromeLabsModel::get_lab_info` returns the labs by value.
//! - `AppInfoArgs` is generic over the mojom `AppInfoData` type.
//! - `TabDragTarget` and `OmniboxPopupWebUiPoolHost` use associated types in
//!   place of the views and WebUI classes.
//! - `BrowserLayoutParams` `Display` uses Rust float formatting.

pub mod app_install_dialog_args;
pub mod browser_view_layout_params;
#[cfg(test)]
mod browser_view_layout_params_test;
pub mod chrome_labs_model;
#[cfg(test)]
mod chrome_labs_model_test;
pub mod chrome_labs_prefs;
pub mod enterprise_reporting_mojom;
pub mod enterprise_reporting_page_handler;
#[cfg(test)]
mod enterprise_reporting_page_handler_test;
pub mod foo_handler;
#[cfg(test)]
mod foo_handler_test;
pub mod history_converter;
#[cfg(test)]
mod history_converter_test;
pub mod logs_page_handler;
#[cfg(test)]
mod logs_page_handler_test;
pub mod multidevice_internals_logs_handler;
#[cfg(test)]
mod multidevice_internals_logs_handler_test;
pub mod office_fallback_page_handler;
#[cfg(test)]
mod office_fallback_page_handler_test;
pub mod omnibox_popup_webui_pool_host;
pub mod opaque_browser_frame_view_layout_delegate;
pub mod parse_data_path;
pub mod partial_translate_bubble_ui_action_logger;
#[cfg(test)]
mod partial_translate_bubble_ui_action_logger_test;
pub mod progress_delay;
#[cfg(test)]
mod progress_delay_test;
pub mod safety_hub_result;
#[cfg(test)]
mod safety_hub_result_test;
pub mod side_panel_content_proxy;
pub mod startup_tab;
pub mod tab_drag_target;
#[cfg(test)]
mod tab_drag_target_test;
pub mod tab_list_model;
pub mod tab_muted_utils;
pub mod thumbnail_image;
#[cfg(test)]
mod thumbnail_image_test;
