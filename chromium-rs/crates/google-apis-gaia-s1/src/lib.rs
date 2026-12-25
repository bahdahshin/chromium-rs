// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `google_apis/gaia` and `google_apis/google_api_keys`.
//!
//! C++ files covered:
//!
//! - `google_apis/gaia/gaia_id.h` and `gaia_id.cc` as [`gaia_id`]
//! - `google_apis/gaia/gaia_id_literal.h` as [`gaia_id_literal`]
//! - `google_apis/gaia/gaia_constants.h` as [`gaia_constants`]
//! - `google_apis/gaia/gaia_urls.h` and `gaia_urls.cc` as [`gaia_urls`]
//! - `google_apis/gaia/device_management_error_details.h` and `.cc` as
//!   [`device_management_error_details`]
//! - `google_apis/gaia/google_service_auth_error.h` and `.cc` as
//!   [`google_service_auth_error`]
//! - `google_apis/gaia/core_account_id.h` and `.cc` as [`core_account_id`]
//! - `google_apis/gaia/gaia_auth_util.h` and `.cc` as [`gaia_auth_util`]
//! - `google_apis/google_api_keys.h` and `.cc` as [`google_api_keys`]
//!
//! The crate uses no `unsafe` code and only the standard library, plus the URL
//! crates, the network error crate, `chromium-base` for base64, and
//! `chromium-proto` for the protocol buffers that `gaia_auth_util` reads and
//! writes.
//!
//! ## Not ported
//!
//! - The Android JNI conversions (`FromJniTrait`, `ToJniTrait`, `FromJavaObject`,
//!   `ToJavaObject`, the `Convert*Java*` functions and `DEFINE_JNI`). They are
//!   only compiled for Android.
//! - `google_apis/gaia/android_device_management_error_details.*`, which is only
//!   for Android, and `google_apis/gaia/gaia_auth_test_util.*`, which is not in
//!   this slice.
//!
//! ## Tests not ported
//!
//! - `google_apis/gaia/gaia_urls_unittest.cc` is not ported. Its cases compare
//!   the URLs of a `GaiaUrls` built from the command line configuration. The
//!   cases need the URL parser (`url-parse-s1`), which this crate does not
//!   depend on yet, and a `GaiaUrlEnvironment` that gives that configuration.
//! - `google_apis/google_api_keys_unittest.cc` is not ported. It includes the
//!   official keys of `google_apis/internal/`, which are not in this checkout,
//!   and the build-time `default_api_keys.h`, which is not ported.
//! - `google_apis/gaia/gaia_auth_util_unittest.cc`: the cases of email
//!   canonicalization, domains, robot accounts and token binding classification
//!   are ported with the same inputs and expected values. The cases of the
//!   Gaia origin and host need a URL parser that this crate does not depend on.
//!   Of the protocol buffer cases, only the list of accounts in order and
//!   with incomplete accounts left out, the bad input of the list, the bound
//!   OAuth token, the approved consent result and the multi-login header are
//!   ported. The other protocol buffer cases are not ported yet.
//! - `google_apis/gaia/google_service_auth_error_unittest.cc` is ported in
//!   full, except its Android test.
//!
//! ## Differences from the C++
//!
//! - `google_apis/gaia/gaia_urls.cc`: the process singleton is a thread-local
//!   in this crate, not a process-wide static: see
//!   [`gaia_urls::get_gaia_urls_instance`] and
//!   [`gaia_urls::set_gaia_urls_instance_for_testing`]. The C++ is not
//!   `thread_local`, so a value made on one thread is not seen by another.
//! - `google_apis/google_api_keys.cc`: the process-wide `ApiKeyCache` is a
//!   thread-local [`Box`] of the [`google_api_keys::ApiKeyCache`] trait, which
//!   the caller supplies. The C++ default keys (`default_api_keys.h`) are not
//!   ported, so the caller gives the defaults as a function. The accessors take
//!   a closure, because the cache cannot be borrowed past the thread-local.
//! - `CHECK`s that abort in C++ return `None` where the function returns a
//!   value that can be absent, such as `GoogleServiceAuthError::get_network_error`.
//!   Where the C++ `CHECK` cannot fail because the caller already ensures the
//!   state, the check is omitted, and the function says so. `DCHECK`s are
//!   omitted.
//! - `GoogleServiceAuthError::State` is an enum with the same values as C++,
//!   without `NUM_STATES`. Every `State` value is valid, so `is_valid` always
//!   returns true. `InvalidGaiaCredentialsReason` and
//!   `ScopeLimitedUnrecoverableErrorReason` have no `NUM_REASONS` variant.
//! - The error details that C++ stores in a `std::variant` are a private enum.
//!   `DeviceManagementErrorDetails` is a trait. The C++ `Clone()` is
//!   `clone_box`, and `FromDeviceManagementError` takes a `Box`, so the `CHECK`
//!   on a null pointer cannot fail.
//! - `std::string` is `String`, so the text of the API must be UTF-8. The
//!   functions of `gaia_auth_util` lower-case ASCII only, as the C++ ones do.
//! - Logging (`LOG`, `VLOG`, `DUMP_WILL_BE_NOTREACHED`) is not kept.
//! - `GaiaUrls` reads the command line, the Gaia config file, the feature flags
//!   and the OAuth2 client through [`gaia_urls::GaiaUrlEnvironment`], which the
//!   caller supplies. The URL parser and the `net::AppendQueryParameter`
//!   function are also methods of that trait.
//! - `HasGaiaSchemeHostPort` and `HasGaiaHost` take the `GaiaUrls` they compare
//!   with, where the C++ code reads `GaiaUrls::GetInstance()`.
//! - `GoogleServiceAuthError` implements `Display`, which gives the C++
//!   `ToString()` text.
//! - `GaiaId::ToString()` and `CoreAccountId::ToString()` return `&str`, and are
//!   named `as_str`.

pub mod core_account_id;
pub mod device_management_error_details;
pub mod gaia_auth_util;
pub mod gaia_constants;
pub mod gaia_id;
pub mod gaia_id_literal;
pub mod gaia_urls;
pub mod google_api_keys;
pub mod google_service_auth_error;
