// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/ip_endpoint.h` and `net/base/ip_endpoint.cc`.
//!
//! The socket addresses are byte buffers in the layout of Linux `sockaddr_in`
//! (16 bytes) and `sockaddr_in6` (28 bytes), so that no `unsafe` is needed.
//! The interface index functions of the C++ (`if_nametoindex` and
//! `if_indextoname`) are the caller's: they are given as an [`InterfaceNames`]
//! argument. The C++ testing hooks that replace them are kept as
//! [`set_name_to_index_func_for_testing`] and [`set_index_to_name_func_for_testing`]:
//! when a hook is set on the current thread, it is used instead of the caller's
//! [`InterfaceNames`].

use std::cell::Cell;
use std::fmt;

use chromium_base::value::{Dict, Value};
use net_base_s1::ip_address::{ip_address_to_string_with_port, IPAddress};

use crate::address_family::{get_address_family, AddressFamily, AF_INET, AF_INET6};

/// `sizeof(struct sockaddr_in)` on Linux.
pub const SOCKADDR_IN_SIZE: usize = 16;
/// `sizeof(struct sockaddr_in6)` on Linux.
pub const SOCKADDR_IN6_SIZE: usize = 28;

const VALUE_ADDRESS_KEY: &str = "address";
const VALUE_PORT_KEY: &str = "port";
const INTERFACE_NAME: &str = "interface_name";

/// The OS calls for interface names and indices: `if_nametoindex()` and
/// `if_indextoname()`. The caller supplies them.
pub trait InterfaceNames {
    /// `if_nametoindex()`: the index of the interface, or 0 if there is none.
    fn name_to_index(&self, name: &str) -> u32;
    /// `if_indextoname()`: the name of the interface, or `None` if there is none.
    fn index_to_name(&self, index: u32) -> Option<String>;
}

/// `net::IPEndPoint`: the address of a transport endpoint, with its port and
/// the scope ID of an IPv6 link-local address.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct IPEndPoint {
    address: IPAddress,
    port: u16,
    scope_id: Option<u32>,
}

/// `IPEndPoint::NameToIndexFunc`: a replacement for `if_nametoindex()`.
pub type NameToIndexFunc = fn(&str) -> u32;

/// `IPEndPoint::IndexToNameFunc`: a replacement for `if_indextoname()`. It
/// returns the name, or `None` where the C++ returns null.
pub type IndexToNameFunc = fn(u32) -> Option<String>;

thread_local! {
    static NAME_TO_INDEX_FUNC_FOR_TESTING: Cell<Option<NameToIndexFunc>> =
        const { Cell::new(None) };
    static INDEX_TO_NAME_FUNC_FOR_TESTING: Cell<Option<IndexToNameFunc>> =
        const { Cell::new(None) };
}

/// `IPEndPoint::SetNameToIndexFuncForTesting`: replaces `if_nametoindex()` on
/// the current thread, or restores the caller's `InterfaceNames` with `None`.
pub fn set_name_to_index_func_for_testing(func: Option<NameToIndexFunc>) {
    NAME_TO_INDEX_FUNC_FOR_TESTING.with(|hook| hook.set(func));
}

/// `IPEndPoint::SetIndexToNameFuncForTesting`: replaces `if_indextoname()` on
/// the current thread, or restores the caller's `InterfaceNames` with `None`.
pub fn set_index_to_name_func_for_testing(func: Option<IndexToNameFunc>) {
    INDEX_TO_NAME_FUNC_FOR_TESTING.with(|hook| hook.set(func));
}

/// `ScopeIdFromInterfaceName`: the index of the interface named by `value`,
/// when `value` is a string. The index is 0 for a name that is not an
/// interface, as `if_nametoindex` returns.
pub fn scope_id_from_interface_name(
    value: Option<&Value>,
    names: &dyn InterfaceNames,
) -> Option<u32> {
    match value {
        Some(Value::String(name)) => {
            let hook = NAME_TO_INDEX_FUNC_FOR_TESTING.with(Cell::get);
            Some(match hook {
                Some(func) => func(name),
                None => names.name_to_index(name),
            })
        }
        _ => None,
    }
}

/// `ScopeIdToInterfaceNameValue`: the name of the interface with `scope_id`
/// as a string, or `Null` if there is none.
pub fn scope_id_to_interface_name_value(
    scope_id: Option<u32>,
    names: &dyn InterfaceNames,
) -> Value {
    let Some(scope_id) = scope_id else {
        return Value::Null;
    };
    let hook = INDEX_TO_NAME_FUNC_FOR_TESTING.with(Cell::get);
    let name = match hook {
        Some(func) => func(scope_id),
        None => names.index_to_name(scope_id),
    };
    match name {
        Some(name) => Value::String(name),
        None => Value::Null,
    }
}

/// Reads `N` bytes at `offset`, or returns `None` if the buffer is too short.
fn read_bytes<const N: usize>(bytes: &[u8], offset: usize) -> Option<[u8; N]> {
    bytes.get(offset..offset.checked_add(N)?)?.try_into().ok()
}

impl IPEndPoint {
    /// `net::IPEndPoint::IPEndPoint(address, port, scope_id)`.
    pub fn new(address: IPAddress, port: u16, scope_id: Option<u32>) -> IPEndPoint {
        IPEndPoint {
            address,
            port,
            scope_id,
        }
    }

    /// `net::IPEndPoint::FromValue`. Returns `None` if `value` is malformed.
    pub fn from_value(value: &Value, names: &dyn InterfaceNames) -> Option<IPEndPoint> {
        let dict: &Dict = value.as_dict()?;
        let address_value = dict.get(VALUE_ADDRESS_KEY)?;
        let address = IPAddress::from_value(address_value)?;
        let port = dict.get(VALUE_PORT_KEY).and_then(Value::as_int)?;
        let port = u16::try_from(port).ok()?;
        let mut endpoint = IPEndPoint::new(address, port, None);
        if let Some(scope_id) = scope_id_from_interface_name(dict.get(INTERFACE_NAME), names) {
            if scope_id == 0 || !endpoint.is_ipv6_link_local() {
                return None;
            }
            endpoint.scope_id = Some(scope_id);
        }
        Some(endpoint)
    }

    /// `net::IPEndPoint::address`.
    pub fn address(&self) -> &IPAddress {
        &self.address
    }

    /// `net::IPEndPoint::port`.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// `net::IPEndPoint::scope_id`: set for an IPv6 link-local address.
    pub fn scope_id(&self) -> Option<u32> {
        self.scope_id
    }

    /// `net::IPEndPoint::CopyWithPort`: the same address and scope ID.
    pub fn copy_with_port(&self, port: u16) -> IPEndPoint {
        IPEndPoint::new(self.address, port, self.scope_id)
    }

    /// `net::IPEndPoint::GetFamily`.
    pub fn get_family(&self) -> AddressFamily {
        get_address_family(&self.address)
    }

    /// `net::IPEndPoint::GetSockAddrFamily`: `AF_INET` or `AF_INET6`. Returns
    /// `None` for an address of another size, where the C++ reaches
    /// `NOTREACHED()`.
    pub fn get_sock_addr_family(&self) -> Option<i32> {
        match self.address.size() {
            IPAddress::IPV4_ADDRESS_SIZE => Some(AF_INET),
            IPAddress::IPV6_ADDRESS_SIZE => Some(AF_INET6),
            _ => None,
        }
    }

    /// `net::IPEndPoint::ToSockAddr`. Writes the `sockaddr_in` or `sockaddr_in6`
    /// of the endpoint to the start of `buffer`, and returns its length.
    /// Returns `None` if the address is neither IPv4 nor IPv6, or if `buffer`
    /// is shorter than the structure.
    pub fn to_sock_addr(&self, buffer: &mut [u8]) -> Option<usize> {
        match self.address.size() {
            IPAddress::IPV4_ADDRESS_SIZE => {
                let out = buffer.get_mut(..SOCKADDR_IN_SIZE)?;
                out.fill(0);
                out.get_mut(0..2)?
                    .copy_from_slice(&(AF_INET as u16).to_ne_bytes());
                out.get_mut(2..4)?.copy_from_slice(&self.port.to_be_bytes());
                out.get_mut(4..8)?
                    .copy_from_slice(self.address.bytes().span());
                Some(SOCKADDR_IN_SIZE)
            }
            IPAddress::IPV6_ADDRESS_SIZE => {
                let out = buffer.get_mut(..SOCKADDR_IN6_SIZE)?;
                out.fill(0);
                out.get_mut(0..2)?
                    .copy_from_slice(&(AF_INET6 as u16).to_ne_bytes());
                out.get_mut(2..4)?.copy_from_slice(&self.port.to_be_bytes());
                out.get_mut(8..24)?
                    .copy_from_slice(self.address.bytes().span());
                if self.is_ipv6_link_local() {
                    if let Some(scope_id) = self.scope_id {
                        out.get_mut(24..28)?
                            .copy_from_slice(&scope_id.to_ne_bytes());
                    }
                }
                Some(SOCKADDR_IN6_SIZE)
            }
            _ => None,
        }
    }

    /// `net::IPEndPoint::FromSockAddr`, for a `sockaddr_in` or `sockaddr_in6`
    /// in `sock_addr`. Returns `None` for another family, or a buffer that is
    /// too short. The C++ method sets `*this` in place and returns a bool.
    pub fn from_sock_addr(sock_addr: &[u8]) -> Option<IPEndPoint> {
        let family = u16::from_ne_bytes(read_bytes::<2>(sock_addr, 0)?);
        match i32::from(family) {
            AF_INET => {
                if sock_addr.len() < SOCKADDR_IN_SIZE {
                    return None;
                }
                let port = u16::from_be_bytes(read_bytes::<2>(sock_addr, 2)?);
                let address = IPAddress::new(&read_bytes::<4>(sock_addr, 4)?);
                Some(IPEndPoint::new(address, port, None))
            }
            AF_INET6 => {
                if sock_addr.len() < SOCKADDR_IN6_SIZE {
                    return None;
                }
                let port = u16::from_be_bytes(read_bytes::<2>(sock_addr, 2)?);
                let address = IPAddress::new(&read_bytes::<16>(sock_addr, 8)?);
                let mut endpoint = IPEndPoint::new(address, port, None);
                let scope_id = u32::from_ne_bytes(read_bytes::<4>(sock_addr, 24)?);
                if endpoint.is_ipv6_link_local() && scope_id != 0 {
                    endpoint.scope_id = Some(scope_id);
                }
                Some(endpoint)
            }
            _ => None,
        }
    }

    /// `net::IPEndPoint::ToStringWithoutPort`. Empty for an invalid address.
    pub fn to_string_without_port(&self) -> String {
        self.address.to_string()
    }

    /// `net::IPEndPoint::ToValue`.
    pub fn to_value(&self, names: &dyn InterfaceNames) -> Value {
        let mut dict = Dict::new();
        dict.insert(VALUE_ADDRESS_KEY.to_string(), self.address.to_value());
        dict.insert(VALUE_PORT_KEY.to_string(), Value::Int(i32::from(self.port)));
        let interface_name = scope_id_to_interface_name_value(self.scope_id, names);
        if !matches!(interface_name, Value::Null) {
            dict.insert(INTERFACE_NAME.to_string(), interface_name);
        }
        Value::Dict(dict)
    }

    fn is_ipv6_link_local(&self) -> bool {
        self.address.is_valid()
            && self.address.is_ipv6()
            && !self.address.is_ipv4_mapped_ipv6()
            && self.address.is_link_local()
    }
}

impl PartialOrd for IPEndPoint {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for IPEndPoint {
    /// `IPEndPoint::operator<`. IPv4 sorts before IPv6, then the address, the
    /// port and the scope ID.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        if self.address.size() != other.address.size() {
            return self.address.size().cmp(&other.address.size());
        }
        (&self.address, self.port, self.scope_id).cmp(&(&other.address, other.port, other.scope_id))
    }
}

/// `operator<<` and `ToString`: the address and the port, such as
/// `127.0.0.1:80`. Empty when the address is invalid.
impl fmt::Display for IPEndPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&ip_address_to_string_with_port(&self.address, self.port))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX_FAKE_INTERFACE_INDEX: u32 = 10;

    /// The fake interface functions of the C++ test: names are the decimal
    /// indices up to 10, and `if_indextoname` gives the first character only.
    struct FakeInterfaces;

    impl InterfaceNames for FakeInterfaces {
        fn name_to_index(&self, name: &str) -> u32 {
            match name.parse::<u32>() {
                Ok(index) if index <= MAX_FAKE_INTERFACE_INDEX => index,
                _ => 0,
            }
        }
        fn index_to_name(&self, index: u32) -> Option<String> {
            if index > MAX_FAKE_INTERFACE_INDEX {
                return None;
            }
            index.to_string().chars().next().map(String::from)
        }
    }

    /// `tests[]` of the C++ test: host, normalized host, IPv6, scope ID.
    fn cases() -> Vec<(&'static str, &'static str, bool, Option<u32>)> {
        vec![
            ("127.0.00.1", "127.0.0.1", false, None),
            ("192.168.1.1", "192.168.1.1", false, None),
            ("::1", "[::1]", true, None),
            ("2001:db8:0::42", "[2001:db8::42]", true, None),
            ("fe80::1", "[fe80::1]", true, Some(1)),
        ]
    }

    fn address_of(text: &str) -> IPAddress {
        let mut address = IPAddress::default();
        assert!(address.assign_from_ip_literal(text));
        address
    }

    #[test]
    fn constructor() {
        assert_eq!(0, IPEndPoint::default().port());
        for (host, _, _, scope_id) in cases() {
            let endpoint = IPEndPoint::new(address_of(host), 80, scope_id);
            assert_eq!(80, endpoint.port());
            assert_eq!(address_of(host), *endpoint.address());
            assert_eq!(scope_id, endpoint.scope_id());
        }
    }

    #[test]
    fn to_and_from_sock_addr() {
        let mut port = 0u16;
        for (host, _, ipv6, scope_id) in cases() {
            port += 1;
            let ip_endpoint = IPEndPoint::new(address_of(host), port, scope_id);
            // Convert to a sockaddr.
            let mut storage = [0u8; 28];
            let len = ip_endpoint.to_sock_addr(&mut storage);
            assert_eq!(
                Some(if ipv6 {
                    SOCKADDR_IN6_SIZE
                } else {
                    SOCKADDR_IN_SIZE
                }),
                len
            );
            let len = len.unwrap_or(0);
            assert_eq!(
                ip_endpoint.port(),
                u16::from_be_bytes([storage[2], storage[3]])
            );
            if ipv6 {
                assert_eq!(
                    u32::from_ne_bytes([storage[24], storage[25], storage[26], storage[27]]),
                    scope_id.unwrap_or(0)
                );
            }
            // And convert back to an IPEndPoint.
            let back = IPEndPoint::from_sock_addr(&storage[..len]);
            assert_eq!(Some(ip_endpoint), back);
        }
    }

    #[test]
    fn to_sock_addr_buffer_too_small() {
        for (host, _, _, _) in cases() {
            let ip_endpoint = IPEndPoint::new(address_of(host), 0, None);
            let mut storage = [0u8; 3];
            assert_eq!(None, ip_endpoint.to_sock_addr(&mut storage));
        }
    }

    #[test]
    fn from_sock_addr_buffer_too_small() {
        // A `sockaddr_in` one byte short.
        let mut addr = [0u8; SOCKADDR_IN_SIZE];
        addr[0..2].copy_from_slice(&(AF_INET as u16).to_ne_bytes());
        assert_eq!(
            None,
            IPEndPoint::from_sock_addr(&addr[..SOCKADDR_IN_SIZE - 1])
        );
    }

    #[test]
    fn equality() {
        let mut port = 0u16;
        for (host, _, _, scope_id) in cases() {
            port += 1;
            let src = IPEndPoint::new(address_of(host), port, scope_id);
            let dest = src.clone();
            assert!(src == dest);
        }
        // Compare scope_id.
        let link_local = address_of("fe80::1");
        let ip_endpoint1 = IPEndPoint::new(link_local, 80, Some(1));
        let mut ip_endpoint2 = IPEndPoint::new(link_local, 80, Some(1));
        assert_eq!(ip_endpoint1, ip_endpoint2);
        ip_endpoint2 = IPEndPoint::new(link_local, 80, Some(2));
        assert_ne!(ip_endpoint1, ip_endpoint2);
    }

    #[test]
    fn less_than() {
        let t = cases();
        let a0 = address_of(t[0].0);
        let a1 = address_of(t[1].0);
        let a2 = address_of(t[2].0);
        let a3 = address_of(t[3].0);
        // Vary by port.
        let mut ip_endpoint1 = IPEndPoint::new(a0, 100, None);
        let mut ip_endpoint2 = IPEndPoint::new(a0, 1000, None);
        assert!(ip_endpoint1 < ip_endpoint2);
        assert!(!(ip_endpoint2 < ip_endpoint1));
        // IPv4 vs IPv6.
        ip_endpoint1 = IPEndPoint::new(a0, 81, None);
        ip_endpoint2 = IPEndPoint::new(a2, 80, None);
        assert!(ip_endpoint1 < ip_endpoint2);
        assert!(!(ip_endpoint2 < ip_endpoint1));
        // IPv4 vs IPv4.
        ip_endpoint1 = IPEndPoint::new(a0, 81, None);
        ip_endpoint2 = IPEndPoint::new(a1, 80, None);
        assert!(ip_endpoint1 < ip_endpoint2);
        assert!(!(ip_endpoint2 < ip_endpoint1));
        // IPv6 vs IPv6.
        ip_endpoint1 = IPEndPoint::new(a2, 81, None);
        ip_endpoint2 = IPEndPoint::new(a3, 80, None);
        assert!(ip_endpoint1 < ip_endpoint2);
        assert!(!(ip_endpoint2 < ip_endpoint1));
        // Equivalent endpoints.
        ip_endpoint1 = IPEndPoint::new(a0, 80, None);
        ip_endpoint2 = IPEndPoint::new(a0, 80, None);
        assert!(!(ip_endpoint1 < ip_endpoint2));
        assert!(!(ip_endpoint2 < ip_endpoint1));
    }

    #[test]
    fn to_string_forms() {
        assert_eq!(0, IPEndPoint::default().port());
        let mut port = 100u16;
        for (host, normalized, _, scope_id) in cases() {
            port += 1;
            let endpoint = IPEndPoint::new(address_of(host), port, scope_id);
            assert_eq!(format!("{normalized}:{port}"), endpoint.to_string());
        }
        // Invalid addresses give the empty string.
        let invalid_endpoint = IPEndPoint::new(IPAddress::default(), 8080, None);
        assert_eq!("", invalid_endpoint.to_string());
        assert_eq!("", invalid_endpoint.to_string_without_port());
    }

    #[test]
    fn roundtrip_through_value() {
        for (host, _, _, scope_id) in cases() {
            let endpoint = IPEndPoint::new(address_of(host), 1645, scope_id);
            let value = endpoint.to_value(&FakeInterfaces);
            assert_eq!(
                IPEndPoint::from_value(&value, &FakeInterfaces),
                Some(endpoint)
            );
        }
    }

    #[test]
    fn from_garbage_value() {
        assert_eq!(
            None,
            IPEndPoint::from_value(&Value::Int(123), &FakeInterfaces)
        );
    }

    /// Replaces one key of the dictionary of `value`.
    fn with_key(value: &Value, key: &str, replacement: Value) -> Value {
        let mut dict = value.as_dict().cloned().unwrap_or_default();
        dict.insert(key.to_string(), replacement);
        Value::Dict(dict)
    }

    fn without_key(value: &Value, key: &str) -> Value {
        let mut dict = value.as_dict().cloned().unwrap_or_default();
        dict.remove(key);
        Value::Dict(dict)
    }

    #[test]
    fn from_malformed_values() {
        for (host, _, _, scope_id) in cases() {
            let valid_value =
                IPEndPoint::new(address_of(host), 1111, scope_id).to_value(&FakeInterfaces);
            assert!(IPEndPoint::from_value(&valid_value, &FakeInterfaces).is_some());
            let missing_address = without_key(&valid_value, "address");
            assert_eq!(
                None,
                IPEndPoint::from_value(&missing_address, &FakeInterfaces)
            );
            let missing_port = without_key(&valid_value, "port");
            assert_eq!(None, IPEndPoint::from_value(&missing_port, &FakeInterfaces));
            let invalid_address =
                with_key(&valid_value, "address", Value::String("1.2.3.4.5".into()));
            assert_eq!(
                None,
                IPEndPoint::from_value(&invalid_address, &FakeInterfaces)
            );
            let negative_port = with_key(&valid_value, "port", Value::Int(-1));
            assert_eq!(
                None,
                IPEndPoint::from_value(&negative_port, &FakeInterfaces)
            );
            let large_port = with_key(&valid_value, "port", Value::Int(66000));
            assert_eq!(None, IPEndPoint::from_value(&large_port, &FakeInterfaces));
        }
        // Invalid values for the scope ID.
        let valid_value =
            IPEndPoint::new(address_of("fe80::1"), 80, Some(1)).to_value(&FakeInterfaces);
        let invalid_scope_id = with_key(&valid_value, "interface_name", Value::String("-1".into()));
        assert_eq!(
            None,
            IPEndPoint::from_value(&invalid_scope_id, &FakeInterfaces)
        );
        let invalid_scope_id2 = with_key(&valid_value, "interface_name", Value::String("0".into()));
        assert_eq!(
            None,
            IPEndPoint::from_value(&invalid_scope_id2, &FakeInterfaces)
        );
        // A scope ID needs an IPv6 link-local address.
        let v4_with_scope = with_key(&valid_value, "address", Value::String("169.254.0.1".into()));
        assert_eq!(
            None,
            IPEndPoint::from_value(&v4_with_scope, &FakeInterfaces)
        );
    }

    #[test]
    fn copy_with_port() {
        let ipv4_endpoint = IPEndPoint::new(address_of("192.168.1.1"), 80, None);
        assert_eq!(
            IPEndPoint::new(address_of("192.168.1.1"), 443, None),
            ipv4_endpoint.copy_with_port(443)
        );
        let ipv6_endpoint = IPEndPoint::new(address_of("fe80::1"), 0, Some(5));
        let copied = ipv6_endpoint.copy_with_port(8443);
        assert_eq!(8443, copied.port());
        assert_eq!(Some(5), copied.scope_id());
    }

    #[test]
    fn assignment_and_copy_keep_fields() {
        let mut port = 0u16;
        for (host, _, _, scope) in cases() {
            port += 1;
            let src = IPEndPoint::new(address_of(host), port, scope);
            let copied = src.clone();
            assert_eq!(src.port(), copied.port());
            assert_eq!(src.address(), copied.address());
            assert_eq!(src.scope_id(), copied.scope_id());
        }
    }

    #[test]
    fn hash_agrees_with_equality() {
        use std::collections::HashSet;
        let endpoints = [
            IPEndPoint::default(),
            IPEndPoint::new(address_of("192.168.0.1"), 80, None),
            IPEndPoint::new(address_of("192.168.0.1"), 8080, None),
            IPEndPoint::new(address_of("2001:db8::42"), 80, None),
            IPEndPoint::new(address_of("fe80::1"), 80, Some(1)),
            IPEndPoint::new(address_of("fe80::1"), 80, Some(2)),
        ];
        let set: HashSet<IPEndPoint> = endpoints.iter().cloned().collect();
        assert_eq!(set.len(), endpoints.len());
    }

    #[test]
    fn interface_name_hooks_replace_the_caller_names() {
        struct NoNames;
        impl InterfaceNames for NoNames {
            fn name_to_index(&self, _name: &str) -> u32 {
                99
            }
            fn index_to_name(&self, _index: u32) -> Option<String> {
                None
            }
        }
        fn fake_name_to_index(name: &str) -> u32 {
            name.parse::<u32>().ok().filter(|i| *i <= 10).unwrap_or(0)
        }
        fn fake_index_to_name(index: u32) -> Option<String> {
            (index <= 10).then(|| index.to_string())
        }
        let name = Value::String("3".to_string());
        assert_eq!(
            scope_id_from_interface_name(Some(&name), &NoNames),
            Some(99)
        );
        set_name_to_index_func_for_testing(Some(fake_name_to_index));
        set_index_to_name_func_for_testing(Some(fake_index_to_name));
        assert_eq!(scope_id_from_interface_name(Some(&name), &NoNames), Some(3));
        let big = Value::String("11".to_string());
        assert_eq!(scope_id_from_interface_name(Some(&big), &NoNames), Some(0));
        assert_eq!(
            scope_id_to_interface_name_value(Some(7), &NoNames),
            Value::String("7".to_string())
        );
        assert_eq!(
            scope_id_to_interface_name_value(Some(11), &NoNames),
            Value::Null
        );
        set_name_to_index_func_for_testing(None);
        set_index_to_name_func_for_testing(None);
        assert_eq!(
            scope_id_from_interface_name(Some(&name), &NoNames),
            Some(99)
        );
        assert_eq!(
            scope_id_to_interface_name_value(Some(7), &NoNames),
            Value::Null
        );
        assert_eq!(scope_id_from_interface_name(None, &NoNames), None);
    }
}
