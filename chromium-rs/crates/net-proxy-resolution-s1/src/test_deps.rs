// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers for the ported unit tests: the dependencies that the C++ tests
//! get from the rest of `net` and `url`, and a no-op net log.

use chromium_base::feature::FeatureList;
use chromium_base::time::{TimeDelta, TimeTicks};
use net_base_s2::host_port_pair::{Authority, UrlAuthority};
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::ProxyServer;
use net_base_s2::proxy_server::{ProxyDeps, Scheme};
use net_base_s2::proxy_string_util::{
    multi_proxy_uris_to_proxy_chain, proxy_uri_to_proxy_chain, proxy_uri_to_proxy_server,
};
use net_base_s4::scheme_host_port_matcher_rule::{
    from_untrimmed_raw_string, SchemeHostPortMatcherRule,
};
use net_log_s1::net_log_event_type::NetLogEventType;
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_parse_s1::url_parse::{parse_authority, ParserMode};

use crate::proxy_host_matching_rules::ProxyHostMatchingRules;
use crate::proxy_list::ProxyListNetLog;

/// The dependencies that the proxy code takes: the authority parser of the URL
/// parser, and an IDNA that accepts no name outside ASCII.
pub(crate) struct TestDeps;

impl UrlAuthority for TestDeps {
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

impl Idna for TestDeps {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

impl ProxyDeps for TestDeps {
    fn idna(&self) -> &dyn Idna {
        self
    }
}

/// `ProxyUriToProxyChain(uri, default_scheme)`.
pub(crate) fn proxy_uri_to_chain(uri: &str, default_scheme: Scheme) -> ProxyChain {
    proxy_uri_to_proxy_chain(&TestDeps, uri, default_scheme, false)
}

/// `TimeTicks::Now()` of the tests. The C++ tests use the real clock or a
/// mock one, and the ported code takes the time as a parameter.
pub(crate) fn now() -> TimeTicks {
    TimeTicks::from_origin(TimeDelta::from_secs(100_000))
}

/// `NetLogWithSource`, which records nothing.
pub(crate) struct NoopNetLog;

impl ProxyListNetLog for NoopNetLog {
    fn add_event_with_string_params(
        &self,
        _event_type: NetLogEventType,
        _name: &str,
        _value: &str,
    ) {
    }
}

/// `ProxyUriToProxyServer(uri, default_scheme)`.
pub(crate) fn proxy_uri_to_server(uri: &str, default_scheme: Scheme) -> ProxyServer {
    proxy_uri_to_proxy_server(&TestDeps, uri, default_scheme, false)
}

/// `MultiProxyUrisToProxyChain(uris, default_scheme)`.
pub(crate) fn multi_proxy_uris_to_chain(uris: &str, default_scheme: Scheme) -> ProxyChain {
    multi_proxy_uris_to_proxy_chain(&TestDeps, uris, default_scheme, false)
}

/// The general rule parser of `SchemeHostPortMatcherRule::FromUntrimmedRawString`,
/// with `IPBlockRuleSchemeFixes` disabled.
pub(crate) fn parse_rule(raw: &str) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
    from_untrimmed_raw_string(&FeatureList::default(), &TestDeps, raw)
}

/// `ProxyHostMatchingRules::AddRuleFromString`, with the test rule parser.
pub(crate) fn add_rule(rules: &mut ProxyHostMatchingRules, raw: &str) -> bool {
    rules.add_rule_from_string(raw, &parse_rule)
}
