// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the password manager core in Chromium's
//! `components/password_manager/core/`: the browser and common parts of the
//! slice `components-password-manager-s1`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `browser/features/password_features.h` and `.cc` as
//!   [`browser::features::password_features`]
//! - `browser/password_manager_switches.h` and `.cc` as
//!   [`browser::password_manager_switches`]
//! - `browser/password_manager_constants.h` and `.cc` as
//!   [`browser::password_manager_constants`]
//! - `browser/leak_detection/leak_detection_check_factory.h` as
//!   [`browser::leak_detection::leak_detection_check_factory`]
//! - `browser/password_change/password_change_service_interface.h` and `.cc` as
//!   [`browser::password_change::password_change_service_interface`]
//! - `browser/password_cross_domain_confirmation_popup_controller.h` as
//!   [`browser::password_cross_domain_confirmation_popup_controller`]
//! - `browser/password_form_cache.h` and `.cc` as
//!   [`browser::password_form_cache`]
//! - `browser/password_store/actionable_error.h` as
//!   [`browser::password_store::actionable_error`]
//! - `browser/password_store/interactions_stats.h` as
//!   [`browser::password_store::interactions_stats`]
//! - `browser/password_store/password_store_backend_error.h` and `.cc` as
//!   [`browser::password_store::password_store_backend_error`]
//! - `browser/password_string.h` and `.cc` as [`browser::password_string`]
//! - `common/password_manager_constants.h` as
//!   [`common::password_manager_constants`]
//! - `common/password_manager_features.h` and `.cc` as
//!   [`common::password_manager_features`]
//! - `common/password_manager_pref_names.h` as
//!   [`common::password_manager_pref_names`]
//!
//! The unit test `browser/password_string_unittest.cc` is ported in
//! [`browser::password_string`].
//!
//! ## Not ported
//!
//! - Code and names that are defined only for Android, iOS, Windows or Apple
//!   systems: the Android features and their parameters, the Windows feature
//!   `kDeviceAuthenticatorWinCancel`, the Android field
//!   `PasswordStoreBackendError::android_backend_api_error`, the Android and
//!   iOS-only preference and file names, and `kKeychainMigrationStatus`,
//!   `kOsPasswordBlank`, `kOsPasswordLastChanged` and `kIsBiometricAvailable`.
//!   Those names are left out of the Linux and ChromeOS build.
//! - The classes that the interfaces refer to and that have no crate yet:
//!   `PasswordManagerDriver`, `PasswordForm`, `PasswordFormManager`,
//!   `LeakDetectionCheck`, `BulkLeakCheck`, `BulkLeakCheckDelegateInterface`,
//!   `signin::IdentityManager`, `LeakedPasswordDetails`,
//!   `LogInWithChangedPasswordOutcome` and `PasswordChangeCredentialsProvider`.
//!   The traits take them as associated types, which the caller supplies.
//! - `base::CheckedObserver`, which C++ uses as the base of
//!   `PasswordFormManagerObserver`. The observer is an ordinary trait here.
//! - The C++ `DCHECK`s and `LOG`s, and tracing.
//!
//! ## Tests not ported
//!
//! None. Every `TEST_P` of `password_string_unittest.cc` is ported. The C++
//! test runs each case with the feature off and on. Each Rust test runs its
//! body for both states, through `for_each_feature_state`.
//!
//! ## Differences from the C++
//!
//! - Feature state is passed in as a [`chromium_base::feature::FeatureList`].
//!   C++ reads the process-wide list. [`browser::password_string::PasswordString::new`]
//!   uses the default list, where `kUseProcessBoundPasswordString` is off.
//! - Feature values are those of Linux. ChromeOS differs from Linux in one
//!   default: `kClearUndecryptablePasswordsOnSync` is on for Linux and off for
//!   ChromeOS in the C++ conditions. This port keeps the Linux value. Other
//!   ChromeOS-only definitions are the same as Linux.
//! - `kPasskeyUnlockPromo` is `BASE_RUNTIME_MUTABLE_FEATURE` in C++. Its
//!   mutability is not modelled.
//! - `std::u16string` is `Vec<u16>`, so a password keeps its code units even
//!   when they are not valid UTF-16. Most `char16_t` string constants are
//!   `&str`, which hold the same characters, since each one is valid UTF-16
//!   text. The preview mask and the replacement character are `u16` values.
//! - `PasswordString` keeps the units in one of two backings, plain or process
//!   bound, as the C++ `std::variant` does. A Rust move does not clear the
//!   source. Where the C++ move constructor leaves the source empty, a caller
//!   uses `std::mem::take`, which leaves an empty `PasswordString` behind, and
//!   a test that moves onto itself is a move out and back. The plain `Vec` of
//!   the caller is moved into the value and is not zeroed. Only the
//!   process-bound copy of the caller's units is zeroed, after it has been
//!   encrypted.
//! - `Debug` of `PasswordString` does not print the password.
//! - `PasswordStoreBackendError` derives its copy and move operations, and the
//!   Linux build has only the error type field.
//! - `GetChangePasswordUrlOverrides()` takes the command line as an argument,
//!   where C++ reads `base::CommandLine::ForCurrentProcess()`.
//! - The `password_manager_switches` and `password_manager_constants` names are
//!   the C++ identifiers in `SCREAMING_SNAKE_CASE`, without the `k` prefix.
//! - `ActionableError`, `PasswordStoreBackendErrorType` and the cross-domain
//!   confirmation enum keep their numeric values. Deprecated values are not
//!   defined.

pub mod browser;
pub mod common;
