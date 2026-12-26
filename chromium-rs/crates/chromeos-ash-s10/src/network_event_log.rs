// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_event_log.h` and `.cc`: short,
//! stable identifiers of networks for the logs.
//!
//! The C++ code looks up the `NetworkHandler` singleton. That class is not ported,
//! so the functions that need the network state handler take it as a parameter:
//! `None` means that the C++ `NetworkHandler::IsInitialized()` is false.

use chromeos_ash_s1::tether_constants::TYPE_TETHER;

/// `shill::kTypeWifi`.
pub const SHILL_TYPE_WIFI: &str = "wifi";
/// `shill::kTypeCellular`.
pub const SHILL_TYPE_CELLULAR: &str = "cellular";
/// `shill::kTypeVPN`.
pub const SHILL_TYPE_VPN: &str = "vpn";

const SERVICE_PREFIX: &str = "/service/";
const UNKNOWN_ID: &str = "<none>";

/// The part of `ash::NetworkState` that the log identifiers use.
pub trait NetworkStateView {
    /// `NetworkState::type()`, the Shill type such as "wifi" or "ethernet".
    fn network_type(&self) -> &str;
    /// `NetworkState::path()`, the Shill service path.
    fn path(&self) -> &str;
    /// `NetworkState::security_class()`.
    fn security_class(&self) -> &str;
    /// `NetworkState::network_technology()`.
    fn network_technology(&self) -> &str;
    /// `NetworkState::GetVpnProviderType()`.
    fn vpn_provider_type(&self) -> &str;
    /// `NetworkState::session_id()`: the Shill NetworkConfig session id, if set.
    fn session_id(&self) -> Option<i32>;
}

/// The part of `ash::NetworkStateHandler` that the log identifiers use.
pub trait NetworkStateHandlerView {
    /// `DefaultNetwork()`.
    fn default_network(&self) -> Option<&dyn NetworkStateView>;
    /// `GetNetworkState(service_path)`.
    fn get_network_state(&self, service_path: &str) -> Option<&dyn NetworkStateView>;
    /// `GetNetworkStateFromGuid(guid)`.
    fn get_network_state_from_guid(&self, guid: &str) -> Option<&dyn NetworkStateView>;
}

/// `NetworkId(network)`: a unique id such as "ethernet_0", "wifi_psk_1",
/// "cellular_LTE_2" or "vpn_openvpn_3". `None` gives "<none>".
pub fn network_id(network: Option<&dyn NetworkStateView>) -> String {
    let Some(network) = network else {
        return UNKNOWN_ID.to_owned();
    };
    let network_type = network.network_type();
    if network_type == TYPE_TETHER {
        // Tether uses a GUID for its service path. Use the first 8 bytes.
        let path = network.path().as_bytes();
        let end = path.len().min(8);
        return format!("{}_{}", network_type, String::from_utf8_lossy(&path[..end]));
    }
    // Test networks may not follow the Shill pattern, so use the path.
    let Some(remainder) = network.path().strip_prefix(SERVICE_PREFIX) else {
        return network.path().to_owned();
    };
    if network_type.is_empty() {
        return format!("service_{remainder}");
    }
    let mut result = format!("{network_type}_");
    if network_type == SHILL_TYPE_WIFI {
        result += &format!("{}_", network.security_class());
    } else if network_type == SHILL_TYPE_CELLULAR {
        result += &format!("{}_", network.network_technology());
    } else if network_type == SHILL_TYPE_VPN {
        result += &format!("{}_", network.vpn_provider_type());
    }
    result + remainder
}

/// `NetworkIdWithSession(network)`: as [`network_id`], with the session id, as in
/// "wifi_psk_1 sid=12" or "wifi_psk_1 sid=none".
pub fn network_id_with_session(network: Option<&dyn NetworkStateView>) -> String {
    let Some(network) = network else {
        return UNKNOWN_ID.to_owned();
    };
    let mut result = network_id(Some(network));
    match network.session_id() {
        Some(session_id) => result += &format!(" sid={session_id}"),
        None => result += " sid=none",
    }
    result
}

/// `DefaultNetworkIdWithSession()`: the id of the default network, or "<none>"
/// when there is no handler or no default network.
pub fn default_network_id_with_session(handler: Option<&dyn NetworkStateHandlerView>) -> String {
    let Some(handler) = handler else {
        return UNKNOWN_ID.to_owned();
    };
    network_id_with_session(handler.default_network())
}

/// `NetworkPathId(service_path)`: [`network_id`] of the network at `service_path`
/// if there is one, else "service_{id}" for "/service/{id}", else the path.
pub fn network_path_id(
    handler: Option<&dyn NetworkStateHandlerView>,
    service_path: &str,
) -> String {
    if let Some(handler) = handler {
        if let Some(network) = handler.get_network_state(service_path) {
            return network_id(Some(network));
        }
    }
    match service_path.strip_prefix(SERVICE_PREFIX) {
        Some(remainder) => format!("service_{remainder}"),
        None => service_path.to_owned(),
    }
}

/// `NetworkGuidId(guid)`: [`network_id`] of the network with `guid` if there is
/// one, else `guid`. An empty guid gives "<none>".
pub fn network_guid_id(handler: Option<&dyn NetworkStateHandlerView>, guid: &str) -> String {
    if guid.is_empty() {
        return UNKNOWN_ID.to_owned();
    }
    if let Some(handler) = handler {
        if let Some(network) = handler.get_network_state_from_guid(guid) {
            return network_id(Some(network));
        }
    }
    guid.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A network as Shill reports it, with the fields the ids use.
    #[derive(Clone, Default)]
    struct FakeNetwork {
        guid: String,
        path: String,
        network_type: String,
        security_class: String,
        network_technology: String,
        vpn_provider_type: String,
        session_id: Option<i32>,
    }

    impl NetworkStateView for FakeNetwork {
        fn network_type(&self) -> &str {
            &self.network_type
        }
        fn path(&self) -> &str {
            &self.path
        }
        fn security_class(&self) -> &str {
            &self.security_class
        }
        fn network_technology(&self) -> &str {
            &self.network_technology
        }
        fn vpn_provider_type(&self) -> &str {
            &self.vpn_provider_type
        }
        fn session_id(&self) -> Option<i32> {
            self.session_id
        }
    }

    /// The services of the test. The default network is "/service/0".
    #[derive(Default)]
    struct FakeHandler {
        services: BTreeMap<String, FakeNetwork>,
    }

    impl FakeHandler {
        fn add(&mut self, path: &str, guid: &str, network_type: &str) -> &mut FakeNetwork {
            self.services.insert(
                path.to_owned(),
                FakeNetwork {
                    guid: guid.to_owned(),
                    path: path.to_owned(),
                    network_type: network_type.to_owned(),
                    ..FakeNetwork::default()
                },
            );
            self.services.get_mut(path).expect("just inserted")
        }
    }

    impl NetworkStateHandlerView for FakeHandler {
        fn default_network(&self) -> Option<&dyn NetworkStateView> {
            self.get_network_state("/service/0")
        }
        fn get_network_state(&self, service_path: &str) -> Option<&dyn NetworkStateView> {
            self.services
                .get(service_path)
                .map(|n| n as &dyn NetworkStateView)
        }
        fn get_network_state_from_guid(&self, guid: &str) -> Option<&dyn NetworkStateView> {
            self.services
                .values()
                .find(|n| n.guid == guid)
                .map(|n| n as &dyn NetworkStateView)
        }
    }

    /// The default networks of the test (see FakeShillManagerClient).
    fn fixture() -> FakeHandler {
        let mut handler = FakeHandler::default();
        handler.add("/service/0", "ethernet_guid", "ethernet");
        handler
            .add("/service/1", "cellular_guid", "cellular")
            .network_technology = "LTE".to_owned();
        handler
            .add("/service/2", "wifi2_guid", "wifi")
            .security_class = "none".to_owned();
        handler
            .add("/service/3", "wifi3_guid", "wifi")
            .security_class = "wep".to_owned();
        handler
            .add("/service/4", "wifi4_guid", "wifi")
            .security_class = "802_1x".to_owned();
        handler
            .add("/service/5", "vpn5_guid", "vpn")
            .vpn_provider_type = "l2tpipsec".to_owned();
        handler
            .add("/service/6", "vpn6_guid", "vpn")
            .vpn_provider_type = "openvpn".to_owned();
        handler
    }

    fn network<'a>(handler: &'a FakeHandler, path: &str) -> &'a dyn NetworkStateView {
        handler
            .get_network_state(path)
            .expect("the test network exists")
    }

    #[test]
    fn network_id_test() {
        let handler = fixture();
        assert_eq!("<none>", super::network_id(None));
        assert_eq!(
            "ethernet_0",
            super::network_id(Some(network(&handler, "/service/0")))
        );
        assert_eq!(
            "cellular_LTE_1",
            super::network_id(Some(network(&handler, "/service/1")))
        );
        assert_eq!(
            "wifi_none_2",
            super::network_id(Some(network(&handler, "/service/2")))
        );
        assert_eq!(
            "wifi_wep_3",
            super::network_id(Some(network(&handler, "/service/3")))
        );
        assert_eq!(
            "wifi_802_1x_4",
            super::network_id(Some(network(&handler, "/service/4")))
        );
        assert_eq!(
            "vpn_l2tpipsec_5",
            super::network_id(Some(network(&handler, "/service/5")))
        );
        assert_eq!(
            "vpn_openvpn_6",
            super::network_id(Some(network(&handler, "/service/6")))
        );
    }

    #[test]
    fn network_id_with_session_test() {
        let mut handler = fixture();
        assert_eq!("<none>", network_id_with_session(None));
        assert_eq!(
            "ethernet_0 sid=none",
            default_network_id_with_session(Some(&handler))
        );
        assert_eq!(None, network(&handler, "/service/2").session_id());
        assert_eq!(
            "wifi_none_2 sid=none",
            network_id_with_session(Some(network(&handler, "/service/2")))
        );
        handler
            .services
            .get_mut("/service/2")
            .expect("exists")
            .session_id = Some(17);
        assert_eq!(Some(17), network(&handler, "/service/2").session_id());
        assert_eq!(
            "wifi_none_2 sid=17",
            network_id_with_session(Some(network(&handler, "/service/2")))
        );
    }

    #[test]
    fn network_path_id_test() {
        let handler = fixture();
        let h = Some(&handler as &dyn NetworkStateHandlerView);
        assert_eq!("ethernet_0", super::network_path_id(h, "/service/0"));
        assert_eq!("cellular_LTE_1", super::network_path_id(h, "/service/1"));
        assert_eq!("wifi_none_2", super::network_path_id(h, "/service/2"));
        assert_eq!("wifi_wep_3", super::network_path_id(h, "/service/3"));
        assert_eq!("wifi_802_1x_4", super::network_path_id(h, "/service/4"));
        assert_eq!("vpn_l2tpipsec_5", super::network_path_id(h, "/service/5"));
        assert_eq!("vpn_openvpn_6", super::network_path_id(h, "/service/6"));
        assert_eq!("service_7", super::network_path_id(h, "/service/7"));
        assert_eq!(
            "service_invalid_path",
            super::network_path_id(h, "service_invalid_path")
        );
    }

    #[test]
    fn network_guid_id_test() {
        let handler = fixture();
        let h = Some(&handler as &dyn NetworkStateHandlerView);
        assert_eq!("ethernet_0", super::network_guid_id(h, "ethernet_guid"));
        assert_eq!("cellular_LTE_1", super::network_guid_id(h, "cellular_guid"));
        assert_eq!("wifi_none_2", super::network_guid_id(h, "wifi2_guid"));
        assert_eq!("wifi_wep_3", super::network_guid_id(h, "wifi3_guid"));
        assert_eq!("wifi_802_1x_4", super::network_guid_id(h, "wifi4_guid"));
        assert_eq!("vpn_l2tpipsec_5", super::network_guid_id(h, "vpn5_guid"));
        assert_eq!("vpn_openvpn_6", super::network_guid_id(h, "vpn6_guid"));
        assert_eq!("wifi99_guid", super::network_guid_id(h, "wifi99_guid"));
    }
}
