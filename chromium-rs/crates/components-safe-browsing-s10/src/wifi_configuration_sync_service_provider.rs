// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `chromeos/ash/components/sync_wifi/wifi_configuration_sync_service_provider.{h,cc}`.

use components_user_manager_s1::account_id::AccountId;

/// `WifiConfigurationSyncServiceProvider`: finds the Wi-Fi configuration sync
/// service of an account.
///
/// The C++ `Find` returns `sync_wifi::WifiConfigurationSyncService*`, which is
/// given by [`WifiConfigurationSyncServiceProvider::Service`]. Use
/// [`crate::provider_singleton::ProviderSingleton`] in place of the C++ `Get()`.
pub trait WifiConfigurationSyncServiceProvider {
    /// The service type that `find` returns.
    type Service: ?Sized;

    /// Returns the service of `account_id`, or `None` if none exists. The
    /// service is not created on demand. The reference is owned by the service
    /// infrastructure.
    fn find(&self, account_id: &AccountId) -> Option<&Self::Service>;
}
