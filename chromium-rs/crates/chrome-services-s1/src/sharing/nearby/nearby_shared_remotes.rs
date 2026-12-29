// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/nearby_shared_remotes.{h,cc}`.
//!
//! The C++ keeps one instance in a global raw pointer. Here it is an `Rc` in
//! thread-local storage, so the instance is used on one thread. The C++
//! `mojo::SharedRemote` is a `Remote`, which is bound on one sequence.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::Remote;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::firewall_hole::FirewallHoleFactory;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::mdns::MdnsManager;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::tcp_socket_factory::TcpSocketFactory;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::webrtc::{
    IceConfigFetcher, MdnsResponderFactory,
};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::webrtc_signaling_messenger::WebRtcSignalingMessenger;
use chromium_mojom::chromeos::ash::services::wifi_direct::public::mojom::wifi_direct_manager::WifiDirectManager;
use chromium_mojom::chromeos::services::network_config::public::mojom::cros_network_config::CrosNetworkConfig;
use chromium_mojom::device::bluetooth::public::mojom::adapter::Adapter;
use chromium_mojom::services::network::public::mojom::p2p::P2PSocketManager;

/// `nearby::NearbySharedRemotes`. Each remote is `None` until it is set, as an
/// unbound `mojo::SharedRemote` is.
#[derive(Default)]
pub struct NearbySharedRemotes {
    pub bluetooth_adapter: Option<Remote<dyn Adapter>>,
    pub socket_manager: Option<Remote<dyn P2PSocketManager>>,
    pub mdns_responder_factory: Option<Remote<dyn MdnsResponderFactory>>,
    pub webrtc_signaling_messenger: Option<Remote<dyn WebRtcSignalingMessenger>>,
    pub ice_config_fetcher: Option<Remote<dyn IceConfigFetcher>>,
    pub cros_network_config: Option<Remote<dyn CrosNetworkConfig>>,
    pub firewall_hole_factory: Option<Remote<dyn FirewallHoleFactory>>,
    pub tcp_socket_factory: Option<Remote<dyn TcpSocketFactory>>,
    pub mdns_manager: Option<Remote<dyn MdnsManager>>,
    pub wifi_direct_manager: Option<Remote<dyn WifiDirectManager>>,
    pub wifi_direct_firewall_hole_factory: Option<Remote<dyn FirewallHoleFactory>>,
}

thread_local! {
    /// `g_instance`.
    static INSTANCE: RefCell<Option<Rc<NearbySharedRemotes>>> = const { RefCell::new(None) };
}

impl NearbySharedRemotes {
    /// `NearbySharedRemotes()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GetInstance()`: the instance set on this thread, or `None`.
    pub fn get_instance() -> Option<Rc<NearbySharedRemotes>> {
        INSTANCE.with(|instance| instance.borrow().clone())
    }

    /// `SetInstance(instance)`. Passing `None` clears it.
    pub fn set_instance(instance: Option<Rc<NearbySharedRemotes>>) {
        INSTANCE.with(|slot| *slot.borrow_mut() = instance);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_get_instance() {
        assert!(NearbySharedRemotes::get_instance().is_none());
        let remotes = Rc::new(NearbySharedRemotes::new());
        NearbySharedRemotes::set_instance(Some(remotes.clone()));
        let Some(found) = NearbySharedRemotes::get_instance() else {
            panic!("instance should be set");
        };
        assert!(Rc::ptr_eq(&found, &remotes));
        assert!(found.bluetooth_adapter.is_none());
        NearbySharedRemotes::set_instance(None);
        assert!(NearbySharedRemotes::get_instance().is_none());
    }
}
