// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/udp_net_log_parameters.{h,cc}`: the NetLog parameters
//! of UDP data transfers and of a UDP connect.

use std::collections::BTreeMap;

use chromium_base::value::{Dict, Value};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_capture_mode::{net_log_capture_includes_socket_bytes, NetLogCaptureMode};
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use net_log_s1::net_log_values::net_log_binary_value;

/// `NetLogUDPDataTransferParams`. The C++ reads `byte_count` bytes from a
/// pointer; here `bytes` is the slice of those bytes, and the caller passes a
/// slice of that length. The bytes are kept only when the capture mode
/// includes socket bytes. `address` is optional, as the C++ pointer is.
fn net_log_udp_data_transfer_params(
    byte_count: i32,
    bytes: &[u8],
    address: Option<&IPEndPoint>,
    capture_mode: NetLogCaptureMode,
) -> Dict {
    let mut dict: Dict = BTreeMap::from([("byte_count".to_string(), Value::Int(byte_count))]);
    if net_log_capture_includes_socket_bytes(capture_mode) {
        dict.insert("bytes".to_string(), net_log_binary_value(bytes));
    }
    if let Some(address) = address {
        dict.insert("address".to_string(), Value::String(address.to_string()));
    }
    dict
}

/// `NetLogUDPConnectParams`: the address, and the network the socket is bound
/// to, unless that is `INVALID_NETWORK_HANDLE`.
fn net_log_udp_connect_params(address: &IPEndPoint, network: NetworkHandle) -> Dict {
    let mut dict: Dict =
        BTreeMap::from([("address".to_string(), Value::String(address.to_string()))]);
    if network != INVALID_NETWORK_HANDLE {
        // `static_cast<int>(network)`: the value is cut to 32 bits, as in C++.
        dict.insert("bound_to_network".to_string(), Value::Int(network as i32));
    }
    dict
}

/// `NetLogUDPDataTransfer(net_log, type, byte_count, bytes, address)`.
pub fn net_log_udp_data_transfer(
    net_log: &NetLogWithSource<'_>,
    event_type: NetLogEventType,
    byte_count: i32,
    bytes: &[u8],
    address: Option<&IPEndPoint>,
) {
    net_log.add_entry_with_capture_mode(event_type, NetLogEventPhase::None, |capture_mode| {
        net_log_udp_data_transfer_params(byte_count, bytes, address, capture_mode)
    });
}

/// `CreateNetLogUDPConnectParams(address, network)`.
pub fn create_net_log_udp_connect_params(address: &IPEndPoint, network: NetworkHandle) -> Dict {
    net_log_udp_connect_params(address, network)
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::ip_address::IPAddress;

    fn address() -> IPEndPoint {
        IPEndPoint::new(IPAddress::from_ipv4(127, 0, 0, 1), 53, None)
    }

    #[test]
    fn connect_params_without_network_have_no_bound_entry() {
        let dict = create_net_log_udp_connect_params(&address(), INVALID_NETWORK_HANDLE);
        assert_eq!(dict.len(), 1);
        assert_eq!(
            dict.get("address"),
            Some(&Value::String("127.0.0.1:53".to_string()))
        );
    }

    #[test]
    fn connect_params_with_network_cut_to_32_bits() {
        let network: NetworkHandle = 0x1_0000_0007;
        let dict = create_net_log_udp_connect_params(&address(), network);
        assert_eq!(dict.get("bound_to_network"), Some(&Value::Int(7)));
    }
}
