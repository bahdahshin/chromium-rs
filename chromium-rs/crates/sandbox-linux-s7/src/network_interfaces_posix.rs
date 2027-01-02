// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/network_interfaces_posix.h` and
//! `net/base/network_interfaces_posix.cc`: the filters of the network
//! interfaces on POSIX systems, and the Wi-Fi options, which are not
//! supported there.
//!
//! The C++ functions read a `sockaddr` pointer. Safe Rust cannot read one, so
//! the fields that the functions read are passed as [`SockAddr`].

use net_base_s5::network_interfaces::{HostAddressSelectionPolicy, ScopedWifiOptions};

/// `INADDR_LOOPBACK` of `<netinet/in.h>`: 127.0.0.1 as a host-order number.
pub const INADDR_LOOPBACK: u32 = 0x7f00_0001;

/// The part of a socket address that [`is_loopback_or_unspecified_address`]
/// reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SockAddr {
    /// `AF_INET6`: the `sin6_addr` bytes of the address.
    Inet6([u8; 16]),
    /// `AF_INET`: the `sin_addr.s_addr` field, as the machine holds it. The
    /// four address bytes are read as a native-endian number.
    Inet(u32),
    /// Any other family. These are not IP addresses.
    Other,
}

/// Returns whether `needle` occurs in `haystack`, as `std::string::find` does.
fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// `ShouldIgnoreInterface`: whether the interface `name` is left out under
/// `policy`. The VMware interfaces, named `vmnet` and `vnic`, are left out when
/// the policy excludes the virtual interfaces of the host.
///
/// The name is bytes, as the operating system gives it.
pub fn should_ignore_interface(name: &[u8], policy: i32) -> bool {
    policy & HostAddressSelectionPolicy::ExcludeHostScopeVirtualInterfaces as i32 != 0
        && (contains_bytes(name, b"vmnet") || contains_bytes(name, b"vnic"))
}

/// `IsLoopbackOrUnspecifiedAddress`: whether `addr` is the loopback or the
/// unspecified address of IPv6 or IPv4. Any other family is reported as `true`,
/// because it is not an IP address.
///
/// The IPv4 value is compared as it is stored, with [`INADDR_LOOPBACK`] and
/// zero, as the C++ code does.
pub fn is_loopback_or_unspecified_address(addr: SockAddr) -> bool {
    match addr {
        SockAddr::Inet6(bytes) => {
            // IN6_IS_ADDR_LOOPBACK: all bytes are zero but the last, which is one.
            let loopback = bytes[..15].iter().all(|&byte| byte == 0) && bytes[15] == 1;
            // IN6_IS_ADDR_UNSPECIFIED: all bytes are zero.
            let unspecified = bytes.iter().all(|&byte| byte == 0);
            loopback || unspecified
        }
        SockAddr::Inet(s_addr) => s_addr == INADDR_LOOPBACK || s_addr == 0,
        // Skip non-IP addresses.
        SockAddr::Other => true,
    }
}

/// `SetWifiOptions`: on POSIX systems there are no Wi-Fi options to set, so no
/// value is returned.
pub fn set_wifi_options(_options: i32) -> Option<Box<dyn ScopedWifiOptions>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXCLUDE: i32 = HostAddressSelectionPolicy::ExcludeHostScopeVirtualInterfaces as i32;
    const INCLUDE: i32 = HostAddressSelectionPolicy::IncludeHostScopeVirtualInterfaces as i32;

    #[test]
    fn ignores_vmware_interfaces_when_virtual_interfaces_are_excluded() {
        assert!(should_ignore_interface(b"vmnet1", EXCLUDE));
        assert!(should_ignore_interface(b"vmnet8", EXCLUDE));
        assert!(should_ignore_interface(b"vnic0", EXCLUDE));
        assert!(should_ignore_interface(b"eth0-vmnet", EXCLUDE));
        assert!(!should_ignore_interface(b"eth0", EXCLUDE));
        assert!(!should_ignore_interface(b"vmne", EXCLUDE));
    }

    #[test]
    fn keeps_vmware_interfaces_when_virtual_interfaces_are_included() {
        assert!(!should_ignore_interface(b"vmnet1", INCLUDE));
        assert!(!should_ignore_interface(b"vnic0", INCLUDE));
    }

    #[test]
    fn names_are_bytes_that_are_not_utf8() {
        assert!(should_ignore_interface(b"\xffvmnet\xfe", EXCLUDE));
        assert!(!should_ignore_interface(b"\xff\xfe", EXCLUDE));
    }

    #[test]
    fn ipv6_loopback_and_unspecified() {
        let mut loopback = [0u8; 16];
        loopback[15] = 1;
        assert!(is_loopback_or_unspecified_address(SockAddr::Inet6(
            loopback
        )));
        assert!(is_loopback_or_unspecified_address(SockAddr::Inet6([0; 16])));

        let mut other = [0u8; 16];
        other[0] = 0x20;
        other[15] = 1;
        assert!(!is_loopback_or_unspecified_address(SockAddr::Inet6(other)));

        // The last byte must be one for the loopback address.
        let mut not_loopback = [0u8; 16];
        not_loopback[15] = 2;
        assert!(!is_loopback_or_unspecified_address(SockAddr::Inet6(
            not_loopback
        )));
    }

    #[test]
    fn ipv4_loopback_and_unspecified() {
        assert!(is_loopback_or_unspecified_address(SockAddr::Inet(
            INADDR_LOOPBACK
        )));
        assert!(is_loopback_or_unspecified_address(SockAddr::Inet(0)));
        // The address 10.0.0.1, as a host-order number.
        assert!(!is_loopback_or_unspecified_address(SockAddr::Inet(
            0x0a00_0001
        )));
    }

    #[test]
    fn ipv4_value_is_compared_as_stored() {
        // 127.0.0.1 stored as its four bytes, read in the byte order of this
        // machine: that is not INADDR_LOOPBACK on a little-endian machine.
        let stored = u32::from_ne_bytes([127, 0, 0, 1]);
        assert_eq!(
            is_loopback_or_unspecified_address(SockAddr::Inet(stored)),
            stored == INADDR_LOOPBACK
        );
    }

    #[test]
    fn other_families_are_skipped() {
        assert!(is_loopback_or_unspecified_address(SockAddr::Other));
    }

    #[test]
    fn set_wifi_options_returns_nothing() {
        assert!(set_wifi_options(0).is_none());
        assert!(set_wifi_options(1).is_none());
    }
}
