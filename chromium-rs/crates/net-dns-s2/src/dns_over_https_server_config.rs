// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/public/dns_over_https_server_config.{h,cc}`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use chromium_base::value::{Dict, List, Value};
use net_base_s1::ip_address::{IPAddress, IPAddressList};

use crate::uri_template::UriTemplateExpander;

const JSON_KEY_TEMPLATE: &str = "template";
const JSON_KEY_ENDPOINTS: &str = "endpoints";
const JSON_KEY_IPS: &str = "ips";

/// `DnsOverHttpsServerConfig::Endpoints`.
pub type Endpoints = Vec<IPAddressList>;

/// `GetHttpsHost`: the canonical host of `url`, if `url` is a valid HTTPS URL.
///
/// The C++ canonicalizes with `SCHEME_WITH_HOST_AND_PORT` by hand, because it
/// runs before GURL's scheme registry is ready. The GURL parser here gives the
/// same scheme and canonical host for the URLs that reach this code.
fn get_https_host(url: &str) -> Option<String> {
    let gurl = url_parse_s1::gurl(url);
    if !gurl.is_valid() || gurl.scheme() != b"https" {
        return None;
    }
    String::from_utf8(gurl.host().to_vec()).ok()
}

/// `IsValidDohTemplate`: whether `server_template` is a valid DoH template.
/// Returns `Some(use_post)` when it is valid.
fn is_valid_doh_template(
    expander: &dyn UriTemplateExpander,
    server_template: &str,
) -> Option<bool> {
    const TEST_QUERY: &str = "this_is_a_test_query";
    let mut template_params = BTreeMap::new();
    template_params.insert("dns".to_string(), TEST_QUERY.to_string());
    let (valid_template, url_string, vars_found): (bool, String, BTreeSet<String>) =
        expander.expand(server_template, &template_params);
    if !valid_template {
        // The URI template is malformed.
        return None;
    }
    let Some(host) = get_https_host(&url_string) else {
        // The expanded template must be a valid HTTPS URL.
        return None;
    };
    if host.contains(TEST_QUERY) {
        // The dns variable must not be part of the hostname.
        return None;
    }
    // If the template contains a dns variable, use GET, otherwise use POST.
    Some(!vars_found.contains("dns"))
}

/// Simple representation of a DoH server for use in configurations.
#[derive(Clone, Debug, Default)]
pub struct DnsOverHttpsServerConfig {
    server_template: String,
    use_post: bool,
    endpoints: Endpoints,
}

impl DnsOverHttpsServerConfig {
    fn new(server_template: String, use_post: bool, endpoints: Endpoints) -> Self {
        Self {
            server_template,
            use_post,
            endpoints,
        }
    }

    /// `DnsOverHttpsServerConfig::FromString`. Returns `None` if
    /// `doh_template` is invalid.
    pub fn from_string(
        expander: &dyn UriTemplateExpander,
        doh_template: String,
        endpoints: Endpoints,
    ) -> Option<Self> {
        let use_post = is_valid_doh_template(expander, &doh_template)?;
        Some(Self::new(doh_template, use_post, endpoints))
    }

    /// `DnsOverHttpsServerConfig::FromValue`.
    pub fn from_value(expander: &dyn UriTemplateExpander, value: &Dict) -> Option<Self> {
        let server_template = value.get(JSON_KEY_TEMPLATE)?.as_str()?;
        let use_post = is_valid_doh_template(expander, server_template)?;
        let mut endpoints = Endpoints::new();
        if let Some(endpoints_json) = value.get(JSON_KEY_ENDPOINTS) {
            let json_list = endpoints_json.as_list()?;
            endpoints.reserve(json_list.len());
            for endpoint in json_list {
                let dict = endpoint.as_dict()?;
                let mut parsed_ips = IPAddressList::new();
                if let Some(ips) = dict.get(JSON_KEY_IPS) {
                    let ip_list = ips.as_list()?;
                    parsed_ips.reserve(ip_list.len());
                    for ip in ip_list {
                        let ip_str = ip.as_str()?;
                        let mut parsed = IPAddress::default();
                        if !parsed.assign_from_ip_literal(ip_str) {
                            return None;
                        }
                        parsed_ips.push(parsed);
                    }
                }
                endpoints.push(parsed_ips);
            }
        }
        Some(Self::new(server_template.to_string(), use_post, endpoints))
    }

    /// `DnsOverHttpsServerConfig::server_template`.
    pub fn server_template(&self) -> &str {
        &self.server_template
    }

    /// `DnsOverHttpsServerConfig::server_template_piece`.
    pub fn server_template_piece(&self) -> &str {
        &self.server_template
    }

    /// `DnsOverHttpsServerConfig::use_post`.
    pub fn use_post(&self) -> bool {
        self.use_post
    }

    /// `DnsOverHttpsServerConfig::endpoints`.
    pub fn endpoints(&self) -> &Endpoints {
        &self.endpoints
    }

    /// `DnsOverHttpsServerConfig::IsSimple`: there are no endpoints.
    pub fn is_simple(&self) -> bool {
        self.endpoints.is_empty()
    }

    /// `DnsOverHttpsServerConfig::ToValue`.
    pub fn to_value(&self) -> Dict {
        let mut value = Dict::new();
        value.insert(
            JSON_KEY_TEMPLATE.to_string(),
            Value::String(self.server_template.clone()),
        );
        if !self.endpoints.is_empty() {
            let mut bindings = List::new();
            for ip_list in &self.endpoints {
                let mut binding = Dict::new();
                let ips: List = ip_list
                    .iter()
                    .map(|ip| Value::String(ip.to_string()))
                    .collect();
                binding.insert(JSON_KEY_IPS.to_string(), Value::List(ips));
                bindings.push(Value::Dict(binding));
            }
            value.insert(JSON_KEY_ENDPOINTS.to_string(), Value::List(bindings));
        }
        value
    }
}

/// `operator==`. `use_post_` is derived from `server_template_`, so it is not
/// compared.
impl PartialEq for DnsOverHttpsServerConfig {
    fn eq(&self, other: &Self) -> bool {
        self.server_template == other.server_template && self.endpoints == other.endpoints
    }
}

impl Eq for DnsOverHttpsServerConfig {}

/// `operator<`: compares `(server_template, endpoints)`.
impl PartialOrd for DnsOverHttpsServerConfig {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for DnsOverHttpsServerConfig {
    fn cmp(&self, other: &Self) -> Ordering {
        (&self.server_template, &self.endpoints).cmp(&(&other.server_template, &other.endpoints))
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::value::JsonOptions;
    use net_base_s1::ip_address::IPAddress;

    use super::*;
    use crate::uri_template::test_support::SubsetExpander;

    const E: SubsetExpander = SubsetExpander;
    const TEMPLATE: &str = "https://dnsserver.example.net/dns-query{?dns}";

    fn ip(literal: &str) -> IPAddress {
        let mut ip = IPAddress::default();
        assert!(ip.assign_from_ip_literal(literal));
        ip
    }

    fn endpoints() -> Endpoints {
        vec![
            vec![ip("192.0.2.1"), ip("2001:db8::1")],
            vec![ip("192.0.2.2"), ip("2001:db8::2")],
        ]
    }

    fn dict(json: &str) -> Dict {
        match Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS) {
            Some(Value::Dict(d)) => d,
            other => panic!("not a dictionary: {other:?}"),
        }
    }

    fn config(template: &str, endpoints: Endpoints) -> DnsOverHttpsServerConfig {
        DnsOverHttpsServerConfig::from_string(&E, template.to_string(), endpoints)
            .unwrap_or_else(|| panic!("valid template"))
    }

    #[test]
    fn empty() {
        assert!(DnsOverHttpsServerConfig::from_string(&E, String::new(), Vec::new()).is_none());
    }

    #[test]
    fn simple() {
        let parsed = config(TEMPLATE, Vec::new());
        assert!(parsed.is_simple());
        assert!(!parsed.use_post());
    }

    #[test]
    fn to_value_simple() {
        let parsed = config(TEMPLATE, Vec::new());
        assert_eq!(
            parsed.to_value(),
            dict(r#"{"template": "https://dnsserver.example.net/dns-query{?dns}"}"#)
        );
    }

    #[test]
    fn to_value_with_endpoints() {
        let parsed = config(TEMPLATE, endpoints());
        assert!(!parsed.is_simple());
        assert_eq!(parsed.endpoints(), &endpoints());
        assert_eq!(
            parsed.to_value(),
            dict(
                r#"{
        "template": "https://dnsserver.example.net/dns-query{?dns}",
        "endpoints": [{
          "ips": ["192.0.2.1", "2001:db8::1"]
        }, {
          "ips": ["192.0.2.2", "2001:db8::2"]
        }]
      }"#
            )
        );
    }

    #[test]
    fn from_value_simple() {
        let input = dict(r#"{"template": "https://dnsserver.example.net/dns-query{?dns}"}"#);
        let parsed = DnsOverHttpsServerConfig::from_value(&E, &input);
        assert_eq!(parsed, Some(config(TEMPLATE, Vec::new())));
    }

    #[test]
    fn from_value_with_endpoints() {
        let input = dict(
            r#"{
      "template": "https://dnsserver.example.net/dns-query{?dns}",
      "endpoints": [{
        "ips": ["192.0.2.1", "2001:db8::1"]
      }, {
        "ips": ["192.0.2.2", "2001:db8::2"]
      }]
    }"#,
        );
        let parsed = DnsOverHttpsServerConfig::from_value(&E, &input);
        assert_eq!(parsed, Some(config(TEMPLATE, endpoints())));
    }

    #[test]
    fn from_value_with_unknown_key() {
        let input = dict(
            r#"{
      "template": "https://dnsserver.example.net/dns-query{?dns}",
      "unknown key": "value is ignored"
    }"#,
        );
        let parsed = DnsOverHttpsServerConfig::from_value(&E, &input);
        assert_eq!(parsed, Some(config(TEMPLATE, Vec::new())));
    }

    #[test]
    fn from_value_invalid() {
        // Empty dictionary.
        assert!(DnsOverHttpsServerConfig::from_value(&E, &Dict::new()).is_none());
        // Wrong scheme.
        let wrong_scheme = dict(r#"{"template": "http://dnsserver.example.net/dns-query{?dns}"}"#);
        assert!(DnsOverHttpsServerConfig::from_value(&E, &wrong_scheme).is_none());
        // Wrong template type.
        assert!(
            DnsOverHttpsServerConfig::from_value(&E, &dict(r#"{"template": 12345}"#)).is_none()
        );
        // Wrong endpoints type.
        let endpoints_dict = dict(
            r#"{
      "template": "https://dnsserver.example.net/dns-query{?dns}",
      "endpoints": {
         "ips": ["192.0.2.1", "2001:db8::1"]
      }
    }"#,
        );
        assert!(DnsOverHttpsServerConfig::from_value(&E, &endpoints_dict).is_none());
        // Wrong "ips" type.
        let ips_string = dict(
            r#"{
      "template": "https://dnsserver.example.net/dns-query{?dns}",
      "endpoints": [{
        "ips": "192.0.2.1"
      }]
    }"#,
        );
        assert!(DnsOverHttpsServerConfig::from_value(&E, &ips_string).is_none());
        // Wrong IP type.
        let ip_number = dict(
            r#"{
      "template": "https://dnsserver.example.net/dns-query{?dns}",
      "endpoints": [{
        "ips": ["2001:db8::1", 192.021]
      }]
    }"#,
        );
        assert!(DnsOverHttpsServerConfig::from_value(&E, &ip_number).is_none());
        // Bad IP address.
        let bad_ip = dict(
            r#"{
      "template": "https://dnsserver.example.net/dns-query{?dns}",
     "endpoints": [{
        "ips": ["2001:db8::1", "256.257.258.259"]
      }]
    }"#,
        );
        assert!(DnsOverHttpsServerConfig::from_value(&E, &bad_ip).is_none());
    }
}
