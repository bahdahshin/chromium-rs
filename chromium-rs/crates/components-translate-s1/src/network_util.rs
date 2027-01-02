// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/openscreen_platform/network_util.h` and `.cc`.

use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;

use crate::openscreen_types::{IpAddress, IpEndpoint, IpVersion};

/// `openscreen_platform::ToNetAddress`.
pub fn to_net_address(address: &IpAddress) -> IPAddress {
    IPAddress::new(address.bytes())
}

/// `openscreen_platform::ToNetEndPoint`.
pub fn to_net_endpoint(endpoint: &IpEndpoint) -> IPEndPoint {
    IPEndPoint::new(to_net_address(&endpoint.address), endpoint.port, None)
}

/// `openscreen_platform::ToOpenScreenVersion`. The unspecified family is a
/// `NOTREACHED()` in the C++, so it panics here.
pub fn to_open_screen_version(family: AddressFamily) -> IpVersion {
    match family {
        AddressFamily::Ipv6 => IpVersion::V6,
        AddressFamily::Ipv4 => IpVersion::V4,
        AddressFamily::Unspecified => panic!("the address family is not unspecified"),
    }
}

/// `openscreen_platform::ToOpenScreenEndPoint`.
pub fn to_open_screen_endpoint(endpoint: &IPEndPoint) -> IpEndpoint {
    let version = to_open_screen_version(endpoint.get_family());
    let bytes = endpoint.address().bytes();
    IpEndpoint {
        address: IpAddress::from_version_and_bytes(version, &bytes.data()[..bytes.size()])
            .expect("an address has the bytes of its family"),
        port: endpoint.port(),
    }
}
