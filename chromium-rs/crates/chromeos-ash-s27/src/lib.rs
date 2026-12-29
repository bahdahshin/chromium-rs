// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/ash/components`: the device
//! policy helpers (`policy/dev_mode`, `policy/device_local_account`,
//! `policy/local_auth_factors`, `policy/weekly_time`) and the scanner types
//! (`scanning/scanner`).
//!
//! The C++ files covered:
//! - `chromeos/ash/components/osauth/impl/auth_hub_vector_lifecycle.{h,cc}`
//! - `chromeos/ash/components/policy/dev_mode/dev_mode_policy_util.{h,cc}`
//! - `chromeos/ash/components/policy/device_local_account/device_local_account_type.{h,cc}`
//! - `chromeos/ash/components/policy/local_auth_factors/local_auth_factors_complexity.{h,cc}`
//! - `chromeos/ash/components/policy/weekly_time/weekly_time_checked.{h,cc}`
//! - `chromeos/ash/components/policy/weekly_time/weekly_time_interval_checked.{h,cc}`
//! - `chromeos/ash/components/policy/weekly_time/checked_util.{h,cc}`
//! - `chromeos/ash/components/scanning/scanner.{h,cc}`
//! - `chromeos/ash/components/platform_keys/platform_keys.{h,cc}`, in
//!   [`platform_keys`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! The lifecycle class has no definition of `OnFactorInitialized`, although its
//! header declares it. The source tree has no body for it, so there is nothing
//! to port.
//!
//! ## Tests not ported
//!
//! None of the C++ unit tests of the covered files is left out. The seven tests
//! of `auth_hub_vector_lifecycle_unittest.cc` are in
//! `auth_hub_vector_lifecycle_tests.rs`, with recording fakes for the engines
//! and the owner.
//!
//! `platform_keys` has no C++ unit test. Its tests in
//! `platform_keys_tests.rs` take their expected values from the C++ source, and
//! they use a fake parser and fake keys.
//!
//! The other C++ unit tests are ported. Some C++ tests that check one class in
//! several cases are one Rust test with the same cases, for example the
//! equality tests of `WeeklyTimeChecked` and `WeeklyTimeIntervalChecked`.
//!
//! ## Differences from the C++
//!
//! - Local time. `base::Time::LocalExplode` and `FromLocalExploded` read the
//!   process time zone, so the functions that need them take a
//!   [`local_time::LocalTimeZone`]. The tests use a Europe/Berlin zone with the
//!   European DST rules, which is what their `TZ` setting gives.
//! - `base::CommandLine::ForCurrentProcess()` is an argument of
//!   `is_device_block_dev_mode_policy_allowed`. `base::SysInfo` is the
//!   [`dev_mode_policy_util::ChromeOsImage`] trait.
//! - `IsValidDeviceLocalAccountType` takes the `FeatureList` of the feature
//!   check, not the global one.
//! - `GetDeviceLocalAccountType` and the other device-local account functions
//!   take the user ID as `&str`. The callers pass e-mail addresses. The
//!   account ID of `GenerateDeviceLocalAccountUserId` is `&[u8]`, and it is hex
//!   encoded.
//! - Passwords and PINs are `&[u8]`, since the C++ takes any bytes. An invalid
//!   UTF-8 password has a length of zero, as in `CountUnicodeCharacters`.
//! - `base::ReadUnicodeCharacter` is written in the crate. A byte that is not
//!   valid UTF-8 is skipped one byte at a time, which differs from ICU for some
//!   truncated sequences.
//! - ICU character classes (`u_isdigit`, `u_islower`, `u_isupper`, `u_isalpha`,
//!   `u_isgraph`, `u_isalnum`) are taken from the Rust `char` methods, because
//!   `std` has no Unicode general category. `u_isdigit` is the category Nd, but
//!   `char::is_numeric` also includes Nl and No, so superscript digits and
//!   Roman numerals count as digits here. `u_islower` and `u_isupper` are the
//!   categories Ll and Lu in ICU, but `char::is_lowercase` and
//!   `char::is_uppercase` are the Lowercase and Uppercase properties. Those also
//!   include some symbols and letter numbers, such as circled letters, which
//!   are symbols in the C++ and letters here. `u_isalpha` is the category L,
//!   but `char::is_alphabetic` also includes letter numbers and some combining
//!   marks, which are symbols in the C++. Unassigned code points are not
//!   excluded from the symbol class.
//! - `base::Value::GetDict()` CHECKs that the value is a dict. Here
//!   `WeeklyTimeIntervalChecked::from_dict` returns `None` instead.
//! - `WeeklyTimeChecked::from_exploded` and `from_time_as_local_time` return
//!   `None` when the day of the week is not 0 to 7. Sunday is 0 or 7 here, as
//!   in the C++. Explode gives only 0 to 6, and the C++ would give an invalid
//!   enum for any other value.
//! - `DUMP_WILL_BE_NOTREACHED` only reports a crash dump in the C++, so it is
//!   not ported. The unknown domain error is returned.
//! - `base::flat_map` and `base::flat_set` are `BTreeMap` and `BTreeSet`.
//!   `ScannerDeviceName` compares by name only, as in the C++.
//! - `base::Time::Exploded` is the `Exploded` type of `chromeos-ash-s12`.
//!   Its `HasValidValues` check is `has_valid_values` in `local_time`.
//! - The auth hub lifecycle owns its engines and runs each engine's callbacks
//!   in the call that reports them, after that call returns. The module
//!   documentation of [`auth_hub_vector_lifecycle`] gives the reasons.
//! - `platform_keys`: BoringSSL and the X.509 parser of `net` are the traits
//!   [`platform_keys::CertificateBackend`] and [`platform_keys::PublicKeyBackend`].
//!   The keys use [`crypto_s1::evp::KeyCodec`], as `crypto::evp` does. The
//!   `NID_X9_62_prime256v1` curve check is a `bool` from the backend.
//! - `platform_keys::IntersectCertificates` compares DER bytes, where the C++
//!   compares SHA-256 fingerprints. Both give the same intersection, except
//!   for a SHA-256 collision. It runs on a new thread and replies through a
//!   [`chromium_base::task::RemotePoster`], not on the thread pool.
//! - `platform_keys`: the `LOG` and `OpenSSLErrStackTracer` calls are not
//!   ported. `base::Value` has no binary type, so the dictionaries use
//!   `chromeos_ash_s21::keystore_service_util::KeystoreDict`.
//! - `platform_keys`: `static_cast<int>` of the key size wraps as the C++ cast
//!   does. `StatusFromKeystoreError` and `KeystoreErrorToString` panic where
//!   the C++ `NOTREACHED` ends the process.

pub mod auth_hub_vector_lifecycle;
#[cfg(test)]
mod auth_hub_vector_lifecycle_tests;
pub mod checked_util;
pub mod dev_mode_policy_util;
pub mod device_local_account_type;
pub mod local_auth_factors_complexity;
pub mod local_time;
pub mod platform_keys;
#[cfg(test)]
mod platform_keys_tests;
pub mod scanner;
pub mod weekly_time_checked;
pub mod weekly_time_interval_checked;
#[cfg(test)]
mod weekly_time_test_support;
