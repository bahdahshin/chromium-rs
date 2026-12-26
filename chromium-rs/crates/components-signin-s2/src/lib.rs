// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of Chromium's `components/signin/public`: the signin
//! metrics of `base`, and the account and primary account mutators of
//! `identity_manager`.
//!
//! ## Files ported
//!
//! - `components/signin/public/base/signin_metrics.h` and `signin_metrics.cc`:
//!   [`signin_metrics`].
//! - `components/signin/public/identity_manager/accounts_mutator.h`:
//!   [`accounts_mutator`].
//! - `components/signin/public/identity_manager/primary_account_mutator.h`:
//!   [`primary_account_mutator`].
//!
//! ## Not ported
//!
//! - Logging: the `VLOG(1)` in `RecordSigninUserActionForAccessPoint` and the
//!   `NOTIMPLEMENTED()` in `GetPromoActionHistogramSuffix` are left out. The
//!   `CHECK` in `LogSigninFunnelEvent` is kept, as an assertion.
//! - The Windows-only and macOS-only code: there is none in these files.
//! - The Android and iOS code is ported, although the C++ compiles it only on
//!   those systems. It is plain data and histogram names, with no platform calls.
//! - The implementations of the `AccountsMutator` and `PrimaryAccountMutator`
//!   interfaces are in other crates (the `IdentityManager` implementation).
//!
//! ## Tests not ported
//!
//! The tests of the two mutator interfaces exercise the `IdentityManager`
//! implementation through `IdentityTestEnvironment`. The interfaces in this crate
//! have no logic of their own, so these tests have nothing to check here. They
//! belong with that implementation.
//!
//! - `accounts_mutator_unittest.cc`:
//!   `AccountsMutatorTest.Basic`, `UpdateAccountInfo`,
//!   `AddOrUpdateAccount_AddNewAccount`, `AddOrUpdateAccount_UpdateExistingAccount`,
//!   `InvalidateRefreshTokenForPrimaryAccount_WithPrimaryAccount`,
//!   `InvalidateRefreshTokenForPrimaryAccount_WithPrimaryAndSecondaryAccounts`,
//!   `InvalidateRefreshTokenForPrimaryAccount_WithoutPrimaryAccount`
//!   (line 449), `RemoveAccount_NonExistingAccount`, `RemoveAccount_ExistingAccount`,
//!   `RemoveAllAccounts`, `UpdateAccessTokenFromSource`, `RemoveRefreshTokenFromSource`,
//!   `AccountsMutatorTest.MoveAccount`, `ExplicitBrowserSigninAccountsMutatorTest.MoveAccount`
//!   and `ExplicitBrowserSigninAccountsMutatorTest.RemoveAccountCopiesAccountId`.
//! - `primary_account_mutator_unittest.cc`:
//!   `PrimaryAccountMutatorTest.SetPrimaryAccount_Signin`, `SetPrimaryAccount_Sync`,
//!   `SetPrimaryAccount_FromOnPrimaryAccountChangedObserver`, `SetPrimaryAccount_NoAccount`,
//!   `SetPrimaryAccount_UnknownAccount`, `SetPrimaryAccount_AlreadyHasPrimaryAccount`,
//!   `SetPrimaryAccount_AlreadyHasNonSyncPrimaryAccount`,
//!   `SetPrimaryAccount_SettingPrimaryAccountForbidden`, `ClearPrimaryAccount_NotSignedIn`,
//!   `ClearPrimaryAccount`, `RevokeSyncConsent`, `ClearPrimaryAccount_SigninOnly`,
//!   `RemovePrimaryAccountButKeepTokens_NotSignedIn`, `RemovePrimaryAccountButKeepTokens`
//!   and `RemovePrimaryAccountButKeepTokens_SigninOnly`.
//!
//! The tests of `signin_metrics_unittest.cc` are all ported.
//!
//! ## Differences from the C++
//!
//! - The histograms and user actions are recorded on the current thread, and
//!   the functions that read them are [`signin_metrics::histograms`] and
//!   [`signin_metrics::user_actions`]. The C++ writes to the global UMA
//!   histograms. Each sample is the number that the C++ records: the enum value,
//!   0 or 1 for a boolean, and milliseconds for a time. Bucket limits are not
//!   applied.
//! - `base::HistogramTester::GetTotalCountForPrefix` cannot list histogram names,
//!   so the test counts the names that it records.
//! - Enum values lose the `k` prefix, and `kMaxValue` is the constant `MAX_VALUE`.
//!   `ProfileSignout::kTest` and `kPrefChanged` have the same value, so `PrefChanged`
//!   is the variant and `TEST` the constant.
//! - `NOTREACHED()` panics in every build, as the C++ macro stops the program in
//!   every build. The C++ `GetPromoActionHistogramSuffix` has no return after its
//!   `NOTREACHED()`, and the Rust version returns the never type there. See
//!   [`signin_metrics::log_signin_funnel_event`] for the `CHECK`.
//! - `ProfileMetricsService` is the type from `components-optimization-guide-s1`.
//!   It records to the histograms it was created with.
//! - `const TokenBindingInfo& info = {}` has no default in Rust. Callers without
//!   token binding pass `&TokenBindingInfo::default()`.
//! - `base::OnceClosure` is `Option<Box<dyn FnOnce()>>`, and the C++ null
//!   callback is `None`.
//! - The mutator interfaces take `&mut self`. The C++ methods are not `const`.

pub mod accounts_mutator;
pub mod primary_account_mutator;
pub mod signin_metrics;
