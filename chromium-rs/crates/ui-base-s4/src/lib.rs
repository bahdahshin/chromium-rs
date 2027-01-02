// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `ui/base` files of slice 4.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `ui/base/clipboard/custom_data_helper.{h,cc}`: [`custom_data_helper`]
//! - `ui/base/emoji/emoji_panel_helper.{h,cc}`: [`emoji_panel_helper`], for
//!   Linux, and `emoji_panel_helper_chromeos.cc` in its `chromeos` module
//! - `ui/base/glib/gsettings.{h,cc}`: [`gsettings`]
//! - `ui/base/ime/ash/input_method_descriptor.{h,cc}`: [`input_method_descriptor`]
//! - `ui/base/interaction/element_specifier.{h,cc}`: [`element_specifier`]
//! - `ui/base/models/list_selection_model.{h,cc}`: [`list_selection_model`]
//! - `ui/base/models/tree_model.{h,cc}`: [`tree_model`]
//! - `ui/base/pointer/pointer_device.{h,cc}`: [`pointer_device`], for Linux
//! - `ui/base/prediction/kalman_filter.{h,cc}`: [`kalman_filter`]
//! - `ui/base/ui_base_switches.h`: [`ui_base_switches`], for Linux and ChromeOS
//! - `ui/base/window_open_disposition_utils.{h,cc}`: [`window_open_disposition_utils`]
//! - `extensions/common/url_pattern_set.{h,cc}`: [`url_pattern_set`]
//!
//! ## Not ported
//!
//! - `ui/base/pointer/pointer_device_linux.cc` and the other platform files of
//!   the pointer device: the platform queries are the trait
//!   [`pointer_device::PlatformPointerDevices`], which the caller supplies.
//!   `GetTouchScreensAvailability` and `MaxTouchPoints` are in that trait too.
//! - The Android and Apple branches of the pointer device, the window open
//!   disposition, and the switches of Android and macOS.
//! - The GLib calls are the traits in [`gsettings`].
//! - The logging and the crash key of `ReportInvalidSchema` are the embedder's.
//!   Each report goes to an `InvalidSchemaReporter`, which the embedder
//!   supplies. `are_gdk_wayland_font_schemas_valid` without a reporter drops the
//!   reports.
//!
//! ## Tests not ported
//!
//! - `ui/base/pointer/pointer_device_unittest.cc`: the three tests under
//!   `#if BUILDFLAG(IS_ANDROID)`. They are compiled only for Android.
//! - `ui/base/models/tree_model_unittest.cc`: `TreeModel(nullptr)` in
//!   `OwnershipInvariants`. A Rust model is always made with a root node, so
//!   there is no null root to check.
//! - `ui/base/glib/gsettings_unittest.cc`: the `GTEST_SKIP` branches, which run
//!   only when the real GSettings schema is missing. The tests here use a fake
//!   schema with the same two keys.
//!
//! ## Differences from the C++
//!
//! - `ListSelectionModel::Move` is [`list_selection_model::ListSelectionModel::move_items`],
//!   since `move` is a keyword. `ToString` is the `Display` implementation.
//! - `TreeModelNode` is a shared handle, and a node's parent is a `Weak`. The
//!   observers are `Weak` references, and `TreeModel::remove_observer` removes
//!   the observer by identity. `TreeModel::set_title` is a plain method, not
//!   virtual. The check that a node is not destroyed while a model owns it is
//!   not needed, because the model holds the root.
//! - Titles of tree nodes and indicators of input methods are `String`. A
//!   `std::u16string` may hold an unpaired surrogate, which a `String` cannot.
//! - Custom clipboard data keeps its strings as `Vec<u16>`, as in C++. For a
//!   repeated type, the first entry is kept, as `unordered_map::insert` does.
//! - `KalmanFilter` keeps its 3x3 matrix in a private type with single precision
//!   arithmetic, because `gfx::Matrix3F` is not ported yet. The vector is
//!   `ui_gfx_s3::geometry::vector3d_f::Vector3dF`.
//! - `InputMethodDescriptor::default()` sets `is_login_keyboard` to `false`.
//! - `GetIndicator` takes the first two bytes of the layout or language code, and
//!   replaces bytes that are not UTF-8 with U+FFFD.
//! - `URLPatternSet` takes the ICU case folding as a `CaseCanonicalizer`
//!   argument. `AddOrigin` with an origin whose serialization is not UTF-8 returns
//!   false. Invalid patterns are reported in the `error` argument only. Without
//!   it, nothing is logged.
//! - The DCHECKs of the C++ are `debug_assert!`s.
//! - The `ElementSpecifier` variants order as in the C++ `std::variant`: empty,
//!   identifier, then name.
//! - The ChromeOS `IsEmojiPanelSupported` and `ShowEmojiPanel` are in
//!   `emoji_panel_helper::chromeos`, with the other ChromeOS functions of the
//!   header. The Linux functions of the same names are at the top of the module.
//!   A platform builds only one of the two.

pub mod custom_data_helper;
pub mod element_specifier;
pub mod emoji_panel_helper;
pub mod gsettings;
pub mod input_method_descriptor;
pub mod kalman_filter;
pub mod list_selection_model;
pub mod pointer_device;
pub mod tree_model;
pub mod ui_base_switches;
pub mod url_pattern_set;
pub mod window_open_disposition_utils;
