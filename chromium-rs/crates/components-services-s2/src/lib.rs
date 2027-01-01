// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of parts of Chromium's `components/services`, `components/error_page`
//! and `components/reporting`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/services/app_service/public/cpp/macros.h`: [`macros`], as
//!   `macro_rules!` with the optional values passed in as expressions.
//! - `components/services/app_service/public/cpp/app_types.{h,cc}`:
//!   [`app_types`].
//! - `components/services/app_service/public/cpp/app_launch_util.{h,cc}`:
//!   [`app_launch_util`].
//! - `components/services/app_service/public/cpp/file_handler.{h,cc}`:
//!   [`file_handler`].
//! - `components/services/app_service/public/cpp/intent_filter.{h,cc}`:
//!   [`intent_filter`].
//! - `components/services/app_service/public/cpp/share_target.{h,cc}`:
//!   [`share_target`].
//! - `components/services/app_service/public/cpp/types_util.{h,cc}`:
//!   [`types_util`], in the namespace `apps_util` of the C++.
//! - `components/services/storage/dom_storage/features.{h,cc}`:
//!   [`dom_storage_features`].
//! - `components/error_page/common/net_error_info.{h,cc}`: [`net_error_info`].
//! - `components/reporting/util/reporting_errors.h`: [`reporting_errors`].
//!
//! The protocol buffer enums that the conversions return are in
//! `chromium-proto`.
//!
//! ## Not ported
//!
//! Nothing in the covered files is left out. Two things are different in form:
//!
//! - `APP_ENUM_TO_STRING` and `ENUM` in `macros.h` are replaced by
//!   [`app_enum_to_string`], which only implements `enum_to_string` for an enum
//!   that is written out in full. The counting macros are not needed, since
//!   `macro_rules!` repetition does that work.
//! - The enums of `app_types.h` that come from the protocol buffers are not
//!   declared here. The `ApplicationType` family comes from `chromium-proto`.
//!
//! ## Tests not ported
//!
//! No `*_unittest.cc` file tests these C++ files directly. The unit tests of
//! other files that include these headers belong to other slices. The tests in
//! `src/tests.rs` were written from the C++ code: each expected value is read
//! from the C++ function that it checks.
//!
//! ## Differences from the C++
//!
//! - `base::FeatureList` is global in C++. The functions that read a feature
//!   take the state as an argument: [`dom_storage_features::get_sqlite_rollout_stage`]
//!   takes `&FeatureList`.
//! - `RecordEvent` writes to the `chromium_base::metrics::Histograms` that the
//!   caller passes in. The C++ writes to the global UMA histograms.
//! - `FileHandler::display_name` is kept as UTF-16 (`Vec<u16>`), as the C++
//!   `std::u16string` is. Converting it for a debug value replaces unpaired
//!   surrogates with U+FFFD, as `base::Value` does.
//! - `dns_probe_status_to_string` returns an empty string for a value that is
//!   not a status.
//! - `ConditionValue`, `Condition` and `IntentFilter` have a `clone_*` method,
//!   which returns a box as the C++ `Clone()` does. Their `ToString()` is
//!   `to_string_debug()`.
//! - `Condition::operator==` and `IntentFilter::operator==` are `PartialEq`
//!   derives. They compare the same fields.
//! - The `operator<<` of the enums of `app_types.h` are `Display`. The texts
//!   are the C++ ones, including `Readiness::KDisabledByBlocklist` and
//!   `InstallReason::SubApp`.
//! - `LaunchContainer::kLaunchContainerNone` is `LaunchContainer::NoContainer`.
//! - `ShouldUseSqlite` returns `false` for `UseLevelDbForNewDatabases`; the
//!   caller must check the SQLite database for that stage first.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

#[macro_use]
pub mod macros;

pub mod app_launch_util;
pub mod app_types;
pub mod dom_storage_features;
pub mod file_handler;
pub mod intent_filter;
pub mod net_error_info;
pub mod reporting_errors;
pub mod share_target;
pub mod types_util;

#[cfg(test)]
mod tests;
