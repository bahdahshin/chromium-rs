// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `ash/webui/diagnostics_ui/mojom/network_health_provider.mojom`
//! that the networking log reads. No crate ports that mojom, so these are
//! plain Rust types with the same fields.

/// `mojom::AuthenticationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthenticationType {
    None,
    /// `k8021x` in C++.
    K8021x,
}

/// `mojom::NetworkState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkState {
    Online,
    Connected,
    Portal,
    Connecting,
    NotConnected,
    Disabled,
}

/// `mojom::NetworkType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkType {
    Cellular,
    Ethernet,
    WiFi,
    Unsupported,
}

/// `mojom::RoamingState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoamingState {
    None,
    Roaming,
    Home,
}

/// `mojom::LockType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockType {
    None,
    SimPin,
    SimPuk,
    NetworkPin,
}

/// `mojom::SecurityType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecurityType {
    None,
    Wep8021x,
    WepPsk,
    WpaEap,
    WpaPsk,
}

/// `mojom::CellularStateProperties`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellularStateProperties {
    pub iccid: String,
    pub eid: String,
    pub network_technology: String,
    pub roaming: bool,
    pub roaming_state: RoamingState,
    pub signal_strength: i32,
    pub sim_locked: bool,
    pub lock_type: LockType,
}

/// `mojom::EthernetStateProperties`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EthernetStateProperties {
    pub authentication: AuthenticationType,
}

/// `mojom::WiFiStateProperties`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WiFiStateProperties {
    pub signal_strength: i32,
    pub frequency: i32,
    pub ssid: String,
    pub bssid: String,
    pub security: SecurityType,
}

/// `mojom::NetworkTypeProperties`, a union.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkTypeProperties {
    Cellular(CellularStateProperties),
    Ethernet(EthernetStateProperties),
    WiFi(WiFiStateProperties),
}

/// `mojom::IPConfigProperties`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IpConfigProperties {
    pub name_servers: Option<Vec<String>>,
    pub routing_prefix: i32,
    pub gateway: Option<String>,
    pub ip_address: Option<String>,
}

/// `mojom::Network`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    pub state: NetworkState,
    pub network_type: NetworkType,
    pub type_properties: Option<NetworkTypeProperties>,
    pub observer_guid: String,
    pub name: String,
    pub mac_address: Option<String>,
    pub ip_config: Option<IpConfigProperties>,
}
