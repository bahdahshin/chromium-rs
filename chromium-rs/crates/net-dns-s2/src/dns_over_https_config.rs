// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/public/dns_over_https_config.{h,cc}`.

use chromium_base::value::{Dict, JsonOptions, List, Value};

use crate::dns_over_https_server_config::DnsOverHttpsServerConfig;
use crate::uri_template::UriTemplateExpander;

const JSON_KEY_SERVERS: &str = "servers";

/// `base::kWhitespaceASCII`.
const WHITESPACE_ASCII: &[char] = &[' ', '\t', '\n', '\u{0b}', '\u{0c}', '\r'];

/// `SplitGroup`: the whitespace-separated templates of a group, without empty
/// ones.
fn split_group(group: &str) -> Vec<String> {
    group
        .split(WHITESPACE_ASCII)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// `ParseTemplates`: each template parsed on its own.
fn parse_templates(
    expander: &dyn UriTemplateExpander,
    templates: Vec<String>,
) -> Vec<Option<DnsOverHttpsServerConfig>> {
    templates
        .into_iter()
        .map(|s| DnsOverHttpsServerConfig::from_string(expander, s, Vec::new()))
        .collect()
}

/// `FromValue` in the anonymous namespace: a config from its JSON dictionary.
fn from_value(expander: &dyn UriTemplateExpander, value: &Dict) -> Option<DnsOverHttpsConfig> {
    let servers_value = value.get(JSON_KEY_SERVERS)?.as_list()?;
    let mut servers = Vec::with_capacity(servers_value.len());
    for elt in servers_value {
        let dict = elt.as_dict()?;
        let parsed = DnsOverHttpsServerConfig::from_value(expander, dict)?;
        servers.push(parsed);
    }
    Some(DnsOverHttpsConfig::new(servers))
}

/// `FromJson`: a config from a JSON object with Chromium's extensions.
fn from_json(expander: &dyn UriTemplateExpander, json: &str) -> Option<DnsOverHttpsConfig> {
    let value = Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS)?;
    let dict = value.as_dict()?;
    from_value(expander, dict)
}

/// Writes `value` as JSON with the layout of `JSONWriter` and
/// `OPTIONS_PRETTY_PRINT` (`base/json/json_writer.cc`). A dictionary puts each
/// member on its own line, indented by three spaces per level, and a closing
/// brace on its own line, even when it is empty. A list is written on one line
/// as `[ a, b ]`, and an empty list as `[  ]`. Scalars use the compact form
/// from `Value::to_json`. The caller adds the final newline.
fn write_pretty(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::List(list) => {
            out.push_str("[ ");
            for (i, item) in list.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_pretty(item, depth, out);
            }
            out.push_str(" ]");
        }
        Value::Dict(dict) => {
            out.push_str("{\n");
            for (i, (key, item)) in dict.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                push_indent(depth + 1, out);
                out.push_str(&Value::String(key.clone()).to_json());
                out.push_str(": ");
                write_pretty(item, depth + 1, out);
            }
            if !dict.is_empty() {
                out.push('\n');
            }
            push_indent(depth, out);
            out.push('}');
        }
        other => out.push_str(&other.to_json()),
    }
}

/// `IndentLine`: three spaces per level.
fn push_indent(depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("   ");
    }
}

/// Represents a collection of `DnsOverHttpsServerConfig`. The string
/// representation is either a JSON object or a whitespace-separated list of DoH
/// URI templates. The Value representation is a list of dictionaries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DnsOverHttpsConfig {
    servers: Vec<DnsOverHttpsServerConfig>,
}

impl DnsOverHttpsConfig {
    /// `explicit DnsOverHttpsConfig(std::vector<DnsOverHttpsServerConfig>)`.
    pub fn new(servers: Vec<DnsOverHttpsServerConfig>) -> Self {
        Self { servers }
    }

    /// `FromTemplates`: all templates must be valid for the group to be valid.
    fn from_templates(
        expander: &dyn UriTemplateExpander,
        server_templates: Vec<String>,
    ) -> Option<Self> {
        let mut servers = Vec::new();
        for server_config in parse_templates(expander, server_templates) {
            servers.push(server_config?);
        }
        Some(Self::new(servers))
    }

    /// `FromTemplatesForTesting`.
    pub fn from_templates_for_testing(
        expander: &dyn UriTemplateExpander,
        server_templates: Vec<String>,
    ) -> Option<Self> {
        Self::from_templates(expander, server_templates)
    }

    /// `FromString`: returns `None` if the input is empty or invalid, even
    /// partly invalid.
    pub fn from_string(expander: &dyn UriTemplateExpander, doh_config: &str) -> Option<Self> {
        let parsed = from_json(expander, doh_config);
        if let Some(parsed) = parsed {
            if !parsed.servers().is_empty() {
                return Some(parsed);
            }
        }
        let server_templates = split_group(doh_config);
        if server_templates.is_empty() {
            // `doh_config` must contain at least one server.
            return None;
        }
        Self::from_templates(expander, server_templates)
    }

    /// `FromStringLax`: skips any invalid templates in the
    /// whitespace-separated form. The result may be empty.
    pub fn from_string_lax(expander: &dyn UriTemplateExpander, doh_config: &str) -> Self {
        if let Some(parsed) = from_json(expander, doh_config) {
            return parsed;
        }
        let servers = parse_templates(expander, split_group(doh_config))
            .into_iter()
            .flatten()
            .collect();
        Self::new(servers)
    }

    /// The servers that comprise this config. May be empty.
    pub fn servers(&self) -> &[DnsOverHttpsServerConfig] {
        &self.servers
    }

    /// `ToString`: inverse of `from_string`. Uses the JSON representation if
    /// some server has endpoints.
    pub fn to_string_form(&self) -> String {
        if self.servers.iter().all(DnsOverHttpsServerConfig::is_simple) {
            // Return the templates on separate lines.
            let strings: Vec<&str> = self
                .servers
                .iter()
                .map(DnsOverHttpsServerConfig::server_template_piece)
                .collect();
            return strings.join("\n");
        }
        let mut json = String::new();
        write_pretty(&Value::Dict(self.to_value()), 0, &mut json);
        // The C++ trims trailing whitespace from the pretty-printed output.
        json.trim_end().to_string()
    }

    /// `ToValue`: encodes the config as a dictionary. Used to produce the JSON
    /// representation.
    pub fn to_value(&self) -> Dict {
        let list: List = self
            .servers
            .iter()
            .map(|server| Value::Dict(server.to_value()))
            .collect();
        let mut dict = Dict::new();
        dict.insert(JSON_KEY_SERVERS.to_string(), Value::List(list));
        dict
    }
}

#[cfg(test)]
mod tests {
    use net_base_s1::ip_address::IPAddress;

    use super::*;
    use crate::uri_template::test_support::SubsetExpander;

    const E: SubsetExpander = SubsetExpander;

    fn server1() -> DnsOverHttpsServerConfig {
        DnsOverHttpsServerConfig::from_string(&E, "https://example1.test".into(), Vec::new())
            .unwrap_or_else(|| panic!("valid template"))
    }

    fn server2() -> DnsOverHttpsServerConfig {
        DnsOverHttpsServerConfig::from_string(&E, "https://example2.test".into(), Vec::new())
            .unwrap_or_else(|| panic!("valid template"))
    }

    fn dict(json: &str) -> Dict {
        match Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS) {
            Some(Value::Dict(d)) => d,
            other => panic!("not a dictionary: {other:?}"),
        }
    }

    #[test]
    fn single_value() {
        let config = DnsOverHttpsConfig::new(vec![server1()]);
        assert_eq!(config.servers(), &[server1()][..]);
        assert_eq!(
            config.to_value(),
            dict(r#"{"servers": [{"template": "https://example1.test"}]}"#)
        );
        assert_eq!(config, config.clone());
    }

    #[test]
    fn multi_value() {
        let servers = vec![server1(), server2()];
        let config = DnsOverHttpsConfig::new(servers.clone());
        assert_eq!(config.servers(), &servers[..]);
        assert_eq!(
            config.to_string_form(),
            "https://example1.test\nhttps://example2.test"
        );
        assert_eq!(
            config.to_value(),
            dict(
                r#"{"servers": [{"template": "https://example1.test"}, {"template": "https://example2.test"}]}"#
            )
        );
        assert_eq!(config, config.clone());
    }

    #[test]
    fn equal() {
        let a = DnsOverHttpsConfig::new(vec![server1()]);
        let a2 = DnsOverHttpsConfig::new(vec![server1()]);
        let b = DnsOverHttpsConfig::new(vec![server1(), server2()]);
        let b2 = DnsOverHttpsConfig::new(vec![server1(), server2()]);
        assert_eq!(a, a2);
        assert_eq!(b, b2);
    }

    #[test]
    fn not_equal() {
        let a = DnsOverHttpsConfig::new(vec![server1()]);
        let b = DnsOverHttpsConfig::new(vec![server2()]);
        let c = DnsOverHttpsConfig::new(vec![server1(), server2()]);
        let d = DnsOverHttpsConfig::new(vec![server2(), server1()]);
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);
        assert_ne!(c, d);
    }

    #[test]
    fn from_string_single_value() {
        assert_eq!(
            DnsOverHttpsConfig::from_string(&E, "https://example1.test"),
            Some(DnsOverHttpsConfig::new(vec![server1()]))
        );
    }

    #[test]
    fn from_string_multi_value() {
        assert_eq!(
            DnsOverHttpsConfig::from_string(&E, "https://example1.test\nhttps://example2.test"),
            Some(DnsOverHttpsConfig::new(vec![server1(), server2()]))
        );
    }

    #[test]
    fn from_string_extra_whitespace() {
        let config = DnsOverHttpsConfig::from_string(
            &E,
            "  \thttps://example1.test    https://example2.test\n ",
        );
        assert_eq!(
            config,
            Some(DnsOverHttpsConfig::new(vec![server1(), server2()]))
        );
        let config2 =
            DnsOverHttpsConfig::from_string(&E, "https://example1.test\thttps://example2.test");
        assert_eq!(config2, config);
    }

    #[test]
    fn from_string_empty() {
        assert_eq!(DnsOverHttpsConfig::from_string(&E, ""), None);
        assert_eq!(
            DnsOverHttpsConfig::from_string_lax(&E, ""),
            DnsOverHttpsConfig::default()
        );
    }

    #[test]
    fn from_string_all_invalid() {
        assert_eq!(DnsOverHttpsConfig::from_string(&E, "foo"), None);
        assert_eq!(
            DnsOverHttpsConfig::from_string_lax(&E, "foo"),
            DnsOverHttpsConfig::default()
        );
        assert_eq!(DnsOverHttpsConfig::from_string(&E, "foo bar"), None);
        assert_eq!(
            DnsOverHttpsConfig::from_string_lax(&E, "foo bar"),
            DnsOverHttpsConfig::default()
        );
    }

    #[test]
    fn from_string_some_invalid() {
        let some_invalid = "foo https://example1.test bar https://example2.test baz";
        assert_eq!(DnsOverHttpsConfig::from_string(&E, some_invalid), None);
        assert_eq!(
            DnsOverHttpsConfig::from_string_lax(&E, some_invalid),
            DnsOverHttpsConfig::new(vec![server1(), server2()])
        );
    }

    #[test]
    fn json() {
        let parsed = DnsOverHttpsConfig::from_string(
            &E,
            r#"
    {
      "servers": [{
        "template": "https://dnsserver.example.net/dns-query{?dns}",
        "endpoints": [{
          "ips": ["192.0.2.1", "2001:db8::1"]
        }, {
          "ips": ["192.0.2.2", "2001:db8::2"]
        }]
      }]
    }
  "#,
        )
        .unwrap_or_else(|| panic!("valid JSON"));
        assert_eq!(parsed.servers().len(), 1);
        assert_eq!(
            DnsOverHttpsConfig::from_string(&E, &parsed.to_string_form()),
            Some(parsed)
        );
    }

    #[test]
    fn json_with_unknown_key() {
        let parsed = DnsOverHttpsConfig::from_string(
            &E,
            r#"
    {
      "servers": [{
        "template": "https://dnsserver.example.net/dns-query{?dns}"
      }],
      "unknown key": "value is ignored"
    }
  "#,
        )
        .unwrap_or_else(|| panic!("valid JSON"));
        assert_eq!(parsed.servers().len(), 1);
        assert_eq!(
            DnsOverHttpsConfig::from_string(&E, &parsed.to_string_form()),
            Some(parsed)
        );
    }

    #[test]
    fn bad_json() {
        // Not JSON.
        assert_eq!(DnsOverHttpsConfig::from_string(&E, "{"), None);
        // No servers.
        assert_eq!(DnsOverHttpsConfig::from_string(&E, "{}"), None);
        // Not a dictionary.
        assert_eq!(DnsOverHttpsConfig::from_string(&E, "[]"), None);
        // Wrong type for "servers".
        assert_eq!(
            DnsOverHttpsConfig::from_string(&E, "{\"servers\": 12345}"),
            None
        );
        // One bad server.
        assert_eq!(
            DnsOverHttpsConfig::from_string(
                &E,
                r#"
    {
      "servers": [{
        "template": "https://dnsserver.example.net/dns-query{?dns}",
      }, {
        "template": "not a valid template"
      }]
    }
  "#
            ),
            None
        );
    }

    #[test]
    fn json_lax() {
        // Valid JSON is allowed.
        let parsed = DnsOverHttpsConfig::from_string(
            &E,
            r#"
    {
      "servers": [{
        "template": "https://dnsserver.example.net/dns-query{?dns}",
        "endpoints": [{
          "ips": ["192.0.2.1", "2001:db8::1"]
        }, {
          "ips": ["192.0.2.2", "2001:db8::2"]
        }]
      }]
    }
  "#,
        )
        .unwrap_or_else(|| panic!("valid JSON"));
        let reparsed = DnsOverHttpsConfig::from_string_lax(&E, &parsed.to_string_form());
        assert_eq!(parsed, reparsed);
        // Lax parsing does not accept bad servers in JSON.
        let from_bad = DnsOverHttpsConfig::from_string_lax(
            &E,
            r#"
    {
      "servers": [{
        "template": "https://dnsserver.example.net/dns-query{?dns}",
      }, {
        "template": "not a valid template"
      }]
    }
  "#,
        );
        assert!(from_bad.servers().is_empty());
    }

    #[test]
    fn to_string_simple_servers_are_one_template_per_line() {
        let config = DnsOverHttpsConfig::new(vec![
            DnsOverHttpsServerConfig::from_string(
                &E,
                "https://a.test/dns{?dns}".into(),
                Vec::new(),
            )
            .unwrap_or_else(|| panic!("valid template")),
            DnsOverHttpsServerConfig::from_string(
                &E,
                "https://b.test/dns{?dns}".into(),
                Vec::new(),
            )
            .unwrap_or_else(|| panic!("valid template")),
        ]);
        assert_eq!(
            config.to_string_form(),
            "https://a.test/dns{?dns}\nhttps://b.test/dns{?dns}"
        );
    }

    #[test]
    fn to_string_with_endpoints_is_pretty_printed_json() {
        // The layout of `JSONWriter` with `OPTIONS_PRETTY_PRINT`: three spaces
        // per level, lists on one line, keys in sorted order.
        let mut ip = IPAddress::default();
        assert!(ip.assign_from_ip_literal("1.2.3.4"));
        let server = DnsOverHttpsServerConfig::from_string(
            &E,
            "https://a.test/dns{?dns}".into(),
            vec![vec![ip]],
        )
        .unwrap_or_else(|| panic!("valid template"));
        let config = DnsOverHttpsConfig::new(vec![server]);
        let expected = concat!(
            "{\n",
            "   \"servers\": [ {\n",
            "      \"endpoints\": [ {\n",
            "         \"ips\": [ \"1.2.3.4\" ]\n",
            "      } ],\n",
            "      \"template\": \"https://a.test/dns{?dns}\"\n",
            "   } ]\n",
            "}"
        );
        assert_eq!(config.to_string_form(), expected);
    }
}
