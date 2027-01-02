// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `ash/` folders.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `ash/ambient/ui/jitter_calculator.h` and `.cc`: [`jitter_calculator`].
//! - `ash/power/hid_battery_util.h` and `.cc`: [`hid_battery_util`].
//! - `ash/quick_insert/search/quick_insert_search_debouncer.h` and `.cc`:
//!   [`quick_insert_search_debouncer`].
//! - `ash/system/scheduled_feature/schedule_utils.h` and `.cc`:
//!   [`schedule_utils`].
//! - `ash/lobster/lobster_metrics_recorder.h` and `.cc`:
//!   [`lobster_metrics_recorder`].
//! - `ash/quick_insert/model/quick_insert_emoji_history_model.h` and `.cc`:
//!   [`quick_insert_emoji_history_model`].
//! - `ash/scanner/scanner_disclaimer.h` and `.cc`: [`scanner_disclaimer`].
//! - `ash/webui/diagnostics_ui/backend/input/healthd_event_reporter.h` and `.cc`:
//!   [`healthd_event_reporter`].
//! - `ash/webui/diagnostics_ui/backend/session_log_async_helper.h` and `.cc`:
//!   [`session_log_async_helper`].
//! - `ash/webui/diagnostics_ui/diagnostics_metrics_message_handler.h` and `.cc`:
//!   [`diagnostics_metrics_message_handler`].
//! - `ash/webui/eche_app_ui/eche_uid_provider.h` and `.cc`: [`eche_uid_provider`].
//! - `ash/webui/print_management/backend/print_management_handler.h` and `.cc`:
//!   [`print_management_handler`].
//! - `ash/rgb_keyboard/histogram_util.h` and `.cc`:
//!   [`rgb_keyboard_histogram_util`].
//! - `ash/quick_pair/pairing/pairer_broker.h`: [`pairer_broker`].
//! - `skia/ext/google_logging.cc`: [`skia_google_logging`].
//! - `skia/ext/opacity_filter_canvas.h` and `.cc`: [`opacity_filter_canvas`].
//! - `skia/public/mojom/skcolorspace_mojom_traits.h`: [`skcolorspace_mojom_traits`].
//! - `ash/quick_pair/repository/fast_pair/fast_pair_image_decoder.h` and `.cc`:
//!   [`fast_pair_image_decoder`].
//! - `ash/login/ui/management_disclosure_field_trial.h` and `.cc`:
//!   [`management_disclosure_field_trial`].
//! - `ash/edusumer/graduation_utils.h` and `.cc`: [`graduation_utils`], and
//!   the profile preferences it reads in [`graduation_prefs`], which is not a
//!   file of the slice but is needed by the tests.
//!
//! ## Not ported
//!
//! Nothing of the files above is left out. The Skia files
//! `skia/ext/google_logging.cc`, `skia/ext/opacity_filter_canvas.h` and `.cc`,
//! and `skia/public/mojom/skcolorspace_mojom_traits.h` are ported against
//! traits, because Skia, `skcms` and the `skia.mojom` DataView types are not in
//! the tree: [`skia_google_logging::LogSink`],
//! [`opacity_filter_canvas::SkPaintFilterCanvas`] and the traits of
//! [`skcolorspace_mojom_traits`]. Their tests use fakes. The C++ files have no
//! unit test, except as noted below.
//!
//! ## Tests not ported
//!
//! No test file exists for `management_disclosure_field_trial` or for
//! `rgb_keyboard/histogram_util`; the rgb tests are written in this crate.
//! The C++ file `skia/public/mojom/skcolorspace_mojom_traits.h` has no unit test.
//!
//! The tests of the other ported files are ported with the same inputs and
//! expected values: all 9 `TEST_F` of `schedule_utils_unittest.cc`, the
//! `TEST_P` of `lobster_metrics_recorder_unittest.cc` (one test over its 28
//! states), the 4 tests of `quick_insert_emoji_history_model_unittest.cc`, the
//! tests of `jitter_calculator_unittest.cc`, `hid_battery_util_unittest.cc` and
//! `quick_insert_search_debouncer_unittest.cc`, the 6 tests of
//! `scanner_disclaimer_unittest.cc`, the 3 tests of
//! `healthd_event_reporter_unittest.cc`, and the 15 tests of
//! `graduation_utils_unittest.cc`, and the 2, 10, 2 and 7 tests of
//! `session_log_async_helper_unittest.cc`, `diagnostics_metrics_message_handler_unittest.cc`,
//! `print_management_handler_unittest.cc` and `eche_uid_provider_unittest.cc`.
//! `session_log_async_helper` and `healthd_event_reporter` have one extra test
//! each, `eche_uid_provider` has two, and `graduation_prefs` has one test of its own.
//!
//! ## Differences from the C++
//!
//! - Paths of `hid_battery_util` are byte strings (`&[u8]`), as `std::string` is
//!   in the C++ code.
//! - The search debouncer takes the [`chromium_base::task::TaskQueue`] that its
//!   timer runs on, as the C++ code takes the current sequence.
//! - The random numbers come from `chromium_base::token::SystemRandom`, which is
//!   `base::RandIntInclusive(0, 1)` in the default constructor.
//! - `schedule_utils` does not port the `DVLOG` output of the schedule. The
//!   debug text of a `NOTREACHED` message is ported as `schedule_to_string`.
//! - The UMA histograms of `lobster_metrics_recorder` are recorded in one sink
//!   per thread, readable with `histograms()`. The C++ histograms are per process.
//! - `QuickInsertEmojiHistoryModel::new` takes the clock. The C++ default clock
//!   (`base::DefaultClock`) is not in `chromium-base`.
//! - `scanner_disclaimer` uses `&PrefService`, because the setters of
//!   `PrefService` take a shared reference.
//! - `healthd_event_reporter` is generic over the keyboard info type, because
//!   the mojom types of the keyboard are not in `chromium-mojom`. The caller
//!   requests the service remote, which the C++ constructor does.
//! - `eche_uid_provider` takes the Ed25519 key generator as a trait object. No
//!   crate has the key generation, so the caller must supply a secure random
//!   source. The PA_LOG calls are not ported.
//! - `graduation_utils` uses the local zone of `DefaultLocalTimeConverter` in
//!   its non-`_at` functions.
//! - `management_disclosure_field_trial` takes the feature overrides and the
//!   field trial list as parameters, and does not call the C++
//!   `FeatureList::IsEnabled()` that only activates the trial for reporting.
//! - `rgb_keyboard_histogram_util` has its own enum `RgbKeyboardCapabilities`
//!   with the names of the C++ code, and no numbers. The integer value of
//!   `rgbkbd::RgbKeyboardCapabilities` is not in the tree, so
//!   `emit_rgb_keyboard_capability_type` takes it from the caller and records it.
//! - `fast_pair_image_decoder` and `pairer_broker` are traits. Their callbacks
//!   are boxed closures, and the observers are `Rc<dyn ...>`.

pub mod diagnostics_metrics_message_handler;
pub mod eche_uid_provider;
pub mod fast_pair_image_decoder;
pub mod graduation_prefs;
pub mod graduation_utils;
pub mod healthd_event_reporter;
pub mod hid_battery_util;
pub mod jitter_calculator;
pub mod lobster_metrics_recorder;
pub mod management_disclosure_field_trial;
pub mod opacity_filter_canvas;
pub mod pairer_broker;
pub mod print_management_handler;
pub mod quick_insert_emoji_history_model;
pub mod quick_insert_search_debouncer;
pub mod rgb_keyboard_histogram_util;
pub mod scanner_disclaimer;
pub mod schedule_utils;
pub mod session_log_async_helper;
pub mod skcolorspace_mojom_traits;
pub mod skia_google_logging;
#[cfg(test)]
mod test_pref_store;
