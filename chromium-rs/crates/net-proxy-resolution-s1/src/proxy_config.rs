// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_config.h` and `proxy_config.cc`.
//!
//! The C++ copy constructors re-parse the bypass rules, and the general rule
//! parser is in no slice. So these types are not `Clone`. A caller copies the
//! rules with [`ProxyHostMatchingRules::copy_from`] and the parser it supplies.
//! The build flags `ENABLE_BRACKETED_PROXY_URIS` and `ENABLE_QUIC_PROXY_SUPPORT`
//! are on, so their `CHECK`s are not made.

use chromium_base::value::{Dict, List, Value};
use net_base_s2::proxy_chain::{ENABLE_BRACKETED_PROXY_URIS, ENABLE_QUIC_PROXY_SUPPORT};
use net_base_s2::proxy_server::{ProxyDeps, Scheme};
use net_base_s2::proxy_string_util::{multi_proxy_uris_to_proxy_chain, proxy_uri_to_proxy_chain};
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::proxy_host_matching_rules::ProxyHostMatchingRules;
use crate::proxy_info::ProxyInfo;
use crate::proxy_list::ProxyList;

/// Converts a `GURL` scheme to a string, as `GURL::GetScheme` does.
fn scheme_string(url: &GURL) -> String {
    String::from_utf8_lossy(url.scheme()).into_owned()
}

/// `AddProxyListToValue`: adds the list under `name`, if it is not empty.
fn add_proxy_list_to_value(name: &str, proxies: &ProxyList, dict: &mut Dict) {
    if !proxies.is_empty() {
        dict.insert(name.to_string(), proxy_list_value(proxies));
    }
}

/// `ProxyList::ToValue`. Direct is `direct://`, and a multi-proxy chain is
/// shown in its debug form.
fn proxy_list_value(proxies: &ProxyList) -> Value {
    proxies.to_value()
}

/// `AddProxyURIListToProxyList`: adds each comma-separated URI as a chain.
fn add_proxy_uri_list_to_proxy_list(
    deps: &dyn ProxyDeps,
    uri_list: &str,
    proxy_list: &mut ProxyList,
    default_scheme: Scheme,
    allow_bracketed_proxy_chains: bool,
    is_quic_allowed: bool,
) {
    for token in uri_list.split(',').filter(|token| !token.is_empty()) {
        let chain = if allow_bracketed_proxy_chains {
            multi_proxy_uris_to_proxy_chain(deps, token, default_scheme, is_quic_allowed)
        } else {
            proxy_uri_to_proxy_chain(deps, token, default_scheme, is_quic_allowed)
        };
        proxy_list.add_proxy_chain(chain);
    }
}

/// `ProxyConfig::ProxyRules`: how to pick proxies for a URL.
#[derive(Debug, Default, PartialEq)]
pub struct ProxyRules {
    /// The bypass rules. A URL that matches them goes direct.
    pub bypass_rules: ProxyHostMatchingRules,
    /// Inverts the bypass rules.
    pub reverse_bypass: bool,
    /// The kind of rules.
    pub ty: ProxyRulesType,
    /// The proxies for `PROXY_LIST`.
    pub single_proxies: ProxyList,
    /// The proxies for `http` in `PROXY_LIST_PER_SCHEME`.
    pub proxies_for_http: ProxyList,
    /// The proxies for `https` in `PROXY_LIST_PER_SCHEME`.
    pub proxies_for_https: ProxyList,
    /// The proxies for `ftp` in `PROXY_LIST_PER_SCHEME`.
    pub proxies_for_ftp: ProxyList,
    /// The proxies for any other scheme, and `socks`.
    pub fallback_proxies: ProxyList,
}

/// `ProxyConfig::ProxyRules::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProxyRulesType {
    #[default]
    Empty,
    ProxyList,
    ProxyListPerScheme,
}

impl ProxyRules {
    /// `ProxyRules()`: empty rules.
    pub fn new() -> ProxyRules {
        ProxyRules::default()
    }

    /// `empty()`: the rules have type `EMPTY`.
    pub fn empty(&self) -> bool {
        self.ty == ProxyRulesType::Empty
    }

    /// `CreateForTesting`: a `PROXY_LIST` with `proxy_list`.
    pub fn create_for_testing(proxy_list: ProxyList) -> ProxyRules {
        ProxyRules {
            ty: ProxyRulesType::ProxyList,
            single_proxies: proxy_list,
            ..ProxyRules::default()
        }
    }

    /// `Apply`: sets the proxies for `url` in `result`.
    pub fn apply(&self, url: &GURL, result: &mut ProxyInfo) {
        if self.empty() {
            result.use_direct();
            return;
        }

        if self.bypass_rules.matches(url, self.reverse_bypass) {
            result.use_direct_with_bypassed_proxy();
            return;
        }

        match self.ty {
            ProxyRulesType::ProxyList => {
                result.use_proxy_list(&self.single_proxies);
            }
            ProxyRulesType::ProxyListPerScheme => {
                match self.map_url_scheme_to_proxy_list(&scheme_string(url)) {
                    Some(entry) => result.use_proxy_list(entry),
                    None => result.use_direct(),
                }
            }
            // The C++ `default` case is NOTREACHED. It is the `EMPTY` case,
            // which is handled above.
            ProxyRulesType::Empty => result.use_direct(),
        }
    }

    /// `ParseFromString`: parses rules such as `"http=a:80;https=b:443"`, or
    /// a single list of proxy URIs.
    pub fn parse_from_string(
        &mut self,
        deps: &dyn ProxyDeps,
        proxy_rules: &str,
        allow_bracketed_proxy_chains: bool,
        is_quic_allowed: bool,
    ) {
        self.ty = ProxyRulesType::Empty;
        self.single_proxies = ProxyList::new();
        self.proxies_for_http = ProxyList::new();
        self.proxies_for_https = ProxyList::new();
        self.proxies_for_ftp = ProxyList::new();
        self.fallback_proxies = ProxyList::new();

        // The build flags are on, so the C++ CHECKs for them are not needed.
        debug_assert!(ENABLE_BRACKETED_PROXY_URIS || !allow_bracketed_proxy_chains);
        debug_assert!(ENABLE_QUIC_PROXY_SUPPORT || !is_quic_allowed);

        for proxy_server_list in proxy_rules.split(';').filter(|token| !token.is_empty()) {
            // Each entry is `scheme=uris`, or a bare list of URIs.
            let mut tokens = proxy_server_list
                .split('=')
                .filter(|token| !token.is_empty());
            while let Some(url_scheme) = tokens.next() {
                let value = match tokens.next() {
                    Some(value) => value,
                    None => {
                        if self.ty == ProxyRulesType::ProxyListPerScheme {
                            // Unexpected. Ignore it.
                            break;
                        }
                        add_proxy_uri_list_to_proxy_list(
                            deps,
                            url_scheme,
                            &mut self.single_proxies,
                            Scheme::Http,
                            allow_bracketed_proxy_chains,
                            is_quic_allowed,
                        );
                        self.ty = ProxyRulesType::ProxyList;
                        return;
                    }
                };

                let url_scheme = url_scheme.trim_matches(|c: char| c == ' ' || c == '\t');
                self.ty = ProxyRulesType::ProxyListPerScheme;
                let mut default_scheme = Scheme::Http;
                let entry: Option<&mut ProxyList> = if url_scheme == "socks" {
                    // `socks` has no entry in the per-scheme lists, so it goes
                    // to the fallback list, with SOCKS4 as the default.
                    default_scheme = Scheme::Socks4;
                    Some(&mut self.fallback_proxies)
                } else {
                    self.map_url_scheme_to_proxy_list_no_fallback_mut(url_scheme)
                };
                if let Some(entry) = entry {
                    add_proxy_uri_list_to_proxy_list(
                        deps,
                        value,
                        entry,
                        default_scheme,
                        allow_bracketed_proxy_chains,
                        is_quic_allowed,
                    );
                }
            }
        }
    }

    /// `MapUrlSchemeToProxyList`: the list for `url_scheme`, or the websocket
    /// or fallback list. `None` means direct.
    pub fn map_url_scheme_to_proxy_list(&self, url_scheme: &str) -> Option<&ProxyList> {
        if let Some(proxy_server_list) = self.map_url_scheme_to_proxy_list_no_fallback(url_scheme) {
            if !proxy_server_list.is_empty() {
                return Some(proxy_server_list);
            }
        }

        if url_scheme == "ws" || url_scheme == "wss" {
            return self.get_proxy_list_for_websocket_scheme();
        }

        if !self.fallback_proxies.is_empty() {
            return Some(&self.fallback_proxies);
        }

        // No mapping for this scheme. Use direct.
        None
    }

    /// `Equals`: true if the rules are the same.
    pub fn equals(&self, other: &ProxyRules) -> bool {
        self.ty == other.ty
            && self.single_proxies.equals(&other.single_proxies)
            && self.proxies_for_http.equals(&other.proxies_for_http)
            && self.proxies_for_https.equals(&other.proxies_for_https)
            && self.proxies_for_ftp.equals(&other.proxies_for_ftp)
            && self.fallback_proxies.equals(&other.fallback_proxies)
            && self.bypass_rules == other.bypass_rules
            && self.reverse_bypass == other.reverse_bypass
    }

    /// `MapUrlSchemeToProxyListNoFallback`, for the mutable case.
    fn map_url_scheme_to_proxy_list_no_fallback_mut(
        &mut self,
        scheme: &str,
    ) -> Option<&mut ProxyList> {
        match scheme {
            "http" => Some(&mut self.proxies_for_http),
            "https" => Some(&mut self.proxies_for_https),
            "ftp" => Some(&mut self.proxies_for_ftp),
            // No mapping for this scheme.
            _ => None,
        }
    }

    /// `MapUrlSchemeToProxyListNoFallback`.
    fn map_url_scheme_to_proxy_list_no_fallback(&self, scheme: &str) -> Option<&ProxyList> {
        match scheme {
            "http" => Some(&self.proxies_for_http),
            "https" => Some(&self.proxies_for_https),
            "ftp" => Some(&self.proxies_for_ftp),
            _ => None,
        }
    }

    /// `GetProxyListForWebSocketScheme`: the fallback list, then https, then
    /// http, the first that is not empty.
    fn get_proxy_list_for_websocket_scheme(&self) -> Option<&ProxyList> {
        if !self.fallback_proxies.is_empty() {
            return Some(&self.fallback_proxies);
        }
        if !self.proxies_for_https.is_empty() {
            return Some(&self.proxies_for_https);
        }
        if !self.proxies_for_http.is_empty() {
            return Some(&self.proxies_for_http);
        }
        None
    }
}

/// `ProxyConfig::ProxyOverrideRule`: a destination that uses its own proxies.
#[derive(Debug, Default, PartialEq)]
pub struct ProxyOverrideRule {
    /// The destinations that the rule applies to.
    pub destination_matchers: ProxyHostMatchingRules,
    /// The destinations that the rule does not apply to.
    pub exclude_destination_matchers: ProxyHostMatchingRules,
    /// The DNS conditions that must hold.
    pub dns_conditions: Vec<DnsProbeCondition>,
    /// The proxies to use.
    pub proxy_list: ProxyList,
}

/// `ProxyOverrideRule::DnsProbeCondition`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DnsProbeCondition {
    /// The host to probe.
    pub host: SchemeHostPort,
    /// The expected result of the probe.
    pub result: DnsProbeResult,
}

/// `DnsProbeCondition::Result`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DnsProbeResult {
    #[default]
    NotFound,
    Resolved,
}

impl DnsProbeCondition {
    /// `ToDict`: the host and the result, which is `NotFound` or `Resolved`.
    pub fn to_dict(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            "host".to_string(),
            Value::String(String::from_utf8_lossy(&self.host.serialize()).into_owned()),
        );
        let result_str = match self.result {
            DnsProbeResult::NotFound => "NotFound",
            DnsProbeResult::Resolved => "Resolved",
        };
        dict.insert("result".to_string(), Value::String(result_str.to_string()));
        dict
    }
}

impl ProxyOverrideRule {
    /// `ToDict`.
    pub fn to_dict(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            "destination_matchers".to_string(),
            Value::String(self.destination_matchers.to_string()),
        );
        dict.insert("proxy_list".to_string(), proxy_list_value(&self.proxy_list));
        let dns_conditions: List = self
            .dns_conditions
            .iter()
            .map(|condition| Value::Dict(condition.to_dict()))
            .collect();
        dict.insert("dns_conditions".to_string(), Value::List(dns_conditions));
        dict
    }

    /// `MatchesDestination`: matches `url`, and is not excluded.
    pub fn matches_destination(&self, url: &GURL) -> bool {
        self.destination_matchers.matches(url, false)
            && !self.exclude_destination_matchers.matches(url, false)
    }
}

/// `ProxyConfig::DynamicRoutingRule`.
#[derive(Debug, Default, PartialEq)]
pub struct DynamicRoutingRule {
    /// The destinations that the rule applies to.
    pub destination_matchers: ProxyHostMatchingRules,
    /// The proxies to use.
    pub proxy_list: ProxyList,
}

impl DynamicRoutingRule {
    /// `ToDict`.
    pub fn to_dict(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            "destination_matchers".to_string(),
            Value::String(self.destination_matchers.to_string()),
        );
        dict.insert("proxy_list".to_string(), proxy_list_value(&self.proxy_list));
        dict
    }

    /// `MatchesDestination`.
    pub fn matches_destination(&self, url: &GURL) -> bool {
        self.destination_matchers.matches(url, false)
    }
}

/// `ProxyConfig::DynamicRoutingConfig`.
#[derive(Debug, Default, PartialEq)]
pub struct DynamicRoutingConfig {
    /// True while an update of the routing rules is in progress.
    pub is_update_in_progress: bool,
    /// The routing rules.
    pub routing_rules: Vec<DynamicRoutingRule>,
}

/// `net::ProxyConfig`: the proxy settings of the system or of the user.
#[derive(Debug, Default, PartialEq)]
pub struct ProxyConfig {
    proxy_override_rules: Vec<ProxyOverrideRule>,
    dynamic_routing_config: DynamicRoutingConfig,
    auto_detect: bool,
    from_system: bool,
    pac_url: GURL,
    pac_mandatory: bool,
    proxy_rules: ProxyRules,
}

impl ProxyConfig {
    /// `ProxyConfig()`: direct, with no automatic settings.
    pub fn new() -> ProxyConfig {
        ProxyConfig::default()
    }

    /// `Equals`: true if the configs are the same, including dynamic routing.
    pub fn equals(&self, other: &ProxyConfig) -> bool {
        self.dynamic_routing_config == other.dynamic_routing_config
            && self.equals_ignoring_dynamic_routing(other)
    }

    /// `EqualsIgnoringDynamicRouting`.
    pub fn equals_ignoring_dynamic_routing(&self, other: &ProxyConfig) -> bool {
        self.proxy_override_rules == other.proxy_override_rules
            && self.auto_detect == other.auto_detect
            && self.pac_url == other.pac_url
            && self.pac_mandatory == other.pac_mandatory
            && self.from_system == other.from_system
            && self.proxy_rules.equals(&other.proxy_rules)
    }

    /// `HasAutomaticSettings`: auto detect, or a PAC URL.
    pub fn has_automatic_settings(&self) -> bool {
        self.auto_detect || self.has_pac_url()
    }

    /// `ClearAutomaticSettings`.
    pub fn clear_automatic_settings(&mut self) {
        self.auto_detect = false;
        self.pac_url = GURL::default();
    }

    /// `ToValue`: the config as a dictionary.
    pub fn to_value(&self) -> Value {
        let mut dict = Dict::new();
        if self.auto_detect {
            dict.insert("auto_detect".to_string(), Value::Bool(true));
        }
        if self.has_pac_url() {
            dict.insert(
                "pac_url".to_string(),
                Value::String(
                    String::from_utf8_lossy(self.pac_url.possibly_invalid_spec()).into_owned(),
                ),
            );
            if self.pac_mandatory {
                dict.insert("pac_mandatory".to_string(), Value::Bool(true));
            }
        }
        if self.from_system {
            dict.insert("from_system".to_string(), Value::Bool(true));
        }
        if self.proxy_rules.ty != ProxyRulesType::Empty {
            match self.proxy_rules.ty {
                ProxyRulesType::ProxyList => {
                    add_proxy_list_to_value(
                        "single_proxy",
                        &self.proxy_rules.single_proxies,
                        &mut dict,
                    );
                }
                ProxyRulesType::ProxyListPerScheme => {
                    let mut dict2 = Dict::new();
                    add_proxy_list_to_value("http", &self.proxy_rules.proxies_for_http, &mut dict2);
                    add_proxy_list_to_value(
                        "https",
                        &self.proxy_rules.proxies_for_https,
                        &mut dict2,
                    );
                    add_proxy_list_to_value("ftp", &self.proxy_rules.proxies_for_ftp, &mut dict2);
                    add_proxy_list_to_value(
                        "fallback",
                        &self.proxy_rules.fallback_proxies,
                        &mut dict2,
                    );
                    dict.insert("proxy_per_scheme".to_string(), Value::Dict(dict2));
                }
                ProxyRulesType::Empty => {}
            }

            let bypass = &self.proxy_rules.bypass_rules;
            if !bypass.rules().is_empty() {
                if self.proxy_rules.reverse_bypass {
                    dict.insert("reverse_bypass".to_string(), Value::Bool(true));
                }
                let list: List = bypass
                    .rules()
                    .iter()
                    .map(|rule| Value::String(rule.to_string()))
                    .collect();
                dict.insert("bypass_list".to_string(), Value::List(list));
            }
        }
        if !self.proxy_override_rules.is_empty() {
            let override_rules: List = self
                .proxy_override_rules
                .iter()
                .map(|rule| Value::Dict(rule.to_dict()))
                .collect();
            dict.insert("override_rules".to_string(), Value::List(override_rules));
        }
        let routing = &self.dynamic_routing_config;
        if !routing.routing_rules.is_empty() || routing.is_update_in_progress {
            let mut config_dict = Dict::new();
            if routing.is_update_in_progress {
                config_dict.insert("is_update_in_progress".to_string(), Value::Bool(true));
            }
            let rules_list: List = routing
                .routing_rules
                .iter()
                .map(|rule| {
                    let mut rule_dict = Dict::new();
                    let matchers: List = rule
                        .destination_matchers
                        .rules()
                        .iter()
                        .map(|matcher| Value::String(matcher.to_string()))
                        .collect();
                    rule_dict.insert("destination_matchers".to_string(), Value::List(matchers));
                    rule_dict.insert("proxy_list".to_string(), proxy_list_value(&rule.proxy_list));
                    Value::Dict(rule_dict)
                })
                .collect();
            config_dict.insert("routing_rules".to_string(), Value::List(rules_list));
            dict.insert(
                "dynamic_routing_config".to_string(),
                Value::Dict(config_dict),
            );
        }
        Value::Dict(dict)
    }

    /// `proxy_override_rules`.
    pub fn proxy_override_rules(&self) -> &[ProxyOverrideRule] {
        &self.proxy_override_rules
    }

    /// `set_proxy_override_rules`.
    pub fn set_proxy_override_rules(&mut self, rules: Vec<ProxyOverrideRule>) {
        self.proxy_override_rules = rules;
    }

    /// `dynamic_routing_config`.
    pub fn dynamic_routing_config(&self) -> &DynamicRoutingConfig {
        &self.dynamic_routing_config
    }

    /// `set_dynamic_routing_config`.
    pub fn set_dynamic_routing_config(&mut self, config: DynamicRoutingConfig) {
        self.dynamic_routing_config = config;
    }

    /// `proxy_rules()`, for reading.
    pub fn proxy_rules(&self) -> &ProxyRules {
        &self.proxy_rules
    }

    /// `proxy_rules()`, for writing.
    pub fn proxy_rules_mut(&mut self) -> &mut ProxyRules {
        &mut self.proxy_rules
    }

    /// `set_pac_url`.
    pub fn set_pac_url(&mut self, url: GURL) {
        self.pac_url = url;
    }

    /// `pac_url`.
    pub fn pac_url(&self) -> &GURL {
        &self.pac_url
    }

    /// `set_pac_mandatory`.
    pub fn set_pac_mandatory(&mut self, enable_pac_mandatory: bool) {
        self.pac_mandatory = enable_pac_mandatory;
    }

    /// `pac_mandatory`.
    pub fn pac_mandatory(&self) -> bool {
        self.pac_mandatory
    }

    /// `has_pac_url`: the PAC URL is valid.
    pub fn has_pac_url(&self) -> bool {
        self.pac_url.is_valid()
    }

    /// `set_auto_detect`.
    pub fn set_auto_detect(&mut self, enable_auto_detect: bool) {
        self.auto_detect = enable_auto_detect;
    }

    /// `auto_detect`.
    pub fn auto_detect(&self) -> bool {
        self.auto_detect
    }

    /// `set_from_system`.
    pub fn set_from_system(&mut self, from_system: bool) {
        self.from_system = from_system;
    }

    /// `from_system`.
    pub fn from_system(&self) -> bool {
        self.from_system
    }

    /// `CreateDirect`.
    pub fn create_direct() -> ProxyConfig {
        ProxyConfig::new()
    }

    /// `CreateAutoDetect`.
    pub fn create_auto_detect() -> ProxyConfig {
        let mut config = ProxyConfig::new();
        config.set_auto_detect(true);
        config
    }

    /// `CreateFromCustomPacURL`.
    pub fn create_from_custom_pac_url(pac_url: GURL) -> ProxyConfig {
        let mut config = ProxyConfig::new();
        config.set_pac_url(pac_url);
        config.set_pac_mandatory(false);
        config
    }

    /// `CreateForTesting`.
    pub fn create_for_testing(proxy_list: ProxyList) -> ProxyConfig {
        ProxyConfig {
            proxy_rules: ProxyRules::create_for_testing(proxy_list),
            ..ProxyConfig::new()
        }
    }
}
