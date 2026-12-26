// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/signin/public/identity_manager/identity_manager.{h,cc}`: in
//!   [`identity_manager`].
//! - `components/signin/public/identity_manager/primary_account_access_token_fetcher.{h,cc}`:
//!   in [`primary_account_access_token_fetcher`].
//! - `components/feed/core/v2/public/types.h`: in [`types`].
//! - `components/feed/core/v2/public/stream_type.{h,cc}`: in [`stream_type`].
//! - `components/feed/core/v2/config.{h,cc}`: in [`config`].
//! - `components/feed/core/v2/public/feed_api.{h,cc}`: in [`feed_api`].
//!
//! ## State
//!
//! This crate has not been accepted, because the 68 C++ tests of
//! `IdentityManager` are not ported, and that class was not fully compared
//! with the C++.
//!
//! ## Not ported
//!
//! - `identity_manager.h` and `identity_manager.cc`: [`identity_manager::IdentityManager`]
//!   is ported with the calls it makes on its services as traits in
//!   [`identity_manager`]. These parts are not ported:
//!   - `GetWeakPtr`: the port has no weak factory. The embedder holds the
//!     identity manager in an `Rc` and uses `Rc::downgrade`.
//!   - `RegisterLocalStatePrefs` and `RegisterProfilePrefs`: they call the
//!     `RegisterPrefs` functions of the internal services
//!     (`PrimaryAccountManager`, `ProfileOAuth2TokenService`,
//!     `AccountFetcherService`, `AccountTrackerService`,
//!     `GaiaCookieManagerService`), which have no crate.
//!   - `GetAccountManagerFacade`: the ChromeOS account manager facade is in
//!     `chromeos/ash`, which is not in this slice.
//!   - The Android JNI functions, and the iOS-only methods, are compiled only
//!     for other systems.
//!   - The friend functions and `FRIEND_TEST_ALL_PREFIXES` declarations of the
//!     header have no meaning in Rust.
//! - `types.h`: `NetworkResponseInfo`, `NetworkResponse` and `DebugStreamData`
//!   have the implicit constructors and copy operations of Rust, not the C++
//!   ones. The `operator<<` of `NetworkResponseInfo` is the `Display` impl in
//!   [`types`]. `SerializeDebugStreamData` and `DeserializeDebugStreamData` are
//!   defined in `components/feed/core/v2/types.cc`, which is not in this slice,
//!   and they are not ported.
//! - `types.h`: `DisplayMetrics`, `ChromeInfo` and the id types are plain data.
//!   The `base::IdTypeU32` template is modeled by [`types::IdTypeU32`].
//! - `feed_api.h`: `feed::SurfaceRenderer` and `feed::LoggingParameters` have
//!   no crate. [`feed_api::FeedApi`] takes them as associated types.
//! - `feed_api.h`: `feed::RefreshTaskScheduler` is included but not used by
//!   the interface.
//! - `config.cc`: the C++ `Config` object is one process-wide object. See
//!   "Differences from the C++".
//!
//! ## Tests not ported
//!
//! - `components/feed/core/v2/public/stream_type_unittest.cc`: both tests are
//!   ported in [`stream_type`].
//! - `components/signin/public/identity_manager/primary_account_access_token_fetcher_unittest.cc`:
//!   23 of its 26 TEST cases are ported in `primary_account_access_token_fetcher::unittest`,
//!   with the C++ inputs and expected values. The C++ fixture uses
//!   `IdentityTestEnvironment`, which is in no slice, so the port uses a fake
//!   identity manager. The 20 `TEST_P` cases are ported for both consent
//!   levels, and the 3 `TEST_F` cases that are compiled only for ChromeOS are
//!   ported too.
//!   Not ported: `WaitForCredentialsRecordsLatencyOnSuccess`,
//!   `RetryOnRequestCanceledDoesNotDoubleCountWaitTime` and
//!   `ImmediateModeRecordsZeroRefreshTokenWait`. They check the
//!   `Signin.AccessTokenFetch.Latency.*` histograms that `AccessTokenFetcher`
//!   records in `components-signin-s5`, and the fake does not run that
//!   fetcher. The tests `wait_for_credentials_passes_fetch_start_time_on_success`,
//!   `retry_on_request_canceled_does_not_double_count_wait_time` and
//!   `immediate_mode_records_zero_refresh_token_wait` check the fetch start time
//!   that this fetcher passes to the token fetcher. They are not ports of the
//!   three tests above.
//! - `components/signin/public/identity_manager/identity_manager_unittest.cc`:
//!   not ported. Its fixture builds the real internal services: the
//!   `AccountTrackerService`, the `PrimaryAccountManager`, the
//!   `GaiaCookieManagerService`, the token service, `TestSigninClient` and the
//!   pref services. The implementations of these classes are in
//!   `components/signin/internal` and in `identity_test_utils.cc`, and none is in
//!   a slice. The tests check the state that those services give the
//!   `IdentityManager`, so they cannot be ported against the fakes of this
//!   crate. The 68 `TEST` cases of the file are not ported.
//!
//! ## Differences from the C++
//!
//! - The C++ `IdentityManager` takes its services as `InitParameters` and owns
//!   them. The port takes an [`identity_manager::IdentityManagerServices`]
//!   value. [`identity_manager::IdentityManager::shutdown`] notifies the
//!   observers but does not release the services, since they belong to the
//!   caller.
//! - When an account is removed, the C++ calls `AccountFetcherService::DestroyFetchers`
//!   only on Android. The port does not call it.
//! - The C++ observers are raw pointers, observed through `ObserverList`. The
//!   port keeps `Rc<dyn Observer>` values in a `chromium_base` observer list.
//!   The services report their events through the `on_*` methods of
//!   [`identity_manager::IdentityManager`], which the embedder calls.
//! - `GetOAuthConsumerForDynamicScopes` is in `oauth_consumer_registry.cc`,
//!   which is in no slice. The signin client trait supplies the consumer.
//! - The C++ `IdentityManager` is observed through `ScopedObservation`. Here the
//!   embedder forwards the events to [`primary_account_access_token_fetcher::PrimaryAccountAccessTokenFetcher`].
//! - `base::TimeTicks::Now()` is read from a [`chromium_base::time::Clock`].
//! - `GetFeedConfig()` returns an `Rc<Config>`, not a reference. The config
//!   lives per thread. `SetUseFeedQueryRequests` and the other setters replace
//!   the config: an `Rc` returned earlier keeps the old value.
//! - The feature parameters and the command line are passed to
//!   [`config::initialize_feed_config`], not read from process-wide globals.
//!   Without that call, the config is read from an empty feature list. The
//!   first call of `initialize_feed_config` or `get_feed_config` on a thread
//!   fixes that thread's config, and a later `initialize_feed_config` does
//!   nothing.
//! - The `Display` of `NetworkResponseInfo` prints `fetch_duration` and
//!   `fetch_time` with their Rust `Debug` format. The C++ `operator<<` prints
//!   them with the stream formats of `base::TimeDelta` and `base::Time`.
//! - `NetworkResponse::response_bytes` is a `Vec<u8>`, since the response body
//!   is binary data.
//! - The HTTP header names and values, `NetworkResponse::response_header_names_and_values`,
//!   `NetworkResponseInfo::response_header_names_and_values` and the
//!   `header_names_and_values` argument of `FeedApi::fetch_resource`, are
//!   `Vec<Vec<u8>>` and `&[Vec<u8>]`. HTTP header bytes from the network may
//!   not be UTF-8, and the C++ holds them as `std::string`. They are not checked
//!   or converted.
//! - `FeedApi` takes the packed data and the data of `ProcessViewAction` as
//!   `&[u8]`.

pub mod config;
pub mod feed_api;
pub mod identity_manager;
pub mod primary_account_access_token_fetcher;
pub mod stream_type;
pub mod types;
