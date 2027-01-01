// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/device_event_log`, `components/webauthn/core`,
//! `components/fcm`, `components/multistep_filter/core` and
//! `components/sync_device_info`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/device_event_log/device_event_log_impl.h` and `.cc`: the
//!   [`device_event_log_impl`] module. `DeviceEventLogImpl` implements the
//!   `DeviceEventLogBackend` trait of `components-lens-s1`, which the global
//!   log functions call.
//! - `components/sync_device_info/device_info_proto_enum_util.h` and `.cc`:
//!   [`device_info_proto_enum_util`], the conversions between the `DeviceInfo`
//!   enums and the sync proto enums, with its 8 tests.
//! - `components/webauthn/core/browser/webauthn_request_outcome_enums.h`:
//!   [`webauthn_request_outcome_enums`].
//! - `components/webauthn/core/browser/client_data_json.h` and `.cc`:
//!   [`client_data_json`].
//! - `components/webauthn/core/browser/webauthn_metrics_util.h` and `.cc`:
//!   [`webauthn_metrics_util`].
//! - `components/fcm/crypto/fcm_decryption_result.h` and `.cc`:
//!   [`fcm_decryption_result`].
//! - `components/fcm/engine/chrome_build_info.h` and `.cc`:
//!   [`chrome_build_info`], with its 2 tests.
//! - `components/fcm/fcm_activity.h` and `.cc`: [`fcm_activity`].
//! - `components/multistep_filter/core/data_models/filter_suggestion_candidate.h`
//!   and `.cc`: [`filter_suggestion_candidate`].
//! - `components/multistep_filter/core/features.h` and `.cc`:
//!   [`multistep_filter_features`].
//! - `components/multistep_filter/core/logging/log_entry.h` and `.cc`:
//!   [`multistep_filter_log_entry`], with two of its three tests. The third
//!   is left out, see below.
//!
//! ## Not ported
//!
//! - `base::Uuid` (`base/uuid.h`) is in no crate. [`filter_suggestion_candidate::Uuid`]
//!   keeps only the lowercase text. Parsing and validation are not ported.
//! - `google_apis/gcm/protocol/android_checkin.proto` is not generated in
//!   `chromium-proto`. [`chrome_build_info::ChromeBuildProto`] is the trait
//!   with the three setters that `ToCheckinProtoVersion` calls.
//! - `base/version_info/channel.h`: INDEX.tsv lists no crate for it. The enum
//!   is [`chrome_build_info::VersionInfoChannel`], with the C++ values.
//! - `GetPlatform()`: the Windows, Apple, iOS and Android branches are not
//!   compiled in this port. The Linux and ChromeOS branches are in
//!   [`chrome_build_info::get_platform`].
//!
//! ## Tests not ported
//!
//! - `device_event_log_impl_unittest.cc`: all 11 tests are ported.
//! - `log_entry_unittest.cc`, `InvalidEventTypeDCHECKs`: the test builds an
//!   entry with a value that is not in `LogEventType` and expects a DCHECK
//!   death. A Rust enum cannot hold such a value in safe code, so the case has
//!   no counterpart. The other two tests are ported.
//! - `device_info_proto_enum_util_unittest.cc` (8 tests) and
//!   `chrome_build_info_unittest.cc` (2 tests) are ported in full.
//! - The C++ code has no unit test file of its own for `client_data_json`,
//!   `webauthn_metrics_util`, `webauthn_request_outcome_enums`,
//!   `fcm_decryption_result`, `fcm_activity`, `filter_suggestion_candidate` and
//!   `features`. The tests of these modules are written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - `device_event_log_impl`:
//!   - The local time zone is UTC. The port has no time zone database, so the
//!     `LocalExplode` and `TimeFormatUnix` results are those of UTC.
//!   - `DeviceEventLogImpl` is not `Send`, and the global log calls it only from
//!     its own thread. The C++ `AddEntry` posts to its task runner when it is
//!     called from another thread, so that branch is not in the port. The task
//!     runner parameter of the constructor is not taken either.
//!   - The clock is a parameter (`Rc<dyn Clock>`), so that tests can set the
//!     time. `DeviceEventLogImpl::new` reads the system clock.
//!   - VLOG(1) is off unless [`device_event_log_impl::set_vlog_on_for_test`] is
//!     called. `LOG(ERROR)` and VLOG output go to standard error.
//!   - An unknown name in the `types` argument of `GetAsString` is ignored. A
//!     type that has no name (`LOG_TYPE_UNKNOWN`) is written with an empty name
//!     in the text and JSON output.
//!   - The event and the file name are `&str`. A C++ `std::string` may hold
//!     bytes that are not UTF-8, which the port cannot receive.
//!   - `Clear()` with an end before the begin removes nothing.
//!   - `RemoveEntry()` checks its precondition with `debug_assert!`, as the C++
//!     code checks it with `DCHECK`. In a release build it removes nothing from
//!     an empty list.
//! - `device_info_proto_enum_util`: a proto value that is not one of the named
//!   values gives a fixed value, which the doc comment of each function names.
//!   A `SyncEnums_DeviceType` or `SyncEnums_OsType` that is not named gives
//!   `Unset` or `Unknown`. `SharingFeature` gives `Unknown`, as the C++ default
//!   branch does.
//! - `webauthn_metrics_util`: the functions take the
//!   [`chromium_base::metrics::Histograms`] stand-in as their first argument,
//!   and record the values that the C++ records. The Conditional UI passkey
//!   count is capped at 10: the C++ exact linear histogram with exclusive
//!   maximum 10 puts 10 and more into its overflow bucket, whose value is 10.
//! - `client_data_json`: `ToJSONString` takes and returns bytes. The input is
//!   checked with `std::str::from_utf8`, as `ReadUnicodeCharacter` checks each
//!   character, so noncharacters are accepted. `BuildClientDataJson` returns the
//!   bytes. Its extra key is drawn from a [`chromium_base::token::SystemRandom`]
//!   in `build_client_data_json`, and from the `Random` of the caller in
//!   `build_client_data_json_with_random`.
//! - `std::u16string` values are `Vec<u16>`. `base::UTF16ToUTF8` is
//!   `String::from_utf16_lossy`, which writes U+FFFD for an unpaired surrogate.
//! - `chrome_build_info`: the build flag `BUILDFLAG(IS_CHROMEOS)` is the
//!   parameter of `get_platform`, and the constant `BUILD_IS_CHROMEOS` is false,
//!   as this port is a Linux build. `GetVersion` is the trait method
//!   `BaseVersionInfo::version_number`, and `GetChromeBuildInfo` takes that
//!   trait as its first argument.
//! - `fcm_activity`: the C++ derived structs hold their `Activity` in the `base`
//!   field. The default time of an `Activity` is the system clock.
//! - `fcm_decryption_result`: `ENUM_SIZE` is a constant, not a variant of the
//!   enum.
//! - `multistep_filter_log_entry`: `LogEntry::new` reads the system clock, as
//!   the C++ default initializer does. `Clone()` is `LogEntry::clone_entry`.
//! - `multistep_filter_features`: a four-argument `BASE_FEATURE_PARAM` takes the
//!   name of the variable without its `k` as the parameter name.

pub mod device_event_log_impl;

pub mod chrome_build_info;
pub mod client_data_json;
pub mod device_info_proto_enum_util;
pub mod fcm_activity;
pub mod fcm_decryption_result;
pub mod filter_suggestion_candidate;
pub mod multistep_filter_features;
pub mod multistep_filter_log_entry;
pub mod webauthn_metrics_util;
pub mod webauthn_request_outcome_enums;
