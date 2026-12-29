// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/sync/sync_service_provider.{h,cc}`.

use components_user_manager_s1::account_id::AccountId;

/// `SyncServiceProvider`: finds the sync service of an account.
///
/// The C++ `Find` returns `syncer::SyncService*`, owned by the BrowserContext
/// keyed service infrastructure. The type of the service is the associated
/// type [`SyncServiceProvider::Service`], so this crate does not depend on the
/// sync crate. Use [`crate::provider_singleton::ProviderSingleton`] in place of
/// the C++ `Get()`.
pub trait SyncServiceProvider {
    /// The sync service type that `find` returns.
    type Service: ?Sized;

    /// Returns the sync service associated with `account_id`, or `None` if none
    /// is available. The reference is owned by the service infrastructure.
    fn find(&self, account_id: &AccountId) -> Option<&Self::Service>;
}
