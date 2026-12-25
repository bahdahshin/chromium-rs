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
//! crates and the network error crate that it depends on.
//!
//! ## Not ported
//!
//! - `google_apis/gaia/gaia_auth_util.cc`: `ParseBinaryListAccountsData`,
//!   `ParseOAuth2MintTokenConsentResult`, `CreateBoundOAuthToken` and
//!   `CreateMultiOAuthHeader`. They use the protocol buffers
//!   `list_accounts_response.proto`, `oauth2_mint_token_consent_result.proto`,
//!   `bound_oauth_token.proto` and `MultiOAuthHeader`, which are not in
//!   `chromium-proto`. They also use the base64 and base64url codecs of `base`,
//!   of which only the strict standard one is in `chromium-base`.
//! - `google_apis/gaia/gaia_urls.cc`: `GaiaUrls::GetInstance()` and
//!   `GaiaUrls::SetInstanceForTesting()`. The process singleton cannot be a
//!   static, because `url::Origin` holds a `Cell` and is not `Sync`. The caller
//!   creates a [`gaia_urls::GaiaUrls`] with `GaiaUrls::new` and passes it on.
//! - `google_apis/google_api_keys.cc`: the process-wide `ApiKeyCache` and its
//!   accessors `GetApiKeyCacheInstance`, `CreateLeakyApiKeyCacheInstance` and
//!   `InitializeApiKeyCacheInstance`, and `SetScopedApiKeyCacheForTesting`. The
//!   cache class and the build-time default keys are in `api_key_cache.h` and
//!   `default_api_keys.h`, which are not ported. The caller supplies the cache as
//!   an [`google_api_keys::ApiKeyCache`].
//! - The Android JNI conversions (`FromJniTrait`, `ToJniTrait`, `FromJavaObject`,
//!   `ToJavaObject`, the `Convert*Java*` functions and `DEFINE_JNI`). They are
//!   only compiled for Android.
//! - `google_apis/gaia/android_device_management_error_details.*`, which is only
//!   for Android, and `google_apis/gaia/gaia_auth_test_util.*`, which is not in
//!   this slice.
//!
//! ## Tests not ported
//!
//! - `google_apis/gaia/gaia_urls_unittest.cc` and
//!   `google_apis/google_api_keys_unittest.cc` are not ported. Their cases parse
//!   URLs with the URL parser, or set up the process-wide API key cache, and
//!   neither is available to these tests.
//! - `google_apis/gaia/gaia_auth_util_unittest.cc`: the cases of email
//!   canonicalization, domains, robot accounts and token binding classification
//!   are ported with the same inputs and expected values. The cases of the
//!   Gaia origin and host need a URL parser. The cases of the protocol buffer
//!   parsers and encoders wait for the missing protocol buffers.
//! - `google_apis/gaia/google_service_auth_error_unittest.cc` is ported in
//!   full, except its Android test.
//!
//! ## Differences from the C++
//!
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
