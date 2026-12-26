// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/public/util.h` and `net/dns/public/util.cc`, the functions
//! of the C++ namespace `net::dns_util`.
//!
//! The C++ `NOTREACHED()` for an address family that is not IPv4 or IPv6 has no
//! value to return. Here the functions that take an address family return `None`
//! for it.

use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use url_4::url_constants::{HTTPS_SCHEME, HTTP_SCHEME, WSS_SCHEME, WS_SCHEME};
use url_s3::scheme_host_port::SchemeHostPort;

use crate::dns_protocol::{
    DEFAULT_PORT_MULTICAST, MDNS_MULTICAST_GROUP_IPV4, MDNS_MULTICAST_GROUP_IPV6,
};

/// The mDNS endpoint of `address`, on the mDNS port, as the C++ `GetMdnsIPEndPoint`.
fn get_mdns_ip_endpoint(address: &str) -> Option<IPEndPoint> {
    let multicast_group_number = IPAddress::from_ip_literal(address)?;
    Some(IPEndPoint::new(
        multicast_group_number,
        DEFAULT_PORT_MULTICAST,
        None,
    ))
}

/// The mDNS multicast group endpoint for `address_family`, as
/// `GetMdnsGroupEndPoint`. `None` for an address family that is neither IPv4 nor
/// IPv6.
pub fn get_mdns_group_end_point(address_family: AddressFamily) -> Option<IPEndPoint> {
    match address_family {
        AddressFamily::Ipv4 => get_mdns_ip_endpoint(MDNS_MULTICAST_GROUP_IPV4),
        AddressFamily::Ipv6 => get_mdns_ip_endpoint(MDNS_MULTICAST_GROUP_IPV6),
        _ => None,
    }
}

/// The mDNS receive endpoint for `address_family`, as `GetMdnsReceiveEndPoint`.
///
/// On Linux and ChromeOS, which are the systems ported here, it is the group
/// endpoint. The Windows and Apple branch, which binds to the all-zero address,
/// is not ported.
pub fn get_mdns_receive_end_point(address_family: AddressFamily) -> Option<IPEndPoint> {
    get_mdns_group_end_point(address_family)
}

/// The name that is queried for HTTPS records of `scheme_host_port`, as
/// `GetNameForHttpsQuery`. The port is written to `out_port` when it is given.
///
/// The host is returned as bytes, since the C++ string is not required to be
/// UTF-8.
pub fn get_name_for_https_query(
    scheme_host_port: &SchemeHostPort,
    out_port: Option<&mut u16>,
) -> Vec<u8> {
    let host = scheme_host_port.host();
    debug_assert!(!host.is_empty() && host.first() != Some(&b'.'));
    // The scheme is compared as bytes, as the C++ string_view is.
    let mut normalized_scheme: &[u8] = scheme_host_port.scheme();
    if normalized_scheme == WS_SCHEME.as_bytes() {
        normalized_scheme = HTTP_SCHEME.as_bytes();
    } else if normalized_scheme == WSS_SCHEME.as_bytes() {
        normalized_scheme = HTTPS_SCHEME.as_bytes();
    }
    let mut port = scheme_host_port.port();
    if normalized_scheme == HTTP_SCHEME.as_bytes() {
        normalized_scheme = HTTPS_SCHEME.as_bytes();
        if port == 80 {
            port = 443;
        }
    }
    debug_assert_eq!(normalized_scheme, HTTPS_SCHEME.as_bytes());
    if let Some(out) = out_port {
        *out = port;
    }
    if port == 443 {
        return host.to_vec();
    }
    let mut name = b"_".to_vec();
    name.extend_from_slice(scheme_host_port.port().to_string().as_bytes());
    name.extend_from_slice(b"._https.");
    name.extend_from_slice(host);
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mdns_group_endpoints() {
        let v4 = get_mdns_group_end_point(AddressFamily::Ipv4);
        assert_eq!(v4.as_ref().map(|e| e.port()), Some(5353));
        assert_eq!(
            v4.as_ref().map(|e| e.address().to_string()),
            Some("224.0.0.251".to_string())
        );
        let v6 = get_mdns_group_end_point(AddressFamily::Ipv6);
        assert_eq!(v6.map(|e| e.port()), Some(5353));
        assert_eq!(get_mdns_group_end_point(AddressFamily::Unspecified), None);
        assert_eq!(get_mdns_receive_end_point(AddressFamily::Ipv4), v4);
    }
}
