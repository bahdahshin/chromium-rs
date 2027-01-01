// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_config_service_common_unittest.{h,cc}`:
//! the expected value of a `ProxyRules`, and the check that a `ProxyRules`
//! matches it. Also the dependencies that the tests of the proxy settings take.

use std::fmt::Write as _;

use net_base_s2::host_port_pair::{Authority, UrlAuthority};
use net_base_s2::proxy_server::{ProxyDeps, ProxyServer};
use net_base_s2::proxy_string_util::proxy_server_to_proxy_uri;
use net_proxy_resolution_s1::proxy_config::{ProxyRules, ProxyRulesType};
use net_proxy_resolution_s1::proxy_list::ProxyList;
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_parse_s1::url_parse::{parse_authority, ParserMode};

/// The dependencies of the proxy code in the tests: the authority parser of the
/// URL parser, and an IDNA that accepts no name outside ASCII.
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

/// `ProxyRulesExpectation`: the expected type, proxies and bypass rules of a
/// `ProxyRules`. An empty string for a proxy means that there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProxyRulesExpectation {
    pub(crate) ty: ProxyRulesType,
    pub(crate) single_proxy: &'static str,
    pub(crate) proxy_for_http: &'static str,
    pub(crate) proxy_for_https: &'static str,
    pub(crate) proxy_for_ftp: &'static str,
    pub(crate) fallback_proxy: &'static str,
    pub(crate) flattened_bypass_rules: &'static str,
    pub(crate) reverse_bypass: bool,
}

impl ProxyRulesExpectation {
    /// `ProxyRulesExpectation(type, single, http, https, ftp, fallback, bypass,
    /// reverse_bypass)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        ty: ProxyRulesType,
        single_proxy: &'static str,
        proxy_for_http: &'static str,
        proxy_for_https: &'static str,
        proxy_for_ftp: &'static str,
        fallback_proxy: &'static str,
        flattened_bypass_rules: &'static str,
        reverse_bypass: bool,
    ) -> ProxyRulesExpectation {
        ProxyRulesExpectation {
            ty,
            single_proxy,
            proxy_for_http,
            proxy_for_https,
            proxy_for_ftp,
            fallback_proxy,
            flattened_bypass_rules,
            reverse_bypass,
        }
    }

    /// `ProxyRulesExpectation::Empty()`: no rules at all.
    pub(crate) fn empty() -> ProxyRulesExpectation {
        ProxyRulesExpectation::new(ProxyRulesType::Empty, "", "", "", "", "", "", false)
    }

    /// `ProxyRulesExpectation::EmptyWithBypass()`.
    pub(crate) fn empty_with_bypass(flattened_bypass_rules: &'static str) -> ProxyRulesExpectation {
        ProxyRulesExpectation::new(
            ProxyRulesType::Empty,
            "",
            "",
            "",
            "",
            "",
            flattened_bypass_rules,
            false,
        )
    }

    /// `ProxyRulesExpectation::Single()`: one proxy for all schemes.
    pub(crate) fn single(
        single_proxy: &'static str,
        flattened_bypass_rules: &'static str,
    ) -> ProxyRulesExpectation {
        ProxyRulesExpectation::new(
            ProxyRulesType::ProxyList,
            single_proxy,
            "",
            "",
            "",
            "",
            flattened_bypass_rules,
            false,
        )
    }

    /// `ProxyRulesExpectation::PerScheme()`: a proxy for each scheme.
    pub(crate) fn per_scheme(
        proxy_http: &'static str,
        proxy_https: &'static str,
        proxy_ftp: &'static str,
        flattened_bypass_rules: &'static str,
    ) -> ProxyRulesExpectation {
        ProxyRulesExpectation::new(
            ProxyRulesType::ProxyListPerScheme,
            "",
            proxy_http,
            proxy_https,
            proxy_ftp,
            "",
            flattened_bypass_rules,
            false,
        )
    }

    /// `ProxyRulesExpectation::PerSchemeWithSocks()`: as `per_scheme`, with a
    /// SOCKS fallback.
    pub(crate) fn per_scheme_with_socks(
        proxy_http: &'static str,
        proxy_https: &'static str,
        proxy_ftp: &'static str,
        socks_proxy: &'static str,
        flattened_bypass_rules: &'static str,
    ) -> ProxyRulesExpectation {
        ProxyRulesExpectation::new(
            ProxyRulesType::ProxyListPerScheme,
            "",
            proxy_http,
            proxy_https,
            proxy_ftp,
            socks_proxy,
            flattened_bypass_rules,
            false,
        )
    }

    /// `ProxyRulesExpectation::PerSchemeWithBypassReversed()`: as `per_scheme`,
    /// with the bypass rules reversed.
    pub(crate) fn per_scheme_with_bypass_reversed(
        proxy_http: &'static str,
        proxy_https: &'static str,
        proxy_ftp: &'static str,
        flattened_bypass_rules: &'static str,
    ) -> ProxyRulesExpectation {
        ProxyRulesExpectation::new(
            ProxyRulesType::ProxyListPerScheme,
            "",
            proxy_http,
            proxy_https,
            proxy_ftp,
            "",
            flattened_bypass_rules,
            true,
        )
    }

    /// `Matches`: checks `rules` against the expectation. On a mismatch, the
    /// error holds a description of every field that differs.
    pub(crate) fn matches(&self, rules: &ProxyRules) -> Result<(), String> {
        let mut failure_details = String::new();

        if rules.ty != self.ty {
            let _ = write!(
                failure_details,
                "Type mismatch. Expected: {:?} but was: {:?}",
                self.ty, rules.ty
            );
        }

        matches_proxy_server_helper(
            "Bad single_proxy",
            self.single_proxy,
            &rules.single_proxies,
            &mut failure_details,
        );
        matches_proxy_server_helper(
            "Bad proxy_for_http",
            self.proxy_for_http,
            &rules.proxies_for_http,
            &mut failure_details,
        );
        matches_proxy_server_helper(
            "Bad proxy_for_https",
            self.proxy_for_https,
            &rules.proxies_for_https,
            &mut failure_details,
        );
        matches_proxy_server_helper(
            "Bad fallback_proxy",
            self.fallback_proxy,
            &rules.fallback_proxies,
            &mut failure_details,
        );

        let actual_flattened_bypass = flatten_proxy_bypass(rules);
        if self.flattened_bypass_rules != actual_flattened_bypass {
            let _ = write!(
                failure_details,
                "Bad bypass rules. Expected: \"{}\" but got: \"{}\"",
                self.flattened_bypass_rules, actual_flattened_bypass
            );
        }

        if rules.reverse_bypass != self.reverse_bypass {
            let _ = write!(
                failure_details,
                "Bad reverse_bypass. Expected: {} but got: {}",
                self.reverse_bypass, rules.reverse_bypass
            );
        }

        if failure_details.is_empty() {
            Ok(())
        } else {
            Err(failure_details)
        }
    }
}

/// `MatchesProxyServerHelper`: `expected_proxy` must be the first proxy of
/// `actual_proxies`, and that list must hold exactly one proxy. An empty
/// `expected_proxy` means the list must be empty.
fn matches_proxy_server_helper(
    failure_message: &str,
    expected_proxy: &str,
    actual_proxies: &ProxyList,
    failure_details: &mut String,
) {
    if expected_proxy.is_empty() {
        if !actual_proxies.is_empty() {
            let _ = write!(
                failure_details,
                "{failure_message}. Was expecting no proxies but got {}.",
                actual_proxies.size()
            );
        }
        return;
    }

    if actual_proxies.size() != 1 {
        let _ = write!(
            failure_details,
            "{failure_message}. Was expecting exactly one proxy but got {}.",
            actual_proxies.size()
        );
        return;
    }

    let Some(chain) = actual_proxies.first() else {
        panic!("a list of one proxy has a first chain");
    };
    assert_eq!(1, chain.length(), "the chain holds one proxy");
    let actual_proxy: Option<&ProxyServer> = chain.first();
    let actual_proxy_string = match actual_proxy {
        Some(proxy) if proxy.is_valid() => proxy_server_to_proxy_uri(proxy).unwrap_or_default(),
        _ => String::new(),
    };

    if expected_proxy != actual_proxy_string {
        let _ = write!(
            failure_details,
            "{failure_message}. Was expecting: \"{expected_proxy}\" but got: \"{actual_proxy_string}\""
        );
    }
}

/// `FlattenProxyBypass`: the bypass rules as text, separated by commas.
fn flatten_proxy_bypass(rules: &ProxyRules) -> String {
    let mut flattened = String::new();
    for bypass_rule in rules.bypass_rules.rules() {
        if !flattened.is_empty() {
            flattened.push(',');
        }
        flattened.push_str(&bypass_rule.to_string());
    }
    flattened
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use net_base_s4::scheme_host_port_matcher_rule::from_untrimmed_raw_string;

    #[test]
    fn empty_with_bypass_matches_only_the_bypass_rules() {
        let deps = TestDeps;
        let parser = |raw: &str| from_untrimmed_raw_string(&FeatureList::default(), &deps, raw);
        let mut rules = ProxyRules::new();
        rules
            .bypass_rules
            .parse_from_string("*.google.com", &parser);

        assert!(ProxyRulesExpectation::empty_with_bypass("*.google.com")
            .matches(&rules)
            .is_ok());
        // A proxy-less expectation without the bypass rule does not match.
        assert!(ProxyRulesExpectation::empty().matches(&rules).is_err());
    }
}
