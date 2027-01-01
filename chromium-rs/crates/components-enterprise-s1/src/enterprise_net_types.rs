// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/net/core/types.{h,cc}`.
//!
//! The C++ special member functions are all defaulted, so they are the Rust
//! derives. The one exception is [`ProxyEndpoint`], whose default proxy chain
//! is `net::ProxyChain()`.
//!
//! `net::ProxyHostMatchingRules` is not `Clone` in Rust. Where the C++ copies
//! it, [`ProvisioningDomainProxyConfig::to_dynamic_routing_config`] copies it
//! with [`ProxyHostMatchingRules::copy_from`], which re-parses its text. The C++
//! parser reads the global feature list and the URL authority, so both are
//! parameters of that method.

use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use chromium_base::time::Time;
use net_base_s2::host_port_pair::UrlAuthority;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s4::scheme_host_port_matcher_rule::from_untrimmed_raw_string;
use net_proxy_resolution_s1::proxy_config::{DynamicRoutingConfig, DynamicRoutingRule};
use net_proxy_resolution_s1::proxy_host_matching_rules::{
    ProxyHostMatchingRules, SUBTRACT_IMPLICIT_BYPASSES,
};
use net_proxy_resolution_s1::proxy_list::ProxyList;

/// `enterprise_net::AuthType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthType {
    #[default]
    None = 0,
    ProfileBearerToken,
}

/// `enterprise_net::AuthScope`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthScope {
    #[default]
    None = 0,
    CloudSecureGateway,
}

/// `enterprise_net::ProxyAuthConfig`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProxyAuthConfig {
    pub auth_type: AuthType,
    pub scope: AuthScope,
}

/// `enterprise_net::ProxyExtraHeader`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProxyExtraHeader {
    pub key: String,
    pub value: String,
    pub header_type: HeaderType,
}

/// `ProxyExtraHeader::HeaderType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeaderType {
    #[default]
    Constant = 0,
    Variable,
}

impl ProxyExtraHeader {
    /// `ProxyExtraHeader(std::string key, std::string value, HeaderType type)`.
    pub fn new(key: String, value: String, header_type: HeaderType) -> Self {
        Self {
            key,
            value,
            header_type,
        }
    }
}

/// `enterprise_net::ProvisioningDomainConfig`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProvisioningDomainConfig {
    /// Provisioning Domain Identifier (FQDN).
    pub pvd_id: String,
    /// Optional authentication configuration used when querying the PvD
    /// endpoint.
    pub auth_config: Option<ProxyAuthConfig>,
    /// Additional HTTP headers to attach when fetching the PvD JSON
    /// configuration from the PvD endpoint.
    pub extra_headers: Vec<ProxyExtraHeader>,
}

/// `enterprise_net::ProvisioningDomainProxyConfig`.
#[derive(Debug, Default, PartialEq)]
pub struct ProvisioningDomainProxyConfig {
    pub pvd_id: String,
    pub expires: Time,
    /// Map of proxy identity to its configuration, in key order as
    /// `base::flat_map` keeps it.
    pub proxy_endpoints: BTreeMap<String, ProxyEndpoint>,
    pub routing_rules: Vec<RoutingRule>,
    pub state: State,
}

/// `ProvisioningDomainProxyConfig::State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Initial state upon creation or restoration from persistent cache. The
    /// cached routing rules remain active.
    #[default]
    RefreshNeeded = 0,
    /// A network or authentication token fetch is in progress.
    Fetching,
    /// The configuration was fetched and validated, and is in use.
    Valid,
    /// A temporary network, 5xx, HTTP 401/403/408/429 or token fetch error.
    FailedTransient,
    /// A blocking condition, such as invalid credentials or non-retryable 4xx.
    FailedBlocked,
    /// An unrecoverable policy or configuration error.
    FailedPermanent,
}

/// `ProvisioningDomainProxyConfig::ProxyEndpoint`.
#[derive(Clone, Debug, PartialEq)]
pub struct ProxyEndpoint {
    /// The proxy chain endpoint (e.g., "[https://proxy1.example.com:443]").
    pub proxy_chain: ProxyChain,
    /// Optional authentication configuration for this proxy endpoint.
    pub auth: Option<ProxyAuthConfig>,
    /// Optional extra headers to be sent to this proxy endpoint.
    pub extra_headers: Vec<ProxyExtraHeader>,
}

impl Default for ProxyEndpoint {
    fn default() -> Self {
        Self::new(ProxyChain::new())
    }
}

impl ProxyEndpoint {
    /// `explicit ProxyEndpoint(const net::ProxyChain& proxy_chain)`.
    pub fn new(proxy_chain: ProxyChain) -> Self {
        Self {
            proxy_chain,
            auth: None,
            extra_headers: Vec::new(),
        }
    }

    /// `ProxyEndpoint(proxy_chain, auth, extra_headers)`.
    pub fn with_auth(
        proxy_chain: ProxyChain,
        auth: Option<ProxyAuthConfig>,
        extra_headers: Vec<ProxyExtraHeader>,
    ) -> Self {
        Self {
            proxy_chain,
            auth,
            extra_headers,
        }
    }
}

/// `ProvisioningDomainProxyConfig::RoutingRule`.
#[derive(Debug, Default, PartialEq)]
pub struct RoutingRule {
    /// Proxy identifier strings that matching requests resolve against
    /// `proxy_endpoints`. "DIRECT" means a direct connection.
    pub proxies: Vec<String>,
    /// Destination matching rules for URLs.
    pub destination_matchers: ProxyHostMatchingRules,
}

impl RoutingRule {
    /// `RoutingRule(std::vector<std::string> proxies, destination_matchers)`.
    pub fn new(proxies: Vec<String>, destination_matchers: ProxyHostMatchingRules) -> Self {
        Self {
            proxies,
            destination_matchers,
        }
    }
}

/// The proxy identifier that means a direct connection.
const DIRECT_PROXY_ID: &str = "DIRECT";

/// Copies the rules of `matchers`, as the C++ copy constructor does.
fn copy_matchers(
    features: &FeatureList,
    authority: &dyn UrlAuthority,
    matchers: &ProxyHostMatchingRules,
) -> ProxyHostMatchingRules {
    let mut copy = ProxyHostMatchingRules::new();
    copy.copy_from(matchers, &|raw: &str| {
        from_untrimmed_raw_string(features, authority, raw)
    });
    copy
}

impl ProvisioningDomainProxyConfig {
    /// `ToDynamicRoutingConfig()`: the routing rules in the network stack's
    /// form. Browser-side metadata (proxy identifiers and auth) is dropped.
    /// Rules with no destination other than the implicit bypasses are left
    /// out, and so are rules whose proxies are all unknown.
    ///
    /// Cached rules are returned whatever the state of the config. `features`
    /// and `authority` are the inputs of the rule parser that the copies use.
    pub fn to_dynamic_routing_config(
        &self,
        features: &FeatureList,
        authority: &dyn UrlAuthority,
    ) -> DynamicRoutingConfig {
        let mut config = DynamicRoutingConfig::default();
        for rule in &self.routing_rules {
            let has_positive_matcher = rule
                .destination_matchers
                .rules()
                .iter()
                .any(|matcher_rule| matcher_rule.to_string() != SUBTRACT_IMPLICIT_BYPASSES);
            if !has_positive_matcher {
                continue;
            }
            let mut proxy_list = ProxyList::default();
            for proxy_id in &rule.proxies {
                if proxy_id == DIRECT_PROXY_ID {
                    proxy_list.add_proxy_chain(ProxyChain::direct());
                } else if let Some(endpoint) = self.proxy_endpoints.get(proxy_id) {
                    proxy_list.add_proxy_chain(endpoint.proxy_chain.clone());
                }
            }
            if proxy_list.is_empty() {
                continue;
            }
            config.routing_rules.push(DynamicRoutingRule {
                destination_matchers: copy_matchers(
                    features,
                    authority,
                    &rule.destination_matchers,
                ),
                proxy_list,
            });
        }
        config
    }
}
