// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `ui/base`, `ui/events`, `ui/ozone` and
//! `ash/public` directories.
//!
//! ## State
//!
//! This crate has not been accepted, because most of its files have not been
//! compared with the C++.
//!
//! ## C++ files covered
//!
//! - `ui/base/prediction/kalman_predictor.{h,cc}`: [`kalman_predictor`], with
//!   its unit tests.
//! - `ui/base/clipboard/url_file_parser.{h,cc}`: [`url_file_parser`], with its
//!   unit tests.
//! - `ui/base/ui_base_switches_util.{h,cc}`: [`ui_base_switches_util`]. The
//!   Linux and ChromeOS branch is ported.
//! - `ui/events/null_event_targeter.{h,cc}`: [`null_event_targeter`].
//! - `ui/ozone/public/overlay_plane.{h,cc}`: [`overlay_plane`].
//! - `ui/ozone/public/hardware_capabilities.{h,cc}`: [`hardware_capabilities`].
//! - `ui/base/clipboard/clipboard_util.{h,cc}`: [`clipboard_util`].
//! - `ui/base/ime/ash/input_method_ukm.{h,cc}`: [`input_method_ukm`], with
//!   its enum `InputMethodApiOperation` written out from the mojom.
//! - `ui/base/interaction/element_highlighter.{h,cc}`:
//!   [`element_highlighter`], with its unit tests.
//! - `ui/base/l10n/l10n_font_util.{h,cc}`: [`l10n_font_util`].
//! - `ui/base/mojom/color_mode_mojom_traits.h`: [`color_mode_mojom_traits`].
//! - `ui/base/resource/resource_handle.h`: [`resource_handle`].
//! - `ui/base/theme_provider.{h,cc}`: [`theme_provider`].
//! - `ui/events/ozone/keyboard/slow_keys_handler.{h,cc}`: [`slow_keys_handler`],
//!   with its unit tests.
//! - `ui/ozone/platform/drm/gpu/proxy_helpers.{h,cc}`: [`proxy_helpers`], with
//!   its unit tests.
//! - `ui/ozone/public/overlay_surface_candidate.{h,cc}`:
//!   [`overlay_surface_candidate`].
//! - `ui/ozone/public/overlay_candidates_ozone.{h,cc}`:
//!   [`overlay_candidates_ozone`].
//! - `ui/ozone/public/surface_ozone_canvas.{h,cc}`: [`surface_ozone_canvas`].
//! - `ash/public/cpp/accessibility_focus_ring_controller.{h,cc}`:
//!   [`accessibility_focus_ring_controller`].
//! - `ash/public/cpp/accessibility_focus_ring_info.{h,cc}`:
//!   [`accessibility_focus_ring_info`].
//! - `ash/public/cpp/holding_space/holding_space_colors.{h,cc}`:
//!   [`holding_space_colors`].
//! - `ash/public/cpp/lobster/lobster_text_input_context.{h,cc}`:
//!   [`lobster_text_input_context`].
//! - `ash/public/cpp/session/session_controller_client.h`:
//!   [`session_controller_client`].
//! - `ash/public/cpp/shelf_item.{h,cc}`: [`shelf_item`].
//! - `ash/public/cpp/shelf_ui_info.{h,cc}`: [`shelf_ui_info`].
//! - `ash/public/cpp/tab_strip_delegate.{h,cc}`: [`tab_strip_delegate`].
//! - `ash/public/cpp/wallpaper/wallpaper_drivefs_delegate.h`:
//!   [`wallpaper_drivefs_delegate`].
//! - `ash/fast_ink/fast_ink_points.{h,cc}`: [`fast_ink_points`], with its unit
//!   tests.
//! - `ash/fast_ink/laser/laser_segment_utils.{h,cc}`: [`laser_segment_utils`],
//!   with its unit tests.
//!
//! ## Not ported
//!
//! These C++ files of the slice are not ported:
//!
//! - `ui/base/resource/resource_handle.h`: `CheckForDuplicateResources` is
//!   compiled only with `DCHECK_IS_ON()`, so it is not ported.
//!
//! ## Tests not ported
//!
//! The unit tests of the slice are ported: `fast_ink_points_unittest.cc`,
//! `laser_segment_utils_unittest.cc`, `element_highlighter_unittest.cc`,
//! `slow_keys_handler_unittest.cc` and `proxy_helpers_unittest.cc`, together
//! with `kalman_predictor_unittest.cc` and `url_file_parser_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `NullEventTargeter::FindNextBestTarget` panics, as the C++ `NOTREACHED()`
//!   does.
//! - The `CHECK` in `KalmanPredictor::generate_prediction` is an `expect`.
//! - `ExtractURLFromURLFileContents` takes and returns bytes, because the
//!   contents of a `.url` file are not necessarily UTF-8.
//! - `ui_base_switches_util` takes the global `base::FeatureList` and the
//!   `IsAndroidWebView` build flag as parameters. It ports only the Linux and
//!   ChromeOS branch of `IsElasticOverscrollSupported`.
//! - Callbacks: `base::OnceCallback` is `Box<dyn FnOnce(..)>`, and a repeating
//!   callback is `Fn`. Each `Box` runs at most once. The `FROM_HERE` location
//!   arguments are dropped.
//! - The functions that have out-parameters in C++ return tuples, as in
//!   `laser_segment_utils`.
//! - Interfaces that are virtual in C++ are traits whose methods take `&self`,
//!   so that implementations keep their state behind `RefCell`. Default bodies
//!   of C++ virtuals are trait default methods. `CheckOverlaySupport` has no
//!   default, because its C++ default is `NOTREACHED()`.
//! - `SurfaceOzoneCanvas::on_swap_buffers` panics by default, as the C++
//!   `NOTREACHED()` does. `SkCanvas` is the associated type `Canvas`, and
//!   `aura::Window` is the associated type `TabStripDelegate::Window`, because
//!   neither has a Rust type in this workspace.
//! - `AccessibilityFocusRingController` has no static `Get()`. It uses a
//!   thread-local registry with `get`, `set_instance` and `clear_instance`.
//! - `SlowKeysHandler` is created with `Rc`. Its timers are tasks of a
//!   `TaskQueue`, and its methods take `&self`.
//! - `ElementHighlighter` backends take the element as `&Rc<dyn TrackedElement>`,
//!   because the highlight keeps a `SafeElementReference` to it.
//! - `proxy_helpers`: `post_sync_task` takes a `RemotePoster` instead of a task
//!   runner, and its callback gets the [`proxy_helpers::WaitableEvent`] that
//!   it must signal.
//! - `clipboard_util` takes the PNG codec backend (`SkiaCodecs`) and the
//!   `FeatureList` as parameters, because neither is global in Rust.
//!   `EncodeBitmapToPng` does not check that long CPU work is allowed.
//! - `l10n_font_util` takes the string resources and the font list as
//!   parameters. The `CHECK_GT`s are asserts.
//! - `resource_handle`: the `ResourceHandle` bytes are `&[u8]`, and static
//!   memory is `Rc<[u8]>`. `CheckForDuplicateResources` is not ported, because
//!   it exists only when `DCHECK_IS_ON()`.
//! - `color_mode_mojom_traits`: the mojom enum `ui::mojom::ColorMode` has no
//!   generated Rust type, so [`color_mode_mojom_traits::MojomColorMode`] stands
//!   in for it.
//! - `theme_provider`: the image half is ported, as on the Linux and ChromeOS
//!   builds. The Android build, which leaves it out, is not ported.
//! - `session_controller_client`: `PrefService` and `PathBuf` are the Rust types
//!   of the pref service and the profile path. `GetExistingUsersCount` returns
//!   `None` when the count cannot be queried.
//! - `ShelfItem`, `TabInfo` and the shelf info structs use `Default` for the
//!   C++ default member values.

pub mod accessibility_focus_ring_controller;
pub mod accessibility_focus_ring_info;
pub mod clipboard_util;
pub mod color_mode_mojom_traits;
pub mod element_highlighter;
pub mod fast_ink_points;
pub mod hardware_capabilities;
pub mod holding_space_colors;
pub mod input_method_ukm;
pub mod kalman_predictor;
pub mod l10n_font_util;
pub mod laser_segment_utils;
pub mod lobster_text_input_context;
pub mod null_event_targeter;
pub mod overlay_candidates_ozone;
pub mod overlay_plane;
pub mod overlay_surface_candidate;
pub mod proxy_helpers;
pub mod resource_handle;
pub mod session_controller_client;
pub mod shelf_item;
pub mod shelf_ui_info;
pub mod slow_keys_handler;
pub mod surface_ozone_canvas;
pub mod tab_strip_delegate;
pub mod theme_provider;
pub mod ui_base_switches_util;
pub mod url_file_parser;
pub mod wallpaper_drivefs_delegate;
