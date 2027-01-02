// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's accessibility code.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `ui/accessibility/ax_tree_id.h` and `ax_tree_id.cc`: module `ax_tree_id`.
//! - `ui/accessibility/platform/assistive_tech.h` and `.cc`: module
//!   `assistive_tech`.
//! - `ui/accessibility/platform/ax_android_constants.h` and `.cc`: module
//!   `ax_android_constants`.
//! - `ui/accessibility/platform/inspect/ax_inspect.h` and `.cc`: module
//!   `ax_inspect`.
//! - `ui/accessibility/platform/inspect/ax_inspect_utils_auralinux.h` and
//!   `.cc`: module `ax_inspect_utils_auralinux`.
//! - `ui/compositor/compositor_animation_observer.h` and `.cc`: module
//!   `compositor_animation_observer`.
//! - `ui/gfx/range/range_f.h` and `.cc`: module `range_f`.
//! - `ui/gl/egl_util.h` and `.cc`: module `egl_util`.
//! - `ui/message_center/public/cpp/notification_delegate.h` and `.cc`: module
//!   `notification_delegate`.
//! - `pdf/pdfium/pdfium_api_string_buffer_adapter.h` and `.cc`: module
//!   `pdfium_api_string_buffer_adapter`.
//!
//! ## Not ported
//!
//! - `RangeF::Floor`, `RangeF::Ceil` and `RangeF::Round`. The header declares
//!   them, and no file of the source tree defines them.
//! - The `operator<<` overloads, which are `Debug` and `Display` in Rust.
//!   `AXTreeID::ToString` is `AXTreeID::to_string_id`, and `RangeF::ToString`
//!   is `RangeF::to_string_range`, since `to_string` is the name of the
//!   `ToString` trait in Rust.
//!
//! ## Tests not ported
//!
//! - None of the tests of `ui/accessibility/ax_tree_id_unittest.cc` and
//!   `ui/message_center/public/cpp/notification_delegate_unittest.cc` are left
//!   out. Their tests are in the modules `ax_tree_id` and
//!   `notification_delegate`.
//!
//! ## Differences from the C++
//!
//! - `AXTreeID` is `Copy`. Its copy constructor, assignment and `swap` are
//!   not needed.
//! - Random tokens come from `chromium_base::token::SystemRandom`, which is
//!   not a cryptographic source. The C++ uses `base::UnguessableToken::Create`.
//! - `AXTreeIDHash` gives different values from the C++ `UnguessableTokenHash`.
//! - `CompositorAnimationObserver` takes the time as a `now` argument instead
//!   of reading the clock. Its failure message goes to standard error, and its
//!   tracing and the debugger check are not ported.
//! - The virtual `NotifyFailure` of `CompositorAnimationObserver` is not a
//!   trait method. `check_with` reports the failure with a closure instead,
//!   and takes the place of an override.
//! - The thread-global default of `CompositorAnimationObserver` is a
//!   thread-local.
//! - `RefCountedThreadSafe` is `Rc`, and `WeakPtr` is `Weak`. Notification
//!   delegates are used on one thread. Reply text is a `Vec<u16>`.
//! - A `ThunkNotificationDelegate` borrows its observer mutably while one of
//!   the observer's methods runs. If that method causes another event on the
//!   same observer, the event panics, where the C++ calls the observer again.
//!   A `HandleNotificationClickDelegate` clones its callback before it runs,
//!   so the callback may set another one.
//! - The PDFium buffer adapter owns its buffer, and `close` returns the
//!   string. A size beyond the buffer is limited to the buffer.
//! - The EGL error numbers and debug-message numbers were written from the EGL
//!   and EGL_KHR_debug specifications. The EGL headers are not in the source
//!   tree, so the numbers were not compared with them.
//! - `GetLastEGLErrorString` takes the error code as an argument, and does not
//!   call `eglGetError`.
//! - `LogEGLDebugMessage` is split into `format_egl_debug_message`, which
//!   returns the text and whether it is an error. The caller writes the log.
//! - The Android class names were generated from
//!   `ax_android_constants.cc` with the same text.
//! - `ax_inspect_utils_auralinux`: the ATK and AT-SPI calls are the trait
//!   `AtspiBackend`, with the calls of that file and no more. Its errors are
//!   `AtError`, and a pointer that may be null is an `Option`.
//! - The ATSPI and ATK enum values are `i32`. The name tables give each name
//!   the position of its entry, in the order of the C++ tables. The ATK and
//!   AT-SPI headers are not in the source tree, so the values were not
//!   compared with them. The version checks of `ATSPI_CHECK_VERSION` are not
//!   ported, and the tables have every entry.
//! - The messages of `LOG(ERROR)` go to standard error. `FindAccessible`
//!   skips a null application of the desktop, where the C++ passes it on. A
//!   null child in the search for an active document panics, as the `CHECK`
//!   of the C++ ends the process.
//! - `GetDOMId` ignores a failed attribute read without a message, as the C++
//!   does. A failed name read is not a match and does not stop the search.
//! - There is no unit test of `ax_inspect_utils_auralinux.cc` in the source
//!   tree. The tests of the module use a fake backend.

pub mod assistive_tech;
pub mod ax_android_constants;
pub mod ax_inspect;
pub mod ax_inspect_utils_auralinux;
pub mod ax_tree_id;
pub mod compositor_animation_observer;
pub mod egl_util;
pub mod notification_delegate;
pub mod pdfium_api_string_buffer_adapter;
pub mod range_f;
