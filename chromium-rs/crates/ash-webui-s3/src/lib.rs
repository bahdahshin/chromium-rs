// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of `ash/webui`, `ash/birch`, `ash/metrics`, `ash/quick_insert`
//! and `ash/wallpaper` of Chromium, plus the Skia files of the slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `ash/metrics/pip_uma.h`: [`pip_uma`].
//! - `ash/metrics/task_switch_time_tracker.{h,cc}` and its unit test:
//!   [`task_switch_time_tracker`].
//! - `ash/webui/graduation/graduation_state_tracker.{h,cc}`:
//!   [`graduation_state_tracker`].
//! - `ash/webui/help_app_ui/help_app_prefs.{h,cc}`: [`help_app_prefs`].
//! - `ash/wallpaper/wallpaper_utils/wallpaper_customization_id.{h,cc}`:
//!   [`wallpaper_customization_id`].
//! - `ash/birch/birch_icon_cache.{h,cc}` and its unit test: [`birch_icon_cache`].
//! - `ash/birch/birch_client.h`: [`birch_client`].
//! - `ash/quick_insert/quick_insert_web_paste_target.{h,cc}`:
//!   [`quick_insert_web_paste_target`].
//! - `ash/webui/common/backend/webui_syslog_emitter.{h,cc}`:
//!   [`webui_syslog_emitter`].
//! - `ash/webui/diagnostics_ui/backend/input/input_data_event_watcher.{h,cc}`
//!   and its unit test: [`input_data_event_watcher`].
//! - `ash/webui/diagnostics_ui/backend/input/keyboard_input_data_event_watcher.{h,cc}`
//!   and its unit test: [`keyboard_input_data_event_watcher`].
//! - `ash/webui/diagnostics_ui/backend/input/event_watcher_factory.{h,cc}`:
//!   [`event_watcher_factory`].
//! - `ash/webui/diagnostics_ui/backend/system/connectivity_problem_formatter.{h,cc}`
//!   and its unit test: [`connectivity_problem_formatter`].
//! - `ash/webui/eche_app_ui/apps_access_setup_operation.{h,cc}` and its unit
//!   test: [`apps_access_setup_operation`].
//! - `ash/webui/files_internals/files_internals_ui_delegate.h`:
//!   [`files_internals_ui_delegate`].
//! - `ash/webui/os_feedback_ui/backend/os_feedback_delegate.h`:
//!   [`os_feedback_delegate`].
//! - `ash/webui/os_feedback_ui/backend/feedback_service_provider.{h,cc}` and its
//!   unit test: [`feedback_service_provider`].
//! - `ash/clipboard/views/clipboard_history_view_constants.h`:
//!   [`clipboard_history_view_constants`].
//! - `ash/bluetooth_devices_observer.{h,cc}`: [`bluetooth_devices_observer`].
//! - `skia/public/mojom/bitmap_skbitmap_mojom_traits.{h,cc}`:
//!   [`bitmap_skbitmap_mojom_traits`]. It also has the parts of
//!   `skia/public/mojom/image_info_mojom_traits.cc` that it uses.
//! - `skia/config/sk_ref_cnt_ext_debug.h`: [`sk_ref_cnt_ext_debug`].
//! - `skia/ext/skcms_ext.{h,cc}`: [`skcms_ext`]. The C++ has no unit test for
//!   this file; the tests of [`skcms_ext`] are new.
//!
//! `ash/webui/os_feedback_ui/backend/os_feedback_ui.mojom` types that are not
//! in `chromium-mojom` are written in [`os_feedback_mojom`].
//!
//! ## Not ported
//!
//! Every file of the slice is in the crate. Two functions are not ported, and
//! their rows in `PORTED.tsv` say why:
//!
//! - `BigBufferPixelRef` in `skia/public/mojom/bitmap_skbitmap_mojom_traits.cc`:
//!   the pixels are a `Vec<u8>`, so no class is needed to hold them.
//! - `SkRefCnt::deref` in `skia/config/sk_ref_cnt_ext_debug.h`: the count is the
//!   one of `Rc`, so there is nothing to release by hand.
//!
//! ## Tests not ported
//!
//! Every unit test of the ported files is in its module, except these:
//!
//! - `skia/public/mojom/test/mojom_traits_unittest.cc` has tests for the traits
//!   of other files (`SkColor4f`, `TileMode`, `SkPath`, `SkColorSpace`,
//!   `SkColorSpacePrimaries` and the HDR metadata). They are not in this crate.
//!   Its bitmap and `ImageInfo` tests are in [`bitmap_skbitmap_mojom_traits`].
//!   Each C++ test sends its value through `mojo::test::SerializeAndDeserialize`.
//!   The Rust tests call the conversion functions directly, so the wire
//!   encoding of the generated bindings is not tested. Three changes of input:
//!   the named Skia color spaces (`kSRGB`, `kAdobeRGB`, `kLinear`, `kRec2020`)
//!   are not in the source tree, so the tests use custom color space values
//!   instead; `eraseColor` and `erase` are written as test helpers
//!   with the same pixels; and the null pointer of a mojom struct is not in the
//!   Rust types, so `BitmapNull` checks `IsNull` and `SetToNull`.
//! - The `event_watcher_factory` and `files_internals_ui_delegate` files have no
//!   unit tests in C++.
//!
//! ## Differences from the C++
//!
//! - The histograms of `TaskSwitchTimeTracker`, `GraduationStateTracker` and
//!   `FeedbackServiceProvider` go to a [`chromium_base::metrics::Histograms`]
//!   handle passed to the constructor, instead of the process-wide UMA system.
//!   The samples are the values that the C++ records.
//! - `TaskSwitchTimeTracker` reads the time from a clock object that it owns
//!   (`Rc<dyn Clock>`), not a pointer to a clock that must outlive it.
//!   `FeedbackServiceProvider` and `AppsAccessSetupOperation` take the clock the
//!   same way.
//! - `GetCustomizationId` takes the `StatisticsProvider` that the C++ gets from
//!   its singleton, as a `&'static` reference.
//! - The mojom interface `WebUiSyslogEmitter` is not generated in
//!   `chromium-mojom`, so its method is a trait in this crate. The line that the
//!   C++ writes with `SYSLOG(INFO)` goes to a [`webui_syslog_emitter::SyslogSink`].
//! - `BirchIconCache` uses a small local LRU list of at most 20 entries; it
//!   does not port `base::LRUCache`.
//! - The evdev file descriptor, its read and its watch are a trait
//!   ([`input_data_event_watcher::EvdevFd`]), and opening a device is a trait
//!   too. The unit tests use fakes in place of the C++ pipe. Starting a watcher
//!   for a device that could not be opened does nothing.
//! - The `input_event` codes in [`input_data_event_watcher::codes`] are written
//!   from the Linux kernel values, because `<linux/input-event-codes.h>` is not
//!   in the Chromium source tree. They were compared with that header of the
//!   Linux 6.12 kernel headers.
//! - `TaskSwitchTimeTracker` records each sample as the whole seconds that the
//!   C++ passes to `Histogram::Add`. The bucket layout of the C++ histogram (50
//!   buckets from 0 to 3600 seconds) is not kept by [`chromium_base::metrics::Histograms`].
//! - `ConnectivityProblemFormatter` takes the locale date formatter (ICU in C++)
//!   as a trait.
//! - The `FeedbackServiceProvider` receiver is held through a `Weak` target, as
//!   in the other mojom ports of the crate.
//! - The adapter of `BluetoothDevicesObserver` and its factory are traits. The
//!   device is matched by vendor and product id, as in C++.
//! - `SkBitmap` setInfo side effects on failure are not reproduced in
//!   [`bitmap_skbitmap_mojom_traits`]. `SkBitmap::MakeRGB` is not checked.
//! - The skcms operations of [`skcms_ext`] use a trait for the matrix inverse,
//!   because skcms is not in the tree. The named gamut `kXYZ` is the identity,
//!   as `ui/gfx/color_space.cc` of the tree says. The linear transfer function
//!   constant is not compared with the Skia
//!   headers.
//! - `SkRefCnt` in [`sk_ref_cnt_ext_debug`] keeps its flags in an atomic, and
//!   its debug checks are `debug_assert!`.

pub mod apps_access_setup_operation;
pub mod birch_client;
pub mod birch_icon_cache;
pub mod bitmap_skbitmap_mojom_traits;
pub mod bluetooth_devices_observer;
pub mod clipboard_history_view_constants;
pub mod connectivity_problem_formatter;
pub mod event_watcher_factory;
pub mod feedback_service_provider;
pub mod files_internals_ui_delegate;
pub mod graduation_state_tracker;
pub mod help_app_prefs;
pub mod input_data_event_watcher;
pub mod keyboard_input_data_event_watcher;
pub mod os_feedback_delegate;
pub mod os_feedback_mojom;
pub mod pip_uma;
pub mod quick_insert_web_paste_target;
pub mod sk_ref_cnt_ext_debug;
pub mod skcms_ext;
pub mod task_switch_time_tracker;
pub mod wallpaper_customization_id;
pub mod webui_syslog_emitter;
