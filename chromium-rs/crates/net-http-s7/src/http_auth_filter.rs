// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_filter.h` and `net/http/http_auth_filter.cc`.
//!
//! An [`HttpAuthFilter`] says whether an auth scheme may be used for a peer.
//! The allowlist filter parses its list with [`ProxyHostMatchingRules`].

use chromium_base::feature::FeatureList;
use net_base_s2::host_port_pair::{Authority, UrlAuthority};
use net_base_s4::scheme_host_port_matcher_rule::{
    from_untrimmed_raw_string, SchemeHostPortMatcherRule,
};
use net_proxy_resolution_s1::proxy_host_matching_rules::ProxyHostMatchingRules;
use url_4::component::Component;
use url_parse_s1::url_parse::{parse_authority, ParserMode};
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::http_auth::auth::Target;

/// `HttpAuthFilter`: decides whether an auth scheme is allowed for a peer.
pub trait HttpAuthFilter {
    /// `IsValid`: checks whether `(scheme_host_port, target)` is supported.
    /// Only the host of `scheme_host_port` is examined.
    fn is_valid(&self, scheme_host_port: &SchemeHostPort, target: Target) -> bool;
}

/// The URL authority parser, `url::ParseAuthority` in `ParserMode::kSpecialURL`,
/// over the whole input. It is what [`ProxyHostMatchingRules`] needs to parse
/// a host and port.
#[derive(Clone, Copy, Debug, Default)]
struct SpecialUrlAuthority;

impl UrlAuthority for SpecialUrlAuthority {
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

/// Parses one rule, as `SchemeHostPortMatcherRule::FromUntrimmedRawString` does
/// for the allowlists. The feature list is the default one, since the C++ reads
/// the global list.
pub(crate) fn parse_allowlist_rule(
    raw_untrimmed: &str,
) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
    from_untrimmed_raw_string(&FeatureList::default(), &SpecialUrlAuthority, raw_untrimmed)
}

/// `HttpAuthFilterAllowlist`: an explicit allowlist of servers. Every proxy is
/// allowed, and the servers are matched with [`ProxyHostMatchingRules`].
#[derive(Default)]
pub struct HttpAuthFilterAllowlist {
    rules: ProxyHostMatchingRules,
}

impl HttpAuthFilterAllowlist {
    /// `HttpAuthFilterAllowlist(server_allowlist)`. The list is parsed with the
    /// implicit bypass rules subtracted, so that they do not apply.
    pub fn new(server_allowlist: &str) -> Self {
        let mut filter = Self::default();
        filter.set_allowlist(server_allowlist);
        filter
    }

    /// `AddFilter`: adds `filter` to the list for `target`. Returns false for
    /// a target that is not a proxy or a server. Proxies always pass, and
    /// nothing is added for them.
    pub fn add_filter(&mut self, filter: &str, target: Target) -> bool {
        if target != Target::Server && target != Target::Proxy {
            return false;
        }
        // All proxies pass.
        if target == Target::Proxy {
            return true;
        }
        self.rules
            .add_rule_from_string(filter, &parse_allowlist_rule);
        true
    }

    /// `rules()`: the rules of the allowlist.
    pub fn rules(&self) -> &ProxyHostMatchingRules {
        &self.rules
    }

    /// `SetAllowlist`: installs `server_allowlist`, after the implicit rules.
    fn set_allowlist(&mut self, server_allowlist: &str) {
        let text = format!(
            "{};{}",
            ProxyHostMatchingRules::get_rules_to_subtract_implicit(),
            server_allowlist
        );
        self.rules.parse_from_string(&text, &parse_allowlist_rule);
    }
}

impl HttpAuthFilter for HttpAuthFilterAllowlist {
    fn is_valid(&self, scheme_host_port: &SchemeHostPort, target: Target) -> bool {
        if target != Target::Server && target != Target::Proxy {
            return false;
        }
        // All proxies pass.
        if target == Target::Proxy {
            return true;
        }
        let url: GURL = scheme_host_port.get_url(&url_parse_s1::Url::default());
        self.rules.matches(&url, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scheme_host_port(url: &str) -> SchemeHostPort {
        let deps = url_parse_s1::Url::default();
        SchemeHostPort::from_gurl(&deps, &url_parse_s1::gurl(url))
    }

    #[test]
    fn proxies_always_pass_and_other_targets_fail() {
        let mut filter = HttpAuthFilterAllowlist::default();
        assert!(filter.add_filter("*example.com", Target::Proxy));
        assert!(!filter.add_filter("*example.com", Target::None));
        assert!(filter.rules().rules().is_empty());
        assert!(filter.is_valid(&scheme_host_port("http://other.org/"), Target::Proxy));
        assert!(!filter.is_valid(&scheme_host_port("http://other.org/"), Target::None));
    }

    #[test]
    fn server_filter_matches_its_rules() {
        let mut filter = HttpAuthFilterAllowlist::default();
        assert!(filter.add_filter("*example.com", Target::Server));
        assert!(filter.is_valid(&scheme_host_port("http://www.example.com/"), Target::Server));
        assert!(!filter.is_valid(&scheme_host_port("http://example.org/"), Target::Server));
    }

    #[test]
    fn new_parses_the_list_without_implicit_rules() {
        let filter = HttpAuthFilterAllowlist::new("*example.com");
        // The implicit subtraction rule, then the rule of the list.
        assert_eq!(filter.rules().rules().len(), 2);
        assert!(filter.is_valid(&scheme_host_port("https://example.com/"), Target::Server));
    }

    /// The test cases of http_auth_filter_unittest.cc.
    const TEST_CASES: [(&str, Target, bool); 12] = [
        ("", Target::None, false),
        ("http://foo.cn", Target::Proxy, true),
        ("http://foo.cn", Target::Server, false),
        ("http://slashdot.org", Target::None, false),
        ("http://www.google.com", Target::Server, true),
        ("http://www.google.com", Target::Proxy, true),
        ("https://login.facebook.com", Target::None, false),
        ("http://codereview.chromium.org", Target::Server, true),
        ("http://code.google.com", Target::Server, true),
        ("https://www.linkedin.com", Target::Server, true),
        ("http://news.slashdot.org", Target::Proxy, true),
        ("http://codereview.chromium.gag", Target::Server, true),
    ];

    #[test]
    fn empty_filter() {
        let filter = HttpAuthFilterAllowlist::new("");
        for (url, target, _) in TEST_CASES {
            let valid = filter.is_valid(&scheme_host_port(url), target);
            assert_eq!(valid, target == Target::Proxy, "{url}");
        }
    }

    #[test]
    fn non_empty_filter() {
        let filter = HttpAuthFilterAllowlist::new(
            "*google.com,*linkedin.com,*book.com,*.chromium.org,*.gag,*gog",
        );
        for (url, target, matches) in TEST_CASES {
            let valid = filter.is_valid(&scheme_host_port(url), target);
            assert_eq!(valid, matches, "{url}");
        }
        let gog = scheme_host_port("http://codereview.chromium.gog");
        assert!(filter.is_valid(&gog, Target::Server));
    }
}
