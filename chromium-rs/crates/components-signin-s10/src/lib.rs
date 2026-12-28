// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/signin/internal/identity_manager/account_info_util.{h,cc}`: in
//!   [`account_info_util`].
//! - `components/signin/internal/identity_manager/account_tracker_service.{h,cc}`:
//!   in [`account_tracker_service`], partly (see below).
//! - `components/signin/public/browser/account_switching_promo_prefs.{h,cc}`: in
//!   [`account_switching_promo_prefs`].
//! - `components/signin/public/identity_manager/account_state_fetcher.{h,cc}`: in
//!   [`account_state_fetcher`].
//! - `gpu/command_buffer/service/context_lost_exit_handler.{h,cc}`: in
//!   [`context_lost_exit_handler`].
//!
//! The `AccountCapabilities` that the C++ names is [`account_capabilities::AccountCapabilities`],
//! a newtype over the type of `components-url-formatter-s2`. It implements the
//! `AccountCapabilitiesApi` trait of `components-signin-s5`, which `AccountInfo`
//! needs.
//!
//! ## State
//!
//! This crate has not been accepted, because 48 C++ tests of the account
//! tracker are not ported.
//!
//! ## Differences from the C++
//!
//! - The C++ reads the global `base::FeatureList`. The functions take the
//!   [`chromium_base::feature::FeatureList`] instead.
//! - `AccountCapabilitiesFromServerResponse` returns `None` when an entry of the
//!   list is not a dictionary. In C++ that is a `CHECK` failure.
//! - `ParseTribool` does not log the unexpected value (`DVLOG`).
//! - `DeserializeAccountInfo` is split in two: [`account_info_util::deserialize_account_info`]
//!   is the Linux side and [`account_info_util::deserialize_account_info_for_chromeos`]
//!   is the ChromeOS side. The C++ chooses with `BUILDFLAG(IS_CHROMEOS)`.
//! - The access point of the serialized form is always read and written, as in
//!   the Linux build, where `ENABLE_DICE_SUPPORT` is on.
//! - `AccountTrackerService` is shared as an `Rc`, and all of its methods take
//!   `&self`. Its state is in `RefCell`s, and no borrow is held while a callback
//!   runs, so a callback may call back into the tracker. The C++ is single
//!   threaded in the same way.
//! - The ChromeOS and the other-platform behaviour of the tracker are both
//!   ported. The C++ chooses with `BUILDFLAG(IS_CHROMEOS)`; the Rust chooses
//!   with [`account_tracker_service::TrackerEnvironment::is_chromeos`]. The
//!   features are read once, when the tracker is created.
//! - The disk reads and writes of account images are synchronous. The C++ posts
//!   them to a task runner. The replies of the tracker, which the C++ posts back
//!   to the caller, are posted to the [`chromium_base::task::TaskQueue`] given
//!   in [`account_tracker_service::TrackerEnvironment`].
//! - The migration state, when the pref holds an unknown value, is
//!   `NotStarted`. The C++ keeps the raw integer, and its
//!   `PickAccountIdForAccount` has no case for such a value.
//! - `AccountSwitchingPromoPrefs` takes the current time as a
//!   [`chromium_base::time::Clock`], and records its histogram on a
//!   [`chromium_base::metrics::Histograms`]. The C++ uses the global clock and
//!   the global histogram functions.
//! - `AccountStateFetcher::new` returns an `Rc`, because the fetcher registers
//!   itself as an identity manager observer. The 3-second timeout is a delayed
//!   task on a `TaskQueue`, and the test-only delay setter is not ported. Use
//!   `enforce_timeout_reached_for_testing` instead.
//!
//! ## Not ported
//!
//! - `account_tracker_service_unittest.cc`: 48 of its 67 tests are not ported
//!   yet. They run the account fetcher: `AccountFetcherService`, its capability
//!   fetcher and the factory of the fakes, the network through a URL loader
//!   fake, and `FakeProfileOAuth2TokenService`. `AccountFetcherService` is in no
//!   crate, so the port of it is still missing work. The tests not ported are:
//!   TokenAvailable, TokenAvailable_Revoked, TokenAvailable_UserInfo_ImageSuccess,
//!   TokenAvailable_UserInfo_ImageFailure,
//!   TokenAvailable_UserInfo_Revoked, TokenAvailable_UserInfoFailed,
//!   TokenAvailable_AccountCapabilities* (8), ForceRefreshUserInfo_* (4),
//!   TokenAvailableTwice_UserInfoOnce, TokenAlreadyExists,
//!   TwoTokenAvailable_TwoUserInfo, TwoTokenAvailable_OneUserInfo,
//!   AccountSeeded_TokenAvailable_UserInfoSuccess, RefreshAccount_FetchImageSuccess,
//!   GetAccounts, GetAccountInfo_TokenAvailable, GetAccountInfo_TokenAvailable_GaiaIdEnforcementDisabled,
//!   GetAccountInfo_TokenAvailable_UserInfo, GetAccountInfo_TokenAvailable_EnableNetwork,
//!   FindAccountInfoByGaiaId, FindAccountInfoByEmail, Persistence,
//!   Persistence_LoadAccountImagesFromDiskFails, UpgradeToFullAccountInfo,
//!   TimerRefresh, FetchAccountCapabilitiesOnRestart (2), ChildAccountBasic,
//!   ChildAccountWithSecondaryEdu, UnsupervisedAccountUpdatedAndRevoked,
//!   ChildAccountUpdatedAndRevoked, ChildAccountUpdatedTwiceThenRevoked,
//!   ChildAccountGraduation, RemoveAccountBeforeImageFetchDone,
//!   RemoveAccountBeforeCapabilitiesFetched, AdvancedProtectionAccountBasic and
//!   RemoveAccountDuringAccountUpdates.
//! - `SimulateSuccessfulFetchOfAccountInfo` and `SimulateAccountImageFetch`, the
//!   friend helpers of the header. They are defined in `identity_test_utils.cc`,
//!   which no slice has.
//! - `account_state_fetcher_unittest.cc`: all four tests are ported, in
//!   `account_state_fetcher::tests`, and the identity manager runs on fake
//!   services there.
//!
//! ## Tests not ported
//!
//! None of the tests of `account_info_util_unittest.cc`,
//! `account_switching_promo_prefs_unittest.cc` and
//! `context_lost_exit_handler_unittest.cc` are left out. Of the 67 tests of
//! `account_tracker_service_unittest.cc`, 19 are ported. The 48 listed under
//! "Not ported" are not. The `remove_account_during_*` tests in
//! `account_tracker_service/tests.rs` are not ports of C++ test names: they check
//! the tracker's callbacks when an account is removed inside a callback. The C++
//! test `RemoveAccountDuringAccountUpdates` is still in the list above.

pub mod account_capabilities;
pub mod account_info_util;
pub mod account_state_fetcher;
pub mod account_switching_promo_prefs;
pub mod account_tracker_service;
pub mod context_lost_exit_handler;
#[cfg(test)]
mod test_support;
