// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of Chromium's `ui/base` and nearby folders that this
//! slice assigns to this crate.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported files
//!
//! - `ui/base/template_expressions.{h,cc}`: [`template_expressions`].
//! - `ui/base/prediction/linear_resampling.{h,cc}`: [`linear_resampling`].
//! - `ui/base/accelerators/menu_label_accelerator_util.{h,cc}`:
//!   [`menu_label_accelerator_util`].
//! - `ui/accessibility/platform/ax_style_data.{h,cc}`: [`ax_style_data`].
//! - `ui/views/accessibility/ax_update_observer.{h,cc}`:
//!   [`ax_update_observer`].
//! - `ui/base/shortcut_mapping_pref_delegate.{h,cc}`:
//!   [`shortcut_mapping_pref_delegate`].
//! - `storage/browser/quota/storage_directory.{h,cc}`: [`storage_directory`].
//! - `storage/browser/quota/storage_directory_util.{h,cc}`:
//!   [`storage_directory_util`].
//! - `ui/base/interaction/implementation_list.h`: [`implementation_list`],
//!   with its unit test. The base class is a trait object that implements
//!   `SafeCastable` (ui-base-s3).
//! - `ui/base/glib/glib_callback.h`: [`glib_callback`], with its unit test,
//!   except `FindGlibUserDataIndex` (see below).
//! - `ui/base/models/table_model.{h,cc}`: [`table_model`]. The interface of
//!   `ui/base/models/table_model_observer.h` is in the same module.
//! - `ui/base/ime/ash/ime_assistive_window_handler_interface.h`:
//!   [`ime_assistive_window_handler_interface`].
//! - `ui/base/ime/ash/ime_candidate_window_handler_interface.h`:
//!   [`ime_candidate_window_handler_interface`].
//! - `ui/touch_selection/touch_selection_draggable.h`:
//!   [`touch_selection_draggable`].
//! - `ui/decoration/highlight_border_value.h`: [`highlight_border_value`].
//! - `ui/views/widget/native_widget_delegate.h`: [`native_widget_delegate`].
//! - `ui/accessibility/platform/inspect/ax_event_recorder.{h,cc}`:
//!   [`ax_event_recorder`], with its unit tests.
//! - `ui/gl/angle_platform_impl.{h,cc}`: [`angle_platform_impl`], with its unit
//!   test.
//! - `ui/compositor/host_begin_frame_observer.{h,cc}`:
//!   [`host_begin_frame_observer`], with its unit tests. Tracing is not
//!   ported.
//!
//! ## Not ported
//!
//! - `ui/base/glib/glib_callback.h`: `FindGlibUserDataIndex`. It finds the
//!   position of the `gpointer` in a C function type, so that the C++ thunk
//!   can be a C function pointer. Rust has no such pointer without `unsafe`,
//!   and the thunk here takes the handle as its first argument.
//! - `ui/compositor/host_begin_frame_observer.cc`: `WriteBeginFrameIdToTrace`
//!   and the `TRACE_EVENT_INSTANT` calls, which are tracing.
//! - `storage/browser/quota/storage_directory.cc` on Windows: the
//!   `#else` branch of `DoomPath` is not ported.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` of the unit test files of the ported files is ported
//! (see the test modules of each file).
//!
//! ## Differences from the C++
//!
//! - `ui::LinearResampling` reads its features from a `FeatureList` that it
//!   is given at construction, not from the global feature list.
//! - The `CHECK`s of `template_expressions` are panics, and the `DCHECK` of the
//!   placeholder check is a `debug_assert!`. The ChromeOS build skips that
//!   check for the key `displayResolutionText`: this crate is built as Linux,
//!   so the `IS_CHROMEOS` constant is off.
//! - `storage_directory` names the doomed entries with the process id, a
//!   counter and the time, not a random UUID. Its name still contains
//!   `-doomed-`, and it does not exist yet when it is chosen.
//! - `ax_style_data` keys `text_sizes` by [`ax_style_data::FloatKey`], which
//!   compares the bits of the float, with zero and negative zero as one key.
//!   A NaN with the same bits is one key here, while the C++ map never finds
//!   a NaN key again, so each NaN adds an entry there.
//! - `ax_update_observer` has associated types for the view classes, which are
//!   not in this crate.
//! - `shortcut_mapping_pref_delegate` keeps the registered delegate per
//!   thread, in a `thread_local!`, because it holds an `Rc`.
//! - `implementation_list`: `maybe_register` and `get_implementation` return
//!   shared references, not mutable pointers. A registered class implements
//!   [`implementation_list::Implementation`] to convert its box into the base
//!   object.
//! - `glib_callback`: a callback is stored in a registry, and GLib's
//!   `user_data` is a handle into it (0 is null). The registry is per thread,
//!   so a callback runs on the thread that wrapped it. The callback is a
//!   `Box<dyn FnOnce>` and cannot be null, so the `CHECK` on a null callback
//!   has no counterpart. The thunk's `invoke` returns `None` if the callback
//!   already ran or was destroyed.
//! - `table_model`: text is `Vec<u16>`. The collator is one per process, set
//!   with `create_collator` and cleared with `clear_collator`. The ICU collator
//!   is a trait object that the caller creates. Resource text comes from the
//!   [`table_model::ResourceStrings`] trait. `TableModel::SetObserver` takes a
//!   `Weak` reference.
//! - `ime_*_interface`, `touch_selection_draggable` and `native_widget_delegate`:
//!   the classes that they name are associated types of the trait. A C++
//!   pointer result that may be null (`AsWidget`) is an `Option`.
//!   `TouchSelectionDraggable` has no protected methods in Rust.
//! - `highlight_border_value`: `SkColor` is a `u32`. The derived ordering
//!   compares the fields in the order of the C++ `operator<`.
//! - `ax_event_recorder`: the log and the listener are behind a `Mutex`, and the
//!   listener runs after the lock is released. `WaitForDoneRecording` does
//!   nothing here, because the platform recorders that override it are not in
//!   this crate.
//! - `angle_platform_impl`: ANGLE is called through the [`angle_platform_impl::AngleLibrary`]
//!   trait, and the logs and histograms go to an [`angle_platform_impl::AngleHost`].
//!   Worker tasks run on a new thread instead of the thread pool, and the
//!   returned handle lets the caller wait for one. `g_PlatformMethodNames` is in
//!   ANGLE, which is not in the source tree, so the list here has the ten names
//!   that this file sets. The monotonic clock counts from the first call in the
//!   process.
//! - `host_begin_frame_observer`: the times come from the clock of the
//!   [`chromium_base::task::TaskQueue`] that the observer is given. The
//!   `viz::mojom::BeginFrameObserver` interface is not in chromium-mojom, so
//!   [`host_begin_frame_observer::BeginFrameObserverInterface`] stands for it.
//!   The observer keeps its receiver, and `get_bound_remote` panics if it is
//!   called twice.

pub mod angle_platform_impl;
pub mod ax_event_recorder;
pub mod ax_style_data;
pub mod ax_update_observer;
pub mod glib_callback;
pub mod highlight_border_value;
pub mod host_begin_frame_observer;
pub mod ime_assistive_window_handler_interface;
pub mod ime_candidate_window_handler_interface;
pub mod implementation_list;
pub mod linear_resampling;
pub mod menu_label_accelerator_util;
pub mod native_widget_delegate;
pub mod shortcut_mapping_pref_delegate;
pub mod storage_directory;
pub mod storage_directory_util;
pub mod table_model;
pub mod template_expressions;
pub mod touch_selection_draggable;
