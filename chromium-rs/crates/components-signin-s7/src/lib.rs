// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the sign-in helpers of Chromium's `components/signin`:
//! `public/identity_manager/identity_utils`, `core/browser/account_list_utils`,
//! `public/base/signin_prefs_registry` and `public/base/signin_prefs_accessor`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/signin/public/identity_manager/identity_utils.{h,cc}`: the
//!   [`identity_utils`] module.
//! - `components/signin/core/browser/account_list_utils.{h,cc}`: the
//!   [`account_list_utils`] module.
//! - `components/signin/public/base/signin_prefs_registry.{h,cc}`: the
//!   [`signin_prefs_registry`] module.
//! - `components/signin/public/base/signin_prefs_accessor.{h,cc}`: the
//!   [`signin_prefs_accessor`] module.
//!
//! ## Not ported
//!
//! - The regular expressions of ICU. The calls that the port makes on
//!   `icu::RegexMatcher` are the traits `RegexCompiler` and `RegexMatcher` in
//!   [`identity_utils`]; the caller supplies the engine. This crate has no
//!   engine of its own. Its tests use the test-only engine of
//!   `testing::regex`, which supports the syntax of the test patterns and of
//!   the domain pattern of `IsUsernamePatternValid`, and not all of ICU.
//! - Logging: the `LOG(ERROR)` of an invalid pattern.
//! - The iOS and Android branches of `GetOrderedAccountsForDisplay`, and the
//!   Android-only `kDeviceSignalsPermanentConsentReceived` entry of the
//!   registry table. They are built only for other systems.
//! - `SigninPrefsAccessor::CreatePassKeyForTesting` is ported as
//!   `SigninPrefsRegistry::create_pass_key_for_testing`, which makes the same
//!   token. The `SigninPrefs` and `SigninPrefsInternalsHandler` callers of the
//!   C++ pass key are not ported here. `SigninPrefs` is in
//!   `components-signin-s8`.
//!
//! ## Tests not ported
//!
//! Every C++ `TEST_F` that is built for Linux is ported. The ones left out are
//! compiled only for another system:
//!
//! - `components/signin/public/identity_manager/identity_utils_unittest.cc`:
//!   `IdentityUtilsPrimaryAccountEligibilityFeatureDisabledTest.FeatureDisabled`,
//!   inside `#if BUILDFLAG(IS_ANDROID)`.
//! - `components/signin/core/browser/account_list_utils_unittest.cc`:
//!   `GetOrderedAccountsForDisplayDeviceOrderOnIOS` (iOS only),
//!   `GetOrderedAccountsForDisplayDeviceOrderOnAndroid` (Android only) and
//!   `AccountPreviewOrderedAccountsRestrictSigninToPatternDisabledTest.SkipsUsernamePatternFilteringWhenFeatureDisabledOnAndroid`
//!   (Android only).
//!
//! The ported tests are `identity_utils::tests` (`SignedInStateToString` and
//! `NullLocalState` of `identity_utils_unittest.cc`, and some checks of the
//! pattern calls that are not C++ tests), `identity_utils_tests` (the other
//! tests of that file for Linux) and `account_list_utils_tests` (all tests of
//! `account_list_utils_unittest.cc` for Linux). Each ported test has a comment
//! that names the C++ test it ports, and its inputs and expected values are the
//! C++ ones. Some names are descriptive rather than the C++ names.
//!
//! The fixtures that the C++ tests use are in no slice, so the tests use
//! copies that are compiled for tests only (`testing`):
//!
//! - `IdentityTestEnvironment` and the identity manager: `testing::env` is the
//!   fixture, on `testing::fake`. The fake is the fake internal services of the
//!   identity manager tests of `components-signin-s6`, copied, because that
//!   fake is private to that crate. `ClearPrimaryAccount` removes the primary
//!   account and every refresh token, as the C++ sign-out with
//!   `kRemoveAllAccounts` does.
//! - `TestingPrefServiceSimple` and `TestingPrefServiceSyncable`:
//!   `testing::prefs` is a copy of the in-memory pref store of
//!   `components-prefs-s2`, whose test module is private to that crate.
//! - `TestAccountPreviewDataService`: `testing::preview`.
//!
//! ## Differences from the C++
//!
//! - The regex engine is a parameter of the functions that match a pattern.
//! - `GetOrderedAccountsForDisplay` and `GetSingleAccountForPromos` take
//!   `Option<&IdentityManager<S>>` and `Option<&P>` for the null pointers of
//!   the C++. The overload with a preview service is named
//!   `get_ordered_accounts_for_display_with_preview`.
//! - `base::flat_set<GaiaId>` is `BTreeSet<GaiaId>`.
//! - `SigninPrefsAccessor::GetAccountPrefsDict` and
//!   `GetMultipleAccountsPrefsList` return copies, and a pref that is not a
//!   dictionary or list reads as empty.
//! - `base::PassKey` is a token with a crate-private constructor.
//! - The `static_assert`s of `signin_prefs_registry.cc` are `const` assertions
//!   over the tables, checked when the crate is built.
//! - Usernames, emails and patterns are `&str`. The C++ takes
//!   `std::string_view`, which may hold bytes that are not UTF-8, and
//!   `base::UTF8ToUTF16` and `icu::UnicodeString::fromUTF8` replace those bytes
//!   with U+FFFD. This port cannot receive such bytes.

pub mod account_list_utils;
pub mod identity_utils;
pub mod signin_prefs_accessor;
pub mod signin_prefs_registry;

#[cfg(test)]
mod account_list_utils_tests;
#[cfg(test)]
mod identity_utils_tests;
#[cfg(test)]
mod testing;
