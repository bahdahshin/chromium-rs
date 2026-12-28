// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/public/cpp/network_interface_mojom_traits.{h,cc}.
//!
//! The C++ `ip_address_mojom_traits.{h,cc}` is not in this slice. Its `Read` is
//! ported here as far as this file needs it: an address of 0, 4 or 16 bytes is
//! read, and any other size is rejected, as in that `Read`.

use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as wire_ip_address;
use chromium_mojom::services::network::public::mojom::network_change_manager::{
    ConnectionCost as wire_connection_cost, ConnectionType as wire_connection_type,
};
use chromium_mojom::services::network::public::mojom::network_interface::NetworkInterface as wire;
use net_base_s1::ip_address::IPAddress;
use net_base_s5::network_change_notifier::{ConnectionCost, ConnectionType};
use net_base_s5::network_interfaces::NetworkInterface;

/// `EnumTraits<network::mojom::ConnectionType, net::NetworkChangeNotifier::ConnectionType>::ToMojom`.
pub fn connection_type_to_mojom(input: ConnectionType) -> wire_connection_type {
    match input {
        ConnectionType::Unknown => wire_connection_type::CONNECTION_UNKNOWN,
        ConnectionType::Ethernet => wire_connection_type::CONNECTION_ETHERNET,
        ConnectionType::Wifi => wire_connection_type::CONNECTION_WIFI,
        ConnectionType::Cellular2G => wire_connection_type::CONNECTION_2G,
        ConnectionType::Cellular3G => wire_connection_type::CONNECTION_3G,
        ConnectionType::Cellular4G => wire_connection_type::CONNECTION_4G,
        ConnectionType::Cellular5G => wire_connection_type::CONNECTION_5G,
        ConnectionType::None => wire_connection_type::CONNECTION_NONE,
        ConnectionType::Bluetooth => wire_connection_type::CONNECTION_BLUETOOTH,
    }
}

/// `EnumTraits<network::mojom::ConnectionType, net::NetworkChangeNotifier::ConnectionType>::FromMojom`.
pub fn connection_type_from_mojom(input: wire_connection_type) -> ConnectionType {
    match input {
        wire_connection_type::CONNECTION_UNKNOWN => ConnectionType::Unknown,
        wire_connection_type::CONNECTION_ETHERNET => ConnectionType::Ethernet,
        wire_connection_type::CONNECTION_WIFI => ConnectionType::Wifi,
        wire_connection_type::CONNECTION_2G => ConnectionType::Cellular2G,
        wire_connection_type::CONNECTION_3G => ConnectionType::Cellular3G,
        wire_connection_type::CONNECTION_4G => ConnectionType::Cellular4G,
        wire_connection_type::CONNECTION_5G => ConnectionType::Cellular5G,
        wire_connection_type::CONNECTION_NONE => ConnectionType::None,
        wire_connection_type::CONNECTION_BLUETOOTH => ConnectionType::Bluetooth,
    }
}

/// `EnumTraits<network::mojom::ConnectionCost, net::NetworkChangeNotifier::ConnectionCost>::ToMojom`.
pub fn connection_cost_to_mojom(input: ConnectionCost) -> wire_connection_cost {
    match input {
        ConnectionCost::Unknown => wire_connection_cost::kUnknown,
        ConnectionCost::Unmetered => wire_connection_cost::kUnmetered,
        ConnectionCost::Metered => wire_connection_cost::kMetered,
    }
}

/// `EnumTraits<network::mojom::ConnectionCost, net::NetworkChangeNotifier::ConnectionCost>::FromMojom`.
pub fn connection_cost_from_mojom(input: wire_connection_cost) -> ConnectionCost {
    match input {
        wire_connection_cost::kUnknown => ConnectionCost::Unknown,
        wire_connection_cost::kUnmetered => ConnectionCost::Unmetered,
        wire_connection_cost::kMetered => ConnectionCost::Metered,
    }
}

/// The `IPAddress` traits, as far as `NetworkInterface` uses them: the bytes go
/// into the mojom struct as they are.
pub fn ip_address_to_mojom(address: &IPAddress) -> wire_ip_address {
    wire_ip_address {
        address_bytes: address.bytes().span().to_vec(),
    }
}

/// The `IPAddress` traits' `Read`: an address of 0, 4 or 16 bytes. Any other
/// size is not a valid address, and the message is rejected.
pub fn ip_address_from_mojom(input: &wire_ip_address) -> Option<IPAddress> {
    let size = input.address_bytes.len();
    if size != 0 && size != IPAddress::IPV4_ADDRESS_SIZE && size != IPAddress::IPV6_ADDRESS_SIZE {
        return None;
    }
    Some(IPAddress::new(&input.address_bytes))
}

/// The getters of `StructTraits<NetworkInterfaceDataView, NetworkInterface>`.
pub fn network_interface_to_mojom(network: &NetworkInterface) -> wire {
    wire {
        name: network.name.clone(),
        friendly_name: network.friendly_name.clone(),
        interface_index: network.interface_index,
        r#type: connection_type_to_mojom(network.connection_type),
        address: ip_address_to_mojom(&network.address),
        prefix_length: network.prefix_length,
        ip_address_attributes: network.ip_address_attributes,
        mac_address: network.mac_address,
    }
}

/// `StructTraits<NetworkInterfaceDataView, NetworkInterface>::Read`. Returns
/// `None` if the address is not valid.
pub fn network_interface_from_mojom(input: wire) -> Option<NetworkInterface> {
    let address = ip_address_from_mojom(&input.address)?;
    Some(NetworkInterface {
        name: input.name,
        friendly_name: input.friendly_name,
        interface_index: input.interface_index,
        connection_type: connection_type_from_mojom(input.r#type),
        address,
        prefix_length: input.prefix_length,
        ip_address_attributes: input.ip_address_attributes,
        mac_address: input.mac_address,
    })
}
