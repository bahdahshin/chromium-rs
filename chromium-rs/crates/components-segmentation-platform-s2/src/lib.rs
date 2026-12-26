// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/segmentation_platform`
//! (the embedder home modules, the public feature flags and interfaces, and
//! the internal config parser, signal keys, result prefs and UKM interfaces),
//! `components/zucchini/crc32` and `version_info`, and the
//! `components/history/core/browser` interfaces `HistoryClient`,
//! `HistoryContext`, `VisitDelegate` and `WebHistoryServiceObserver`.
//!
//! The module of a file is its path under `components/segmentation_platform`,
//! so `internal/database/signal_key.h` is `internal::database::signal_key`.
//! The zucchini and history files are under `zucchini` and at the top level.
//!
//! ## C++ files covered
//!
//! - `embedder/home_modules/card_selection_signals.{h,cc}` as
//!   [`embedder::home_modules::card_selection_signals`]
//! - `embedder/home_modules/card_selection_info.{h,cc}` as
//!   [`embedder::home_modules::card_selection_info`]
//! - `embedder/home_modules/constants.{h,cc}` as
//!   [`embedder::home_modules::constants`]
//! - `embedder/home_modules/ephemeral_module_utils.{h,cc}` as
//!   [`embedder::home_modules::ephemeral_module_utils`]
//! - `public/features.{h,cc}` as [`public::features`]
//! - `public/database_client.{h,cc}` as [`public::database_client`]
//! - `public/field_trial_register.h` as [`public::field_trial_register`]
//! - `public/local_state_helper.h` as [`public::local_state_helper`]
//! - `public/segment_selection_result.{h,cc}` as
//!   [`public::segment_selection_result`]
//! - `internal/config_parser.{h,cc}` as [`internal::config_parser`]
//! - `internal/constants.{h,cc}` as [`internal::constants`]
//! - `internal/platform_options.{h,cc}` as [`internal::platform_options`]
//! - `internal/ukm_data_manager.h` as [`internal::ukm_data_manager`]
//! - `internal/execution/model_execution_status.h` as
//!   [`internal::execution::model_execution_status`]
//! - `internal/execution/processing/query_processor.h` as
//!   [`internal::execution::processing::query_processor`]
//! - `internal/metadata/feature_query.{h,cc}` as
//!   [`internal::metadata::feature_query`]
//! - `internal/database/signal_key_internal.{h,cc}` as
//!   [`internal::database::signal_key_internal`]
//! - `internal/database/signal_key.{h,cc}` as [`internal::database::signal_key`]
//! - `internal/database/signal_database.h` as
//!   [`internal::database::signal_database`]
//! - `internal/database/ukm_database.{h,cc}` as
//!   [`internal::database::ukm_database`]
//! - `internal/selection/segmentation_result_prefs.{h,cc}` as
//!   [`internal::selection::segmentation_result_prefs`]
//! - `components/zucchini/crc32.{h,cc}` as [`zucchini::crc32`]
//! - `components/zucchini/version_info.h` as [`zucchini::version_info`]
//! - `components/history/core/browser/history_client.h` as [`history_client`]
//! - `components/history/core/browser/history_context.h` as [`history_context`]
//! - `components/history/core/browser/visit_delegate.{h,cc}` as
//!   [`visit_delegate`]
//! - `components/history/core/browser/web_history_service_observer.h` as
//!   [`web_history_service_observer`]
//!
//! ## Not ported
//!
//! - `base::HashMetricName` is taken as the trait `MetricNameHasher` of
//!   `components-segmentation-platform-s1`, which the caller supplies.
//! - `LocalStateHelper::GetInstance()` in `public/local_state_helper.h` is
//!   defined in `internal/local_state_helper_impl.cc`, which is not in this
//!   slice. It is not ported. The helper is the trait
//!   [`public::local_state_helper::LocalStateHelper`]; the embedder keeps the
//!   instance.
//! - The Android branch of `GetForcedEphemeralModuleShowResult()` in
//!   `ephemeral_module_utils.cc`, which places a forced card last, is not
//!   ported. The other branch, which places a forced card on top, is ported.
//! - The Android and iOS branches of the feature defaults in `features.cc` are
//!   not ported. The Chrome OS defaults are in [`public::features`] and are
//!   selected by the constant `IS_CHROMEOS`, which is `false` in this port.
//! - `STACK_ALLOCATED()` in `feature_query.h` is a compile-time check of the
//!   C++ compiler plugin. It has no Rust counterpart.
//! - `CHECK_EQ(writer.remaining(), 0u)` and `CHECK_EQ(reader.remaining(), 0u)`
//!   in `signal_key_internal.cc`: the Rust code writes and reads the fixed
//!   number of bytes directly, so there is nothing to check.
//! - The associated types of the traits in this crate, `UkmObserver`,
//!   `UrlSignalHandler`, `UkmConfig`, `HistoryService` and
//!   `HistoryBackendClient`, are declared in other C++ files. The caller
//!   supplies them.
//! - The `DCHECK`, `VLOG` and `LOG` calls, and `raw_ptr`, are not ported.
//!
//! ## Tests not ported
//!
//! - All tests of `card_selection_signals_unittest.cc`,
//!   `config_parser_unittest.cc`, `signal_key_internal_unittest.cc`,
//!   `signal_key_unittest.cc`, `segmentation_result_prefs_unittest.cc` and
//!   `crc32_unittest.cc` are ported with the same inputs and expected values.
//!   Where the C++ uses `base::Time::Now()`, the port uses the system clock too.
//!   The prefs test uses an in-memory user pref store, because the in-memory
//!   store of `components-prefs-s2` is private to its own tests.
//!
//! ## Differences from the C++
//!
//! - `base::FeatureList::IsEnabled` and the field trial parameters are read
//!   from a `chromium_base::feature::FeatureList` passed to the function. C++
//!   reads a process global.
//! - Binary keys (`SignalKeyInternal`, `SignalKey`, prefixes) are `Vec<u8>` and
//!   `&[u8]`, not `std::string`: they contain bytes that are not UTF-8.
//! - `SignalKeyInternal` has no `padding` field. It is always zero, and the
//!   binary form writes zeros for it, which is what the C++ does.
//! - `kind` of `SignalKeyInternal` is a `u8`. The debug strings print it as the
//!   Unicode character with the same value, so a value above 127 is written as
//!   UTF-8 text.
//! - `chromium-base` has no text form of `Time`. The debug string of `SignalKey`
//!   formats the time in UTC here, with the layout of the C++ `operator<<`. For
//!   a time before the Windows epoch (1601) the microsecond part is never
//!   negative here.
//! - `SignalKey::operator<` is `SignalKey::is_less_than`, with the same logic.
//! - Where the C++ uses `CHECK` or `value()` on data that comes from prefs, from
//!   a JSON config or from the signal map, the port returns `None`. Each
//!   function says so.
//! - `parse_config_from_string` takes a `&str`, so text that is not UTF-8 cannot
//!   be given to it.
//! - `PlatformOptions::create_default` takes the command line as an argument.
//!   The C++ reads the command line of the process.
//! - The `DEFINE_UMA_FEATURE_ENUM_COUNT` macro takes the enum IDs only. The
//!   C++ `enum_size` is the length of those IDs.
//! - Constructors with default arguments take every argument.
//! - `ShowResult::default()` gives `position` the value
//!   `EphemeralHomeModuleRank::NotShown`.
//! - `CanAddURLCallback` is an `Arc` of a `Fn` that is `Send` and `Sync`, since
//!   the C++ callback is documented to be callable from any thread.
//! - Callbacks are `Box<dyn FnOnce(..)>`, the Rust form of `base::OnceCallback`.
//! - `SegmentationResultPrefs` keeps the C++ shape with plain methods. The
//!   `CardSelectionInfo` virtual methods are trait methods with default bodies
//!   where C++ has them.

pub mod embedder;
pub mod history_client;
pub mod history_context;
pub mod internal;
pub mod public;
pub mod visit_delegate;
pub mod web_history_service_observer;
pub mod zucchini;
