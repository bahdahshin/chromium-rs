// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `components/payments/core`, `components/webapps`,
//! `components/media_router`, `components/gcm_driver` and
//! `components/supervised_user/core/common` that are in slice
//! `components-payments-s1`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/payments/core/features.h` and `features.cc`: [`features`]
//! - `components/payments/core/native_error_strings.h` and `.cc`:
//!   [`native_error_strings`]
//! - `components/payments/core/secure_payment_confirmation_metrics.h` and
//!   `.cc`: [`secure_payment_confirmation_metrics`]
//! - `components/webapps/browser/install_result_code.h` and `.cc`:
//!   [`install_result_code`]
//! - `components/webapps/isolated_web_apps/types/update_channel.h` and `.cc`:
//!   [`update_channel`]
//! - `components/media_router/browser/route_message_util.h` and `.cc`:
//!   [`route_message_util`]
//! - `components/media_router/common/providers/cast/channel/enum_table.h` and
//!   `.cc`: [`enum_table`]
//! - `components/gcm_driver/registration_info.h` and `.cc`:
//!   [`registration_info`]
//! - `components/supervised_user/core/common/pref_names.h`: [`pref_names`]
//! - `components/supervised_user/core/common/supervised_user_constants.h` and
//!   `.cc`, with the short `supervised_user_shared_constants.cc`:
//!   [`supervised_user_constants`]
//!
//! ## Not ported
//!
//! - `PrintTo(WebFilterType, std::ostream*)` is declared in
//!   `supervised_user_constants.h`, and is not defined in the slice. It is a
//!   gtest printer.
//! - The `operator<<` of `InstallResultCode` is [`std::fmt::Display`], and the
//!   `PrintTo` of `UpdateChannel` is its `Display` too.
//! - `alignas`, the `static_assert` on the size of the enum, and the `constexpr`
//!   placement of the tables are not needed in Rust.
//! - The C++ `GenericEnumTableEntry` is not a separate type: its fields are
//!   in [`enum_table::EnumTableEntry`].
//!
//! ## Tests not ported
//!
//! The death tests of `enum_table_unittest.cc` are `EXPECT_DCHECK_DEATH` and
//! `EXPECT_NOTREACHED_DEATH`. They are ported as `#[should_panic]` tests. The
//! DCHECK ones run in debug builds only, as the C++ ones run only when
//! `NDEBUG` is not defined.
//!
//! A Rust enum cannot hold the value 3 of the test enum `MyEnum` without
//! unsafe code. The two death tests of the invalid value, `EnumToString` and
//! `StaticEnumToString`, use a test type `Raw` with the same numbers and the
//! same strings `ZERO`, `ONE` and `TWO`. The other tests use `MyEnum`.
//!
//! ## Differences from the C++
//!
//! - The UMA histograms are global in C++. Here the recording functions of
//!   [`secure_payment_confirmation_metrics`] take a
//!   [`chromium_base::metrics::Histograms`] to record into.
//! - The feature state is passed in as a [`chromium_base::feature::FeatureList`]
//!   and is not global.
//! - AppStoreBilling has two constants, for ChromeOS (enabled by default) and
//!   Linux (disabled by default). The Android and Windows defaults are not
//!   ported: the Linux and ChromeOS default is used for the other parameters.
//! - Some values in `pref_names.h` depend on the system. The migration state
//!   pref is a function of `is_chromeos`.
//! - The [`RegistrationInfo`](registration_info::RegistrationInfo) type is an
//!   enum of the two subclasses. Keys and values are bytes, as `std::string` in
//!   C++ may hold any bytes.
//! - `RouteMessage` and `PresentationConnectionMessage` are not in any crate.
//!   [`route_message_util`] defines the fields that it uses.
//! - `UpdateChannel::Create` returns `None` where the C++ returns the
//!   `std::monostate` error.
//! - `EnumTable` is a value with a `Vec`, not a global. The compile-time forms
//!   `GetString<Value>()` and `EnumToString<Value>()` are
//!   [`enum_table::EnumTable::get_string_or_notreached`] and
//!   [`enum_table::enum_to_string_constant`], which check at run time.
//! - The three constants of `supervised_user_shared_constants.cc` are in
//!   [`supervised_user_constants`].

pub mod enum_table;
pub mod features;
pub mod install_result_code;
pub mod native_error_strings;
pub mod pref_names;
pub mod registration_info;
pub mod route_message_util;
pub mod secure_payment_confirmation_metrics;
pub mod supervised_user_constants;
pub mod update_channel;
