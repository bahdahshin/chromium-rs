// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `AccountInfoGetter`, from `components/autofill/core/browser/payments/account_info_getter.h`.

use components_signin_s5::account_info::CoreAccountInfo;

/// `AccountInfoGetter`: the account information that Autofill uses.
pub trait AccountInfoGetter {
    /// `GetAccountInfoForPaymentsServer()`: the account to use with the Payments
    /// server. The account can be empty if the server should not use one.
    fn get_account_info_for_payments_server(&self) -> CoreAccountInfo;

    /// `IsSyncFeatureEnabledForPaymentsServerMetrics()`: true only when the user
    /// is signed in and has the sync feature enabled. It is for metrics, or for
    /// a call to the Payments server that only changes metrics.
    fn is_sync_feature_enabled_for_payments_server_metrics(&self) -> bool;
}
