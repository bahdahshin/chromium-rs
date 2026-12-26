// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/sync_wifi/synced_network_updater.h`.

use chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics;

/// Applies the updates of synced networks to the local networking stack.
///
/// `NetworkIdentifier` is not in any crate, so it is an associated type.
pub trait SyncedNetworkUpdater {
    /// `ash::sync_wifi::NetworkIdentifier`.
    type NetworkIdentifier: ?Sized;

    fn add_or_update_network(&self, specifics: &WifiConfigurationSpecifics);

    fn remove_network(&self, id: &Self::NetworkIdentifier);

    /// Whether an update of the network with `network_guid` is in progress.
    fn is_update_in_progress(&self, network_guid: &str) -> bool;
}
