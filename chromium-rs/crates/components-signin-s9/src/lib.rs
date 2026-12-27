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
//! This crate has not been accepted, because 21 C++ tests of the token service
//! are not ported, and the service was not compared with the C++.
//!
//! ## Not ported
//!
//! - `PrimaryAccountChangeEvent::ConvertToJavaPrimaryAccountChangeEvent`
//!   and the JNI headers: compiled only for Android.
//! - The Android JNI helpers of `profile_oauth2_token_service`.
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
//! - `profile_oauth2_token_service_unittest.cc`: 4 of the 28 `TEST_F`s are
//!   ported in `profile_oauth2_token_service::unittests`: `GetAccounts`,
//!   `StartRequestForMultiloginDesktopBoundToken`,
//!   `StartRequestForMultiloginBoundTokenAssertionFails` and
//!   `GenerateBindingKeyRegistrationToken`. The fixture uses
//!   `FakeProfileOAuth2TokenServiceDelegate`, which is a fake in this crate
//!   (`FakeDelegate` in that module), since its base
//!   class is in no slice. The other 24 are not ported:
//!   - Access tokens, caching, expiration, retries, cancellation and
//!     `SameScopesRequestedForDifferentClients` (NoOAuth2RefreshToken,
//!     FailureShouldNotRetry, SuccessWithoutCaching, SuccessWithCaching,
//!     SuccessAndExpirationAndFailure, SuccessAndExpirationAndSuccess,
//!     RequestDeletedBeforeCompletion, RequestDeletedAfterCompletion,
//!     MultipleRequestsForTheSameScopesWithOneDeleted,
//!     ClearedRefreshTokenFailsSubsequentRequests,
//!     ChangedRefreshTokenCancelsInFlightRequests,
//!     ServiceShutDownBeforeFetchComplete, RetryingConsumer, InvalidateToken,
//!     SameScopesRequestedForDifferentClients, FixAccountErrorIfPossible): they
//!     drive `OAuth2AccessTokenManager` and its fetcher, whose `.cc` files are in
//!     no slice. The access token manager is only the trait
//!     [`profile_oauth2_token_service::OAuth2AccessTokenManagerForService`] here.
//!   - `RequestParametersOrderTest` orders `OAuth2AccessTokenManager::RequestParameters`,
//!     a type of the manager's header, which is in no slice.
//!   - `StartRequestForMultiloginDesktop`: its first block is in the module
//!     (`start_request_for_multilogin_desktop_with_refresh_token`), but the other
//!     two blocks need an access token request through the manager.
//!   - `StartRequestForMultiloginBoundTokenWithAuthError` and
//!     `StartRequestForMultiloginMobile`: the access token request goes through
//!     the manager, and the second one also through the network.
//!   - `NotificationOrderOnRefreshTokenAdded`, `NotificationOrderOnRefreshTokenRevoked`,
//!     `InvalidateTokensForMultiloginDesktop` and
//!     `InvalidateTokensForMultiloginMobile`: the observer notifications
//!     (`OnAuthErrorChanged`, `OnRefreshTokenAvailable`, ...) are fired by
//!     `ProfileOAuth2TokenServiceDelegate`, in `profile_oauth2_token_service_delegate.cc`,
//!     which is in no slice. The service does not fire them in this crate.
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
//! - `ProfileOAuth2TokenService::RecreateDeviceIdIfNeeded` runs on every
//!   platform. The C++ does nothing on ChromeOS, where the device ID is not
//!   managed by the token service, and this port has no such switch.
//! - The response body of [`account_preview_data_fetcher::PreviewRequests`] is
//!   `Option<Vec<u8>>`, as the C++ `std::string` holds any bytes. The JSON is
//!   parsed only when the body is valid UTF-8: `base::JSONReader` reads UTF-8,
//!   and replaces invalid characters only with `JSON_REPLACE_INVALID_CHARACTERS`,
//!   which the fetcher does not set (`base/json/json_reader.h`). A body that is
//!   not UTF-8 counts as a failed parse.
//! - `ProfileOAuth2TokenService::new` does not register the revocation
//!   notification of the delegate, nor observe it. The caller does both, as the
//!   module documentation says.

pub mod account_management_type_metrics_recorder;
pub mod account_preview_data_fetcher;
pub mod metrics;
pub mod password_manager_interface;
pub mod primary_account_change_event;
pub mod profile_oauth2_token_service;
