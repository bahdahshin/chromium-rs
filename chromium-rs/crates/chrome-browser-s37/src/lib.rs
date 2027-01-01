// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/browser`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `chrome/browser/readaloud/read_aloud_blocklist.{h,cc}`: [`read_aloud_blocklist`], with its unit test.
//! - `chrome/browser/speech/extension_api/tts_audio_output_stream_factory.{h,cc}`: [`tts_audio_output_stream_factory`], with its unit test.
//! - `chrome/browser/sync/sync_startup_tracker.{h,cc}`: [`sync_startup_tracker`], with its unit test.
//! - `chrome/browser/safe_browsing/extension_telemetry/extension_js_callstacks.{h,cc}`: [`extension_js_callstacks`], with its unit test.
//! - `chrome/browser/signin/signin_ui_chromeos_util.{h,cc}`: [`signin_ui_chromeos_util`]. The C++ has no unit test.
//! - `chrome/browser/skills/skills_glic_mojom_util.{h,cc}`: [`skills_glic_mojom_util`]. The C++ has no unit test.
//! - `chrome/browser/sync_file_system/sync_operation_type.{h,cc}`: [`sync_operation_type`]. The C++ has no unit test.
//! - `chrome/browser/tab/payload_util.{h,cc}`: [`payload_util`], with its unit test.
//! - `chrome/browser/task_manager/task_manager_metrics_recorder.{h,cc}`: [`task_manager_metrics_recorder`], with its unit test.
//! - `chrome/browser/text_selection/foreign_timezone_detector.{h,cc}`: [`foreign_timezone_detector`], with its unit test.
//! - `chrome/browser/text_selection/selection_span_selector.{h,cc}`: [`selection_span_selector`], with its unit test.
//! - `chrome/browser/text_selection/utf8_span_converter.{h,cc}`: [`utf8_span_converter`], with its unit test.
//! - `chrome/browser/ttc/core/output_volume_monitor.{h,cc}`: [`output_volume_monitor`], with its unit test.
//!
//! ## Not ported
//!
//! The platform implementations of `OutputVolumeMonitor::CreateForPlatform`
//! (`output_volume_monitor_chromeos.cc`, `output_volume_monitor_win.cc`,
//! `output_volume_monitor_mac.h`) are in other files, and are not ported here.
//! On Linux `output_volume_monitor::create` returns `None`, as
//! `output_volume_monitor_null.cc` does. Every other function of the slice is
//! ported.
//!
//! ## Tests not ported
//!
//! None. The parameterized tests of the C++ (`TEST_P`, `INSTANTIATE_TEST_SUITE_P`)
//! are written as loops over their cases inside one `#[test]`. The C++ files
//! `signin_ui_chromeos_util`, `skills_glic_mojom_util` and `sync_operation_type`
//! have no unit test.
//!
//! ## Differences from the C++
//!
//! - Global state is passed in or kept per thread. The read-aloud feature list is a
//!   `FeatureList` argument of `ReadAloudBlocklist::is_blocked`. The output volume test
//!   factory is a `thread_local!` because it holds `Rc` values.
//! - The SHA-1 of the call stacks, the AEAD of the payloads and the random bytes are
//!   taken as traits (`ObsoletePrimitives`, `AeadLibrary`, `SecureRandom`). Tests use
//!   the reference implementations of `crypto-s1` and a test-only AEAD built on its HMAC.
//! - The Glic mojom types `glic::mojom::SkillSource` and `SkillPreview` (from
//!   `chrome/browser/glic/host/glic.mojom`) have no Rust form in `chromium-mojom`.
//!   `skills_glic_mojom_util::glic_mojom` holds the names and fields that the C++
//!   uses. The Rust enum has no numeric values.
//! - In `extension_js_callstacks`, the function and script names of a call stack are
//!   converted with `base::UTF16ToUTF8`, so unpaired surrogates become U+FFFD, as
//!   `String::from_utf16_lossy` does. The timezone detector returns no spans for text
//!   with unpaired surrogates, as its C++ does.
//! - The UMA histograms are recorded in `chromium_base::metrics::Histograms`. Times are
//!   recorded in milliseconds.
//! - On Linux there is no platform output volume monitor, so `output_volume_monitor::create`
//!   returns `None` unless a test factory is installed. This is the behaviour of
//!   `output_volume_monitor_null.cc`, whose file is not ported here.
//! - The ICU time zones of `foreign_timezone_detector` are a `TimeZoneProvider` trait,
//!   and the RE2 timezone pattern is a hand-written leftmost-first matcher. Unicode
//!   Latin, M and Nd classes are a documented subset of the full Unicode tables.
//! - `foreign_timezone_detector` keeps its clock in a `SystemClock`, which is a `Clock`
//!   trait object. Calendar conversion is written in the crate, because `chromium-base`
//!   has no calendar.
//! - `tts_audio_output_stream_factory` takes a `BadMessageReporter` in `create` instead of
//!   calling the C++ `ReportBadMessage`. Its self-owned receiver is kept by the factory
//!   and dropped on disconnect through weak handlers.
//! - `sync_startup_tracker` takes the four `SyncService` calls it makes as the
//!   `SyncServiceStartupSource` trait. `g_wait_timeout` is a `static` `Mutex`.
//! - `SignalInfoJSCallStack`s are moved out by `ExtensionJSCallStacks::get_all`, which
//!   leaves each stored call stack empty, as the C++ `std::move` does.

pub mod extension_js_callstacks;
pub mod foreign_timezone_detector;
#[cfg(test)]
mod foreign_timezone_detector_tests;
pub mod output_volume_monitor;
pub mod payload_util;
pub mod read_aloud_blocklist;
pub mod selection_span_selector;
#[cfg(test)]
mod selection_span_selector_tests;
pub mod signin_ui_chromeos_util;
pub mod skills_glic_mojom_util;
pub mod sync_operation_type;
pub mod sync_startup_tracker;
#[cfg(test)]
mod sync_startup_tracker_tests;
pub mod task_manager_metrics_recorder;
pub mod tts_audio_output_stream_factory;
#[cfg(test)]
mod tts_audio_output_stream_factory_tests;
pub mod utf8_span_converter;
