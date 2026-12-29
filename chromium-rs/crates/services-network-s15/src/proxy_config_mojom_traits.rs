// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/proxy_config_mojom_traits.h` and `.cc`:
//! the `StructTraits` and `EnumTraits` of `net::ProxyConfig`, its rules, its
//! override rules, its dynamic routing and the lists of proxies.
//!
//! Three conversions that the C++ takes from other headers are not in any crate
//! here, so the caller gives them as [`ProxyMojomConverters`]:
//! `network_param_mojom_traits.h` (`ProxyChain`), `url/mojom/scheme_host_port_mojom_traits.h`
//! (`SchemeHostPort`), and the default rule parser that the C++
//! `ProxyHostMatchingRules::AddRuleFromString` uses.
//!
//! The C++ `Read` functions write into `out` as they read, and a failed read
//! can leave `out` changed. The functions here do the same, in the same order.
//! `base::debug::DumpWithoutCrashing` when a bypass rule does not parse is a
//! crash report, and it is not ported: the read still returns `false`.

use chromium_mojom::services::network::public::mojom::network_param::ProxyChain as wire_chain;
use chromium_mojom::services::network::public::mojom::proxy_config as wire;
use chromium_mojom::url::mojom::scheme_host_port::SchemeHostPort as wire_scheme_host_port;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s4::scheme_host_port_matcher_rule::SchemeHostPortMatcherRule;
use net_proxy_resolution_s1::proxy_config::{
    DnsProbeCondition, DnsProbeResult, DynamicRoutingConfig, DynamicRoutingRule, ProxyConfig,
    ProxyOverrideRule, ProxyRules, ProxyRulesType,
};
use net_proxy_resolution_s1::proxy_host_matching_rules::ProxyHostMatchingRules;
use net_proxy_resolution_s1::proxy_list::ProxyList;
use url_parse_s1::gurl;
use url_s3::scheme_host_port::SchemeHostPort;

/// The conversions that the C++ traits take from other headers, and the rule
/// parser of `AddRuleFromString`.
pub trait ProxyMojomConverters {
    /// `ProxyChain` as a wire struct. `None` if it cannot be written.
    fn proxy_chain_to_mojom(&self, chain: &ProxyChain) -> Option<wire_chain>;
    /// `ProxyChain` from a wire struct. `None` if it cannot be read.
    fn proxy_chain_from_mojom(&self, chain: wire_chain) -> Option<ProxyChain>;
    /// `SchemeHostPort` as a wire struct. `None` if it cannot be written.
    fn scheme_host_port_to_mojom(&self, host: &SchemeHostPort) -> Option<wire_scheme_host_port>;
    /// `SchemeHostPort` from a wire struct. `None` if it cannot be read.
    fn scheme_host_port_from_mojom(&self, host: wire_scheme_host_port) -> Option<SchemeHostPort>;
    /// The parser of a bypass rule of `ProxyHostMatchingRules::AddRuleFromString`.
    fn rule_parser(&self) -> &dyn Fn(&str) -> Option<Box<dyn SchemeHostPortMatcherRule>>;
}

/// `EnumTraits<ProxyRulesType, ProxyConfig::ProxyRules::Type>::ToMojom`.
pub fn proxy_rules_type_to_mojom(rules_type: ProxyRulesType) -> wire::ProxyRulesType {
    match rules_type {
        ProxyRulesType::Empty => wire::ProxyRulesType::EMPTY,
        ProxyRulesType::ProxyList => wire::ProxyRulesType::PROXY_LIST,
        ProxyRulesType::ProxyListPerScheme => wire::ProxyRulesType::PROXY_LIST_PER_SCHEME,
    }
}

/// `EnumTraits<ProxyRulesType, ProxyConfig::ProxyRules::Type>::FromMojom`.
pub fn proxy_rules_type_from_mojom(mojo_rules_type: wire::ProxyRulesType) -> ProxyRulesType {
    match mojo_rules_type {
        wire::ProxyRulesType::EMPTY => ProxyRulesType::Empty,
        wire::ProxyRulesType::PROXY_LIST => ProxyRulesType::ProxyList,
        wire::ProxyRulesType::PROXY_LIST_PER_SCHEME => ProxyRulesType::ProxyListPerScheme,
    }
}

/// `EnumTraits<ProxyOverrideRuleResult, DnsProbeCondition::Result>::ToMojom`.
pub fn dns_probe_result_to_mojom(result: DnsProbeResult) -> wire::ProxyOverrideRuleResult {
    match result {
        DnsProbeResult::NotFound => wire::ProxyOverrideRuleResult::kNotFound,
        DnsProbeResult::Resolved => wire::ProxyOverrideRuleResult::kResolved,
    }
}

/// `EnumTraits<ProxyOverrideRuleResult, DnsProbeCondition::Result>::FromMojom`.
pub fn dns_probe_result_from_mojom(mojom_result: wire::ProxyOverrideRuleResult) -> DnsProbeResult {
    match mojom_result {
        wire::ProxyOverrideRuleResult::kNotFound => DnsProbeResult::NotFound,
        wire::ProxyOverrideRuleResult::kResolved => DnsProbeResult::Resolved,
    }
}

/// `StructTraits<ProxyHostMatchingRulesDataView, ProxyHostMatchingRules>::rules`:
/// the text of each rule.
pub fn proxy_host_matching_rules_to_mojom(
    rules: &ProxyHostMatchingRules,
) -> wire::ProxyHostMatchingRules {
    wire::ProxyHostMatchingRules {
        rules: rules.rules().iter().map(|rule| rule.to_string()).collect(),
    }
}

/// `StructTraits<ProxyHostMatchingRulesDataView, ProxyHostMatchingRules>::Read`.
/// Each rule is added to `out` in order. A rule that does not parse fails the read.
pub fn proxy_host_matching_rules_from_mojom(
    data: wire::ProxyHostMatchingRules,
    converters: &dyn ProxyMojomConverters,
    out: &mut ProxyHostMatchingRules,
) -> bool {
    for rule in &data.rules {
        if !out.add_rule_from_string(rule, converters.rule_parser()) {
            return false;
        }
    }
    true
}

/// `StructTraits<ProxyListDataView, ProxyList>::proxies`, as a wire struct.
/// `None` if a chain cannot be written.
pub fn proxy_list_to_mojom(
    list: &ProxyList,
    converters: &dyn ProxyMojomConverters,
) -> Option<wire::ProxyList> {
    let proxies = list
        .all_chains()
        .iter()
        .map(|chain| converters.proxy_chain_to_mojom(chain))
        .collect::<Option<Vec<_>>>()?;
    Some(wire::ProxyList { proxies })
}

/// `StructTraits<ProxyListDataView, ProxyList>::Read`: every chain is read
/// first, and then added. A failed read leaves `out` as it was.
pub fn proxy_list_from_mojom(
    data: wire::ProxyList,
    converters: &dyn ProxyMojomConverters,
    out: &mut ProxyList,
) -> bool {
    let mut proxy_chains = Vec::with_capacity(data.proxies.len());
    for chain in data.proxies {
        let Some(chain) = converters.proxy_chain_from_mojom(chain) else {
            return false;
        };
        proxy_chains.push(chain);
    }
    for proxy_chain in proxy_chains {
        out.add_proxy_chain(proxy_chain);
    }
    true
}

/// `StructTraits<ProxyRulesDataView, ProxyRules>`, as a wire struct.
pub fn proxy_rules_to_mojom(
    rules: &ProxyRules,
    converters: &dyn ProxyMojomConverters,
) -> Option<wire::ProxyRules> {
    Some(wire::ProxyRules {
        bypass_rules: proxy_host_matching_rules_to_mojom(&rules.bypass_rules),
        reverse_bypass: rules.reverse_bypass,
        r#type: proxy_rules_type_to_mojom(rules.ty),
        single_proxies: proxy_list_to_mojom(&rules.single_proxies, converters)?,
        proxies_for_http: proxy_list_to_mojom(&rules.proxies_for_http, converters)?,
        proxies_for_https: proxy_list_to_mojom(&rules.proxies_for_https, converters)?,
        proxies_for_ftp: proxy_list_to_mojom(&rules.proxies_for_ftp, converters)?,
        fallback_proxies: proxy_list_to_mojom(&rules.fallback_proxies, converters)?,
    })
}

/// `StructTraits<ProxyRulesDataView, ProxyRules>::Read`. The bypass rules are read
/// first, then the type and each list, and `reverse_bypass` is set first, as in C++.
pub fn proxy_rules_from_mojom(
    data: wire::ProxyRules,
    converters: &dyn ProxyMojomConverters,
    out: &mut ProxyRules,
) -> bool {
    out.reverse_bypass = data.reverse_bypass;
    proxy_host_matching_rules_from_mojom(data.bypass_rules, converters, &mut out.bypass_rules)
        && {
            out.ty = proxy_rules_type_from_mojom(data.r#type);
            true
        }
        && proxy_list_from_mojom(data.single_proxies, converters, &mut out.single_proxies)
        && proxy_list_from_mojom(data.proxies_for_http, converters, &mut out.proxies_for_http)
        && proxy_list_from_mojom(
            data.proxies_for_https,
            converters,
            &mut out.proxies_for_https,
        )
        && proxy_list_from_mojom(data.proxies_for_ftp, converters, &mut out.proxies_for_ftp)
        && proxy_list_from_mojom(data.fallback_proxies, converters, &mut out.fallback_proxies)
}

/// `StructTraits<DnsProbeConditionDataView, DnsProbeCondition>`, as a wire struct.
pub fn dns_probe_condition_to_mojom(
    condition: &DnsProbeCondition,
    converters: &dyn ProxyMojomConverters,
) -> Option<wire::DnsProbeCondition> {
    Some(wire::DnsProbeCondition {
        host: converters.scheme_host_port_to_mojom(&condition.host)?,
        result: dns_probe_result_to_mojom(condition.result),
    })
}

/// `StructTraits<DnsProbeConditionDataView, DnsProbeCondition>::Read`. `None`
/// if the host cannot be read.
pub fn dns_probe_condition_from_mojom(
    data: wire::DnsProbeCondition,
    converters: &dyn ProxyMojomConverters,
) -> Option<DnsProbeCondition> {
    Some(DnsProbeCondition {
        host: converters.scheme_host_port_from_mojom(data.host)?,
        result: dns_probe_result_from_mojom(data.result),
    })
}

/// `StructTraits<ProxyOverrideRuleDataView, ProxyOverrideRule>`, as a wire struct.
pub fn proxy_override_rule_to_mojom(
    rule: &ProxyOverrideRule,
    converters: &dyn ProxyMojomConverters,
) -> Option<wire::ProxyOverrideRule> {
    Some(wire::ProxyOverrideRule {
        destination_matchers: proxy_host_matching_rules_to_mojom(&rule.destination_matchers),
        exclude_destination_matchers: proxy_host_matching_rules_to_mojom(
            &rule.exclude_destination_matchers,
        ),
        dns_conditions: rule
            .dns_conditions
            .iter()
            .map(|condition| dns_probe_condition_to_mojom(condition, converters))
            .collect::<Option<Vec<_>>>()?,
        proxy_list: proxy_list_to_mojom(&rule.proxy_list, converters)?,
    })
}

/// `StructTraits<ProxyOverrideRuleDataView, ProxyOverrideRule>::Read`. The
/// elements are read into new values, as the C++ vector read does. The
/// destination matchers must not be empty, and the proxy list must not be empty.
pub fn proxy_override_rule_from_mojom(
    data: wire::ProxyOverrideRule,
    converters: &dyn ProxyMojomConverters,
) -> Option<ProxyOverrideRule> {
    let mut destination_matchers = ProxyHostMatchingRules::new();
    if !proxy_host_matching_rules_from_mojom(
        data.destination_matchers,
        converters,
        &mut destination_matchers,
    ) {
        return None;
    }
    let mut exclude_destination_matchers = ProxyHostMatchingRules::new();
    if !proxy_host_matching_rules_from_mojom(
        data.exclude_destination_matchers,
        converters,
        &mut exclude_destination_matchers,
    ) {
        return None;
    }
    let mut proxy_list = ProxyList::new();
    if !proxy_list_from_mojom(data.proxy_list, converters, &mut proxy_list) {
        return None;
    }
    let dns_conditions = data
        .dns_conditions
        .into_iter()
        .map(|condition| dns_probe_condition_from_mojom(condition, converters))
        .collect::<Option<Vec<_>>>()?;
    let rule = ProxyOverrideRule {
        destination_matchers,
        exclude_destination_matchers,
        dns_conditions,
        proxy_list,
    };
    (!rule.destination_matchers.rules().is_empty() && !rule.proxy_list.is_empty()).then_some(rule)
}

/// `StructTraits<DynamicRoutingRuleDataView, DynamicRoutingRule>`, as a wire struct.
pub fn dynamic_routing_rule_to_mojom(
    rule: &DynamicRoutingRule,
    converters: &dyn ProxyMojomConverters,
) -> Option<wire::DynamicRoutingRule> {
    Some(wire::DynamicRoutingRule {
        destination_matchers: proxy_host_matching_rules_to_mojom(&rule.destination_matchers),
        proxy_list: proxy_list_to_mojom(&rule.proxy_list, converters)?,
    })
}

/// `StructTraits<DynamicRoutingRuleDataView, DynamicRoutingRule>::Read`. The
/// destination matchers and the proxy list must not be empty.
pub fn dynamic_routing_rule_from_mojom(
    data: wire::DynamicRoutingRule,
    converters: &dyn ProxyMojomConverters,
) -> Option<DynamicRoutingRule> {
    let mut destination_matchers = ProxyHostMatchingRules::new();
    if !proxy_host_matching_rules_from_mojom(
        data.destination_matchers,
        converters,
        &mut destination_matchers,
    ) {
        return None;
    }
    let mut proxy_list = ProxyList::new();
    if !proxy_list_from_mojom(data.proxy_list, converters, &mut proxy_list) {
        return None;
    }
    let rule = DynamicRoutingRule {
        destination_matchers,
        proxy_list,
    };
    (!rule.destination_matchers.rules().is_empty() && !rule.proxy_list.is_empty()).then_some(rule)
}

/// `StructTraits<DynamicRoutingConfigDataView, DynamicRoutingConfig>`, as a wire struct.
pub fn dynamic_routing_config_to_mojom(
    config: &DynamicRoutingConfig,
    converters: &dyn ProxyMojomConverters,
) -> Option<wire::DynamicRoutingConfig> {
    Some(wire::DynamicRoutingConfig {
        is_update_in_progress: config.is_update_in_progress,
        routing_rules: config
            .routing_rules
            .iter()
            .map(|rule| dynamic_routing_rule_to_mojom(rule, converters))
            .collect::<Option<Vec<_>>>()?,
    })
}

/// `StructTraits<DynamicRoutingConfigDataView, DynamicRoutingConfig>::Read`.
pub fn dynamic_routing_config_from_mojom(
    data: wire::DynamicRoutingConfig,
    converters: &dyn ProxyMojomConverters,
) -> Option<DynamicRoutingConfig> {
    let routing_rules = data
        .routing_rules
        .into_iter()
        .map(|rule| dynamic_routing_rule_from_mojom(rule, converters))
        .collect::<Option<Vec<_>>>()?;
    Some(DynamicRoutingConfig {
        is_update_in_progress: data.is_update_in_progress,
        routing_rules,
    })
}

/// `StructTraits<ProxyConfigDataView, ProxyConfig>`, as a wire struct. The PAC
/// URL is written as its spec, which must be UTF-8.
pub fn proxy_config_to_mojom(
    config: &ProxyConfig,
    converters: &dyn ProxyMojomConverters,
) -> Option<wire::ProxyConfig> {
    let pac_url = String::from_utf8(config.pac_url().possibly_invalid_spec().to_vec()).ok()?;
    Some(wire::ProxyConfig {
        proxy_override_rules: config
            .proxy_override_rules()
            .iter()
            .map(|rule| proxy_override_rule_to_mojom(rule, converters))
            .collect::<Option<Vec<_>>>()?,
        dynamic_routing_config: dynamic_routing_config_to_mojom(
            config.dynamic_routing_config(),
            converters,
        )?,
        auto_detect: config.auto_detect(),
        from_system: config.from_system(),
        pac_url,
        pac_mandatory: config.pac_mandatory(),
        proxy_rules: proxy_rules_to_mojom(config.proxy_rules(), converters)?,
    })
}

/// `StructTraits<ProxyConfigDataView, ProxyConfig>::Read`. The override rules,
/// the dynamic routing and the PAC URL and rules are read in that order, and the
/// flags are set last. The PAC URL is parsed with `GURL(pac_url)`.
pub fn proxy_config_from_mojom(
    data: wire::ProxyConfig,
    converters: &dyn ProxyMojomConverters,
    out: &mut ProxyConfig,
) -> bool {
    let Ok(proxy_override_rules) = data
        .proxy_override_rules
        .into_iter()
        .map(|rule| proxy_override_rule_from_mojom(rule, converters).ok_or(()))
        .collect::<Result<Vec<_>, ()>>()
    else {
        return false;
    };
    out.set_proxy_override_rules(proxy_override_rules);

    let Some(dynamic_routing_config) =
        dynamic_routing_config_from_mojom(data.dynamic_routing_config, converters)
    else {
        return false;
    };
    out.set_dynamic_routing_config(dynamic_routing_config);

    if !proxy_rules_from_mojom(data.proxy_rules, converters, out.proxy_rules_mut()) {
        return false;
    }
    out.set_pac_url(gurl(&data.pac_url));
    out.set_auto_detect(data.auto_detect);
    out.set_pac_mandatory(data.pac_mandatory);
    out.set_from_system(data.from_system);
    true
}

#[cfg(test)]
mod tests {
    //! Port of `services/network/public/cpp/proxy_config_mojom_traits_unittest.cc`.
    //!
    //! The tests round-trip a `ProxyConfigWithAnnotation`, as the C++ tests do,
    //! and compare its value and its annotation. The rules are parsed with the
    //! URL parser's authority code and the default rule parser, through
    //! [`FakeDeps`], which stands in for the C++ `ProxyDeps`.

    use chromium_base::feature::FeatureList;
    use chromium_mojom::services::network::public::mojom::network_param::{
        HostPortPair as wire_host_port, ProxyChain as wire_proxy_chain, ProxyScheme,
        ProxyServer as wire_proxy_server,
    };
    use net_base_s2::host_port_pair::{Authority, HostPortPair, UrlAuthority};
    use net_base_s2::proxy_chain::ProxyChain;
    use net_base_s2::proxy_server::{ProxyDeps, ProxyServer, Scheme};
    use net_base_s4::scheme_host_port_matcher_rule::from_untrimmed_raw_string;
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
    };
    use net_proxy_resolution_s1::proxy_config::ProxyConfig;
    use net_proxy_resolution_s1::proxy_config_with_annotation::ProxyConfigWithAnnotation;
    use third_party_api::icu::Idna;
    use url_4::component::Component;
    use url_parse_s1::gurl;
    use url_parse_s1::url_parse::{parse_authority, ParserMode};
    use url_s3::scheme_host_port::SchemeHostPort;

    use super::*;
    use crate::proxy_config_with_annotation_mojom_traits::{
        proxy_config_with_annotation_from_mojom, proxy_config_with_annotation_to_mojom,
    };

    /// The dependencies of the proxy code: the authority parser of the URL
    /// parser, and an IDNA that accepts no name outside ASCII. The test hosts are
    /// all ASCII.
    struct FakeDeps;

    impl UrlAuthority for FakeDeps {
        fn parse_authority(&self, spec: &str) -> Authority {
            let whole = Component {
                begin: 0,
                len: i32::try_from(spec.len()).unwrap_or(i32::MAX),
            };
            let [username, password, hostname, port] =
                parse_authority(spec.as_bytes(), &whole, ParserMode::SpecialUrl);
            Authority {
                username,
                password,
                hostname,
                port,
            }
        }
    }

    impl Idna for FakeDeps {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    impl ProxyDeps for FakeDeps {
        fn idna(&self) -> &dyn Idna {
            self
        }
    }

    /// The default rule parser of `ProxyHostMatchingRules::AddRuleFromString`.
    fn parse_rule(raw: &str) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
        from_untrimmed_raw_string(&FeatureList::default(), &FakeDeps, raw)
    }

    fn scheme_to_mojom(scheme: Scheme) -> ProxyScheme {
        match scheme {
            Scheme::Http => ProxyScheme::kHttp,
            Scheme::Socks4 => ProxyScheme::kSocks4,
            Scheme::Socks5 => ProxyScheme::kSocks5,
            Scheme::Https => ProxyScheme::kHttps,
            Scheme::Quic => ProxyScheme::kQuic,
            Scheme::Invalid => ProxyScheme::kInvalid,
        }
    }

    fn scheme_from_mojom(scheme: ProxyScheme) -> Scheme {
        match scheme {
            ProxyScheme::kHttp => Scheme::Http,
            ProxyScheme::kSocks4 => Scheme::Socks4,
            ProxyScheme::kSocks5 => Scheme::Socks5,
            ProxyScheme::kHttps => Scheme::Https,
            ProxyScheme::kQuic => Scheme::Quic,
            ProxyScheme::kInvalid => Scheme::Invalid,
        }
    }

    /// The converters of the traits: `ProxyChain`, `ProxyServer` and
    /// `SchemeHostPort` as their wire structs, and the default rule parser.
    struct TestConverters;

    impl ProxyMojomConverters for TestConverters {
        fn proxy_chain_to_mojom(&self, chain: &ProxyChain) -> Option<wire_proxy_chain> {
            let proxy_servers = chain.proxy_servers().map(|servers| {
                servers
                    .iter()
                    .map(|server| wire_proxy_server {
                        scheme: scheme_to_mojom(server.scheme()),
                        host_and_port: Some(wire_host_port {
                            host: server.host_port_pair().host().to_string(),
                            port: server.host_port_pair().port(),
                        }),
                    })
                    .collect()
            });
            Some(wire_proxy_chain { proxy_servers })
        }

        fn proxy_chain_from_mojom(&self, chain: wire_proxy_chain) -> Option<ProxyChain> {
            let Some(servers) = chain.proxy_servers else {
                return Some(ProxyChain::direct());
            };
            let mut converted = Vec::with_capacity(servers.len());
            for server in servers {
                let host_and_port = server.host_and_port?;
                converted.push(ProxyServer::new(
                    scheme_from_mojom(server.scheme),
                    HostPortPair::new(host_and_port.host, host_and_port.port),
                ));
            }
            Some(ProxyChain::from_list(converted))
        }

        fn scheme_host_port_to_mojom(
            &self,
            host: &SchemeHostPort,
        ) -> Option<wire_scheme_host_port> {
            Some(wire_scheme_host_port {
                scheme: String::from_utf8(host.scheme().to_vec()).ok()?,
                host: String::from_utf8(host.host().to_vec()).ok()?,
                port: host.port(),
            })
        }

        /// `StructTraits<url::mojom::SchemeHostPortDataView>::Read`: a value that
        /// is not valid is refused, unless all of it is empty.
        fn scheme_host_port_from_mojom(
            &self,
            host: wire_scheme_host_port,
        ) -> Option<SchemeHostPort> {
            let all_empty = host.scheme.is_empty() && host.host.is_empty() && host.port == 0;
            let parsed = SchemeHostPort::new(
                &FakeDeps,
                host.scheme.as_bytes(),
                host.host.as_bytes(),
                host.port,
            );
            (parsed.is_valid() || all_empty).then_some(parsed)
        }

        fn rule_parser(&self) -> &dyn Fn(&str) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
            &parse_rule
        }
    }

    /// `TRAFFIC_ANNOTATION_FOR_TESTS`: the annotation of the unit tests.
    fn traffic_annotation_for_tests() -> NetworkTrafficAnnotationTag {
        define_network_traffic_annotation(
            StringLiteralToHash::new("test"),
            "Traffic annotation for unit, browser and other tests",
        )
    }

    /// `TestProxyConfigRoundTrip`: the config with its annotation is written and
    /// read back. The copy must have an equal value and the same annotation.
    fn assert_round_trips(config: ProxyConfig) {
        assert_annotated_round_trips(ProxyConfigWithAnnotation::new(
            config,
            traffic_annotation_for_tests(),
        ));
    }

    /// The round trip of [`assert_round_trips`] for a config that has its own
    /// annotation.
    fn assert_annotated_round_trips(original: ProxyConfigWithAnnotation) {
        let converters = TestConverters;
        let wire = proxy_config_with_annotation_to_mojom(&original, &converters)
            .expect("the config is written");
        let copy = proxy_config_with_annotation_from_mojom(wire, &converters)
            .expect("the config is read back");
        assert!(original.value().equals(copy.value()));
        assert_eq!(original.traffic_annotation(), copy.traffic_annotation());
    }

    /// The config is written, but its read is refused, as `SerializeAndDeserialize`
    /// returns false in the C++ tests.
    fn assert_read_refused(config: ProxyConfig) {
        let converters = TestConverters;
        let original = ProxyConfigWithAnnotation::new(config, traffic_annotation_for_tests());
        let wire = proxy_config_with_annotation_to_mojom(&original, &converters)
            .expect("the config is written");
        assert!(proxy_config_with_annotation_from_mojom(wire, &converters).is_none());
    }

    /// The two DNS probe conditions of the override rule tests.
    fn dns_conditions() -> Vec<DnsProbeCondition> {
        vec![
            DnsProbeCondition {
                host: SchemeHostPort::new(&FakeDeps, b"https", b"corp.ads", 123),
                result: DnsProbeResult::Resolved,
            },
            DnsProbeCondition {
                host: SchemeHostPort::new(&FakeDeps, b"https", b"ads.corps", 321),
                result: DnsProbeResult::NotFound,
            },
        ]
    }

    /// `rule.destination_matchers` of the override rule tests.
    fn override_destination_matchers() -> ProxyHostMatchingRules {
        let mut matchers = ProxyHostMatchingRules::new();
        for raw in [
            "192.168.1.1",
            "[3ffe:2a00:100:7031:0:0::1]",
            "*.org:443",
            "www.google.com",
            "http://www.google.com",
        ] {
            assert!(matchers.add_rule_from_string(raw, &parse_rule));
        }
        matchers
    }

    /// A proxy list of `HTTPS foo:333; DIRECT`.
    fn https_then_direct() -> ProxyList {
        let mut list = ProxyList::new();
        list.set_from_pac_string(&FakeDeps, "HTTPS foo:333; DIRECT");
        list
    }

    /// `ProxyConfigTraitsTest.ProxyRules`: the cases of proxy_config_unittests.
    #[test]
    fn proxy_rules() {
        let cases = [
            "myproxy:80",
            "myproxy:80,https://myotherproxy",
            "http=myproxy:80",
            "ftp=ftp-proxy ; https=socks4://foopy",
            "foopy ; ftp=ftp-proxy",
            "ftp=ftp-proxy ; foopy",
            "ftp=ftp1,ftp2,ftp3",
            "http=http1,http2; http=http3",
            "ftp=ftp1,ftp2,ftp3 ; http=http1,http2; ",
            "http=https://secure_proxy; ftp=socks4://socks_proxy; https=socks://foo",
            "socks=foopy",
            "http=httpproxy ; https=httpsproxy ; ftp=ftpproxy ; socks=foopy ",
            "http=httpproxy ; https=httpsproxy ; socks=socks5://foopy ",
            "crazy=foopy ; foo=bar ; https=myhttpsproxy",
            "http=direct://,myhttpproxy; https=direct://",
            "http=myhttpproxy,direct://",
        ];
        for case in cases {
            let mut config = ProxyConfig::new();
            config
                .proxy_rules_mut()
                .parse_from_string(&FakeDeps, case, false, false);
            assert_round_trips(config);
        }
    }

    /// `ProxyConfigTraitsTest.BypassRules`: one rule of each documented type,
    /// with the meaning of the bypass rules both as they are and reversed.
    #[test]
    fn bypass_rules() {
        let cases = [
            ".foo.com",
            "*foo1.com:80, foo2.com",
            "*",
            "<local>",
            "http://1.2.3.4:99",
            "1.2.3.4/16",
            "fe80::/10",
            "<-loopback>",
            "[e1f3:dEaD::3]",
        ];
        for case in cases {
            let build = |reverse_bypass: bool| {
                let mut config = ProxyConfig::new();
                config
                    .proxy_rules_mut()
                    .parse_from_string(&FakeDeps, "myproxy:80", false, false);
                config
                    .proxy_rules_mut()
                    .bypass_rules
                    .parse_from_string(case, &parse_rule);
                config.proxy_rules_mut().reverse_bypass = reverse_bypass;
                config
            };
            let config = build(false);
            // Make sure that the test case is properly formatted.
            assert!(!config.proxy_rules().bypass_rules.rules().is_empty());
            assert_round_trips(config);

            // Run the test again, except reversing the meaning of the bypass rules.
            assert_round_trips(build(true));
        }
    }

    /// `ProxyConfigTraitsTest.ProxyOverrideRules`.
    #[test]
    fn proxy_override_rules() {
        let rule = ProxyOverrideRule {
            destination_matchers: override_destination_matchers(),
            exclude_destination_matchers: {
                let mut matchers = ProxyHostMatchingRules::new();
                for raw in ["*.org:123", "www.mailgoogle.com", "http://mail.google.com"] {
                    assert!(matchers.add_rule_from_string(raw, &parse_rule));
                }
                matchers
            },
            dns_conditions: dns_conditions(),
            proxy_list: https_then_direct(),
        };
        let mut config = ProxyConfig::new();
        config.set_proxy_override_rules(vec![rule]);
        assert_round_trips(config);
    }

    /// `ProxyConfigTraitsTest.ProxyOverrideRules_EmptyDestinationMatchers`.
    #[test]
    fn proxy_override_rules_empty_destination_matchers() {
        let rule = ProxyOverrideRule {
            destination_matchers: ProxyHostMatchingRules::new(),
            exclude_destination_matchers: ProxyHostMatchingRules::new(),
            dns_conditions: dns_conditions(),
            proxy_list: https_then_direct(),
        };
        let mut config = ProxyConfig::new();
        config.set_proxy_override_rules(vec![rule]);
        assert_read_refused(config);
    }

    /// `ProxyConfigTraitsTest.ProxyOverrideRules_EmptyProxyList`.
    #[test]
    fn proxy_override_rules_empty_proxy_list() {
        let rule = ProxyOverrideRule {
            destination_matchers: override_destination_matchers(),
            exclude_destination_matchers: ProxyHostMatchingRules::new(),
            dns_conditions: dns_conditions(),
            proxy_list: ProxyList::new(),
        };
        let mut config = ProxyConfig::new();
        config.set_proxy_override_rules(vec![rule]);
        assert_read_refused(config);
    }

    /// A routing rule to `foo:333`, with the destinations of the C++ test.
    fn routing_rule(destinations: &[&str]) -> DynamicRoutingRule {
        let mut rule = DynamicRoutingRule::default();
        for raw in destinations {
            assert!(rule
                .destination_matchers
                .add_rule_from_string(raw, &parse_rule));
        }
        rule.proxy_list
            .add_proxy_chain(ProxyChain::from_server(ProxyServer::new(
                Scheme::Https,
                HostPortPair::new("foo", 333),
            )));
        rule
    }

    /// `ProxyConfigTraitsTest.DynamicRoutingConfig`.
    #[test]
    fn dynamic_routing_config() {
        for is_update_in_progress in [false, true] {
            let mut config = ProxyConfig::new();
            config.set_dynamic_routing_config(DynamicRoutingConfig {
                is_update_in_progress,
                routing_rules: vec![routing_rule(&[
                    "192.168.1.1",
                    "*.org:443",
                    "www.google.com",
                ])],
            });
            assert_round_trips(config);
        }
    }

    /// `ProxyConfigTraitsTest.DynamicRoutingConfig_UpdateInProgressEmptyRules`.
    #[test]
    fn dynamic_routing_config_update_in_progress_empty_rules() {
        let mut config = ProxyConfig::new();
        config.set_dynamic_routing_config(DynamicRoutingConfig {
            is_update_in_progress: true,
            routing_rules: Vec::new(),
        });
        assert_round_trips(config);
    }

    /// `ProxyConfigTraitsTest.DynamicRoutingConfig_EmptyProxyList`.
    #[test]
    fn dynamic_routing_config_empty_proxy_list() {
        let mut rule = DynamicRoutingRule::default();
        assert!(rule
            .destination_matchers
            .add_rule_from_string("192.168.1.1", &parse_rule));
        let mut config = ProxyConfig::new();
        config.set_dynamic_routing_config(DynamicRoutingConfig {
            is_update_in_progress: false,
            routing_rules: vec![rule],
        });
        assert_read_refused(config);
    }

    #[test]
    fn auto_detect() {
        assert_round_trips(ProxyConfig::create_auto_detect());
    }

    /// `ProxyConfigTraitsTest.Direct`.
    #[test]
    fn direct() {
        assert_annotated_round_trips(ProxyConfigWithAnnotation::create_direct());
    }

    /// `ProxyConfigTraitsTest.FromSystem`.
    #[test]
    fn from_system() {
        let mut config = ProxyConfig::new();
        config.set_from_system(true);
        assert_round_trips(config);
    }

    /// `ProxyConfigTraitsTest.CustomPacURL`.
    #[test]
    fn custom_pac_url() {
        assert_round_trips(ProxyConfig::create_from_custom_pac_url(gurl("http://foo/")));
    }

    /// `ProxyConfigTraitsTest.MultiProxy`.
    #[test]
    fn multi_proxy() {
        let mut config = ProxyConfig::new();
        config.proxy_rules_mut().ty = ProxyRulesType::ProxyList;
        config
            .proxy_rules_mut()
            .single_proxies
            .add_proxy_chain(ProxyChain::from_list(vec![
                ProxyServer::new(Scheme::Https, HostPortPair::new("foo", 333)),
                ProxyServer::new(Scheme::Https, HostPortPair::new("foo", 444)),
            ]));
        assert_round_trips(config);
    }

    /// A routing rule without destinations is refused when it is read.
    #[test]
    fn dynamic_routing_config_empty_destination_matchers_is_refused() {
        let mut rule = DynamicRoutingRule::default();
        rule.proxy_list
            .add_proxy_chain(ProxyChain::from_server(ProxyServer::new(
                Scheme::Https,
                HostPortPair::new("foo", 333),
            )));
        let mut config = ProxyConfig::new();
        config.set_dynamic_routing_config(DynamicRoutingConfig {
            is_update_in_progress: false,
            routing_rules: vec![rule],
        });
        assert_read_refused(config);
    }
}
