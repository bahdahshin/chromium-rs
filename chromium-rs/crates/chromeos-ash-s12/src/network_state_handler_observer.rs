// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_state_handler_observer.{h,cc}`.
//!
//! The C++ class has only empty virtual methods, so it is a trait whose methods
//! all have empty default bodies. `NetworkState`, `DeviceState` and
//! `NetworkState::PortalState` are declared in `network_state.h`, which is in no
//! crate. The trait takes them as associated types. A C++ `const NetworkState*`
//! that may be null is an `Option`.
//!
//! `base::ScopedObservation` is the caller's registration helper, so it is not
//! ported here.

use crate::network_type_pattern::NetworkTypePattern;

/// `ash::NetworkStateHandlerObserver`.
pub trait NetworkStateHandlerObserver {
    /// `NetworkState`, from `network_state.h`.
    type NetworkState: ?Sized;
    /// `DeviceState`, from `device_state.h`.
    type DeviceState: ?Sized;
    /// `NetworkState::PortalState`.
    type PortalState: Copy;

    /// The list of networks changed.
    fn network_list_changed(&mut self) {}

    /// The list of devices changed.
    fn device_list_changed(&mut self) {}

    /// The default network changed. `network` is `None` when there is no longer a
    /// default network.
    fn default_network_changed(&mut self, _network: Option<&Self::NetworkState>) {}

    /// The portal state or the proxy configuration of the default network changed.
    /// `default_network` may be `None`, and then `portal_state` is unknown.
    fn portal_state_changed(
        &mut self,
        _default_network: Option<&Self::NetworkState>,
        _portal_state: Self::PortalState,
    ) {
    }

    /// The connection state of `network` changed.
    fn network_connection_state_changed(&mut self, _network: &Self::NetworkState) {}

    /// The connection state of a current or previously active network changed.
    fn active_networks_changed(&mut self, _active_networks: &[&Self::NetworkState]) {}

    /// One or more properties of `network` were updated.
    fn network_properties_updated(&mut self, _network: &Self::NetworkState) {}

    /// One or more properties of `device` were updated.
    fn device_properties_updated(&mut self, _device: &Self::DeviceState) {}

    /// A scan for a given network type was requested.
    fn scan_requested(&mut self, _type: &NetworkTypePattern) {}

    /// A scan for `device` started.
    fn scan_started(&mut self, _device: &Self::DeviceState) {}

    /// A scan for `device` completed.
    fn scan_completed(&mut self, _device: &Self::DeviceState) {}

    /// A network updated its identifiers (path and GUID).
    fn network_identifier_transitioned(
        &mut self,
        _old_service_path: &str,
        _new_service_path: &str,
        _old_guid: &str,
        _new_guid: &str,
    ) {
    }

    /// The DHCP hostname changed.
    fn hostname_changed(&mut self, _hostname: &str) {}

    /// Called just before the handler is destroyed, so that observers can stop
    /// observing.
    fn on_shutting_down(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An observer that overrides nothing, so every method is the default.
    struct Silent;

    impl NetworkStateHandlerObserver for Silent {
        type NetworkState = str;
        type DeviceState = str;
        type PortalState = u8;
    }

    /// An observer that counts the calls it overrides.
    #[derive(Default)]
    struct Counting {
        network_list: usize,
        shutting_down: usize,
    }

    impl NetworkStateHandlerObserver for Counting {
        type NetworkState = str;
        type DeviceState = str;
        type PortalState = u8;

        fn network_list_changed(&mut self) {
            self.network_list += 1;
        }

        fn on_shutting_down(&mut self) {
            self.shutting_down += 1;
        }
    }

    #[test]
    fn default_methods_do_nothing() {
        let mut silent = Silent;
        silent.network_list_changed();
        silent.default_network_changed(None);
        silent.portal_state_changed(None, 0);
        silent.network_connection_state_changed("n");
        silent.active_networks_changed(&["n"]);
        silent.scan_requested(&NetworkTypePattern::wifi());
        silent.network_identifier_transitioned("/a", "/b", "g1", "g2");
        silent.hostname_changed("host");
        silent.on_shutting_down();
    }

    #[test]
    fn overridden_methods_are_called() {
        let mut counting = Counting::default();
        counting.network_list_changed();
        counting.network_list_changed();
        counting.on_shutting_down();
        counting.device_list_changed();
        assert_eq!(counting.network_list, 2);
        assert_eq!(counting.shutting_down, 1);
    }
}
