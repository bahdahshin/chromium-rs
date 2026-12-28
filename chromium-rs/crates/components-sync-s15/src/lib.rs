// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/sync/service`,
//! `components/signin/public/webdata`, `components/signin/public/identity_manager`
//! and `printing`, in the slice `components-sync-s15`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! Fully ported (every function, constant and type, and every unit test):
//!
//! - `components/sync/service/device_statistics_tracker.h` and `.cc`, with
//!   `components/sync/service/device_statistics_tracker_unittest.cc` (26 tests):
//!   [`device_statistics_tracker`]
//! - `printing/backend/printing_restrictions.h` and `.cc`:
//!   [`printing_restrictions`]
//! - `printing/print_settings_conversion.h` and `.cc`, with
//!   `printing/print_settings_conversion_unittest.cc`:
//!   [`print_settings_conversion`]
//! - `components/signin/public/webdata/token_service_table.h` and `.cc`, with
//!   `components/signin/public/webdata/token_service_table_unittest.cc`:
//!   [`token_service_table`]
//!
//! Not ported:
//!
//! - `components/signin/public/identity_manager/objc/identity_manager_observer_bridge.h`
//!   is an Objective-C header, only compiled for Apple.
//!
//! ## Tests not ported
//!
//! - `printing/print_settings_conversion_chromeos_unittest.cc` (two tests). They
//!   run `ConvertClientInfoToJobSetting` and `ConvertJobSettingToClientInfo`,
//!   which are ported in `net-http-s10`, with the same test data, as
//!   `convert_client_info_to_job_setting_test` and
//!   `convert_job_setting_to_client_info_test`.
//!
//! ## Differences from the C++
//!
//! - The `base::DictValue` lookups are the trait [`dict::DictExt`], over
//!   `chromium_base::value::Dict`. `FindInt` and the other lookups accept only
//!   the value type, as in C++.
//! - The device statistics tracker reads its inputs through seams that the
//!   caller gives: [`device_statistics_tracker::IdentityManager`] for the
//!   `signin::IdentityManager` calls, a `chromium_base::time::Clock` for
//!   `base::Time::Now()`, a `TaskPoster` for the posted callbacks, a
//!   `SecureRandom` for the cache GUIDs, and a `LocalBuild` in place of the
//!   `BUILDFLAG(IS_*)` checks. The histograms are a `Histograms` value that the
//!   tracker records, not the global UMA registry.
//! - `DeviceStatisticsTracker::start` takes the `UrlFunctions` that build the
//!   request URLs, since Rust has no global URL functions.
//! - The tracker takes each request out of its map while it starts that
//!   request. A request that completed inside `start` would be a use of a
//!   missing request, and panics on the `CHECK`.
//! - A `ProtoEnum` value of an OS type or form factor that is not in the enum
//!   gives "no platform" (`None`). The C++ `switch` has no case for such a
//!   value.
//! - The `Platform` of the local build is the value of `get_local_platform`
//!   for the `LocalBuild` that the caller gives.
//! - The tests use fakes: `FakeIdentity` for `IdentityTestEnvironment`,
//!   `FakeDeviceStatisticsRequest` for the fake of `components/sync/test`, and
//!   `TaskQueue` for `TaskEnvironment`. The clock starts 400 days after the
//!   Unix epoch, so that no device time is negative.
//! - `PrintSettingsFromJobSettings` returns `None` where the C++ returns
//!   `nullptr`. It also returns `None` where the C++ reads a missing value with
//!   `.value()`: a missing `marginsCustom` value, and a client-info item that
//!   is not a dictionary.
//! - A colour model, duplex mode or printer status reason that is not listed
//!   in its enum is kept as the unknown value (`kUnknownColorModel`,
//!   `kUnknownDuplexMode` and `UnknownReason`). The C++ keeps the number, which
//!   Rust enums cannot hold.
//! - The margin type is `kDefaultMargins` for any number outside the listed
//!   values, as in C++.
//! - The integer subtractions in the imageable area and the page range wrap
//!   on overflow, and the scale factor of the debug output saturates when it is
//!   cast to an integer.
//! - Both the ChromeOS and the Linux CUPS branches of
//!   `PrintSettingsFromJobSettings` are ported, as the printing slice does.
//! - `PrintSettingsFromJobSettings` and `PrintSettingsToJobSettingsDebug` use
//!   UTF-16 for the title, URL and device name, and UTF-8 for the rest, as
//!   `printing-s2` does. `utf16_to_utf8` replaces an unpaired surrogate with
//!   U+FFFD.
//! - `TokenServiceTable` has a `Histograms` field (from `chromium-base`) that
//!   records the UMA histograms of the C++ code. The C++ records them globally.
//! - A token is `Vec<u8>` (`TokenWithBindingInfo::token`), since the decrypted
//!   bytes of a C++ `std::string` need not be UTF-8. The services are `String`.
//! - `TokenServiceTable::get_all_tokens` and `get_all_wrapped_binding_keys`
//!   use the database `query` method of `third_party_api::sql::Database`. A
//!   table without a connection (before `init`) returns a failure.
//! - The `TokenServiceTable` tests use an in-memory model of the database
//!   (`tests::ModelDatabase`). The SQLite engine is not in the tree, so the
//!   model understands only the statements of the `token_service` table that
//!   the port runs, and it has no migrations. Their cipher (`tests::TestCipher`)
//!   is a stand-in that is not cryptography.
//! - The enum `TokenServiceTable::Result` is named `TokenDbResult`, since
//!   `Result` is the standard library type.

pub mod device_statistics_tracker;
pub mod dict;
pub mod print_settings_conversion;
pub mod printing_restrictions;
pub mod token_service_table;
