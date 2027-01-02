// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `ui/base`, `ui/display`,
//! `ui/platform_window` and `extensions/common` that this slice lists.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `ui/base/accelerators/command_constants.h`: [`command_constants`]
//! - `ui/base/base_window.{h,cc}`: [`base_window`]
//! - `ui/base/ime/ash/ime_keyboard_impl.{h,cc}`: [`ime_keyboard_impl`]
//! - `ui/base/ime/ime_text_span.{h,cc}`: [`ime_text_span`]
//! - `ui/base/l10n/l10n_util_collator.h`: [`l10n_util_collator`]
//! - `ui/base/prediction/input_predictor.{h,cc}`: [`input_predictor`]
//! - `ui/base/prediction/prediction_metrics_handler.{h,cc}`: [`prediction_metrics_handler`]
//! - `ui/base/resource/data_pack_literal.{h,cc}`: [`data_pack_literal`]
//! - `ui/base/resource/scoped_file_writer.{h,cc}`: [`scoped_file_writer`]
//! - `ui/base/scoped_time.{h,cc}`: [`scoped_time`]
//! - `ui/base/scoped_visibility_tracker.{h,cc}`: [`scoped_visibility_tracker`]
//! - `ui/base/view_prop.{h,cc}`: [`view_prop`]
//! - `ui/display/mojom/screen_info_mojom_traits.{h,cc}`: [`screen_info_mojom_traits`]
//! - `ui/display/types/display_configuration_params.{h,cc}`: [`display_configuration_params`]
//! - `ui/platform_window/extensions/begin_frame_source_extension.{h,cc}`: [`begin_frame_source_extension`]
//! - `ui/platform_window/platform_window_init_properties.{h,cc}`: [`platform_window_init_properties`]
//! - `extensions/common/api/web_request/web_request_activity_log_constants.{h,cc}`: [`web_request_activity_log_constants`]
//! - `extensions/common/features/behavior_feature.{h,cc}`: [`behavior_feature`]
//! - `extensions/common/features/feature_developer_mode_only.{h,cc}`: [`feature_developer_mode_only`]
//! - `extensions/common/install_warning.{h,cc}`: [`install_warning`]
//! - `extensions/common/value_counter.{h,cc}`: [`value_counter`]
//!
//! ## Not ported
//!
//! - The Fuchsia fields of `PlatformWindowInitProperties` (the FIDL view tokens,
//!   the view controller and the Scenic delegate). They are compiled only on
//!   Fuchsia.
//! - The `ui/gfx/mojom/display_color_spaces_mojom_traits`, which no crate has.
//!   `read_screen_info` takes its read as a closure.
//!
//! ## Tests not ported
//!
//! No C++ unit test of this slice is left out. Each test keeps its C++ name in
//! snake case, with the same inputs and expected values:
//!
//! - `extensions/common/install_warning_unittest.cc`: `CopiesStringViews`.
//! - `extensions/common/value_counter_unittest.cc`: `TestAddingSameValue`,
//!   `TestAddingDifferentValue`, `TestRemovingSameValue`,
//!   `TestReAddingSameValue` and `TestIsEmpty`.
//! - `ui/base/prediction/prediction_metrics_handler_unittest.cc`:
//!   `CanComputeMetricsTest`, `InterpolationTest`, `PredictionMetricTest` and
//!   `PredictedTimePriorToReal`.
//! - `ui/base/scoped_time_unittest.cc`: `DefaultIsNull`,
//!   `BindsAndRestoresAcrossNestedScopes` and `DistinctIdsDoNotCollide`.
//! - `ui/base/scoped_visibility_tracker_unittest.cc`: `NeverVisible`,
//!   `SimpleVisibility`, `HiddenThenShown`, `InitiallyHidden` and
//!   `DoubleNotifications`.
//! - `ui/base/view_prop_unittest.cc`: `Basic`.
//!
//! The tests use `TestClock` and `Histograms` of `chromium-base` instead of
//! the C++ test clock and `HistogramTester`.
//!
//! ## Differences from the C++
//!
//! - `feature_developer_mode_only`: the map is a `Mutex`. A poisoned lock is
//!   used anyway, since the map is still valid.
//! - `view_prop`: the value is kept as a `usize` address, and never
//!   dereferenced. Keys are compared by their text, not by their address.
//! - `scoped_time`: the bindings of a thread are a stack in a `thread_local`.
//!   Releasing them out of order panics.
//! - `input_predictor`: `generate_prediction` returns `Option<InputData>` where
//!   the C++ returns a `unique_ptr`. `max_prediction_time` is a default method.
//! - `prediction_metrics_handler`: the histograms are passed to `new` as a
//!   `Histograms`. A sample is truncated toward zero, and the start of its
//!   bucket in the histogram of 1 to 1000 with 50 buckets is recorded, as
//!   `HistogramTester` reports it. Sorting the predicted events is stable, where
//!   `std::sort` is not.
//! - `l10n_util_collator`: the caller creates the ICU collator and passes it as
//!   a `Collator`, or `None`. The unstable sort of the C++ is `sort_unstable_by`,
//!   so equal elements may be ordered differently.
//! - `ime_keyboard_impl`: the input controller is borrowed for `'a`. The user
//!   actions are kept in a `Vec`, and `user_actions()` returns them.
//! - `ime_text_span`: the field `type` is `type_`. The default constructor is
//!   `Default`, and the other arguments are struct fields.
//! - `base_window`: `WindowShowState` is defined here, from its `.mojom` file,
//!   because the generated code is not in `chromium-mojom`.
//! - `display_configuration_params`: a copy is made with `new`, which clones the
//!   mode.
//! - `begin_frame_source_extension`: the source is an
//!   `Rc<RefCell<dyn BeginFrameSourceExtension>>` held in an owned property of
//!   the window, which gives it through `BeginFrameWindow`. The delegate is a
//!   `Weak` reference.
//! - `platform_window_init_properties`: the delegates and the icon are `Weak`
//!   references. The interfaces of the delegates are marker traits here.
//! - `screen_info_mojom_traits`: `depth` and `depth_per_component` are stored as
//!   `i32` with the same bits as the `uint32` of the mojom struct. A rect with a
//!   negative width or height is rejected, as in the C++. `read_screen_info`
//!   returns the value instead of writing into `out`: a rejected message gives
//!   no value, where the C++ may already have written some fields of `out`.
//! - `scoped_file_writer`: `close` does not report an error from closing the
//!   file, as `base::File::Close` does not.
//! - `data_pack_literal`: the byte tables are kept as `&[u8]` and are generated
//!   from the C++ arrays. Their sizes are the lengths of the tables.

pub mod base_window;
pub mod begin_frame_source_extension;
pub mod behavior_feature;
pub mod command_constants;
pub mod data_pack_literal;
pub mod display_configuration_params;
pub mod feature_developer_mode_only;
pub mod ime_keyboard_impl;
pub mod ime_text_span;
pub mod input_predictor;
pub mod install_warning;
pub mod l10n_util_collator;
pub mod platform_window_init_properties;
pub mod prediction_metrics_handler;
pub mod scoped_file_writer;
pub mod scoped_time;
pub mod scoped_visibility_tracker;
pub mod screen_info_mojom_traits;
pub mod value_counter;
pub mod view_prop;
pub mod web_request_activity_log_constants;
