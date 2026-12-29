// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_config.{h,cc}`.
//!
//! [`NetworkConfig::parse_from_service_property_value`] reads the Shill
//! `NetworkConfig` dictionary. The C++ takes the property names from
//! `third_party/cros_system_api/dbus/shill/dbus-constants.h`, which is not in
//! the source tree this port uses. So the names are passed in as
//! [`NetworkConfigPropertyNames`], and the caller supplies the real strings.
//!
//! `NET_LOG(ERROR)` is not ported (logging is not in this port). The C++ logs
//! each rejected value and then keeps going, so the Rust skips it silently.
//!
//! The C++ calls `Value::GetString()` on each search domain without checking
//! its type. That CHECK-fails in C++ on a non-string. Here a non-string search
//! domain is skipped.

use chromium_base::value::Value;
use net_base_s1::ip_address::{parse_cidr_block, IPAddress};

/// The Shill property names that [`NetworkConfig::parse_from_service_property_value`]
/// reads. These are the `shill::kNetworkConfig*Property` constants.
#[derive(Clone, Copy, Debug)]
pub struct NetworkConfigPropertyNames<'a> {
    pub ipv4_address: &'a str,
    pub ipv4_gateway: &'a str,
    pub ipv6_addresses: &'a str,
    pub ipv6_gateway: &'a str,
    pub name_servers: &'a str,
    pub search_domains: &'a str,
    pub included_routes: &'a str,
    pub excluded_routes: &'a str,
    pub mtu: &'a str,
    pub session_id: &'a str,
}

/// `NetworkConfig::IPCIDR`: an address with a prefix length.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IpCidr {
    pub addr: IPAddress,
    pub prefix_len: i32,
}

/// `ash::NetworkConfig`: the network layer configuration of a Shill service.
/// All fields are optional, so they can be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkConfig {
    /// The assigned IPv4 address of the device on this network.
    pub ipv4_address: Option<IpCidr>,
    /// The IPv4 gateway on the network.
    pub ipv4_gateway: Option<IPAddress>,
    /// The assigned IPv6 addresses of the device on this network.
    pub ipv6_addresses: Vec<IpCidr>,
    /// The IPv6 gateway on the network.
    pub ipv6_gateway: Option<IPAddress>,
    /// The name servers, IPv4 and IPv6, and the search domains.
    pub dns_servers: Vec<IPAddress>,
    pub search_domains: Vec<String>,
    /// The maximum transmission unit. 0 means the platform default (1500).
    pub mtu: i32,
    /// The unique id of the current connection instance, from Shill's Network layer.
    pub session_id: Option<i32>,
    /// The prefixes that should be routed via this network. Only meaningful for VPNs.
    pub included_routes: Vec<IpCidr>,
    pub excluded_routes: Vec<IpCidr>,
}

/// `ParseCIDR`: a CIDR string value. An empty string gives `None`, as does a
/// value that is not a string or does not parse.
fn parse_cidr(value: &Value) -> Option<IpCidr> {
    let text = value.as_str()?;
    if text.is_empty() {
        return None;
    }
    let mut addr = IPAddress::default();
    let mut prefix_len = 0usize;
    if !parse_cidr_block(text, &mut addr, &mut prefix_len) {
        return None;
    }
    Some(IpCidr {
        addr,
        // `static_cast<int>(prefix_len)`: the C++ truncates the value.
        prefix_len: prefix_len as i32,
    })
}

/// `ParseIPAddress`: an IP literal string value. An empty string gives `None`.
fn parse_ip_address(value: &Value) -> Option<IPAddress> {
    let text = value.as_str()?;
    if text.is_empty() {
        return None;
    }
    IPAddress::from_ip_literal(text)
}

fn parse_cidr_list(list: Option<&Value>) -> Vec<IpCidr> {
    let Some(items) = list.and_then(Value::as_list) else {
        return Vec::new();
    };
    items.iter().filter_map(parse_cidr).collect()
}

impl NetworkConfig {
    /// `ParseFromServicePropertyValue`: parses the `NetworkConfig` property of
    /// a Shill service. Returns `None` if `value` is not a dictionary or is an
    /// empty one. Otherwise it parses on a best-effort basis.
    pub fn parse_from_service_property_value(
        value: &Value,
        names: &NetworkConfigPropertyNames<'_>,
    ) -> Option<NetworkConfig> {
        let dict = value.as_dict()?;
        if dict.is_empty() {
            return None;
        }
        let mut config = NetworkConfig::default();

        // IPv4 address and gateway.
        if let Some(v) = dict.get(names.ipv4_address) {
            config.ipv4_address = parse_cidr(v);
        }
        if let Some(v) = dict.get(names.ipv4_gateway) {
            config.ipv4_gateway = parse_ip_address(v);
        }

        // IPv6 addresses and gateway.
        config.ipv6_addresses = parse_cidr_list(dict.get(names.ipv6_addresses));
        if let Some(v) = dict.get(names.ipv6_gateway) {
            config.ipv6_gateway = parse_ip_address(v);
        }

        // DNS and search domains. Unspecified entries can show up as 0.0.0.0.
        if let Some(items) = dict.get(names.name_servers).and_then(Value::as_list) {
            config.dns_servers = items
                .iter()
                .filter_map(parse_ip_address)
                .filter(|address| !address.is_zero())
                .collect();
        }
        if let Some(items) = dict.get(names.search_domains).and_then(Value::as_list) {
            config.search_domains = items
                .iter()
                .filter_map(|domain| domain.as_str().map(str::to_owned))
                .collect();
        }

        // Included and excluded routes.
        config.included_routes = parse_cidr_list(dict.get(names.included_routes));
        config.excluded_routes = parse_cidr_list(dict.get(names.excluded_routes));

        // MTU and session id. Only positive whole numbers are kept.
        let mtu = dict.get(names.mtu).and_then(Value::as_int).unwrap_or(0);
        if mtu > 0 {
            config.mtu = mtu;
        }
        let session_id = dict
            .get(names.session_id)
            .and_then(Value::as_int)
            .unwrap_or(0);
        if session_id > 0 {
            config.session_id = Some(session_id);
        }

        Some(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const NAMES: NetworkConfigPropertyNames<'static> = NetworkConfigPropertyNames {
        ipv4_address: "IPv4Address",
        ipv4_gateway: "IPv4Gateway",
        ipv6_addresses: "IPv6Addresses",
        ipv6_gateway: "IPv6Gateway",
        name_servers: "NameServers",
        search_domains: "SearchDomains",
        included_routes: "IncludedRoutes",
        excluded_routes: "ExcludedRoutes",
        mtu: "MTU",
        session_id: "SessionID",
    };

    fn dict(entries: Vec<(&str, Value)>) -> Value {
        let map: BTreeMap<String, Value> = entries
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
        Value::Dict(map)
    }

    fn list(items: Vec<&str>) -> Value {
        Value::List(items.into_iter().map(Value::from).collect())
    }

    #[test]
    fn non_dictionary_and_empty_dictionary_give_none() {
        assert!(NetworkConfig::parse_from_service_property_value(&Value::Null, &NAMES).is_none());
        assert!(NetworkConfig::parse_from_service_property_value(&dict(vec![]), &NAMES).is_none());
    }

    #[test]
    fn parses_addresses_gateways_and_routes() {
        let value = dict(vec![
            ("IPv4Address", Value::from("10.10.3.1/20")),
            ("IPv4Gateway", Value::from("10.10.0.1")),
            (
                "IPv6Addresses",
                list(vec!["a:b:c::/46", "", "not-an-address"]),
            ),
            ("IncludedRoutes", list(vec!["0.0.0.0/0"])),
            ("ExcludedRoutes", list(vec!["10.0.0.0/8"])),
        ]);
        let config = NetworkConfig::parse_from_service_property_value(&value, &NAMES)
            .expect("the dictionary is not empty");
        let ipv4 = config.ipv4_address.expect("the IPv4 address parses");
        assert_eq!(ipv4.prefix_len, 20);
        assert_eq!(
            ipv4.addr,
            IPAddress::from_ip_literal("10.10.3.1").expect("literal")
        );
        assert_eq!(config.ipv4_gateway, IPAddress::from_ip_literal("10.10.0.1"));
        assert_eq!(config.ipv6_addresses.len(), 1);
        assert_eq!(config.ipv6_addresses[0].prefix_len, 46);
        assert_eq!(config.included_routes.len(), 1);
        assert_eq!(config.included_routes[0].prefix_len, 0);
        assert_eq!(config.excluded_routes[0].prefix_len, 8);
    }

    #[test]
    fn zero_name_servers_are_dropped() {
        let value = dict(vec![("NameServers", list(vec!["8.8.8.8", "0.0.0.0", ""]))]);
        let config = NetworkConfig::parse_from_service_property_value(&value, &NAMES)
            .expect("the dictionary is not empty");
        assert_eq!(
            config.dns_servers,
            vec![IPAddress::from_ip_literal("8.8.8.8").expect("literal")]
        );
    }

    #[test]
    fn mtu_and_session_id_are_kept_only_when_positive_integers() {
        let value = dict(vec![
            ("MTU", Value::Int(1400)),
            ("SessionID", Value::Int(0)),
        ]);
        let config = NetworkConfig::parse_from_service_property_value(&value, &NAMES)
            .expect("the dictionary is not empty");
        assert_eq!(config.mtu, 1400);
        assert_eq!(config.session_id, None);

        let value = dict(vec![
            ("MTU", Value::Double(1400.0)),
            ("SessionID", Value::Int(7)),
        ]);
        let config = NetworkConfig::parse_from_service_property_value(&value, &NAMES)
            .expect("the dictionary is not empty");
        assert_eq!(config.mtu, 0);
        assert_eq!(config.session_id, Some(7));
    }

    #[test]
    fn parse_value() {
        let value = dict(vec![
            ("IPv4Address", Value::from("1.2.3.4/24")),
            ("IPv4Gateway", Value::from("1.2.3.5")),
            ("IPv6Addresses", list(vec!["fd00::1/64", "fd00::2/64"])),
            ("IPv6Gateway", Value::from("fd01::2")),
            ("NameServers", list(vec!["4.3.2.1", "fdfd::1", "0.0.0.0"])),
            ("SearchDomains", list(vec!["domain1", "domain2"])),
            ("MTU", Value::Int(1400)),
            ("SessionID", Value::Int(42)),
            ("IncludedRoutes", list(vec!["10.10.10.0/24", "fd01::/64"])),
            ("ExcludedRoutes", list(vec!["10.20.30.0/24", "fd02::/64"])),
        ]);
        let config = NetworkConfig::parse_from_service_property_value(&value, &NAMES)
            .expect("the dictionary is not empty");
        let ipv4 = config.ipv4_address.expect("the IPv4 address parses");
        assert_eq!(ipv4.addr.to_string(), "1.2.3.4");
        assert_eq!(ipv4.prefix_len, 24);
        assert_eq!(
            config.ipv4_gateway.map(|a| a.to_string()),
            Some("1.2.3.5".to_owned())
        );
        assert_eq!(config.ipv6_addresses.len(), 2);
        assert_eq!(config.ipv6_addresses[0].addr.to_string(), "fd00::1");
        assert_eq!(config.ipv6_addresses[0].prefix_len, 64);
        assert_eq!(config.ipv6_addresses[1].addr.to_string(), "fd00::2");
        assert_eq!(config.ipv6_addresses[1].prefix_len, 64);
        assert_eq!(
            config.ipv6_gateway.map(|a| a.to_string()),
            Some("fd01::2".to_owned())
        );
        assert_eq!(config.dns_servers.len(), 2);
        assert_eq!(config.dns_servers[0].to_string(), "4.3.2.1");
        assert_eq!(config.dns_servers[1].to_string(), "fdfd::1");
        assert_eq!(
            config.search_domains,
            vec!["domain1".to_owned(), "domain2".to_owned()]
        );
        assert_eq!(config.mtu, 1400);
        assert_eq!(config.session_id, Some(42));
        assert_eq!(config.included_routes.len(), 2);
        assert_eq!(config.included_routes[0].addr.to_string(), "10.10.10.0");
        assert_eq!(config.included_routes[0].prefix_len, 24);
        assert_eq!(config.included_routes[1].addr.to_string(), "fd01::");
        assert_eq!(config.included_routes[1].prefix_len, 64);
        assert_eq!(config.excluded_routes.len(), 2);
        assert_eq!(config.excluded_routes[0].addr.to_string(), "10.20.30.0");
        assert_eq!(config.excluded_routes[0].prefix_len, 24);
        assert_eq!(config.excluded_routes[1].addr.to_string(), "fd02::");
        assert_eq!(config.excluded_routes[1].prefix_len, 64);
    }

    #[test]
    fn parse_empty_value() {
        assert!(NetworkConfig::parse_from_service_property_value(&dict(vec![]), &NAMES).is_none());
    }

    #[test]
    fn non_string_search_domains_are_skipped() {
        let value = dict(vec![(
            "SearchDomains",
            Value::List(vec![Value::from("example.com"), Value::Int(3)]),
        )]);
        let config = NetworkConfig::parse_from_service_property_value(&value, &NAMES)
            .expect("the dictionary is not empty");
        assert_eq!(config.search_domains, vec!["example.com".to_owned()]);
    }
}
