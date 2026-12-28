// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/trusted_vault/trusted_vault_service_provider.{h,cc}`.

use components_user_manager_s1::account_id::AccountId;

/// `TrustedVaultServiceProvider`: finds the trusted vault service of an
/// account.
///
/// The C++ `Find` returns `trusted_vault::TrustedVaultService*`, which is given
/// by [`TrustedVaultServiceProvider::Service`]. Use
/// [`crate::provider_singleton::ProviderSingleton`] in place of the C++ `Get()`.
pub trait TrustedVaultServiceProvider {
    /// The service type that `find` returns.
    type Service: ?Sized;

    /// Returns the trusted vault service of `account_id`, or `None` if none is
    /// available. The reference is owned by the service infrastructure.
    fn find(&self, account_id: &AccountId) -> Option<&Self::Service>;
}
