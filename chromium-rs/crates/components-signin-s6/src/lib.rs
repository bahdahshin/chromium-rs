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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//!   - The Android JNI functions, and the iOS-only methods, are compiled only
//!     for other systems. The iOS methods are the ones marked `IS_IOS` in
//!     `identity_manager.h`: `IsBatchOfPrimaryAccountChangesInProgress`,
//!     `StartBatchOfPrimaryAccountChanges`, `HasAccountWithRefreshTokenOnDevice`,
//!     `GetAccountsOnDevice` and `FindAccountInfoOnDeviceByGaiaId`, and the
//!     observer methods `OnAccountsOnDeviceChanged` and
//!     `OnEndBatchOfPrimaryAccountChanges`.
//!   - The friend functions of the header (`ClearPrimaryAccount`,
//!     `SetRefreshTokenForAccount`, `MakeAccountAvailable` and the others) are
//!     defined in `identity_test_utils.cc`, which no crate has. The tests
//!     reach the same state through the fake services of
//!     `identity_manager::fake`, in `identity_manager::unittest`.
//!     `FRIEND_TEST_ALL_PREFIXES` declarations have no meaning in Rust.
//! - `types.h`: `NetworkResponseInfo`, `NetworkResponse` and `DebugStreamData`
//!   have the implicit constructors and copy operations of Rust, not the C++
//!   ones. The `operator<<` of `NetworkResponseInfo` is the `Display` impl in
//!   [`types`]. `SerializeDebugStreamData` and `DeserializeDebugStreamData` are
//!   ported as [`types::serialize_debug_stream_data`] and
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
//!   all 26 TEST cases are ported in `primary_account_access_token_fetcher::unittest`,
//!   with the C++ inputs and expected values. The C++ fixture uses
//!   `IdentityTestEnvironment`, which is in no slice, so the port uses a fake
//!   identity manager. The 23 `TEST_P` cases run for both consent levels, and
//!   the 3 `TEST_F` cases that are compiled only for ChromeOS are ported too.
//!   The three latency cases, `WaitForCredentialsRecordsLatencyOnSuccess`,
//!   `RetryOnRequestCanceledDoesNotDoubleCountWaitTime` and
//!   `ImmediateModeRecordsZeroRefreshTokenWait`, use the real
//!   `AccessTokenFetcher` of `components-signin-s5`, driven by a fake token
//!   service, and check the `Signin.AccessTokenFetch.Latency.*` histograms of
//!   `signin_metrics`. Each consent level runs on its own thread, since the
//!   histograms are per thread.
//! - `components/signin/public/identity_manager/identity_manager_unittest.cc`:
//!   64 of its 68 `TEST_F` cases are ported in `identity_manager::unittest`,
//!   against the fake services of `identity_manager::fake`. The fake services
//!   queue the events that the real services would send, and the fixture
//!   flushes them, as the C++ `IdentityTestEnvironment` does. The ported cases
//!   use the C++ expected values. Some inputs differ: the two cookie-deletion
//!   cases (`CallbackSentOnAccountsCookieDeletedByUserAction`,
//!   `OnNetworkInitialized`) pass the name `SAPISID` and an EXPLICIT change to
//!   the fake, which reports the deletion only for that change, as the C++
//!   `OnCookieChange` does, but they do not pass the `.google.com` domain,
//!   which the fake does not model. The binding-key cases do not pass the C++
//!   token strings, since the helpers take no token.
//!   `IdentityManagerReflectsUpdatedEmailAddress` is compiled only for
//!   ChromeOS, and it is ported as the ChromeOS side of the code. The other 4
//!   are compiled only for other platforms, and this port is built for Linux
//!   and ChromeOS:
//!   - `AccountInfoFetchedWhenRefreshTokenAvailable`: Android only.
//!   - `BatchOfPrimaryAccountChanges`, `FindAccountInfoOnDeviceByGaiaIdFound`
//!     and `FindAccountInfoOnDeviceByGaiaIdMissing`: iOS only.
//!
//!   `PrimaryAccountInfoAfterSigninAndRefreshTokenRemoval` enables account
//!   removal on revoke, as the C++ does, and checks that the account tracker
//!   stopped tracking the account. The fake account fetcher models only the
//!   revoke path with network fetches disabled, since the fake never enables
//!   them. The `CallbackSentOnSetAccountsInCookieCompleted_Success` test also
//!   checks the mode, the source and the accounts of its
//!   `SetAccountsInCookie` request of the fake `GaiaCookieManagerService`; the
//!   C++ test checks only the result. The `_Failure` test checks the error
//!   result only, as the C++ test does.
//!
//! ## Differences from the C++
//!
//! - The C++ `IdentityManager` takes its services as `InitParameters` and owns
//!   them. The port takes an [`identity_manager::IdentityManagerServices`]
//!   value. [`identity_manager::IdentityManager::services`] replaces the C++
//!   getters `GetPrimaryAccountManager`, `GetTokenService`,
//!   `GetAccountTrackerService`, `GetAccountFetcherService` and
//!   `GetGaiaCookieManagerService`: each one is an accessor of the value that
//!   `services` returns. The C++ constructor connects the services to the
//!   identity manager as observers. The port has no such wiring: the embedder
//!   forwards the events of the services to the `on_*` methods of
//!   [`identity_manager::IdentityManager`]. [`identity_manager::IdentityManager::shutdown`]
//!   takes the identity manager by value. It notifies the observers, removes the
//!   diagnostics observer from the token service, and drops the services. The C++
//!   keeps the object alive after `Shutdown()` and resets the services one by one
//!   in its own order. The port drops them together, in the field order of the
//!   services type. The C++ constructor adds the identity manager as a diagnostics
//!   observer of the token service, which the port does not do: the embedder
//!   registers it, and `shutdown` removes it through
//!   [`identity_manager::TokenServiceForIdentityManager::remove_access_token_diagnostics_observer`].
//!   [`primary_account_change_event::PrimaryAccountChangeEvent`] is ported in
//!   its own module, and the `PrimaryAccountChangeEvent` trait of
//!   [`identity_manager`] has `to_event` to convert to it.
//! - `GetAccountManagerFacade` (ChromeOS) is [`identity_manager::IdentityManager::get_account_manager_facade`].
//!   The facade class has no crate, so it is the associated type of the
//!   [`identity_manager::ChromeOsServices`] trait, which the embedder implements.
//!   The port makes no call on the facade.
//! - `InitParameters` is not a struct here: the services are given as one
//!   value of the [`identity_manager::IdentityManagerServices`] trait. Its
//!   default arguments (`Source::kProfile` for the token source of the
//!   `CreateAccessTokenFetcher*` functions) are not defaults here: the callers
//!   pass `Source::Profile`.
//! - `GetDeviceAccountsSynchronizer` and the other mutator accessors return a
//!   reference to what the services provide. The C++ returns null for some of
//!   them on Linux (the device accounts synchronizer), and the port cannot
//!   return null there.
//! - [`identity_manager::IdentityManager`] reads
//!   `kAvoidAutoTriggerListAccountsOnStale` from the `FeatureList` given to
//!   [`identity_manager::IdentityManager::new`], not from a process-wide list.
//! - `NetworkResponseInfo::bless_nonce` and `DebugStreamData::load_stream_status`
//!   are `Vec<u8>`, as the C++ `std::string` fields may hold any bytes. The
//!   `Display` impl of `NetworkResponseInfo` shows bytes that are not UTF-8 as
//!   U+FFFD, since a `fmt::Formatter` takes text. The C++ stream writes them as
//!   they are.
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
//! - The access token fetcher tests take the expiration time of their token from
//!   `TestClock::default().now()` plus one hour, where the C++ fixture takes
//!   `base::Time::Now()` plus one hour. The tests only compare that value with
//!   the results, and both values come from the same expression, so the results
//!   do not depend on the clock source.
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
pub mod primary_account_change_event;
pub mod stream_type;
pub mod types;
