// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `chrome/browser/ui/browser_window/public`,
//! `chrome/browser/ui/tabs`, `chrome/browser/ui/toasts/api`,
//! `chrome/browser/ui/view_ids.h`, `chrome/browser/ui/webauthn`,
//! `chrome/browser/ui/webui/management`, `chrome/browser/vr` (the element names and
//! scene constants) and `chrome/browser/web_applications` (file utilities and
//! user display modes) files of this slice:
//!
//! - `ui/browser_window/public/browser_window_features.h`: [`browser_window_features`]
//! - `ui/tabs/tab_enums.h`: [`tab_enums`]
//! - `ui/toasts/api/toast_id.h` and `.cc`: [`toast_id`]
//! - `ui/view_ids.h`: [`view_ids`]
//! - `ui/webauthn/authenticator_request_sheet_model.h` and `.cc`:
//!   [`authenticator_request_sheet_model`]
//! - `ui/webui/management/management_ui_constants.h` and `.cc`:
//!   [`management_ui_constants`]
//! - `vr/elements/ui_element_name.h` and `.cc`: [`ui_element_name`]
//! - `vr/ui_scene_constants.h`: [`ui_scene_constants`]
//! - `web_applications/file_utils_wrapper.h` and `.cc`: [`file_utils_wrapper`]
//! - `web_applications/user_display_mode.h` and `.cc`: [`user_display_mode`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `browser_window_features.cc`, which is not in any slice. The class
//!   [`browser_window_features::BrowserWindowFeatures`] is a trait of its lifecycle
//!   methods. Its members (about 120 owned controllers of other classes), its
//!   constructor and destructor, and the static `GetUserDataFactory` and
//!   `GetUserDataFactoryForTesting` are not here.
//! - `kPolicyKeyReportDlpEvents` in `management_ui_constants.h`. It is declared
//!   there, but no file of the source tree defines it, so it has no value here.
//! - `TestFileUtils`, the test implementation of the file utilities. Only its name
//!   is here, as the marker trait [`file_utils_wrapper::TestFileUtils`].
//! - `gfx::VectorIcon`, which no crate provides. The authenticator sheet model
//!   takes it as the associated type `VectorIcon`.
//! - The generated `web_app::mojom::UserDisplayMode` of
//!   `chrome/browser/web_applications/mojom/user_display_mode.mojom`. No crate has
//!   it, so [`user_display_mode::UserDisplayMode`] is written here with the three
//!   values of the mojom file.
//!
//! ## Tests not ported
//!
//! No unit test in the source tree is for these files. The unit tests that call
//! their functions, such as those of `web_app_sync_bridge_unittest.cc` and
//! `sheet_models_unittest.cc`, test other classes and belong to other slices. The
//! tests in this crate check the values, the conversions and the file utilities of
//! these files against the C++ code.
//!
//! ## Differences from the C++
//!
//! - `std::u16string` texts are `String`, so a lone surrogate cannot be held.
//! - `base::FilePath` is `std::path::Path`. File contents, which are a
//!   `std::string` in C++, are `Vec<u8>`, so bytes that are not UTF-8 are kept.
//! - `base::File::Info` is [`file_utils_wrapper::FileInfo`], with its times as
//!   `SystemTime`. `GetFileInfo` returns `Option<FileInfo>` in place of a result
//!   and an out-parameter.
//! - `FileUtilsWrapper` is not reference counted. A caller that shares it wraps it
//!   in an `Arc<dyn FileUtils>`.
//! - `base::CreateDirectory` and `base::Move` are from `base/files`, which is not in
//!   this crate. Their Linux behaviour is reproduced with `std::fs`: directories
//!   are created with mode 0700, and a move that cannot rename copies the tree
//!   without the checks and the mode copying of `base::CopyDirectory`. The
//!   ChromeOS-only directory mode bits of `base::CreateDirectory` are not applied.
//! - The ChromeOS and Linux branches of `user_display_mode.cc` are both ported as
//!   `_for_platform` functions that take `is_chromeos`. The functions without the
//!   suffix use the Linux side.
//! - Every constant of `management_ui_constants` that the `.cc` file defines is
//!   present, on both sides of the ChromeOS build flag, since each is a string and
//!   no branch changes a value.
//! - `UiElementNameToString` returns `&'static str`, and the names keep the `k`
//!   prefix of the C++ strings.
//! - `ToastId::kMinValue` and `kMaxValue` are the associated constants `MIN_VALUE`
//!   and `MAX_VALUE`, since an enum cannot have two variants with one value.
//!   `ViewID` and the flag enums `TabCloseTypes` and `AddTabTypes` are newtypes
//!   over their integer values, with one associated constant per enumerator.
//! - The scene constants are `f32` and `i32` constants. Their expressions are
//!   evaluated at compile time in single precision, as in C++. `base::DegToRad`
//!   is the private `deg_to_rad` function.

pub mod authenticator_request_sheet_model;
pub mod browser_window_features;
pub mod file_utils_wrapper;
pub mod management_ui_constants;
pub mod tab_enums;
pub mod toast_id;
pub mod ui_element_name;
pub mod ui_scene_constants;
pub mod user_display_mode;
pub mod view_ids;
