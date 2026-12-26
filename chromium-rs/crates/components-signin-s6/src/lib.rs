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
//! This crate has not been accepted, because 31 of the 68 C++ tests of
//! `IdentityManager` and three of the access token fetcher are not ported, and
//! the others were only partly compared with the C++.
//!
//! ## Not ported
//!
//! - `identity_manager.h` and `identity_manager.cc`: [`identity_manager::IdentityManager`]
//!   is ported with the calls it makes on its services as traits in
//!   [`identity_manager`]. `GetWeakPtr` is [`identity_manager::IdentityManager::get_weak_ptr`],
//!   which returns `Rc::downgrade` of the `Rc` the embedder holds.
//!   `RegisterLocalStatePrefs` and `RegisterProfilePrefs` are
//!   [`identity_manager::register_local_state_prefs`] and
//!   [`identity_manager::register_profile_prefs`]. They call the
//!   `RegisterPrefs` functions of the internal services through the
//!   [`identity_manager::InternalServicePrefs`] trait, in the C++ order. The
//!   internal services themselves have no crate, so the prefs they register
//!   are not defined here. These parts are not ported:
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
//!   are ported as [`types::serialize_debug_stream_data`] and
//!   [`types::deserialize_debug_stream_data`]. They are defined in
//!   `components/feed/core/v2/types.cc`, which is not in this slice; the port
//!   follows that file's base64 and pickle layout.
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
//!   37 of its 68 `TEST_F` cases are ported in `identity_manager::unittest`,
//!   against the fake services of `identity_manager::fake`. The fake services
//!   queue the events that the real services would send, and the fixture
//!   flushes them, as the C++ `IdentityTestEnvironment` does.
//!   The other 31 are not ported, each for the reason below.
//!   - `PrimaryAccountInfoAfterSignin`, `PrimaryAccountInfoAfterSigninAndSignout`
//!     and `HasPrimaryAccount`: they call `PrimaryAccountChangeEvent::GetEventTypeFor`
//!     and `GetPreviousState`. The `PrimaryAccountChangeEvent` trait of this port
//!     does not have them, and `primary_account_change_event.cc` has no crate.
//!   - `PrimaryAccountInfoAfterSigninAndRefreshTokenRemoval`: it uses
//!     `EnableAccountRemovalForTest` and the revoke internals of the token
//!     service, which are not in a slice.
//!   - `CreateAccessTokenFetcherWithCustomURLLoaderFactory`,
//!     `ObserveAccessTokenFetch`, `ObserveAccessTokenRequestCompletionWithoutRefreshToken`,
//!     `ObserveAccessTokenRequestCompletionWithRefreshToken` and
//!     `ObserveAccessTokenRequestCompletionAfterRevokingRefreshToken`: the
//!     diagnostics they check come from `OAuth2AccessTokenManager`
//!     (`google_apis/gaia/oauth2_access_token_manager.cc`), which has no crate.
//!   - `IdentityManagerReflectsUpdatedEmailAddress`: ChromeOS only, and it
//!     depends on the account info HTTP fetch of `AccountFetcherService`, which
//!     has no crate.
//!   - `CallbackSentOnSecondaryAccountRefreshTokenUpdateWithValidTokenWhenNoPrimaryAccount`,
//!     `...WithInvalidTokenWhenNoPrimaryAccount` and
//!     `...RemovalWhenNoPrimaryAccount`: they use `WithCookie(true)`, which
//!     needs `GaiaCookieManagerService`, which has no crate.
//!   - `CallbackSentOnUpdateToAccountsInCookieWithNoAccounts`,
//!     `...WithOneAccount`, `...WithTwoAccounts`,
//!     `CallbackSentOnUpdateToSignOutAccountsInCookie`,
//!     `CallbackSentOnUpdateToAccountsInCookieWithStaleAccounts`,
//!     `GetAccountsInCookieJarWithNoAccounts`, `...WithOneAccount`,
//!     `...WithTwoAccounts`, `CallbackSentOnSetAccountsInCookieCompleted_Success`,
//!     `CallbackSentOnSetAccountsInCookieCompleted_Failure` and
//!     `CallbackSentOnAccountsCookieDeletedByUserAction`: the cookie list comes
//!     from `GaiaCookieManagerService::ListAccounts` over HTTP, and the setting
//!     of the cookie is `SetAccountsInCookie`. Neither service has a crate.
//!   - `OnNetworkInitialized`: it needs the `services/network` cookie manager
//!     and the `GaiaCookieManagerService` listener, which have no crate.
//!   - `BatchChangeObserversAreNotifiedOnCredentialsUpdate`: it needs the
//!     batch update of `ProfileOAuth2TokenService`, which is not in a slice,
//!     and the `TestIdentityManagerObserver`, which has no crate.
//!   - `ObserveOnAccountUpdated`: it needs the HTTP account info fetch of
//!     `AccountFetcherService`, which has no crate.
//!   - `BatchOfPrimaryAccountChanges`, `FindAccountInfoOnDeviceByGaiaIdFound`
//!     and `FindAccountInfoOnDeviceByGaiaIdMissing`: they are compiled only for
//!     iOS (`IS_IOS`), and this port is built for Linux.
//!   - `AccountInfoFetchedWhenRefreshTokenAvailable`: it is compiled only for
//!     Android (`IS_ANDROID`).
//!
//! ## Differences from the C++
//!
//! - The C++ `IdentityManager` takes its services as `InitParameters` and owns
//!   them. The port takes an [`identity_manager::IdentityManagerServices`]
//!   value. [`identity_manager::IdentityManager::shutdown`] notifies the
//!   observers but does not release the services, since they belong to the
//!   caller. It also does not remove the diagnostics observer from the token
//!   service, which the port does not register with.
//! - `GetDeviceAccountsSynchronizer` and the other mutator accessors return a
//!   reference to what the services provide. The C++ returns null for some of
//!   them on Linux (the device accounts synchronizer), and the port cannot
//!   return null there.
//! - [`identity_manager::IdentityManager`] reads
//!   `kAvoidAutoTriggerListAccountsOnStale` from the `FeatureList` given to
//!   [`identity_manager::IdentityManager::new`], not from a process-wide list.
//! - `DeserializeDebugStreamData` returns `None` when the `bless_nonce` or the
//!   `load_stream_status` bytes are not UTF-8, because those fields are
//!   `String`. The C++ `std::string` accepts any bytes there.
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
