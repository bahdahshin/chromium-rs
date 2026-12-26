// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/optimization_guide/content/browser`,
//! `components/optimization_guide/core` and `components/url_matcher`.
//!
//! Files ported completely, with the same names as in C++ (module paths follow the
//! C++ directories):
//! - `content/browser/page_context_eligibility_api.h` and `.cc`: `content::browser::page_context_eligibility_api`
//! - `core/delivery/optimization_guide_model_provider.h` and `.cc`: `delivery::optimization_guide_model_provider`
//! - `core/feature_registry/feature_registration.h` and `.cc`: `feature_registry::feature_registration`
//! - `core/hints/url_pattern_with_wildcards.h` and `.cc`: `hints::url_pattern_with_wildcards`
//! - `core/inference/model_execution_timeout_watchdog.h` and `.cc`: `inference::model_execution_timeout_watchdog`
//! - `core/model_execution/manifest_broker/asset_ledger.h` and `.cc`: `model_execution::manifest_broker::asset_ledger`
//! - `core/model_execution/on_device_telemetry_logger.h` and `.cc`: `model_execution::on_device_telemetry_logger`
//! - `core/model_quality/model_quality_prefs.h` and `.cc`: `model_quality::model_quality_prefs`
//! - `core/model_quality/model_quality_util.h` and `.cc`: `model_quality::model_quality_util`
//! - `core/feature_registry/settings_ui_registry.h` and `.cc`: `feature_registry::settings_ui_registry`
//! - `components/url_matcher/url_matcher_constants.h`: `url_matcher_constants`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in the slice is left out, except the Android-only code of
//! `feature_registration.cc` (the `ComposeFeedbackCallback`,
//! `WallpaperSearchFeedbackCallback` and `ProductSpecificationsFeedbackCallback`
//! definitions under the Android build flag), which PORTED.tsv marks `other-system`.
//!
//! The `OptimizationGuideModelProvider` trait does not name `download::SchedulingParams`
//! (`download_params.h`), which no crate in the workspace has. It is an associated
//! type, `OptimizationGuideModelProvider::SchedulingParams`, that the implementation
//! supplies.
//!
//! ## Tests not ported
//!
//! Every C++ test of the slice is ported:
//! - `URLPatternWithWildcardsTest` (six tests of `url_pattern_with_wildcards_unittest.cc`)
//!   as `hints::url_pattern_with_wildcards::tests`.
//! - `SettingsUiRegistryTest.Register` (`settings_ui_registry_unittest.cc`).
//! - The 43 `TEST_F` cases of `asset_ledger_unittest.cc` as
//!   `model_execution::manifest_broker::asset_ledger::tests`, with the same inputs and
//!   expected values. The C++ `ManifestBuilder` is not ported. The test manifests are
//!   built with the same asset and recipe fields.
//! - The 2 `TEST`s of `model_quality_util_unittest.cc` as
//!   `model_quality::model_quality_util::tests`.
//!
//! `inference/model_execution_timeout_watchdog.cc` and `on_device_telemetry_logger.cc`
//! have no C++ unit test. The Rust port of the telemetry logger has its own tests.
//!
//! ## Differences from the C++
//!
//! `URLPatternWithWildcards` keeps the C++ split and match rules. The C++ DCHECKs
//! that the pattern is not empty; the Rust port accepts it.
//!
//! `SettingsUiRegistry::GetInstance()` is a process-wide singleton in C++. The Rust
//! port keeps one registry per thread, reached through
//! `SettingsUiRegistry::with_instance`, so that tests on several threads do not share
//! state.
//!
//! The C++ `CHECK`s in `SettingsUiMetadata`, `SettingsUiRegistry::Register`,
//! `OnDeviceRequestTelemetryLogger` and `AssetLedger` are `assert!`s, documented under
//! "# Panics".
//!
//! `model_quality_util` takes the things the C++ gets from the rest of the browser
//! through the `ModelQualityEnvironment` trait: the clock, the random numbers, and the
//! hash. C++ uses CityHash64 for `FastHash`. The Rust trait has no default hash, so a
//! caller must supply one. The date string is computed as GMT `YYYY-MM-DD` in Rust,
//! where C++ formats it with ICU.
//!
//! `ModelExecutionTimeoutWatchdog` runs its alarm on the task queue it is given, where
//! C++ uses a separate watchdog sequence with a lock. The Rust port does not take a
//! lock, so it is only safe when the execution and the watchdog use the same queue.
//!
//! `OnDeviceRequestTelemetryLogger` reads time through the `TicksClock` trait, so that
//! tests can move the clock. Its `Result` enum shadows `std::result::Result` in its
//! module.
//!
//! The Rust port of `feature_registration` does not include the Android-only feedback
//! callbacks.
//!
//! The constants of `url_matcher::url_matcher_constants` are top-level constants
//! named in SCREAMING_SNAKE_CASE without the C++ `k` prefix (`kPortsKey` is
//! `PORTS_KEY`). Their values are the same strings.

pub mod content;
pub mod delivery;
pub mod feature_registry;
pub mod hints;
pub mod inference;
pub mod model_execution;
pub mod model_quality;
pub mod url_matcher_constants;
