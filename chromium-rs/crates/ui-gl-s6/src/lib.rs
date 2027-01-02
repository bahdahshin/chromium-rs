// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium's `ui/gl` and neighbouring `ui/`
//! code:
//!
//! - `ui/gl/gl_display_manager.h` and `.cc`, as [`gl_display_manager`], with
//!   its unit test.
//! - `ui/gl/gl_fence_arb.h` and `.cc`, as [`gl_fence_arb`].
//! - `ui/gl/gl_fence_nv.h` and `.cc`, as [`gl_fence_nv`].
//! - `ui/gl/scoped_make_current_unsafe.h` and `.cc`, as
//!   [`scoped_make_current_unsafe`].
//! - `ui/gl/os_compositor_tree_base.h` and its unit test, as
//!   [`os_compositor_tree_base`].
//! - `ui/compositor/compositor_lock.h` and `.cc`, as [`compositor_lock`], with
//!   its unit test.
//! - `ui/views/repeat_controller.h` and `.cc`, as [`repeat_controller`], with
//!   its unit test.
//! - `ui/display/manager/display_properties_parser.h` and `.cc`, as
//!   [`display_properties_parser`], with its unit test.
//! - `ui/linux/linux_ui_getter.h` and `.cc`, as [`linux_ui_getter`].
//! - `ui/gfx/mojom/gpu_extra_info_mojom_traits.h` and `.cc`, as
//!   [`gpu_extra_info_mojom_traits`].
//! - `ui/display/mojom/display_configuration_params_mojom_traits.h` and `.cc`,
//!   as [`display_configuration_params_mojom_traits`].
//! - `ui/platform_window/extensions/x11_extension.h` and `.cc`, as
//!   [`x11_extension`].
//! - `ui/platform_window/wm/wm_move_loop_handler.h` and `.cc`, as
//!   [`wm_move_loop_handler`].
//! - `chromeos/printing/ppd_line_reader.h` and `.cc`, as [`ppd_line_reader`],
//!   with its unit test.
//! - `chromeos/components/quick_answers/public/cpp/service/spell_check_dictionary.h`
//!   and `.cc`, as [`spell_check_dictionary`].
//! - `chromeos/components/quick_answers/public/cpp/service/spell_check_service.h`
//!   and `.cc`, as [`spell_check_service`].
//! - `chromeos/components/quick_answers/utils/translation_v2_utils.h` and `.cc`,
//!   as [`translation_v2_utils`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ui/accessibility/platform/iaccessible2/scoped_co_mem_array.h` and `.cc`
//!   (and its unit test): the file uses `base/win/windows_types.h` and the COM
//!   task allocator, so it is Windows code. It has no preprocessor condition,
//!   and it is not ported.
//! - `ui/gl/gl_display_manager.cc` uses `features::SupportsEGLDualGPURendering`
//!   of `gl_switches.cc`. Its Linux value, `false`, is written in
//!   [`gl_display_manager`]. Windows and macOS are not ported.
//!
//! ## Tests not ported
//!
//! - `ui/accessibility/platform/iaccessible2/scoped_co_mem_array_unittest.cc`:
//!   not ported, with the file above.
//! - The C++ directory `chromeos/components/quick_answers/public/cpp/service/`
//!   has no unit test, and neither has `ui/linux/linux_ui_getter.cc`, the
//!   mojom traits, `x11_extension.cc` or `wm_move_loop_handler.cc`. Their
//!   modules have tests of the Rust code only.
//! - `ui/gl/gl_display_manager_unittest.cc`: all five tests are ported, in
//!   [`gl_display_manager`].
//! - `ui/display/manager/display_properties_parser_unittest.cc`: all five
//!   tests are ported, in [`display_properties_parser`].
//! - `ui/gl/os_compositor_tree_base_unittest.cc`: ported in
//!   [`os_compositor_tree_base`], except the five death tests
//!   `UnsortedSiblings`, `UnsortedSiblingsInLayer`, `NoSameZOrder`,
//!   `NotTopologicallySorted` and `NoDuplicateLayerId`. They check the sibling
//!   and hierarchy validation, which is compiled only under
//!   `EXPENSIVE_DCHECKS_ARE_ON()` and is not ported.
//! - `ui/compositor/compositor_lock_unittest.cc`: all eleven tests are ported,
//!   in [`compositor_lock`].
//! - `ui/views/repeat_controller_unittest.cc`: all five tests are ported, in
//!   [`repeat_controller`].
//! - `chromeos/printing/ppd_line_reader_unittest.cc`: all tests are ported, in
//!   [`ppd_line_reader`].
//!
//! ## Differences from the C++
//!
//! - `GLDisplayManager` is a struct. Its singleton is a thread-local, made by
//!   [`gl_display_manager::with_instance`], because its displays are `Rc`.
//! - The displays are `Rc<dyn GlDisplayEgl>`. A caller that holds a display
//!   after the manager has removed it keeps a live object.
//! - `GLFenceARB`, `GLFenceNV` and `ScopedMakeCurrentUnsafe` hold the GL
//!   object through a trait or `Rc`, where the C++ holds raw pointers.
//! - The GL calls of the fences are [`gl_fence_arb::GlFenceFunctions`] and
//!   [`gl_fence_nv::GlFenceNvFunctions`]. The GL constants are in their
//!   implementations, not in this crate.
//! - `LOG(ERROR)` and `DCHECK` messages are not ported. `LOG(FATAL)` is a
//!   `panic!`.
//! - `ParseDisplayPanelRadii` takes `Option<&Value>`. A missing value gives
//!   `None`. An empty list of displays gives `None`.
//! - `OsCompositorTreeBase` owns its backend, and its layers are keyed by
//!   layer id. The `z_order` field is not ported, since only the validation
//!   reads it.
//! - `CompositorLock` and `CompositorLockManager` share their state through
//!   `Rc` and `Weak`. A lock does not keep its manager alive, and a timeout is
//!   cancelled through its task id, not through a weak pointer.
//! - `RepeatController` takes its callback out while it runs, so that the
//!   callback can call `start` and `stop`. It keeps the callback until the
//!   controller is dropped.
//! - `LinuxUiGetter` is a `thread_local!`, not a static, since a `Weak` to a
//!   trait object is not `Send`.
//! - The window properties of `X11Extension` and `WmMoveLoopHandler` are
//!   `Weak` handles, as in `ui_gfx_s9::wm_move_resize_handler`.
//! - `PpdLineReader::create` takes a copy of the contents and the gzip
//!   environment, since the gzip decoder is the caller's. Lines are `Vec<u8>`,
//!   since PPD files are not always UTF-8.
//! - `SpellCheckDictionary` takes its Hunspell through [`spell_check_dictionary::HunspellBackend`],
//!   which copies the dictionary, so the mapping is not kept alive.
//! - The language check of `TranslationV2Utils` takes the primary subtag of
//!   each locale, and applies only the replacements `iw` to `he` and `tl` to
//!   `fil`. The other replacements of the ICU alias data are not in the source
//!   tree, so they are not applied.
//! - The `CHECK` in `CompositorLockManager` that no locks remain is ported as
//!   `assert!`, which always panics. The C++ `CHECK` has
//!   `NotFatalUntil::M163`, so it only dumps the failure before that milestone.
//! - `ScopedMakeCurrentUnsafe` makes the context current with its default
//!   surface when there is no previous surface. The C++ code has a `DCHECK` for
//!   this case and passes a null surface.
//! - `SpellCheckDictionary::check_spelling` before a successful `initialize`
//!   replies `false` in release builds, where the C++ `DCHECK` is the only check.
//!
pub mod compositor_lock;
pub mod display_configuration_params_mojom_traits;
pub mod display_properties_parser;
pub mod gl_display_manager;
pub mod gl_fence_arb;
pub mod gl_fence_nv;
pub mod gpu_extra_info_mojom_traits;
pub mod linux_ui_getter;
pub mod os_compositor_tree_base;
pub mod ppd_line_reader;
pub mod repeat_controller;
pub mod scoped_make_current_unsafe;
pub mod spell_check_dictionary;
pub mod spell_check_service;
pub mod translation_v2_utils;
pub mod wm_move_loop_handler;
pub mod x11_extension;
