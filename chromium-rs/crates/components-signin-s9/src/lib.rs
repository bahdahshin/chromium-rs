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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `PrimaryAccountChangeEvent::ConvertToJavaPrimaryAccountChangeEvent` and the
//!   JNI glue: compiled only for Android.
//! - `ProfileOAuth2TokenService::GetRefreshTokenFromDevice`,
//!   `GetAccountsOnDevice` and `RefreshTokenIsAvailableOnDevice`: compiled only
//!   for Apple platforms.
//! - The `PasswordManagerInterface` methods marked other-system in PORTED.tsv:
//!   compiled only for Apple platforms.
//!
//! ## Tests
//!
//! Every C++ `TEST_F` of the four unit test files has a Rust test with the same
//! name in snake case, except `GetRequestedDataTypes`, which is
//! `requested_data_types_follow_the_features`. The C++ files have 24 `TEST_F`s
//! (`account_preview_data_fetcher_unittest.cc`), 28 (`profile_oauth2_token_service_unittest.cc`),
//! 5 (`account_management_type_metrics_recorder_unittest.cc`) and 6
//! (`primary_account_change_event_unittest.cc`).
//!
//! - `profile_oauth2_token_service_unittest.cc` has 28 `TEST_F`s. They are in
//!   `profile_oauth2_token_service::unittests`, with the snake-case names of the
//!   C++ tests. The four multilogin tests of the C++ file are
//!   `start_request_for_multilogin_desktop_with_refresh_token` (C++
//!   `StartRequestForMultiloginDesktop`),
//!   `start_request_for_multilogin_desktop_bound_token`,
//!   `start_request_for_multilogin_bound_token_with_auth_error` and
//!   `start_request_for_multilogin_bound_token_assertion_fails`. The Rust file
//!   also has `start_request_for_multilogin_desktop_auth_error_and_unknown_account`,
//!   which has no C++ test of that name. The
//!   tests with an access token request use `FetchFixture`, which runs the real
//!   [`oauth2_access_token_manager`] with the fetcher of
//!   [`oauth2_access_token_fetcher_impl`]. Its network is `TestUrlLoaderFactory`,
//!   which follows `services/network/test/test_url_loader_factory.cc`. The token
//!   endpoint is the constant `TOKEN_URL`, since `GaiaUrls` needs a full
//!   environment. `FakeDelegate` is the test delegate.
//! - `account_preview_data_fetcher_unittest.cc` has 24 `TEST_F`s. They are in
//!   `account_preview_data_fetcher::unittests`.
//! - `account_management_type_metrics_recorder_unittest.cc` has 5 `TEST_F`s,
//!   ported as `no_accounts`, `some_accounts_known_synchronously`,
//!   `some_accounts_known_asynchronously`, `some_accounts_known_sync_and_async`
//!   and `some_accounts_known_async_and_sync`. The recorder's Rust-only tests
//!   are `waits_for_refresh_tokens_then_queries` and `shutdown_stops_observing`.
//! - `primary_account_change_event_unittest.cc` has 6 `TEST_F`s, ported as
//!   `no_state_change`, `consent_level_change_from_not_required_to_not_required`,
//!   `consent_level_change_from_not_required_to_sync`,
//!   `consent_level_change_from_sync_to_not_required`,
//!   `states_and_event_source_are_valid` and `to_string_supported`.
//!
//! ## Differences from the C++
//!
//! - `profile_oauth2_token_service::ProfileOAuth2TokenService::new` sets the
//!   revoked-notified callback of the delegate, as the C++ constructor does. It
//!   does not make the service the first observer of the delegate: the C++
//!   constructor does (it DCHECKs that the delegate has no observer). That
//!   observation is [`profile_oauth2_token_service::ProfileOAuth2TokenService::observe_delegate`],
//!   which takes an `Rc<RefCell<_>>`, since `new` returns the service by value and
//!   cannot hand out a handle to itself. The delegate calls the service from its
//!   own methods, so a caller must not hold a borrow of the service while it calls
//!   the delegate. The tests forward `on_refresh_token_available` by hand.
//! - `OAuthMultiloginTokenRequest::invoke_callback_with_result` takes the
//!   `Result` of the C++ `InvokeCallbackWithResult`. A multilogin request gets an
//!   error only from its access token request.
//! - The fake delegate of the token service tests shares its refresh tokens and
//!   auth errors with the token manager delegate. The manager reports to the
//!   delegate also the requests that a service call cancels. The test delegate
//!   skips that report when the service is already borrowed, since the caller
//!   holds it then. No test depends on that report. `FixAccountErrorIfPossible`
//!   runs its test callback after the service call has returned.
//! - `OAuth2AccessTokenFetcherImpl` is ported in [`oauth2_access_token_fetcher_impl`],
//!   with the network behind [`oauth2_access_token_fetcher_impl::TokenUrlLoader`].
//!   The Gaia histograms are recorded only when `gaia_histograms` is set, which is
//!   how `GaiaAccessTokenFetcher` differs. The RAPT errors of an invalid grant are
//!   mapped only when `chromeos_rapt_errors` is set. The message of a service error
//!   is the response body decoded with `String::from_utf8_lossy`.
//! - The `AccountPreviewDataFetcher` response body is `Option<Vec<u8>>`. The JSON is
//!   parsed only when the body is valid UTF-8: the fetcher does not set
//!   `JSON_REPLACE_INVALID_CHARACTERS`, so a body that is not UTF-8 counts as a
//!   failed parse.
//! - `REQUESTED_DATA_TYPES` always includes `Extensions`. The C++ header includes
//!   it only when `ENABLE_DICE_SUPPORT` is set.
//! - The `AccountManagementTypeMetricsRecorder` of the C++ constructor observes the
//!   `IdentityManager` when the refresh tokens are not loaded, and gets
//!   `OnRefreshTokensLoaded` and `OnIdentityManagerShutdown` through it. The Rust
//!   recorder observes nothing. It keeps an observing flag, reported by
//!   [`account_management_type_metrics_recorder::AccountManagementTypeMetricsRecorder::is_observing`].
//!   The caller forwards the two notifications to `on_refresh_tokens_loaded` and
//!   `on_identity_manager_shutdown`.
//! - `StartRequestForMultilogin` follows the `ENABLE_DICE_SUPPORT` branch of the
//!   C++ file in every build. The branch without DICE, which sends the refresh
//!   token alone, is not ported. The binding key functions of the service are
//!   present for the same reason.
//! - The `operator<<` overloads of `PrimaryAccountChangeEvent` are `fmt::Display`
//!   impls.

pub mod account_management_type_metrics_recorder;
pub mod account_preview_data_fetcher;
pub mod metrics;
pub mod oauth2_access_token_fetcher_impl;
pub mod oauth2_access_token_manager;
pub mod password_manager_interface;
pub mod primary_account_change_event;
pub mod profile_oauth2_token_service;
