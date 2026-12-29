// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/signin/internal/identity_manager/account_info_util.{h,cc}`: in
//!   [`account_info_util`].
//! - `components/signin/internal/identity_manager/account_tracker_service.{h,cc}`:
//!   in [`account_tracker_service`], partly (see below).
//! - `components/signin/internal/identity_manager/account_fetcher_service.{h,cc}`:
//!   in [`account_fetcher_service`]. Its user info, capabilities and image
//!   requests are traits, since the Gaia request layer is in no slice.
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
//! This crate has not been accepted, because the values in the tests of the
//! account tracker and of four other files have not been compared with the
//! C++.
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
//! - [`account_fetcher_service::AccountFetcherService`] is ported with its
//!   dependencies as traits: the client, the token service, the factory of the
//!   user info and capabilities fetches, and the image fetcher. `Initialize`
//!   is part of `new`. The token service calls the service's
//!   `on_refresh_token_*` methods itself, instead of the C++ observer
//!   registration. The network does not check an access token before a user
//!   info request is pending.
//! - The `fetch` tests of `account_tracker_service/tests/fetch.rs` drive the
//!   tracker with a fake of the fetcher's calls. The C++ `ReturnFetchResults`
//!   also checks that the request is pending. The fake has no requests, so that
//!   check is not made. The `fetcher` tests of `account_tracker_service/tests/fetcher.rs`
//!   use the real service, and their fake requests check that they are pending.
//! - The C++ `FakeImageDecoder` decodes any image data to a 2 by 3 image. The
//!   fake fetcher uses the same image.
//!
//! ## Not ported
//!
//! - The test inputs and values of `account_info_util_unittest.cc`,
//!   `account_switching_promo_prefs_unittest.cc`,
//!   `account_state_fetcher_unittest.cc` and `context_lost_exit_handler_unittest.cc`
//!   have not been compared with the Rust tests yet.
//! - The Gaia requests are not in this crate. The C++ `AccountInfoFetcherGaia`,
//!   `AccountCapabilitiesFetcher` and `ImageFetcherImpl` are in no slice. The
//!   `fetcher` tests answer these requests with fakes, which complete a request
//!   when the test responds to it. The access token step is not modelled.
//!
//! ## Tests not ported
//!
//! The 28 tests of `account_tracker_service_unittest.cc` that check the account
//! fetcher are in `account_tracker_service/tests/fetcher.rs`. They run the real
//! [`account_fetcher_service::AccountFetcherService`] with the fake requests
//! described above, in the order of the C++ file. The 20 tests in
//! `account_tracker_service/tests/fetch.rs` run the tracker with a fake of the
//! fetcher's calls. The other tests are in `account_tracker_service/tests.rs`.
//!
//! The `remove_account_during_*` tests of `account_tracker_service/tests.rs` are
//! ports of single sections of `RemoveAccountDuringAccountUpdates`. The full
//! test, with all six sections, is `remove_account_during_account_updates` in
//! `account_tracker_service/tests/fetch.rs`.

pub mod account_capabilities;
pub mod account_fetcher_service;
pub mod account_info_util;
pub mod account_state_fetcher;
pub mod account_switching_promo_prefs;
pub mod account_tracker_service;
pub mod context_lost_exit_handler;
#[cfg(test)]
mod test_support;
