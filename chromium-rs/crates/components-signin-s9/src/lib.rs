// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/signin/core/browser/account_preview_data_fetcher.{h,cc}`: in
//!   [`account_preview_data_fetcher`].
//! - `components/signin/public/browser/account_management_type_metrics_recorder.{h,cc}`:
//!   in [`account_management_type_metrics_recorder`].
//! - `components/signin/public/identity_manager/primary_account_change_event.{h,cc}`:
//!   in [`primary_account_change_event`].
//! - `components/password_manager/core/browser/password_manager_interface.h`: in
//!   [`password_manager_interface`].
//! - `components/signin/internal/identity_manager/profile_oauth2_token_service.{h,cc}`:
//!   in [`profile_oauth2_token_service`].
//! - `components/signin/internal/identity_manager/profile_oauth2_token_service_observer.h`
//!   is in another slice.
//!
//! The histograms of the C++ code are recorded in [`metrics`].
//!
//! ## State
//!
//! This crate has not been accepted, because 19 C++ tests of the token service
//! are not ported, the service does not register itself with its delegate, and
//! its files were not compared with the C++.
//!
//! ## Not ported
//!
//! - `PrimaryAccountChangeEvent::ConvertToJavaPrimaryAccountChangeEvent`
//!   and the JNI headers: compiled only for Android.
//! - The network traffic annotation of the fetcher is
//!   [`account_preview_data_fetcher::get_traffic_annotation`]. The policy text
//!   is passed to `define_network_traffic_annotation` of `net-log-s1`, which
//!   does not keep it.
//!
//! ## Tests not ported
//!
//! - `account_preview_data_fetcher_unittest.cc`: all 24 `TEST_F`s are ported in
//!   `account_preview_data_fetcher::unittests`, with fakes of the identity
//!   manager and of the two requests, and the canned bodies of
//!   `account_preview_data_test_util.cc`. The clock is the mock time of the
//!   task queue.
//! - `profile_oauth2_token_service_unittest.cc`: 9 of the 28 `TEST_F`s are
//!   ported in `profile_oauth2_token_service::unittests`: `GetAccounts`,
//!   `StartRequestForMultiloginDesktop` (its first block),
//!   `StartRequestForMultiloginDesktopBoundToken`,
//!   `StartRequestForMultiloginBoundTokenAssertionFails`,
//!   `GenerateBindingKeyRegistrationToken`, `NotificationOrderOnRefreshTokenAdded`,
//!   `InvalidateTokensForMultiloginDesktop` and `InvalidateTokensForMultiloginMobile`.
//!   `NotificationOrderOnRefreshTokenRevoked` is ported as
//!   `notification_order_on_refresh_token_revoked_observers`, without its
//!   consumer part. The fixture uses `FakeDelegate`, the fake of the delegate in
//!   this crate: `ProfileOAuth2TokenServiceDelegate` is a trait here, and the
//!   fake fires the observer notifications of the C++ base class
//!   (`profile_oauth2_token_service_delegate.cc`, which is in no slice). The
//!   service is not registered as an observer of the fake, so the tests call
//!   `on_refresh_tokens_loaded` by hand.
//!   The other 19 are not ported. Each one needs the access token fetcher
//!   implementation (`google_apis/gaia/oauth2_access_token_fetcher_impl.{h,cc}`)
//!   and the fake delegate, which are not ported yet. The manager itself is now
//!   in [`oauth2_access_token_manager`], which ports
//!   `google_apis/gaia/oauth2_access_token_manager.{h,cc}` and the consumer and
//!   fetcher interfaces of `oauth2_access_token_consumer.{h,cc}` and
//!   `oauth2_access_token_fetcher.{h,cc}`. The result the test checks is the
//!   manager's. The service only forwards
//!   `StartRequest` and the other calls to it, so the expected values are the
//!   manager's, and a fake manager would prove nothing:
//!   - `NoOAuth2RefreshToken`, `FailureShouldNotRetry`, `SuccessWithoutCaching`,
//!     `SuccessWithCaching`, `SuccessAndExpirationAndFailure`,
//!     `SuccessAndExpirationAndSuccess`, `RequestDeletedBeforeCompletion`,
//!     `RequestDeletedAfterCompletion`,
//!     `MultipleRequestsForTheSameScopesWithOneDeleted`,
//!     `ClearedRefreshTokenFailsSubsequentRequests`,
//!     `ChangedRefreshTokenCancelsInFlightRequests`,
//!     `ServiceShutDownBeforeFetchComplete`, `RetryingConsumer`, `InvalidateToken`,
//!     `SameScopesRequestedForDifferentClients` and `FixAccountErrorIfPossible`
//!     drive the manager and its access token fetcher through the test URL loader.
//!   - `RequestParametersOrderTest` orders `OAuth2AccessTokenManager::RequestParameters`,
//!     which is ported as [`oauth2_access_token_manager::RequestParameters`]. The
//!     test itself is not ported yet.
//!   - `StartRequestForMultiloginDesktop`, second and third blocks: an access
//!     token request, through the manager, with an immediate error for an
//!     account with an auth error and for an unknown account.
//!   - `StartRequestForMultiloginBoundTokenWithAuthError` and
//!     `StartRequestForMultiloginMobile`: the access token request goes through
//!     the manager, and the second one also through the network.
//!   - `NotificationOrderOnRefreshTokenRevoked`, consumer part: the ongoing
//!     request gets `CreateAccountNotFound`, which the manager reports.
//! - `account_management_type_metrics_recorder_unittest.cc`: its five tests are
//!   ported in the module as `no_accounts`, `some_accounts_known_synchronously`,
//!   `some_accounts_known_asynchronously`, `some_accounts_known_sync_and_async`
//!   and `some_accounts_known_async_and_sync`, with a fake finder.
//! - `primary_account_change_event_unittest.cc`: its six tests are ported in the module.
//!
//! ## Differences from the C++
//!
//! - `operator<<` is [`std::fmt::Display`].
//! - `AccountPreviewDataFetcher` and `AccountManagementTypeMetricsRecorder`
//!   hold their state in `Rc<RefCell<_>>`, and their callbacks hold `Weak`
//!   handles. A callback that arrives after the object is dropped does nothing,
//!   as a C++ `WeakPtr` callback does.
//! - The status finder of the metrics recorder and the token fetcher are traits
//!   ([`account_management_type_metrics_recorder::AccountManagedStatusFinder`],
//!   [`account_preview_data_fetcher::AccountPreviewIdentityManager`]).
//! - Durations are read from the clock of the [`TaskQueue`] that the fetcher
//!   runs on, as `base::ElapsedTimer` reads `TimeTicks`. Tests with
//!   `TaskEnvironment::MOCK_TIME` therefore see the same durations.
//! - `ProfileOAuth2TokenService::RecreateDeviceIdIfNeeded` is switched by
//!   `set_device_id_recreation_enabled`, which is on by default: that is the
//!   C++ behaviour outside ChromeOS. The ChromeOS build turns it off, where the
//!   C++ does nothing, since the device ID is not managed by the token service.
//!   The switch is tested in
//!   `profile_oauth2_token_service::unittests::device_id_is_recreated_only_when_recreation_is_on`.
//! - The response body of [`account_preview_data_fetcher::PreviewRequests`] is
//!   `Option<Vec<u8>>`, as the C++ `std::string` holds any bytes. The JSON is
//!   parsed only when the body is valid UTF-8: `base::JSONReader` reads UTF-8,
//!   and replaces invalid characters only with `JSON_REPLACE_INVALID_CHARACTERS`,
//!   which the fetcher does not set (`base/json/json_reader.h`). A body that is
//!   not UTF-8 counts as a failed parse.
//! - `ProfileOAuth2TokenService::new` sets the revocation callback of the
//!   delegate. The callback holds a `Weak` handle to the token manager, not to
//!   the service, and cancels the requests of the account at once, as the C++
//!   callback does. It follows `override_access_token_manager_for_testing`. It is
//!   tested in
//!   `profile_oauth2_token_service::unittests::revoked_notified_callback_cancels_requests_at_once`
//!   and `revoked_notified_callback_follows_the_overridden_token_manager`.
//!   The service does not observe the delegate: the C++ `token_service_observation_`
//!   would need the service in an `Rc<RefCell<_>>`, which `new` does not take.
//!   The caller forwards the observer notifications of the delegate, as
//!   the `ProfileOAuth2TokenServiceObserver` trait describes. Observing the delegate is
//!   not tested here, since the tests call `on_refresh_tokens_loaded` by hand.
//! - The fetcher's requests are the trait
//!   [`account_preview_data_fetcher::PreviewRequests`]. The traffic annotation of
//!   the C++ `SimpleURLLoader` is not passed to it: the caller's loader must use
//!   [`account_preview_data_fetcher::get_traffic_annotation`].
//! - The feature list is passed to `get_requested_data_types`,
//!   `get_stats_url_for_channel` and `AccountPreviewDataFetcher::new`, where the C++
//!   reads the global feature list. `REQUESTED_DATA_TYPES` always includes
//!   `Extensions`; the C++ includes it only when `ENABLE_DICE_SUPPORT` is set.

pub mod account_management_type_metrics_recorder;
pub mod account_preview_data_fetcher;
pub mod metrics;
pub mod oauth2_access_token_manager;
pub mod password_manager_interface;
pub mod primary_account_change_event;
pub mod profile_oauth2_token_service;
