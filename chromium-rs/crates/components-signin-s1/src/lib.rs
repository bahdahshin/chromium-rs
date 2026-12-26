// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium.
//!
//! Signin, from `components/signin/public/base`, `components/signin/public/identity_manager`
//! and `components/signin/internal/identity_manager`:
//! `consent_level.h`, `account_consistency_method.h`, `binding_key_registration_token_result.h`
//! and `.cc`, `bound_session_oauth_multilogin_delegate.h`, `gaia_id_hash.h` and `.cc`,
//! `oauth_consumer_id.h`, `signin_pref_names.h` and `.cc`, `access_token_info.h`,
//! `account_managed_status_finder_outcome.h`, `accounts_in_cookie_jar_info.h` and `.cc`,
//! `token_binding_info.h` and `.cc`, `load_credentials_state.h`, `diagnostics_provider.h`,
//! `internal/identity_manager/diagnostics_provider_impl.h` and `.cc`,
//! `set_accounts_in_cookie_result.h`, `tribool.h` and `.cc`,
//! `account_capabilities_list.h`, `account_capabilities_constants.h`.
//!
//! Zucchini, from `components/zucchini`: `algorithm.h`, `buffer_view.h`, `typed_value.h`,
//! `image_utils.h` and `.cc`.
//!
//! Safe Browsing, from `components/safe_browsing/core`: `utils/safe_browsing_web_app_utils.h`
//! and `.cc`, `referring_app_info/referring_app_info.h` and `.cc`,
//! `client_side_detection/credit_card_form_event.h` and `.cc`,
//! `safe_browsing_token_fetcher.h`, `common/client_side_detection_enums.h`,
//! `common/safebrowsing_switches.h` and `.cc`, `common/threat_enums.h`.
//!
//! ## State
//!
//! This crate has not been accepted, because four C++ tests of the diagnostics
//! provider are not ported.
//!
//! ## Not ported
//!
//! - Code that is compiled only for Android, iOS, Apple, Windows or Fuchsia. This covers the
//!   preference names and account capabilities that only those systems use, and
//!   `FromReferringAppInfo` in `credit_card_form_event`, which is `other-system Android`
//!   in `PORTED.tsv`.
//! - The SHA-256 implementation of `GaiaIdHash::from_gaia_id`. It is passed in as
//!   `crypto_s1::primitives::Primitives`, since the crate takes the primitives as a trait.
//! - `BoundSessionOAuthMultiLoginDelegate` is generic over the result type, since the
//!   result type is not in this crate.
//! - `LOG` calls. `IsImageSizeValid` does not write its `LOG(ERROR)` line when the size is too
//!   large. Its `label` argument is accepted and not used. The result is the same as in C++.
//!
//! ## Tests not ported
//!
//! - `DiagnosticsProviderTest.Basic`, `GetDetailedStateOfLoadingOfRefreshTokens`,
//!   `GetDelayBeforeMakingAccessTokenRequests` and `GetDelayBeforeMakingCookieRequests`
//!   (4 tests in `diagnostics_provider_unittest.cc`). Each test gets the provider with
//!   `IdentityManager::GetDiagnosticsProvider()` in `IdentityTestEnvironment`, and uses
//!   `MakeAccountAvailable`, `UpdatePersistentErrorOfRefreshTokenForAccount` and
//!   `SimulateGaiaLogOutFailure`. No crate has `IdentityManager` or
//!   `IdentityTestEnvironment`, so the tests cannot run yet. The logic they check is
//!   ported in `diagnostics_provider_impl.rs`, with the two services as traits. Its
//!   `#[cfg(test)]` tests use fake services and check the same behaviour. They are not
//!   the C++ tests. This is a blocker: the crate cannot be accepted until the identity
//!   manager and its test environment are ported, and these four tests run against them.
//! - `ReferringAppTest.FromReferrinugAppInfo` in `credit_card_form_event_unittest.cc`. It is
//!   compiled only for Android, like `FromReferringAppInfo`.
//! - The `static_cast<int>(ValueA(42))` line of `TypedIdTest.Value` in `typed_value_unittest.cc`.
//!   It uses the explicit conversion to `T`, which `TypedValue` does not have (see below). The
//!   `value()` line of the same test is ported.
//!
//! ## Differences from the C++
//!
//! - Histograms are passed in as `chromium_base::metrics::Histograms`, instead of the global
//!   `UMA` functions.
//! - Strings that may hold bytes that are not UTF-8 are `Vec<u8>`. This applies to the name
//!   returned by `cast_executable_type_to_string`.
//! - Pointers are indices or slices. `BufferViewBase` is `ConstBufferView` and
//!   `MutableBufferView`, and `seek` takes an offset.
//! - `read<T>` and `write<T>` are only for the integer types `u8`, `u16`, `u32` and `u64`
//!   (the `Pod` trait). The C++ templates accept any trivially copyable type.
//! - Integer templates over `T` are functions over the `BitInt` trait. The bit operations
//!   behave as in C++ for every width.
//! - `TypedValue` has no `explicit operator T()`. This is a limit of Rust, not a choice: a
//!   generic `impl<T> From<TypedValue<..>> for T` is rejected by the orphan and coherence
//!   rules, since it overlaps with `impl<T> From<T> for T`. The value is read with `value()`.
//! - The `static_assert` in `TypedIdTest.StrongType` that the two tags do not convert
//!   is not a runtime check. In Rust the two tagged types have no conversion, which
//!   the compiler checks. The test only checks that the two tags are different types.
//! - The default and copy constructors and the destructors of the C++ classes are the
//!   Rust defaults (`Default`, `Clone`, `Drop`). Move-only classes are not `Clone`.
//! - `GetSafeBrowsingWebAppKey` returns `None` when a part of the key is not valid UTF-8. A
//!   canonical URL spec is ASCII, so this does not happen for a valid GURL.
//! - `AccountCapabilities` constants: the Rust constants are named by the Java label of
//!   `ACCOUNT_CAPABILITY`, not by the C++ name (`kCanFetchFamilyMemberInfoCapabilityName`).
//!   `ACCOUNT_CAPABILITY_LIST` has the C++ name, the Java label and the value of each entry.
//!   Three constants differ from their Java label: `CAN_USE_CHROME_OS_GENERATIVE_AI`,
//!   `CAN_USE_DEV_TOOLS_GENERATIVE_AI_FEATURES_CAPABILITY_NAME` and
//!   `SUPPORTS_WALLET_PRIVATE_PASSES_IN_AUTOFILL_CAPABILITY_NAME`. The names were kept.
//! - `OAuthConsumerId` has variants for the entries that the C++ enum removed as deprecated
//!   (3, 11, 12, 51, 58, 60, 79 and 91). They keep their values, so that the values are not
//!   reused. They are documented in `oauth_consumer_id.rs`.
//! - `BindingKeyRegistrationTokenResult::registration_token` is a `String`, while the C++
//!   field is a `std::string`, which may hold any bytes. A Rust `String` must be valid
//!   UTF-8, so a token with bytes that are not UTF-8 cannot be stored in this type. The
//!   field type is kept, because a `Vec<u8>` would change the public signature. Callers
//!   that get such a token from the C++ side cannot pass it through this crate.

pub mod access_token_info;
pub mod account_capabilities_constants;
pub mod account_capabilities_list;
pub mod account_consistency_method;
pub mod account_managed_status_finder_outcome;
pub mod accounts_in_cookie_jar_info;
pub mod algorithm;
pub mod binding_key_registration_token_result;
pub mod bound_session_oauth_multilogin_delegate;
pub mod buffer_view;
pub mod client_side_detection_enums;
pub mod consent_level;
pub mod credit_card_form_event;
pub mod diagnostics_provider;
pub mod diagnostics_provider_impl;
pub mod gaia_id_hash;
pub mod image_utils;
pub mod load_credentials_state;
pub mod oauth_consumer_id;
pub mod referring_app_info;
pub mod safe_browsing_token_fetcher;
pub mod safe_browsing_web_app_utils;
pub mod safebrowsing_switches;
pub mod set_accounts_in_cookie_result;
pub mod signin_pref_names;
pub mod threat_enums;
pub mod token_binding_info;
pub mod tribool;
pub mod typed_value;
