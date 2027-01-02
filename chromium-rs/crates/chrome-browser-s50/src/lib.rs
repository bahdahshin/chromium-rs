// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/browser` (slice 50).
//!
//! ## State
//!
//! This crate has not been accepted, because 20 C++ files and the tests of six
//! files are not ported.
//!
//! ## Ported
//!
//! - `chrome/browser/ttc/core/search_input_policy.{h,cc}`: module `search_input_policy`.
//! - `chrome/browser/ui/webui/ash/settings/pages/printing/server_printer_url_util.{h,cc}`:
//!   module `server_printer_url_util`, with its two tests.
//! - `chrome/browser/ui/contextual_search/searchbox_context_data.{h,cc}`: module
//!   `searchbox_context_data`, with its six tests.
//! - `chrome/browser/web_applications/isolated_web_apps/update/version_change_validator.{h,cc}`:
//!   module `version_change_validator`.
//! - `chrome/browser/web_applications/model/iwa_update_info.{h,cc}`: module `iwa_update_info`.
//! - `chrome/browser/vr/model/color_scheme.{h,cc}`: module `color_scheme`.
//! - `chrome/browser/ui/tabs/saved_tab_groups/saved_tab_group_pref_names.{h,cc}`:
//!   module `saved_tab_group_pref_names`.
//! - `chrome/browser/ui/views/media_preview/camera_preview/video_format_comparison.{h,cc}`:
//!   module `video_format_comparison`.
//!
//! ## Not ported
//!
//! The other files of the slice are not ported yet. Their rows in PORTED.tsv say `missing`.
//! They are `refresh_token_waiter`, `fullscreen_within_tab_helper`, `browser_elements`,
//! `password_dialog_prompts`, `account_switching_switch_back_confirmation_dialog`,
//! `tab_menu_model_delegate`, `find_bar_owner`, `tab_container_controller`, `new_window_proxy`,
//! `autofill_ml_internals_page_handler`, `help_utils_chromeos`, `notification_card`,
//! `unexportable_keys_internals_handler`, `unexportable_keys_internals_mojom_traits`,
//! `whats_new_interaction_data`, `usb_policy_allowed_devices`, `vr_web_contents_observer`,
//! `visited_manifest_manager`, and `authenticator_reference`.
//!
//! ## Tests not ported
//!
//! Ported with their C++ tests: `search_input_policy` (eight tests, in its `tests` module),
//! `server_printer_url_util` (two), `searchbox_context_data` (six) and `video_format_comparison`
//! (four).
//!
//! Not ported yet, with their C++ test files: `refresh_token_waiter_unittest.cc`,
//! `usb_policy_allowed_devices_unittest.cc`, `unexportable_keys_internals_handler_unittest.cc`,
//! `notification_card_unittest.cc`, `visited_manifest_manager_unittest.cc` and
//! `autofill_ml_internals_page_handler_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `ttc::ResolvedApcNode` (declared in `apc_node_resolver.h`, which no crate has yet) is
//!   declared in `search_input_policy` with the three fields that the policy reads.
//! - The Skia colour constants `SK_ColorBLACK` and `SK_ColorWHITE` are written in
//!   `color_scheme` with the values of Skia. `SkColor.h` is not in the source tree, so they
//!   were not compared with it.
//! - `IwaUpdateInfo` copies, moves and drops with the Rust defaults.
//! - `SearchboxContextData` is held in an `Rc`, and the unowned user data host is an `Rc`
//!   too. The C++ sequence checker is not needed, since `Rc` is not `Send`.
//! - The `searchbox_context_data` test uses a fixed `UnguessableToken` instead of
//!   `UnguessableToken::Create()`: the C++ test checks nothing about the value.
//! - `server_printer_url_util` takes the URL as bytes, because the C++ takes a `std::string`.
//! - `url-parse-s1` is a normal dependency now: `GURL(spec)` needs the `UrlFunctions` of
//!   the parser, and the server printer code parses URLs in non-test code.

pub mod color_scheme;
pub mod iwa_update_info;
pub mod saved_tab_group_pref_names;
pub mod search_input_policy;
pub mod searchbox_context_data;
pub mod server_printer_url_util;
pub mod version_change_validator;
pub mod video_format_comparison;
