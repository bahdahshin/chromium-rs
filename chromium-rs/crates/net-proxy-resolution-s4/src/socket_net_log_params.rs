// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/socket_net_log_params.{h,cc}`: the NetLog parameters
//! of socket errors and of the endpoints of a socket.

use std::collections::BTreeMap;

use chromium_base::value::{Dict, Value};
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_event_type::NetLogEventType;

/// `NetLogSocketErrorParams(net_error, os_error)`.
pub fn net_log_socket_error_params(net_error: i32, os_error: i32) -> Dict {
    BTreeMap::from([
        ("net_error".to_string(), Value::Int(net_error)),
        ("os_error".to_string(), Value::Int(os_error)),
    ])
}

/// `NetLogSocketError(net_log, type, net_error, os_error)`: adds an event of
/// `event_type` with the error codes as parameters.
pub fn net_log_socket_error(
    net_log: &NetLogWithSource<'_>,
    event_type: NetLogEventType,
    net_error: i32,
    os_error: i32,
) {
    net_log.add_event_with_params(event_type, || {
        net_log_socket_error_params(net_error, os_error)
    });
}

/// `CreateNetLogHostPortPairParams(host_and_port)`.
pub fn create_net_log_host_port_pair_params(host_and_port: &HostPortPair) -> Dict {
    BTreeMap::from([(
        "host_and_port".to_string(),
        Value::String(host_and_port.to_string()),
    )])
}

/// `CreateNetLogIPEndPointParams(address)`.
pub fn create_net_log_ip_endpoint_params(address: &IPEndPoint) -> Dict {
    BTreeMap::from([("address".to_string(), Value::String(address.to_string()))])
}

/// `CreateNetLogAddressPairParams(local_address, remote_address)`.
pub fn create_net_log_address_pair_params(
    local_address: &IPEndPoint,
    remote_address: &IPEndPoint,
) -> Dict {
    BTreeMap::from([
        (
            "local_address".to_string(),
            Value::String(local_address.to_string()),
        ),
        (
            "remote_address".to_string(),
            Value::String(remote_address.to_string()),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_error_params_have_both_codes() {
        let dict = net_log_socket_error_params(-100, 11);
        assert_eq!(dict.get("net_error"), Some(&Value::Int(-100)));
        assert_eq!(dict.get("os_error"), Some(&Value::Int(11)));
        assert_eq!(dict.len(), 2);
    }

    #[test]
    fn host_port_pair_params_use_the_string_form() {
        let pair = HostPortPair::new("example.com", 443);
        let dict = create_net_log_host_port_pair_params(&pair);
        assert_eq!(
            dict.get("host_and_port"),
            Some(&Value::String("example.com:443".to_string()))
        );
    }
}
