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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Differences from the C++
//!
//! - The C++ reads the global `base::FeatureList`. The functions take the
//!   [`chromium_base::feature::FeatureList`] instead.
//! - `AccountCapabilitiesFromServerResponse` returns `None` when an entry of the
//!   list is not a dictionary, and the whole response is rejected.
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
//!   `NotStarted`.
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
//! - In `fetch.rs` the token service and the fetcher's completions are direct
//!   calls on the tracker. `simulate_token_available` and
//!   `simulate_token_revoked` call `start_tracking_account` and
//!   `stop_tracking_account`. The capability helpers call
//!   `set_account_capabilities` without a completed fetch, and
//!   `return_account_image_fetch_failure` does nothing, since a failed image
//!   fetch changes nothing in the tracker. The fetch path itself is run by the
//!   `fetcher` tests.
//! - `signin::SimulateSuccessfulFetchOfAccountInfo` and
//!   `signin::SimulateAccountImageFetch` are friends of the C++ tracker, and are
//!   defined in `identity_test_utils.cc`, which no crate ports. They are ported
//!   as [`account_tracker_service::simulate_successful_fetch_of_account_info`]
//!   and [`account_tracker_service::simulate_account_image_fetch`], which take the
//!   tracker instead of the identity manager. No test of this crate calls them.
//!
//! ## Not ported
//!
//! - The Gaia requests are not in this crate. The C++ `AccountInfoFetcherGaia`,
//!   `AccountCapabilitiesFetcher` and `ImageFetcherImpl` are in no slice. The
//!   `fetcher` tests answer these requests with fakes, which complete a request
//!   when the test responds to it. The access token step is not modelled.
//!
//! ## Tests not ported
//!
//! None of the C++ `TEST`s is left out. Every test name of the five test files is
//! ported:
//!
//! - `account_tracker_service_unittest.cc`: all 67 tests. 28 of them are in
//!   `account_tracker_service/tests/fetcher.rs`, which runs the real
//!   [`account_fetcher_service::AccountFetcherService`] with the fake requests
//!   described above. 20 are in `account_tracker_service/tests/fetch.rs`, which
//!   runs the tracker with a fake of the fetcher's calls. The other 19 are in
//!   `account_tracker_service/tests.rs`. The four `remove_account_during_*`
//!   tests of `tests.rs` are four of the six sections of
//!   `RemoveAccountDuringAccountUpdates`. The full test, with all six sections,
//!   is `remove_account_during_account_updates` in `tests/fetch.rs`.
//! - `account_info_util_unittest.cc`: all 35 tests, in `account_info_util.rs`.
//!   `DeserializeAccountInfo_NoGaiaWithoutEnforcement` checks both sides: the
//!   Linux function returns nothing, and `deserialize_account_info_for_chromeos`
//!   accepts the empty Gaia ID.
//! - `account_switching_promo_prefs_unittest.cc`: all 15 tests.
//! - `account_state_fetcher_unittest.cc`: all 4 tests.
//! - `context_lost_exit_handler_unittest.cc`: both tests.
//!
//! The tests of the ChromeOS-only migration are run with the ChromeOS fixture
//! (`is_chromeos` set), since the C++ builds them only for ChromeOS.

pub mod account_capabilities;
pub mod account_fetcher_service;
pub mod account_info_util;
pub mod account_state_fetcher;
pub mod account_switching_promo_prefs;
pub mod account_tracker_service;
pub mod context_lost_exit_handler;
#[cfg(test)]
mod test_support;
