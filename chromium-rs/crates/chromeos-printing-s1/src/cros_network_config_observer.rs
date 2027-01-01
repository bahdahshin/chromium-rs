// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/services/network_config/public/cpp/
//! cros_network_config_observer.h` and `.cc`.
//!
//! The C++ class implements the mojom observer with empty methods, so that a
//! derived observer overrides only the methods it needs. In Rust the class is
//! the [`CrosNetworkConfigObserver`] struct with empty methods. A Rust observer
//! that needs some of the notifications implements the mojom trait itself.

use chromium_mojom::chromeos::services::network_config::public::mojom::cros_network_config::{
    CrosNetworkConfigObserver as CrosNetworkConfigObserverInterface, NetworkStateProperties,
};

/// Observer of the network state with empty methods. See the module
/// documentation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CrosNetworkConfigObserver;

impl CrosNetworkConfigObserverInterface for CrosNetworkConfigObserver {
    fn on_active_networks_changed(&self, _networks: Vec<NetworkStateProperties>) {}

    fn on_network_state_changed(&self, _network: NetworkStateProperties) {}

    fn on_network_state_list_changed(&self) {}

    fn on_device_state_list_changed(&self) {}

    fn on_vpn_providers_changed(&self) {}

    fn on_network_certificates_changed(&self) {}

    fn on_policies_applied(&self, _userhash: String) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_observer_accepts_every_notification() {
        let observer = CrosNetworkConfigObserver;
        let interface: &dyn CrosNetworkConfigObserverInterface = &observer;
        interface.on_active_networks_changed(Vec::new());
        interface.on_network_state_list_changed();
        interface.on_device_state_list_changed();
        interface.on_vpn_providers_changed();
        interface.on_network_certificates_changed();
        interface.on_policies_applied("userhash".to_owned());
    }
}
