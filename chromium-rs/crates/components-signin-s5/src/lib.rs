// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/signin/public/identity_manager/account_info.{h,cc}`: in [`account_info`].
//! - `components/signin/public/identity_manager/access_token_fetcher.{h,cc}`: in
//!   [`access_token_fetcher`].
//! - `components/signin/public/base/signin_client.{h,cc}`: in [`signin_client`].
//! - `components/signin/internal/identity_manager/profile_oauth2_token_service_observer.h`:
//!   in [`profile_oauth2_token_service_observer`].
//! - `sql/table_management_helpers.{h,cc}`: in [`table_management_helpers`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `account_info.h`: the Android JNI conversions, which are compiled only for
//!   Android. `operator==` on `AccountInfo` is deleted in C++, and is not
//!   ported. `kNoPictureURLFound` is [`account_info::NO_PICTURE_URL_FOUND`].
//! - `account_capabilities.h`: no crate has it. [`account_info::AccountInfo`]
//!   is generic over [`account_info::AccountCapabilitiesApi`], with the four
//!   methods that `AccountInfo` calls.
//! - `account_info.h` `AccountInfo::Builder` friends `AccountTrackerService` and
//!   `signin::DeserializeAccountInfo`: other crates. The two private
//!   `CreateWithPossiblyEmptyGaiaId*` functions are `pub` here, so that the
//!   friend in the other crate can call them.
//! - `signin_client.h`: the methods that return an object of a type that no
//!   crate has are associated types. `SigninClient` is a trait with the same
//!   default bodies as the C++. The base class data member is held by
//!   [`signin_client::SigninClientState`].
//! - `access_token_fetcher.h`: `Source::kDevice` (iOS only). `base::PassKey`
//!   of `SetFetchStartTime` is not modeled. The observer registration with the
//!   token service is not modeled: the embedder calls
//!   `on_refresh_token_available`.
//! - `access_token_fetcher.cc`: the identity check `DCHECK_EQ(request, ...)` in
//!   the consumer callbacks, since the token service passes no request handle
//!   back. The VLOG lines.
//! - `profile_oauth2_token_service_observer.h`: the iOS-only methods.
//! - `table_management_helpers.h`: nothing beyond the C++ functions.
//!
//! ## Tests not ported
//!
//! - `components/signin/public/identity_manager/account_info_unittest.cc`: the
//!   four `ConvertXxxJavaXxx` tests are compiled only for Android
//!   (`BUILDFLAG(IS_ANDROID)`). The other 21 tests are ported.
//!
//! Every other TEST and TEST_F of the three test files is ported.
//!
//! ## Differences from the C++
//!
//! - The C++ global `base::FeatureList` is read from the `FeatureList` that
//!   the caller passes to [`account_info::AccountInfoBuilder`] and to
//!   [`access_token_fetcher::AccessTokenFetcher`].
//! - `base::TimeTicks::Now()` is read from a [`chromium_base::time::Clock`].
//! - The C++ `base::UmaHistogram*` calls record into
//!   `components_signin_s2::signin_metrics::histograms()`.
//! - The tests of `table_management_helpers` run against a model of the
//!   database that is written in the test module, not against SQLite. It keeps
//!   the tables, columns, indexes and rows that the tests check. Its columns
//!   have no type checks, `PRIMARY KEY` is recorded but not enforced, and the
//!   `UPDATE` and `SELECT` statements with modifiers such as `WHERE` are
//!   prepared for their text only: they cannot run. The tests check only the
//!   text of those statements, as the C++ tests do.
//! - The tests of `access_token_fetcher` use a fake token service and a fake
//!   primary account manager, and call the fetcher's `on_*` methods where the
//!   C++ token service calls the consumer. A request that the C++ token service
//!   fails at once (no refresh token) is pending in the fake, and the test
//!   delivers its failure. The C++ `CHECK` death tests are `catch_unwind`
//!   checks of the panic message.
//! - The tests of `account_info` use a fake `AccountCapabilitiesApi` with the
//!   fields that `AccountCapabilitiesTestMutator` sets, and build the image of
//!   `gfx::test::CreateImage` from a `third_party_api` bitmap.

pub mod access_token_fetcher;
pub mod account_info;
pub mod profile_oauth2_token_service_observer;
pub mod signin_client;
pub mod table_management_helpers;
