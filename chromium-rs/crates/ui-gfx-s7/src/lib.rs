// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui-gfx-s7` slice.
//!
//! Covers these C++ files:
//!
//! - `ui/gfx/geometry/matrix3_f.h` and `.cc`: [`matrix3_f`].
//! - `ui/gfx/font_list_impl.h` and `.cc`: [`font_list_impl`].
//! - `ui/gfx/hdr_static_metadata.h` and `.cc`: [`hdr_static_metadata`].
//! - `ui/gfx/selection_model.h` and `.cc`: [`selection_model`].
//! - `ui/gfx/sequential_id_generator.h` and `.cc`: [`sequential_id_generator`].
//! - `ui/views/animation/ink_drop_state.h` and `.cc`: [`ink_drop_state`].
//! - `ui/views/context_menu_controller.h` and `.cc`: [`context_menu_controller`].
//! - `ui/views/debug/debugger_utils.h` and `.cc`: [`debugger_utils`].
//! - `ui/views/focus/native_view_focus_manager.h` and `.cc`:
//!   [`native_view_focus_manager`].
//! - `ui/views/view_observer.h`: [`view_observer`].
//! - `ui/views/widget/widget_observer.h`: [`widget_observer`].
//! - `content/renderer/accessibility/annotations/ax_image_stopwords.h` and
//!   `.cc`: [`ax_image_stopwords`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ui/views/animation/test/ink_drop_utils.cc` defines `PrintTo` for
//!   `InkDropState`. The port is [`ink_drop_state::print_to`], which writes the
//!   same text.
//! - `ViewObserver` and `WidgetObserver` derive from `base::CheckedObserver` in
//!   C++. The port has no observer check. `View`, `Widget` and
//!   `ViewHierarchyChangedDetails` are associated types.
//! - `ContextMenuController::ShowContextMenuForView` keeps the C++ flag
//!   `is_opening_`. The C++ weak pointer that checks whether the controller was
//!   deleted while the menu opened is not needed, because the Rust call holds
//!   `&mut self`.
//! - `MenuSourceType` (`ui::mojom`) is not in any crate, so the menu source
//!   type is an associated type.
//! - `NativeViewFocusManager::GetInstance` is one instance per thread, kept in
//!   a `thread_local!`. Notifications go to an `Rc<dyn
//!   NativeViewFocusChangeListener>`, and removal compares the pointers of the
//!   `Rc`s.
//! - `FontListImpl` is generic over the parser of `FontList::ParseDescription`,
//!   because no crate implements the `FontList` trait. Fonts are made with an
//!   `Rc<dyn PlatformFontFactory>` that the caller passes in, where the C++ uses
//!   the platform font factory.
//! - `AXImageStopwords` needs ICU for case folding (`base::i18n::FoldCase`) and
//!   for the Unicode block of a code point (`ublock_getCode`). Both are the
//!   [`ax_image_stopwords::UnicodeServices`] trait, which the caller implements.
//!   The blocks are [`ax_image_stopwords::UnicodeBlock`].
//! - `AXImageStopwords::GetInstance` is `AXImageStopwords::get_instance`, a
//!   `OnceLock`.
//!
//! ## Tests not ported
//!
//! - `content/renderer/accessibility/annotations/ax_image_stopwords_unittest.cc`
//!   is ported with the same inputs. Its case folding uses the Unicode
//!   lowercase mapping of the test stand-in, which agrees with `FoldCase` for the
//!   letters in the tests.
//! - `ui/gfx/selection_model_unittest.cc` and
//!   `ui/gfx/sequential_id_generator_unittest.cc` are ported.
//! - The C++ files `matrix3_f`, `hdr_static_metadata`, `font_list_impl`,
//!   `ink_drop_state`, `context_menu_controller`, `debugger_utils`,
//!   `native_view_focus_manager`, `view_observer` and `widget_observer` have no
//!   unit test in this slice. Their tests here were written from the C++ code,
//!   with expected values read from it. `font_list_impl` is only tested for
//!   its description string, because a font list needs a platform font
//!   factory and a `FontList` parser, which no crate in this slice provides.
//!
//! ## Differences from the C++
//!
//! - `Matrix3F` indices are `usize`. Indices of 3 or more panic, where the C++
//!   only checks them with `DCHECK`.
//! - `SelectionModel::new` takes a `u32` position, as `gfx::Range` stores its
//!   bounds. `SelectionModel::from_ranges` with no ranges gives the default
//!   model, a caret at 0.
//! - `HDRStaticMetadata::default()` has all fields zero. The C++ default
//!   constructor does not set them.
//! - `VisualCursorDirection` and `LogicalCursorDirection` are enums named
//!   `Left`, `Right`, `Up`, `Down`, `Backward` and `Forward`.
//! - `SequentialIDGenerator` is `SequentialIdGenerator`, and its method names are
//!   in snake case.
//! - `FontListImpl::derive` adds the size delta with saturation.
//! - The `AXImageStopwords` word list is the C++ list, in the same order, as an
//!   array of words. The C++ splits one string at newlines and trims each piece.
//! - `ui::SequentialIDGenerator` keeps its maps in `HashMap`s, and its generated
//!   IDs do not depend on their order.
//! - `Matrix3F::to_string_cc` formats NaN and infinities as Rust does.
//! - `InkDropState::to_string` is a free function, `ink_drop_state::to_string`.

pub mod ax_image_stopwords;
pub mod context_menu_controller;
pub mod debugger_utils;
pub mod font_list_impl;
pub mod hdr_static_metadata;
pub mod ink_drop_state;
pub mod matrix3_f;
pub mod native_view_focus_manager;
pub mod selection_model;
pub mod sequential_id_generator;
pub mod view_observer;
pub mod widget_observer;
