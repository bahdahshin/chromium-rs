// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/public/resolv_reader.h` and
//! `net/dns/public/resolv_reader.cc`, for Linux and ChromeOS.
//!
//! [`ResolvReader`] reads the resolver configuration of the system.
//! [`get_nameservers`] turns a `__res_state` into endpoints.

use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;

use crate::scoped_res_state::{ResState, ResolvLibrary, ScopedResState, MAXNS, RES_INIT};

/// `ResolvReader`. The default methods are the C++ implementations, and an
/// implementation may override them, as a C++ subclass does.
pub trait ResolvReader {
    /// The C library that the default methods call.
    fn resolv_library(&self) -> &dyn ResolvLibrary;

    /// `GetResState()`. It returns `None` on failure.
    fn get_res_state(&self) -> Option<ScopedResState<'_>> {
        let res = ScopedResState::new(self.resolv_library());
        if res.is_valid() {
            Some(res)
        } else {
            None
        }
    }

    /// `IsLikelySystemdResolved()`. It is true when the only nameserver is
    /// 127.0.0.53:53, which is the systemd-resolved local resolver.
    fn is_likely_systemd_resolved(&self) -> bool {
        // This path is reached only when nss-resolve is configured, which is
        // another sign of systemd-resolved.
        let Some(res) = self.get_res_state() else {
            return false;
        };
        let Some(nameservers) = get_nameservers(res.state()) else {
            return false;
        };
        let systemd_endpoint = IPEndPoint::new(IPAddress::from_ipv4(127, 0, 0, 53), 53, None);
        nameservers.len() == 1 && nameservers.first() == Some(&systemd_endpoint)
    }
}

/// `GetNameservers(res)`. It returns the nameservers of the state, or `None`
/// when the state is not initialised or an entry does not parse.
pub fn get_nameservers(res: &ResState) -> Option<Vec<IPEndPoint>> {
    if res.options & RES_INIT == 0 {
        return None;
    }

    // `nscount` tracks the configured nameservers. It should never be negative
    // or more than MAXNS, but the value is checked, because it bounds the reads
    // below.
    let Ok(nscount) = usize::try_from(res.nscount) else {
        return None;
    };
    if nscount > MAXNS {
        return None;
    }

    // glibc stores IPv6 in `_ext.nsaddrs` and IPv4 in `nsaddr_list`, and
    // `res_nsend` merges them. This reads both, and uses the one that is set.
    let mut nameservers = Vec::with_capacity(nscount);
    for i in 0..nscount {
        let addr = match (
            res.nsaddr_list.get(i).and_then(Option::as_deref),
            res.nsaddrs.get(i).and_then(Option::as_deref),
        ) {
            (Some(addr), _) => addr,
            (None, Some(addr)) => addr,
            (None, None) => return None,
        };
        nameservers.push(IPEndPoint::from_sock_addr(addr)?);
    }
    Some(nameservers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scoped_res_state::NS_DEFAULTPORT;

    const NAMESERVERS_IPV4: [&str; 4] = ["8.8.8.8", "192.168.1.1", "63.1.2.4", "1.0.0.1"];
    /// `nullptr` entries of the C++ array are `None`.
    const NAMESERVERS_IPV6: [Option<&str>; 4] = [
        None,
        Some("2001:db8::42"),
        None,
        Some("::FFFF:129.144.52.38"),
    ];

    /// The `sockaddr` bytes of an endpoint, as `res_ninit` stores them. It is
    /// `None` when the endpoint has no sockaddr form.
    fn sock_addr_of(endpoint: &IPEndPoint) -> Option<Vec<u8>> {
        let mut buffer = [0u8; net_base_s2::ip_endpoint::SOCKADDR_IN6_SIZE];
        let len = endpoint.to_sock_addr(&mut buffer)?;
        buffer.get(..len).map(<[u8]>::to_vec)
    }

    /// `InitializeResState` of the C++ test. IPv4 goes in `nsaddr_list`, and
    /// IPv6 in `nsaddrs`, which replaces the IPv4 slot. Only the first `MAXNS`
    /// entries are used.
    fn initialize_res_state() -> ResState {
        let mut res = ResState {
            options: RES_INIT,
            ..ResState::default()
        };
        for (i, text) in NAMESERVERS_IPV4.iter().enumerate().take(MAXNS) {
            let port = NS_DEFAULTPORT + u16::try_from(i).unwrap_or(0);
            let address = IPAddress::from_ip_literal(text).expect("IPv4 literal");
            let endpoint = IPEndPoint::new(address, port, None);
            if let Some(slot) = res.nsaddr_list.get_mut(i) {
                *slot = sock_addr_of(&endpoint);
            }
            res.nscount += 1;
        }
        // Install IPv6 addresses, replacing the corresponding IPv4 addresses.
        for (i, text) in NAMESERVERS_IPV6.iter().enumerate().take(MAXNS) {
            let Some(text) = text else {
                continue;
            };
            let port = NS_DEFAULTPORT - u16::try_from(i).unwrap_or(0);
            let address = IPAddress::from_ip_literal(text).expect("IPv6 literal");
            let endpoint = IPEndPoint::new(address, port, None);
            if let Some(slot) = res.nsaddrs.get_mut(i) {
                *slot = sock_addr_of(&endpoint);
            }
            if let Some(slot) = res.nsaddr_list.get_mut(i) {
                *slot = None;
            }
        }
        res
    }

    #[test]
    fn get_nameservers() {
        let res = initialize_res_state();
        let nameservers = super::get_nameservers(&res).expect("nameservers");
        // The first, second and third are the same as the C++ test expects.
        let text = |i: usize| nameservers.get(i).map(IPEndPoint::to_string_without_port);
        assert_eq!(text(0).as_deref(), Some(NAMESERVERS_IPV4[0]));
        assert_eq!(text(1).as_deref(), NAMESERVERS_IPV6[1]);
        assert_eq!(text(2).as_deref(), Some(NAMESERVERS_IPV4[2]));
    }

    #[test]
    fn not_initialised_has_no_nameservers() {
        let res = ResState::default();
        assert_eq!(super::get_nameservers(&res), None);
    }

    #[test]
    fn nscount_out_of_range_has_no_nameservers() {
        let res = ResState {
            options: RES_INIT,
            nscount: i32::try_from(MAXNS).unwrap_or(0) + 1,
            ..ResState::default()
        };
        assert_eq!(super::get_nameservers(&res), None);
    }
}
