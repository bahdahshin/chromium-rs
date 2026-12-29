// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files from `chromeos/ash/components` and `printing`:
//!
//! - `boca/babelorca/tachyon_response.{h,cc}` as [`tachyon_response`]
//! - `cryptohome/cryptohome_parameters.{h,cc}` as [`cryptohome_parameters`]
//! - `dbus/dbus_thread_manager.{h,cc}` as [`dbus_thread_manager`]
//! - `login/auth/public/auth_factors_configuration.{h,cc}` as
//!   [`auth_factors_configuration`]
//! - `network/network_handler_callbacks.{h,cc}` as [`network_handler_callbacks`]
//! - `network/network_type_pattern.{h,cc}` as [`network_type_pattern`]
//! - `network/network_state_handler_observer.{h,cc}` as
//!   [`network_state_handler_observer`]
//! - `network/shill_property_util.{h,cc}` as [`shill_property_util`]
//! - `osauth/public/auth_factor_engine_factory.h` as
//!   [`auth_factor_engine_factory`]
//! - `report/utils/device_metadata_utils.{h,cc}` as [`device_metadata_utils`]
//! - `report/utils/time_utils.{h,cc}` as [`time_utils`]
//! - `printing/printing_utils.{h,cc}` as [`printing_utils`], for Linux and
//!   ChromeOS
//!
//! Two modules are not ports of C++ files. [`shill_constants`] holds the shill
//! names that the files use, and [`machine_statistics`] is the part of
//! `StatisticsProvider` that they call.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `printing/printing_utils`: `GetCenteredPageContentRect` and
//!   `GetPrintableAreaDeviceUnits` are only compiled for Windows.
//! - `network/network_handler_callbacks`: the `DEVICE_LOG` line of
//!   `ShillErrorCallbackFunction`. `SuppressError` is ported, but its result
//!   only chooses the level of that line, which is not written.
//! - `network/network_type_pattern`: the `NET_LOG` lines.
//! - `network/network_state_handler_observer`: `base::ScopedObservation`, the
//!   caller's registration helper.
//! - `dbus/dbus_thread_manager`: the `VLOG` lines, and the base class
//!   `chromeos::DBusThreadManagerBase`, which is in no crate. The base class
//!   creates the D-Bus clients and provides `IsUsingFakes()`.
//! - `cryptohome/cryptohome_parameters`: `GetCryptohomeId()` is taken as a
//!   parameter, and `cryptohome::AccountIdentifier` is a plain struct with its
//!   one field. `known_user.h` is not used by these functions.
//! - `report/utils/time_utils`: the `LOG` lines, and the `DCHECK` in
//!   `ConvertGmtToPt`, which is a `debug_assert!`.
//! - `printing/printing_utils`: `GetDefaultPaperSizeFromLocaleMicrons` and
//!   `SimplifyDocumentTitle` depend on ICU locale data and on
//!   `base::i18n::ReplaceIllegalCharacters` and `gfx::ElideString`. The port takes
//!   those as the traits [`printing_utils::LocalePaperSizes`] and
//!   [`printing_utils::DocumentTitleText`].
//!
//! ## Tests not ported
//!
//! The tests are named here with the reason, as the C++ file has them.
//!
//! - `boca/babelorca/tachyon_response_unittest.cc`: all tests are ported.
//! - `dbus/dbus_thread_manager_unittest.cc`, `Initialize`: the check
//!   `manager->IsUsingFakes()` is not ported, because `IsUsingFakes` belongs to
//!   the base class, which is in no crate. The other checks are ported as
//!   `initialize_and_shutdown`.
//! - `network/network_type_pattern_unittest.cc`: all six tests are ported.
//! - `network/shill_property_util_unittest.cc`: all three tests are ported.
//! - `report/utils/device_metadata_utils_unittest.cc`, `GetChromeMilestone`:
//!   not ported. The test checks that the build's major version is not empty,
//!   and the value comes from the build's version info, which is not in this
//!   port. `GetChromeChannel` and `GetFullHardwareClass` are ported.
//! - `report/utils/time_utils_unittest.cc`, `ConvertGmtToPt` and
//!   `ConvertGmtToPtDaylightSavings`: not ported. They expect the Pacific offset
//!   of January (-8 hours) and of March (-7 hours), which comes from
//!   `policy::weekly_time_utils`. That library is in no crate. The other 26 tests
//!   are ported. `ConvertGmtToPtUnknownTimeZone` uses a provider that answers
//!   `None`, in place of the ICU mock, and checks the -8 hour fallback.
//! - `printing/printing_utils_unittest.cc`, `SimplifyDocumentTitle`: not ported.
//!   Its expected titles depend on `base::i18n::ReplaceIllegalCharacters` and
//!   `gfx::ElideString`, which are in no crate.
//! - `printing/printing_utils_unittest.cc`, `GetDefaultPaperSizeFromLocaleMicrons`:
//!   the empty-locale, failed-lookup and conversion checks are ported with a fake
//!   locale table. The expected sizes for `en-US`, `fr-CA` and the other real
//!   locales depend on ICU data, and are not checked.
//! - `printing/printing_utils_unittest.cc`, `SizesEqualWithinEpsilon`: all
//!   checks are ported.
//! - `printing/printing_utils_unittest.cc`, `GetCenteredPageContentRect` and
//!   `GetPrintableAreaDeviceUnits`: compiled for Windows only.
//!
//! ## Differences from the C++
//!
//! - Logging is left out, as the crate documentation says above.
//! - Global state is passed in or kept per thread. The feature list is a
//!   parameter (`set_random_mac_policy`), and the D-Bus manager is a
//!   thread-local.
//! - C++ strings that can hold any bytes are `Vec<u8>` here: SSIDs, keys and
//!   secrets (`cryptohome_parameters`, `shill_property_util`). The printing title
//!   is UTF-8, as described in its module.
//! - `std::sort` in `AuthFactorsConfiguration` is a stable sort here. The order of
//!   equal labels is not specified in C++.
//! - `base::Time::UTCExplode` and `FromUTCExploded` are written in `time_utils`,
//!   because `chromium-base` does not have them.
//! - `IsSuccessfulStatus` from `services/network/public/cpp/header_util.h` is one
//!   comparison, written in `tachyon_response`.
//! - `Default()` in `NetworkTypePattern` is `default_pattern()`.
//! - `NetworkStateHandlerObserver` takes its state types as associated types, and
//!   `AuthFactorEngineFactory` takes its engine type as an associated type,
//!   because those types are in headers that no crate has.
//! - `GetDefaultPaperSizeFromLocaleMicrons` multiplies millimeters by 1000 with
//!   `saturating_mul`, where the C++ uses a plain `int` multiplication.
//! - The shill names in [`shill_constants`] were not compared with the shill
//!   header, which is not in the source tree. Only `kActivateDateKey` and
//!   `kHardwareClassKey` in `statistics_provider.h` were compared.

pub mod auth_factor_engine_factory;
pub mod auth_factors_configuration;
pub mod cryptohome_parameters;
pub mod dbus_thread_manager;
pub mod device_metadata_utils;
pub mod machine_statistics;
pub mod network_handler_callbacks;
pub mod network_state_handler_observer;
pub mod network_type_pattern;
pub mod printing_utils;
pub mod shill_constants;
pub mod shill_property_util;
pub mod tachyon_response;
pub mod time_utils;
