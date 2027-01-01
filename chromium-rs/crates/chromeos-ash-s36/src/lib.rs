// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these files of Chromium:
//!
//! * `chromeos/ash/components/phonehub/recent_apps_interaction_handler.{h,cc}`
//!   in [`recent_apps_interaction_handler`].
//! * `chromeos/ash/components/settings/cros_settings_names.h` in
//!   [`cros_settings_names`].
//! * `chromeos/ash/components/settings/cros_settings_provider.{h,cc}` in
//!   [`cros_settings_provider`].
//! * `chromeos/ash/components/settings/system_settings_provider.{h,cc}` in
//!   [`system_settings_provider`].
//! * `chromeos/ash/components/settings/cros_settings.{h,cc}` in
//!   [`cros_settings`].
//! * `chromeos/ash/experiences/arc/arc_features.{h,cc}` in [`arc_features`].
//! * `chromeos/ash/services/device_sync/cryptauth_device_sync_result.{h,cc}` in
//!   [`cryptauth_device_sync_result`].
//! * `chromeos/ash/services/device_sync/cryptauth_ecies_encryptor.{h,cc}` in
//!   [`cryptauth_ecies_encryptor`].
//! * `chromeos/ash/services/device_sync/cryptauth_enrollment_result.{h,cc}` in
//!   [`cryptauth_enrollment_result`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! * `CrosSettings::Get()`, the process singleton. The owner keeps the
//!   `CrosSettings` instance, and [`cros_settings::CrosSettings::is_initialized`]
//!   reports whether one exists on the thread.
//! * `kGmsCoreLowMemoryKillerProtection` in `arc_features.h`. It is declared in
//!   the header, and its definition is in no file of the source tree that was
//!   given.
//! * The `namespace chromeos` using-declarations at the end of
//!   `cros_settings_names.h`. They name the same constants again in another
//!   namespace, and Rust has one namespace for them.
//!
//! ## Tests not ported
//!
//! The slice has no unit test files. The tests of this crate were written from
//! the C++ code. Three unit test files of the Chromium tree sit next to files
//! of the slice, and they are not ported, for these reasons:
//!
//! * `chromeos/ash/components/phonehub/recent_apps_interaction_handler_impl_unittest.cc`
//!   tests `RecentAppsInteractionHandlerImpl`. Its implementation file,
//!   `recent_apps_interaction_handler_impl.cc`, is in no slice.
//! * `chromeos/ash/services/device_sync/cryptauth_ecies_encryptor_impl_unittest.cc`
//!   tests `CryptAuthEciesEncryptorImpl`. Its implementation file,
//!   `cryptauth_ecies_encryptor_impl.cc`, is in no slice, and its cases check
//!   the SecureMessage operation of that class.
//! * `chromeos/ash/experiences/arc/arc_features_parser_unittest.cc` tests
//!   `arc_features_parser`, whose files are in no slice.
//!
//! ## Differences from the C++
//!
//! * The C++ abstract classes `CrosSettingsProvider` and
//!   `RecentAppsInteractionHandler` are traits. Their state is a base struct
//!   that each implementation holds.
//! * The `cryptauthv2::ClientDirective` message is not in `chromium-proto`. The
//!   result classes and the ECIES encryptor take the directive as a type
//!   parameter. Directive equality uses `PartialEq`, which C++ replaces with
//!   comparing the serialized bytes.
//! * `CrosSettings` gets the process command line in `new`, because
//!   chromium-base has no process-wide command line. `PrepareTrustedValues`
//!   takes `&mut self`, because the providers are mutable.
//! * `SystemSettingsProvider` does not register with the `TimezoneSettings`
//!   singleton. The owner calls `timezone_changed` when the time zone changes.
//! * The ECIES encryptor's hooks are the trait `EciesBackend`. The backend
//!   reports through an `AttemptFinisher`, which is a clonable handle.
//! * Payloads, keys and directives of the ECIES encryptor are bytes
//!   (`Vec<u8>`), as the C++ strings hold binary data. The `UTF16` time zone
//!   IDs become strings with U+FFFD for unpaired surrogates, as
//!   `base::UTF16ToUTF8` does.

pub mod arc_features;
pub mod cros_settings;
pub mod cros_settings_names;
pub mod cros_settings_provider;
pub mod cryptauth_device_sync_result;
pub mod cryptauth_ecies_encryptor;
pub mod cryptauth_enrollment_result;
pub mod recent_apps_interaction_handler;
pub mod system_settings_provider;
