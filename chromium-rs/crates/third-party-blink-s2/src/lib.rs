// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's Blink headers and sources in
//! `third_party/blink/public/platform`, `third_party/blink/public/common`,
//! `third_party/blink/renderer/core` and `third_party/blink/renderer/platform`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `third_party/blink/public/common/web_preferences/web_preferences.h`, with the
//!   constructor of `third_party/blink/common/web_preferences/web_preferences.cc`:
//!   [`web_preferences`].
//! - `third_party/blink/public/platform/cross_variant_mojo_util.h`: [`cross_variant_mojo_util`].
//! - `third_party/blink/public/platform/task_type.h`: [`task_type`].
//! - `third_party/blink/public/platform/web_common.h`: [`web_common`].
//! - `third_party/blink/public/platform/web_url_request.h`, with the exported part of
//!   `third_party/blink/renderer/platform/exported/web_url_request.cc`: [`web_url_request`].
//! - `third_party/blink/renderer/bindings/core/v8/active_script_wrappable_creation_key.h`:
//!   [`active_script_wrappable_creation_key`].
//! - `third_party/blink/renderer/core/editing/commands/editing_command_type.h`:
//!   [`editing_command_type`].
//! - `third_party/blink/renderer/bindings/core/v8/pass_as_span.h`: [`pass_as_span`].
//! - `third_party/blink/renderer/core/scroll/scroll_alignment.h` and `.cc`:
//!   [`scroll_alignment`].
//! - `third_party/blink/renderer/core/timing/performance_timeline_entry_id_generator.h`
//!   and `.cc`: [`performance_timeline_entry_id_generator`].
//! - `third_party/blink/renderer/platform/bindings/exception_code.h`: [`exception_code`].
//! - `third_party/blink/renderer/platform/graphics/paint_invalidation_reason.h` and `.cc`:
//!   [`paint_invalidation_reason`].
//! - `third_party/blink/renderer/platform/keyboard_codes.h`: [`keyboard_codes`].
//! - `third_party/blink/renderer/platform/wtf/assertions.h`: [`assertions`].
//!
//! ## Not ported
//!
//! - `third_party/blink/public/common/web_preferences/web_preferences.h`: the
//!   Android, iOS, macOS, Windows and Fuchsia fields. The Linux and ChromeOS
//!   build does not have them.
//! - `third_party/blink/public/platform/web_url_request.h`: `AttachedCredential`,
//!   `SetAttachedCredential`, `RequestorID`, `SetRequestorID`, `ShouldResetAppCache`
//!   and `SetShouldResetAppCache` are declared in the header and have no definition
//!   in the `.cc` file, so there is nothing to port.
//! - `third_party/blink/renderer/core/testing/pass_as_span_test.h`: a fixture for the
//!   generated bindings tests, with `ScriptWrappable`. It is not a unit test.
//!
//! ## Tests not ported
//!
//! None of the C++ tests of the files above is left out. The tests are in the
//! `tests` modules of the ported files:
//!
//! - `performance_timeline_entry_id_generator_test.cc`: four tests, all ported.
//! - `paint_invalidation_reason_test.cc`: two tests, both ported.
//! - `assertions_test.cc`: one test. The `EXPECT_DEATH_IF_SUPPORTED` checks
//!   are `catch_unwind` checks. Only the debug-build branches run in a debug test build.
//!
//! The other files of this crate have no C++ unit test of their own. Their tests
//! in the crate were written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - The `BLINK_*_EXPORT` macros of `web_common.h` are not ported. Rust crates
//!   have no symbol visibility macros.
//! - `WebUChar32`, `WebUChar` and `WebLChar` are `i32`, `u16` and `u8`.
//! - `TaskType` and `EditingCommandType` keep their numbers, but the names lose
//!   the leading `k`. The entries that `task_type.h` comments out are not in `TaskType`.
//! - The `VKEY_` values in `keyboard_codes` were copied from `windows_keyboard_codes.h`.
//!   The character codes (`VKEY_0` to `VKEY_Z`) are ASCII values.
//! - `ToExceptionCode` is a trait with one impl per enum, because Rust has no overloads.
//! - `PerformanceTimelineEntryIdGenerator` takes its random source as a parameter
//!   (`chromium_base::token::Random`). `new()` uses `SystemRandom`, as the C++ default
//!   constructor uses `base::RandIntInclusive`.
//! - `ScrollAlignment` values are `static` items. The C++ uses function-local statics.
//! - The `DCHECK_AT` location is evaluated but not shown, since Rust has no `base::Location`.
//! - `DEFINE_COMPARISON_OPERATORS_WITH_REFERENCES` becomes an identity comparison
//!   macro. It implements `PartialEq` on the type, so it must not be used with a type
//!   that also derives `PartialEq`.
//! - `ActiveScriptWrappableCreationKey` has no friend list. Its only constructor is `Default`.
//! - `WebPreferences` takes the Linux defaults. [`web_preferences::WebPreferences::for_chromeos`]
//!   gives the ChromeOS editing behaviour. `std::string` fields are `Vec<u8>`, and
//!   `std::u16string` font family names are `Vec<u16>`.
//! - `CrossVariantMojoReceiver` and the other wrappers take the endpoint calls as the trait
//!   [`cross_variant_mojo_util::PendingEndpoint`]. The Rust bindings do not split an
//!   endpoint into a handle or give it a version. The associated types are aliases of the
//!   receiver and remote, because the C++ classes differ only in the handle type.
//! - `WebURLRequest` works on a `ResourceRequest` that the trait [`web_url_request::ResourceRequest`]
//!   describes. `SetFavicon` ignores its argument and sets true, as the C++ does.
//! - `PassAsSpan::ReturnType` is a conditional type in C++. Rust names the span type in
//!   the generated code. The spans own their bytes, and `as_span` returns a `Cow`.

pub mod active_script_wrappable_creation_key;
pub mod assertions;
pub mod cross_variant_mojo_util;
pub mod editing_command_type;
pub mod exception_code;
pub mod keyboard_codes;
pub mod paint_invalidation_reason;
pub mod pass_as_span;
pub mod performance_timeline_entry_id_generator;
pub mod scroll_alignment;
pub mod task_type;
pub mod web_common;
pub mod web_preferences;
pub mod web_url_request;
