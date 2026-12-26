// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/address_list.h` and `net/base/address_list.cc`.

use chromium_base::value::{Dict, List, Value};
use net_base_s1::ip_address::IPAddressList;
use net_base_s2::ip_endpoint::IPEndPoint;

/// The part of `struct addrinfo` that `AddressList::CreateFromAddrinfo` reads.
///
/// The caller fills this from the operating system's list. `sockaddr` is the
/// raw socket address, as `ai_addr` with `ai_addrlen` bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddrInfo {
    /// `ai_canonname`, if the resolver set it.
    pub canonname: Option<String>,
    /// `ai_addr`, of `ai_addrlen` bytes.
    pub sockaddr: Vec<u8>,
}

/// A list of IP endpoints, with the DNS aliases of the host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddressList {
    endpoints: Vec<IPEndPoint>,
    /// In no particular order.
    dns_aliases: Vec<String>,
}

impl AddressList {
    /// Creates an empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an address list for a single IP endpoint.
    pub fn from_endpoint(endpoint: IPEndPoint) -> Self {
        Self {
            endpoints: vec![endpoint],
            dns_aliases: Vec::new(),
        }
    }

    /// Creates an address list for a single IP endpoint and a list of DNS aliases.
    pub fn from_endpoint_with_aliases(endpoint: IPEndPoint, aliases: Vec<String>) -> Self {
        Self {
            endpoints: vec![endpoint],
            dns_aliases: aliases,
        }
    }

    /// Creates an address list for a list of IP endpoints.
    pub fn from_endpoints(endpoints: Vec<IPEndPoint>) -> Self {
        Self {
            endpoints,
            dns_aliases: Vec::new(),
        }
    }

    /// Creates an address list for one IP address.
    pub fn create_from_ip_address(address: &net_base_s1::ip_address::IPAddress, port: u16) -> Self {
        Self::from_endpoint(IPEndPoint::new(*address, port, None))
    }

    /// Creates an address list for a list of IP addresses, all with port 0.
    pub fn create_from_ip_address_list(addresses: &IPAddressList, aliases: Vec<String>) -> Self {
        let mut list = Self::new();
        for address in addresses {
            list.push_back(IPEndPoint::new(*address, 0, None));
        }
        list.set_dns_aliases(aliases);
        list
    }

    /// Copies the data from the address infos into an `AddressList`.
    ///
    /// The canonical name of the first entry becomes the alias. An entry whose
    /// address is not an IPv4 or IPv6 socket address is skipped, as in C++.
    pub fn create_from_addrinfo(head: &[AddrInfo]) -> Self {
        let mut list = Self::new();
        if let Some(canonname) = head.first().and_then(|ai| ai.canonname.as_ref()) {
            list.set_dns_aliases(vec![canonname.clone()]);
        }
        for ai in head {
            // Entries whose family is not INET or INET6 are skipped.
            if let Some(endpoint) = IPEndPoint::from_sock_addr(&ai.sockaddr) {
                list.push_back(endpoint);
            }
        }
        list
    }

    /// Returns a copy of `list` with the port on each element set to `port`.
    pub fn copy_with_port(list: &AddressList, port: u16) -> Self {
        let mut out = Self::new();
        out.set_dns_aliases(list.dns_aliases.clone());
        for endpoint in &list.endpoints {
            out.push_back(endpoint.copy_with_port(port));
        }
        out
    }

    /// Sets the first entry of `dns_aliases` to the literal of the first IP
    /// address on the list. Assumes that `dns_aliases` is empty.
    pub fn set_default_canonical_name(&mut self) {
        debug_assert!(!self.is_empty());
        debug_assert!(self.dns_aliases.is_empty());
        if let Some(first) = self.endpoints.first() {
            let name = first.to_string_without_port();
            self.set_dns_aliases(vec![name]);
        }
    }

    /// The alias chain, in no particular order.
    pub fn dns_aliases(&self) -> &[String] {
        &self.dns_aliases
    }

    /// Replaces the aliases. The single empty alias `{""}` means no canonical name.
    pub fn set_dns_aliases(&mut self, aliases: Vec<String>) {
        // The empty canonical name is represented by an empty `dns_aliases`.
        if aliases.len() == 1 && aliases.first().is_some_and(|a| a.is_empty()) {
            self.dns_aliases = Vec::new();
            return;
        }
        self.dns_aliases = aliases;
    }

    /// Appends aliases. The single empty alias `{""}` is not allowed.
    pub fn append_dns_aliases(&mut self, aliases: Vec<String>) {
        debug_assert!(!(aliases.len() == 1 && aliases.first().is_some_and(|a| a.is_empty())));
        self.dns_aliases.extend(aliases);
    }

    /// Returns a value representation of the address list, for a NetLog.
    pub fn net_log_params(&self) -> Dict {
        let mut dict = Dict::new();
        let address_list: List = self
            .endpoints
            .iter()
            .map(|endpoint| Value::String(endpoint.to_string()))
            .collect();
        dict.insert("address_list".to_string(), Value::List(address_list));
        let alias_list: List = self
            .dns_aliases
            .iter()
            .map(|alias| Value::String(alias.clone()))
            .collect();
        dict.insert("aliases".to_string(), Value::List(alias_list));
        dict
    }

    /// Deduplicates the stored addresses, keeping the first of each and the order.
    pub fn deduplicate(&mut self) {
        if self.size() > 1 {
            let mut seen = std::collections::BTreeSet::new();
            self.endpoints.retain(|addr| seen.insert(addr.clone()));
        }
    }

    /// The number of endpoints.
    pub fn size(&self) -> usize {
        self.endpoints.len()
    }

    /// Whether there are no endpoints.
    pub fn is_empty(&self) -> bool {
        self.endpoints.is_empty()
    }

    /// Removes all endpoints. The aliases are kept, as in C++.
    pub fn clear(&mut self) {
        self.endpoints.clear();
    }

    /// Reserves room for `count` more endpoints.
    pub fn reserve(&mut self, count: usize) {
        self.endpoints.reserve(count);
    }

    /// The capacity of the endpoint storage.
    pub fn capacity(&self) -> usize {
        self.endpoints.capacity()
    }

    /// The first endpoint, if any.
    pub fn front(&self) -> Option<&IPEndPoint> {
        self.endpoints.first()
    }

    /// The last endpoint, if any.
    pub fn back(&self) -> Option<&IPEndPoint> {
        self.endpoints.last()
    }

    /// Appends an endpoint.
    pub fn push_back(&mut self, val: IPEndPoint) {
        self.endpoints.push(val);
    }

    /// Inserts the endpoints at `pos`.
    pub fn insert<I: IntoIterator<Item = IPEndPoint>>(&mut self, pos: usize, items: I) {
        let tail = self.endpoints.split_off(pos.min(self.endpoints.len()));
        self.endpoints.extend(items);
        self.endpoints.extend(tail);
    }

    /// The endpoints.
    pub fn endpoints(&self) -> &[IPEndPoint] {
        &self.endpoints
    }

    /// The endpoints, mutably.
    pub fn endpoints_mut(&mut self) -> &mut Vec<IPEndPoint> {
        &mut self.endpoints
    }

    /// The endpoint at `index`, if any.
    pub fn get(&self, index: usize) -> Option<&IPEndPoint> {
        self.endpoints.get(index)
    }
}

impl<'a> IntoIterator for &'a AddressList {
    type Item = &'a IPEndPoint;
    type IntoIter = std::slice::Iter<'a, IPEndPoint>;

    fn into_iter(self) -> Self::IntoIter {
        self.endpoints.iter()
    }
}

#[cfg(test)]
mod tests {
    use net_base_s1::ip_address::IPAddress;
    use net_base_s2::address_family::AddressFamily;

    use super::*;

    const CANONICAL_HOSTNAME: &str = "canonical.bar.com";

    /// The bytes of a \`sockaddr_in\` with \`addr\` and \`port\`, as on Linux.
    fn sockaddr_in(addr: [u8; 4], port: u16) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&2u16.to_ne_bytes());
        bytes.extend_from_slice(&port.to_be_bytes());
        bytes.extend_from_slice(&addr);
        bytes.extend_from_slice(&[0; 8]);
        bytes
    }

    /// The next permutation in lexicographic order, as \`std::next_permutation\`.
    fn next_permutation<T: Ord>(items: &mut [T]) -> bool {
        let Some(i) = (1..items.len()).rev().find(|&i| items[i - 1] < items[i]) else {
            return false;
        };
        let j = (i..items.len())
            .rev()
            .find(|&j| items[i - 1] < items[j])
            .unwrap_or(i);
        items.swap(i - 1, j);
        items[i..].reverse();
        true
    }

    #[test]
    fn canonical() {
        let addrinfo = AddrInfo {
            canonname: Some(CANONICAL_HOSTNAME.to_string()),
            sockaddr: sockaddr_in([0; 4], 0),
        };
        let addrlist1 = AddressList::create_from_addrinfo(&[addrinfo]);
        assert_eq!(addrlist1.dns_aliases(), ["canonical.bar.com".to_string()]);
        // Copying keeps the aliases.
        let addrlist2 = addrlist1.clone();
        assert_eq!(addrlist2.dns_aliases(), ["canonical.bar.com".to_string()]);
    }

    #[test]
    fn create_from_addrinfo() {
        let infos: Vec<AddrInfo> = (0u8..4)
            .map(|i| AddrInfo {
                canonname: None,
                sockaddr: sockaddr_in([i; 4], u16::from(i) << 2),
            })
            .collect();
        let list = AddressList::create_from_addrinfo(&infos);
        assert_eq!(list.size(), 4);
        for (i, endpoint) in list.endpoints().iter().enumerate() {
            assert_eq!(endpoint.get_family(), AddressFamily::Ipv4);
            // Only the first byte of the address is checked.
            assert_eq!(usize::from(endpoint.address().bytes().data()[0]), i);
            assert_eq!(usize::from(endpoint.port()), i << 2);
        }
        // A copy is independent of the original.
        let mut copy = list.clone();
        assert_eq!(copy.size(), 4);
        if let Some(entry) = copy.endpoints_mut().get_mut(1) {
            *entry = IPEndPoint::new(copy_address(&infos, 2), 0xBEEF, None);
        }
        let original = list.get(1).expect("entry 1");
        assert_eq!(original.address().bytes().data()[0], 1);
        assert_eq!(original.port(), 1 << 2);
    }

    fn copy_address(infos: &[AddrInfo], index: usize) -> IPAddress {
        let info = &infos[index];
        IPAddress::new(&info.sockaddr[4..8])
    }

    #[test]
    fn create_from_ip_address_list() {
        let literals = ["127.0.0.1", "2001:db8:0::42", "192.168.1.1"];
        let mut ip_list = IPAddressList::new();
        for literal in literals {
            let ip_address = IPAddress::from_ip_literal(literal).expect("valid literal");
            ip_list.push(ip_address);
        }
        let canonical_name = "canonical.example.com".to_string();
        let test_list =
            AddressList::create_from_ip_address_list(&ip_list, vec![canonical_name.clone()]);
        assert_eq!(test_list.dns_aliases(), [canonical_name]);
        assert_eq!(test_list.size(), literals.len());
    }

    #[test]
    fn get_canonical_name_when_unset() {
        let endpoint = IPEndPoint::new(IPAddress::from_ipv4(1, 2, 3, 4), 0, None);
        let addrlist = AddressList::from_endpoint(endpoint);
        assert!(addrlist.dns_aliases().is_empty());
    }

    #[test]
    fn set_default_canonical_name_then_set_dns_aliases() {
        let endpoint = IPEndPoint::new(IPAddress::from_ipv4(1, 2, 3, 4), 0, None);
        let mut addrlist = AddressList::from_endpoint(endpoint);
        addrlist.set_default_canonical_name();
        assert_eq!(addrlist.dns_aliases(), ["1.2.3.4".to_string()]);
        // Setting the aliases replaces the default canonical name.
        addrlist.set_dns_aliases(vec!["alias1".into(), "alias2".into(), "alias3".into()]);
        assert_eq!(addrlist.dns_aliases(), ["alias1", "alias2", "alias3"]);
    }

    #[test]
    fn set_default_canonical_name_then_append_dns_aliases() {
        let endpoint = IPEndPoint::new(IPAddress::from_ipv4(1, 2, 3, 4), 0, None);
        let mut addrlist = AddressList::from_endpoint(endpoint);
        addrlist.set_default_canonical_name();
        // Appending keeps the default canonical name.
        addrlist.append_dns_aliases(vec!["alias1".into(), "alias2".into(), "alias3".into()]);
        assert_eq!(
            addrlist.dns_aliases(),
            ["1.2.3.4", "alias1", "alias2", "alias3"]
        );
    }

    #[test]
    fn dns_aliases() {
        let endpoint = IPEndPoint::new(IPAddress::from_ipv4(1, 2, 3, 4), 0, None);
        let mut addrlist = AddressList::from_endpoint_with_aliases(
            endpoint,
            vec!["alias1".into(), "alias2".into(), "alias3".into()],
        );
        assert_eq!(addrlist.dns_aliases(), ["alias1", "alias2", "alias3"]);
        addrlist.append_dns_aliases(vec!["alias4".into(), "alias5".into(), "alias6".into()]);
        assert_eq!(
            addrlist.dns_aliases(),
            ["alias1", "alias2", "alias3", "alias4", "alias5", "alias6"]
        );
        addrlist.set_dns_aliases(vec!["alias7".into(), "alias8".into(), "alias9".into()]);
        assert_eq!(addrlist.dns_aliases(), ["alias7", "alias8", "alias9"]);
    }

    #[test]
    fn set_dns_aliases_with_single_empty_alias_clears_them() {
        let endpoint = IPEndPoint::new(IPAddress::from_ipv4(1, 2, 3, 4), 0, None);
        let mut addrlist = AddressList::from_endpoint(endpoint);
        addrlist.set_dns_aliases(vec![String::new()]);
        assert!(addrlist.dns_aliases().is_empty());
    }

    #[test]
    fn deduplicates_empty_address_list() {
        let mut empty = AddressList::new();
        empty.deduplicate();
        assert_eq!(empty.size(), 0);
    }

    #[test]
    fn deduplicates_singleton_address_list() {
        let mut singleton = AddressList::new();
        singleton.push_back(IPEndPoint::default());
        singleton.deduplicate();
        assert_eq!(singleton.endpoints(), [IPEndPoint::default()]);
    }

    #[test]
    fn deduplicates_longer_address_list() {
        let ep = |last: u8| IPEndPoint::new(IPAddress::from_ipv4(0, 0, 0, last), 0, None);
        let mut several = AddressList::new();
        *several.endpoints_mut() = vec![
            ep(1),
            ep(2),
            ep(2),
            ep(3),
            ep(2),
            ep(1),
            ep(2),
            ep(3),
            ep(2),
        ];
        several.deduplicate();
        // The order of the first instances is preserved.
        assert_eq!(several.endpoints(), [ep(1), ep(2), ep(3)]);
    }

    #[test]
    fn deduplicate_preserves_order() {
        let ep = |last: u8| IPEndPoint::new(IPAddress::from_ipv4(0, 0, 0, last), 0, None);
        let mut permutation = vec![ep(1), ep(1), ep(2), ep(2), ep(3)];
        loop {
            let mut expected: Vec<IPEndPoint> = Vec::new();
            for endpoint in &permutation {
                if !expected.contains(endpoint) {
                    expected.push(endpoint.clone());
                }
            }
            assert_eq!(expected.len(), 3);
            let mut address_list = AddressList::new();
            *address_list.endpoints_mut() = permutation.clone();
            address_list.deduplicate();
            assert_eq!(address_list.endpoints(), expected);
            if !next_permutation(&mut permutation) {
                break;
            }
        }
    }

    #[test]
    fn copy_with_port_preserves_scope_id() {
        let endpoint = IPEndPoint::new(
            IPAddress::from_ipv6([0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]),
            0,
            Some(10),
        );
        let list = AddressList::from_endpoint(endpoint);
        let copied = AddressList::copy_with_port(&list, 443);
        assert_eq!(copied.size(), 1);
        assert_eq!(copied.get(0).map(|e| e.port()), Some(443));
        assert_eq!(copied.get(0).map(|e| e.scope_id()), Some(Some(10)));
    }
}
