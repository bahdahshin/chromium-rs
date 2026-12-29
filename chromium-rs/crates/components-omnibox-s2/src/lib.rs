// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/omnibox/common` and
//! `components/optimization_guide/core/model_execution`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/omnibox/common/logger.{h,cc}`: [`logger`]. `OMNIBOX_LOG` and
//!   `OMNIBOX_LOG_WITH_PROTO` are the macros [`omnibox_log`] and
//!   [`omnibox_log_with_proto`].
//! - `components/omnibox/common/omnibox_feature_configs.{h,cc}`:
//!   [`omnibox_feature_configs`].
//! - `components/omnibox/common/string_cleaning.{h,cc}`: [`string_cleaning`].
//! - `components/optimization_guide/core/model_execution/settings_enabled_observer.{h,cc}`:
//!   [`settings_enabled_observer`].
//! - `components/optimization_guide/core/model_execution/usage_tracker.{h,cc}`:
//!   [`usage_tracker`].
//!
//! The crate also has [`features`], the feature list of each thread, and
//! [`clock`], the system clock. They take the place of C++ globals.
//!
//! ## Not ported
//!
//! - `DVLOG` in `Logger::LogMessageBuilder::~LogMessageBuilder`, and the
//!   `TRACE_EVENT` calls of the usage tracker. Logging and tracing are left out.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` and the `SEQUENCE_CHECKER` members of
//!   the usage tracker. The tracker is used on one thread.
//! - `components/optimization_guide/core/model_execution/model_execution_features_controller.h`.
//!   `settings_enabled_observer.cc` includes it, but does not use it, so
//!   nothing is ported from it.
//! - The platform flags `IS_ANDROID` and `IS_IOS` of `omnibox_feature_configs.cc`
//!   are false in this crate, so the defaults of the desktop build apply.
//! - The Windows, Apple, Android and Fuchsia branches of the files. None of the
//!   functions of these files is only compiled for one of those systems.
//! - The `lens::ClientToAimMessage` proto. The `aim_communication.proto` file
//!   is not in the source tree, and `chromium-proto` does not have it. The
//!   logger takes any message through the trait [`logger::MessageLite`].
//!
//! ## Tests not ported
//!
//! No TEST or TEST_F of the four unit test files is left out. The tests are
//! ported in the modules of the files that they test:
//! `logger_unittest.cc` (three cases, in [`logger`]),
//! `omnibox_feature_configs_unittest.cc` (five cases, in
//! [`omnibox_feature_configs`]), `string_cleaning_unittest.cc` (six cases,
//! in [`string_cleaning`]) and `usage_tracker_unittest.cc` (thirteen cases, in
//! [`usage_tracker`]).
//!
//! Two differences of these tests are of the test setup, not of the tests:
//! - The logger tests send a message of a stand-in type, which reports the name
//!   `lens.ClientToAimMessage`. The C++ class is generated from a `.proto` file
//!   that the source tree does not have.
//! - `CleanUpEmptyUrlForMatching` runs only in debug builds. It checks the
//!   `DCHECK` of the C++ test, which the C++ test also checks only in debug
//!   builds.
//! - The usage tracker tests register the two local state prefs that the
//!   tracker reads, with the defaults of `on_device_prefs.cc`. They do not call
//!   `RegisterLocalStatePrefs`, because the port of that function takes a
//!   `PrefRegistrySimple`, which cannot be turned into the `Rc` registry that
//!   the pref service factory needs.
//!
//! ## Differences from the C++
//!
//! - `Config<T>::Get()` returns an `Rc<T>` from a cache of this thread. The
//!   `const T&` of C++ is the same value. The C++ constructors read the global
//!   feature list. Here each config has `from_features`, and [`Config::get`]
//!   reads the list of [`features`] on the first call.
//! - `ScopedConfigForTesting::Get()` returns a mutable reference in C++. Here
//!   [`omnibox_feature_configs::ScopedConfigForTesting::update`] changes the
//!   cached value. `Reset()` reads the config again from the feature list.
//! - `Logger::GetInstance()` returns the logger of this thread. The logger is
//!   an `Rc<Logger>`, and its observers are `Rc<dyn Observer>`. The weak
//!   pointer of the logger is a `std::rc::Weak`.
//! - The protos are not in this crate. A message that is logged implements
//!   [`logger::MessageLite`]: its type name and its serialized bytes.
//! - `UsageTracker` takes its clock as an `Rc<dyn Clock>`. The tests use
//!   `TestClock` for the `TaskEnvironment` of the C++ tests. The tracker reads
//!   the prefs through `PrefService`, which takes `&self` for each call.
//! - `CleanUpUrlForMatching` and `CleanUpTitleForMatching` take the formatter
//!   environment and the ICU lower-case function as parameters. The C++ reads
//!   them from globals.
//! - `TruncateUrl` is private, as it is only declared in the `.cc` file.
//! - `SearchAggregatorProvider::CreateMockSearchAggregator` uses an `assert!`
//!   for the `CHECK`. The date of the engines is the system clock, as in C++.
//! - The `SettingsEnabledObserver` base class is a struct, and its virtual
//!   callback is the trait [`settings_enabled_observer::OnChangeInFeatureCurrentlyEnabledState`].
//! - `SuggestPathClientConfig::allowed_clients` is a `HashSet`, as the C++ is an
//!   `unordered_set`.

pub mod clock;
pub mod features;
pub mod logger;
pub mod omnibox_feature_configs;
pub mod settings_enabled_observer;
pub mod string_cleaning;
pub mod usage_tracker;
