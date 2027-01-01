// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/webui/flags`, and of the
//! other files in slice `components-webui-s1`:
//!
//! - `components/webui/flags/feature_entry.{h,cc}`: [`feature_entry`].
//! - `components/webui/version/version_ui_constants.{h,cc}`:
//!   [`version_ui_constants`].
//! - `components/permissions/chooser_controller.{h,cc}`: [`chooser_controller`].
//! - `components/permissions/constants.{h,cc}`: [`permissions_constants`].
//! - `components/permissions/permission_uma_constants.h`:
//!   [`permission_uma_constants`].
//! - `third_party/blink/renderer/platform/windows_keyboard_codes.h`:
//!   [`windows_keyboard_codes`].
//! - `third_party/blink/renderer/platform/mediastream/
//!   media_stream_audio_processor_options.{h,cc}`:
//!   [`media_stream_audio_processor_options`].
//! - `third_party/blink/renderer/platform/scheduler/common/
//!   task_priority.{h,cc}`: [`task_priority`].
//! - `third_party/blink/renderer/platform/wtf/hash_functions.h`:
//!   [`hash_functions`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in the files listed above is left out. Two things are not written
//! for the Linux and ChromeOS build:
//!
//! - The Windows constant `kUpdateCohortName` of `version_ui_constants.h`, and
//!   the Android constants `kOSVersion`, `kVersionCode`,
//!   `kTargetSdkVersionName`, `kTargetSdkVersion`, `kGmsName` and `kGmsVersion`.
//!   Their `#if` is `BUILDFLAG(IS_WIN)` or `BUILDFLAG(IS_ANDROID)`, which
//!   excludes Linux and ChromeOS.
//! - `kTargetsUName` and `kTargetsU`. The header declares them under Android,
//!   but no `.cc` defines them.
//!
//! The other files have no Windows, Android, macOS or iOS branch.
//!
//! ## Tests not ported
//!
//! The slice lists no unit tests of its own. The C++ tests of the classes below
//! are in the source tree, but they test classes whose implementation files
//! are in no slice of this crate. Their subjects are not in this crate, so the
//! tests stay out:
//!
//! - `components/webui/flags/flags_state_unittest.cc`: 30 `TEST_F` of
//!   `FlagsStateTest`. They test `flags_ui::FlagsState`, implemented in
//!   `components/webui/flags/flags_state.cc`, which no crate has.
//! - `components/permissions/bluetooth_chooser_controller_unittest.cc`: 18
//!   `TEST_F` of `BluetoothChooserControllerTest` and
//!   `BluetoothChooserControllerWithDevicesAddedTest`. They test
//!   `BluetoothChooserController`, implemented in
//!   `components/permissions/bluetooth_chooser_controller.cc`, which no crate
//!   has. Only the interface, `ChooserController`, is in this crate.
//! - `third_party/blink/renderer/platform/wtf/hash_functions_memory_test.cc`:
//!   1 `TEST`, `HashFunctionsMemoryTest.HashMemory`. It tests
//!   `hash_functions_memory.h`, which is not in this slice.
//!
//! The tests in this crate are the Rust tests of each module. They are written
//! from the C++ logic, not ported from a C++ test file.
//!
//! ## Differences from the C++
//!
//! - **Constants.** The `k` prefix is dropped and the name is in capitals:
//!   `kRequestVersionInfo` is `REQUEST_VERSION_INFO`. Enum values are
//!   `i32`, as the C++ enums are written to histograms.
//! - **`FeatureEntry`.** The C++ union is four fields. A member that the entry
//!   type does not use is empty, and the accessors that index options return
//!   `None` for a type or index that does not apply. The `ChromeOS`-only entry
//!   types exist in every build. The build flag
//!   `ENABLE_BANNED_BASE_FEATURE_PREFIX` is an argument of `is_valid`. The
//!   ChromeOS build passes `CHROMEOS_BANNED_BASE_FEATURE_PREFIX` (`CrOSLateBoot`,
//!   from `base/BUILD.gn`), and the Linux build passes `None`, since its flag is
//!   off. Names are `&[u8]`, since the C++ takes a
//!   `string_view`. Entry text is converted to UTF-16 with `encode_utf16`,
//!   where the C++ `ASCIIToUTF16` requires ASCII.
//! - **`ChooserController`.** The trait holds the virtual methods. The C++
//!   data (title and view) is in [`chooser_controller::ChooserBase`]. The view
//!   is held as a `Weak`, and the view methods take `&self`, since the view is
//!   shared. The text lookup `l10n_util::GetStringUTF16` is a trait method.
//! - **`EchoCancellerType` and the switches.** The C++ reads
//!   `media::IsChromeWideEchoCancellationEnabled` and related switches as
//!   globals. They are methods of [`media_stream_audio_processor_options::EchoCancelSwitches`],
//!   which `FeatureList` implements. The C++ build flag
//!   `CHROME_WIDE_ECHO_CANCELLATION` is the constant
//!   `media_base_s2::media_switches::BUILD_CHROME_WIDE_ECHO_CANCELLATION`. The
//!   `VoiceIsolationType::Default` variant is in both builds. Only its default
//!   value depends on the flag.
//! - **`TaskPriority`.** The C++ `kPriorityCount` is the constant
//!   `TaskPriority::PRIORITY_COUNT`, not a variant. `base::ThreadType`,
//!   `SequenceManager::PrioritySettings` and the trace proto enum are small
//!   types defined in this crate; the proto values are those of
//!   `base/tracing/protos/chrome_track_event.proto`.
//! - **`HashInt`.** The C++ overloads are the trait [`hash_functions::HashInt`],
//!   for integer types. Enum keys are converted to an integer first. The
//!   `IntTypes` table is the `as` casts.
//! - **`windows_keyboard_codes.h`.** The `VK_` names are `i32` constants,
//!   generated from the `#define` lines of the header. The `#ifndef` guards
//!   are dropped.
//! - **`NOTREACHED` and `CHECK`.** A NOTREACHED in a C++ default body is a
//!   panic in the Rust default body. A CHECK is an `assert!` with a `# Panics`
//!   note.

pub mod chooser_controller;
pub mod feature_entry;
pub mod hash_functions;
pub mod media_stream_audio_processor_options;
pub mod permission_uma_constants;
pub mod permissions_constants;
pub mod task_priority;
pub mod version_ui_constants;
pub mod windows_keyboard_codes;
