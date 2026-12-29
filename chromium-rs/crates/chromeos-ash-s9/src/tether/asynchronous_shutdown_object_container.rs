// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/asynchronous_shutdown_object_container.h`.
//!
//! The container gives the objects that are shut down asynchronously. The
//! implementation is not in this slice, so this is the interface.

use chromeos_ash_s5::tether::tether_host_fetcher::TetherHostFetcher;
use chromeos_ash_s8::tether::disconnect_tethering_request_sender::DisconnectTetheringRequestSender;

use super::host_connection::Factory;
use super::tether_host::PresenceDevice;

/// `AsynchronousShutdownObjectContainer`. `P` is the presence device type.
///
/// `NetworkConfigurationRemover` and `WifiHotspotDisconnector` are classes that
/// no crate has, so they are associated types.
pub trait AsynchronousShutdownObjectContainer<P: PresenceDevice> {
    type NetworkConfigurationRemover: ?Sized;
    type WifiHotspotDisconnector: ?Sized;

    /// Shuts the objects down. `shutdown_complete_callback` runs when they are
    /// all shut down.
    fn shutdown(&self, shutdown_complete_callback: Box<dyn FnOnce()>);

    fn tether_host_fetcher(&self) -> &TetherHostFetcher;

    fn disconnect_tethering_request_sender(&self) -> &dyn DisconnectTetheringRequestSender;

    fn network_configuration_remover(&self) -> &Self::NetworkConfigurationRemover;

    fn wifi_hotspot_disconnector(&self) -> &Self::WifiHotspotDisconnector;

    fn host_connection_factory(&self) -> &dyn Factory<P>;
}
