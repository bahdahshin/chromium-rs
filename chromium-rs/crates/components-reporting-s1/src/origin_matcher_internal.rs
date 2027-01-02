// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/origin_matcher/origin_matcher_internal.h` and `.cc`.
//!
//! `OriginMatcherRule` is the base class of the rules, so it is a trait with
//! `net::SchemeHostPortMatcherRule` as its supertrait. The rules are ordered
//! first by their type, and then by their own fields, as the C++
//! `operator<=>` orders them.
//!
//! Differences from the C++:
//! - `OriginMatcherRule::type()` is `rule_type()`, `Clone()` is `clone_rule()`,
//!   and `operator<=>` is `Ord`. `CompareSameType` is a method of the trait
//!   that callers do not use.
//! - `CompareSameType` receives the other rule as `&dyn OriginMatcherRule` and
//!   checks that it is a [`SubdomainMatchingRule`] with `as_any`, where C++
//!   uses `static_cast`.
//! - `GURL::EffectiveIntPort` is computed from the canonical URL, as the
//!   matcher rules of `net-base-s4` do.
//! - The `DCHECK`s of the constructors are `debug_assert!`s.

use std::any::Any;
use std::cmp::Ordering;

use chromium_base::strings::match_pattern;
use net_base_s4::scheme_host_port_matcher_result::SchemeHostPortMatcherResult;
use net_base_s4::scheme_host_port_matcher_rule::SchemeHostPortMatcherRule;
use url_4::url_constants::{HTTPS_SCHEME, HTTP_SCHEME};
use url_s2::gurl::GURL;
use url_s3::url_canon_stdurl::default_port_for_scheme;

/// `origin_matcher::OriginMatcherRuleType`. The order of the values is the
/// order of the rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OriginMatcherRuleType {
    Any = 0,
    Subdomain = 1,
}

/// `origin_matcher::OriginMatcherRule`: a rule of an origin matcher.
pub trait OriginMatcherRule: SchemeHostPortMatcherRule {
    /// Returns the type of the rule (`type()` in the C++).
    fn rule_type(&self) -> OriginMatcherRuleType;

    /// Returns a copy of the rule (`Clone()` in the C++).
    fn clone_rule(&self) -> Box<dyn OriginMatcherRule>;

    /// Compares with `other`, which has the same type. Called by `Ord`, after
    /// the types are found equal.
    fn compare_same_type(&self, other: &dyn OriginMatcherRule) -> Ordering;

    /// Returns the rule as `Any`, so that a rule can look at the fields of
    /// another rule of its type.
    fn as_any(&self) -> &dyn Any;
}

impl PartialEq for dyn OriginMatcherRule {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for dyn OriginMatcherRule {}

impl PartialOrd for dyn OriginMatcherRule {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for dyn OriginMatcherRule {
    /// `OriginMatcherRule::operator<=>`.
    fn cmp(&self, other: &Self) -> Ordering {
        match self.rule_type().cmp(&other.rule_type()) {
            Ordering::Equal => self.compare_same_type(other),
            order => order,
        }
    }
}

/// Returns false if `host` has too many wildcards.
fn host_wildcard_sanity_check(host: &str) -> bool {
    let wildcard_count = host.matches('*').count();
    if wildcard_count == 0 {
        return true;
    }
    // Only one wildcard is allowed.
    if wildcard_count > 1 {
        return false;
    }
    // Start with "*." for subdomain matching.
    host.starts_with("*.")
}

/// `origin_matcher::MatchAllOriginsRule`: matches every origin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MatchAllOriginsRule;

impl MatchAllOriginsRule {
    /// Creates the rule.
    pub fn new() -> Self {
        Self
    }
}

impl SchemeHostPortMatcherRule for MatchAllOriginsRule {
    fn evaluate(&self, _url: &GURL) -> SchemeHostPortMatcherResult {
        SchemeHostPortMatcherResult::Include
    }

    fn to_string(&self) -> String {
        "*".to_string()
    }
}

impl OriginMatcherRule for MatchAllOriginsRule {
    fn rule_type(&self) -> OriginMatcherRuleType {
        OriginMatcherRuleType::Any
    }

    fn clone_rule(&self) -> Box<dyn OriginMatcherRule> {
        Box::new(MatchAllOriginsRule::new())
    }

    fn compare_same_type(&self, other: &dyn OriginMatcherRule) -> Ordering {
        assert_eq!(self.rule_type(), other.rule_type());
        Ordering::Equal
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `origin_matcher::SubdomainMatchingRule`: matches the origins with one
/// scheme, and optionally one host pattern and one port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubdomainMatchingRule {
    scheme: String,
    // Empty string means no host is given. This is the case for all schemes
    // except http and https.
    optional_host: String,
    // Port to use for matching. It is -1 for schemes that do not use ports.
    optional_port: i32,
}

impl SubdomainMatchingRule {
    /// Creates a rule. The scheme and the host are stored in lower case.
    pub fn new(scheme: &str, optional_host: &str, optional_port: i32) -> Self {
        debug_assert!(Self::is_valid_scheme(scheme));
        let scheme = scheme.to_ascii_lowercase();
        let optional_host = optional_host.to_ascii_lowercase();
        debug_assert!(Self::is_valid_scheme_and_host(&scheme, &optional_host));
        Self {
            scheme,
            optional_host,
            optional_port,
        }
    }

    /// Creates a rule without checks or lower-casing, for tests.
    pub fn new_for_test(scheme: &str, optional_host: &str, optional_port: i32) -> Self {
        Self {
            scheme: scheme.to_string(),
            optional_host: optional_host.to_string(),
            optional_port,
        }
    }

    /// Returns true if `scheme` is a valid scheme identifier.
    pub fn is_valid_scheme(scheme: &str) -> bool {
        // Wild cards are not allowed in the scheme.
        !scheme.is_empty() && !scheme.contains('*')
    }

    /// Returns true if the `scheme` may have a host and a port.
    pub fn can_scheme_have_host(scheme: &str) -> bool {
        scheme == HTTP_SCHEME || scheme == HTTPS_SCHEME
    }

    /// Returns true if `scheme` and `host` are valid together.
    pub fn is_valid_scheme_and_host(scheme: &str, host: &str) -> bool {
        if host.is_empty() {
            return !Self::can_scheme_have_host(scheme);
        }
        if !Self::can_scheme_have_host(scheme) {
            return false;
        }
        // The scheme is either https or http. A URL-like rule is invalid.
        if host.contains('/') {
            return false;
        }
        host_wildcard_sanity_check(host)
    }

    /// Returns the scheme, in lower case.
    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    /// Returns the host pattern, in lower case. Empty if there is none.
    pub fn optional_host(&self) -> &str {
        &self.optional_host
    }

    /// Returns the port, or -1 if the scheme does not use ports.
    pub fn optional_port(&self) -> i32 {
        self.optional_port
    }
}

impl SchemeHostPortMatcherRule for SubdomainMatchingRule {
    fn evaluate(&self, url: &GURL) -> SchemeHostPortMatcherResult {
        if self.optional_port != -1 && effective_int_port(url) != self.optional_port {
            // Did not match the port expectation.
            return SchemeHostPortMatcherResult::NoMatch;
        }
        if url.get_scheme() != self.scheme.as_bytes() {
            // Did not match the scheme expectation.
            return SchemeHostPortMatcherResult::NoMatch;
        }
        if match_pattern(url.get_host(), self.optional_host.as_bytes()) {
            SchemeHostPortMatcherResult::Include
        } else {
            SchemeHostPortMatcherResult::NoMatch
        }
    }

    fn to_string(&self) -> String {
        let mut text = format!("{}://{}", self.scheme, self.optional_host);
        if self.optional_port != -1 {
            text.push_str(&format!(":{}", self.optional_port));
        }
        text
    }
}

impl OriginMatcherRule for SubdomainMatchingRule {
    fn rule_type(&self) -> OriginMatcherRuleType {
        OriginMatcherRuleType::Subdomain
    }

    fn clone_rule(&self) -> Box<dyn OriginMatcherRule> {
        Box::new(SubdomainMatchingRule::new(
            &self.scheme,
            &self.optional_host,
            self.optional_port,
        ))
    }

    fn compare_same_type(&self, other: &dyn OriginMatcherRule) -> Ordering {
        assert_eq!(self.rule_type(), other.rule_type());
        let other_rule = other.as_any().downcast_ref::<SubdomainMatchingRule>();
        assert!(
            other_rule.is_some(),
            "a subdomain rule has the subdomain type"
        );
        match other_rule {
            Some(other_rule) => (&self.scheme, &self.optional_host, self.optional_port).cmp(&(
                &other_rule.scheme,
                &other_rule.optional_host,
                other_rule.optional_port,
            )),
            None => Ordering::Equal,
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `GURL::EffectiveIntPort` of a canonical URL: the port, or the default port
/// of a standard scheme when the URL has no port.
fn effective_int_port(url: &GURL) -> i32 {
    let int_port = url.int_port();
    // `PORT_UNSPECIFIED` is -1.
    if int_port == -1 && url.is_standard() {
        return default_port_for_scheme(url.scheme());
    }
    int_port
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(scheme: &str, host: &str, port: i32) -> Box<dyn OriginMatcherRule> {
        Box::new(SubdomainMatchingRule::new(scheme, host, port))
    }

    #[test]
    fn rule_types_have_the_cpp_values() {
        assert_eq!(OriginMatcherRuleType::Any as i32, 0);
        assert_eq!(OriginMatcherRuleType::Subdomain as i32, 1);
        assert!(OriginMatcherRuleType::Any < OriginMatcherRuleType::Subdomain);
    }

    #[test]
    fn valid_scheme() {
        assert!(SubdomainMatchingRule::is_valid_scheme("https"));
        assert!(SubdomainMatchingRule::is_valid_scheme("chrome-extension"));
        assert!(!SubdomainMatchingRule::is_valid_scheme(""));
        assert!(!SubdomainMatchingRule::is_valid_scheme("ht*p"));
    }

    #[test]
    fn scheme_and_host_validity() {
        // Schemes without a host: the host must be empty.
        assert!(SubdomainMatchingRule::is_valid_scheme_and_host("file", ""));
        assert!(!SubdomainMatchingRule::is_valid_scheme_and_host(
            "file", "a.com"
        ));
        // http and https: the host must be present.
        assert!(!SubdomainMatchingRule::is_valid_scheme_and_host(
            "https", ""
        ));
        assert!(SubdomainMatchingRule::is_valid_scheme_and_host(
            "https", "a.com"
        ));
        assert!(SubdomainMatchingRule::is_valid_scheme_and_host(
            "https", "*.a.com"
        ));
        // No URL-like host.
        assert!(!SubdomainMatchingRule::is_valid_scheme_and_host(
            "https", "a.com/b"
        ));
        // At most one wildcard, and it starts the host.
        assert!(!SubdomainMatchingRule::is_valid_scheme_and_host(
            "https", "**"
        ));
        assert!(!SubdomainMatchingRule::is_valid_scheme_and_host(
            "https", "ab*"
        ));
        assert!(!SubdomainMatchingRule::is_valid_scheme_and_host(
            "https", "*a.com"
        ));
    }

    #[test]
    fn constructor_lowers_case() {
        let rule = SubdomainMatchingRule::new("HTTPS", "Example.COM", 443);
        assert_eq!(rule.scheme(), "https");
        assert_eq!(rule.optional_host(), "example.com");
        assert_eq!(rule.optional_port(), 443);
    }

    #[test]
    fn to_string_shows_the_port_only_when_set() {
        assert_eq!(
            SubdomainMatchingRule::new("https", "a.com", 443).to_string(),
            "https://a.com:443"
        );
        assert_eq!(
            SubdomainMatchingRule::new("file", "", -1).to_string(),
            "file://"
        );
        assert_eq!(MatchAllOriginsRule::new().to_string(), "*");
    }

    #[test]
    fn test_constructor_keeps_its_arguments() {
        let rule = SubdomainMatchingRule::new_for_test("HTTP", "**", 101);
        assert_eq!(rule.scheme(), "HTTP");
        assert_eq!(rule.optional_host(), "**");
        assert_eq!(rule.optional_port(), 101);
    }

    #[test]
    fn match_all_sorts_before_subdomain_rules() {
        let mut rules: [Box<dyn OriginMatcherRule>; 2] = [
            rule("https", "example.com", 443),
            Box::new(MatchAllOriginsRule::new()) as Box<dyn OriginMatcherRule>,
        ];
        rules.sort();
        assert_eq!(rules[0].rule_type(), OriginMatcherRuleType::Any);
        assert_eq!(rules[1].rule_type(), OriginMatcherRuleType::Subdomain);
    }

    #[test]
    fn rules_compare_by_scheme_host_and_port() {
        let a = rule("http", "a.com", 80);
        let b = rule("http", "a.com", 81);
        let c = rule("https", "a.com", 80);
        let d = rule("http", "b.com", 80);
        assert!(*a < *b);
        assert!(*a < *c);
        assert!(*a < *d);
        assert!(*a == *rule("http", "a.com", 80));
        assert!(*a != *b);
        assert!(*a.clone_rule() == *a);
    }

    #[test]
    fn match_all_equals_itself_only() {
        let all: Box<dyn OriginMatcherRule> = Box::new(MatchAllOriginsRule::new());
        assert!(*all == *MatchAllOriginsRule::new().clone_rule());
        assert!(*all < *rule("http", "a.com", -1));
    }

    #[test]
    fn subdomain_rule_matches_scheme_host_and_port() {
        let rule = SubdomainMatchingRule::new("https", "*.example.com", 443);
        let matches = |spec: &str| rule.evaluate(&url_parse_s1::gurl(spec));
        assert_eq!(
            matches("https://a.example.com/"),
            SchemeHostPortMatcherResult::Include
        );
        // The default port of https is 443.
        assert_eq!(
            matches("https://a.example.com:443/"),
            SchemeHostPortMatcherResult::Include
        );
        assert_eq!(
            matches("https://a.example.com:8443/"),
            SchemeHostPortMatcherResult::NoMatch
        );
        assert_eq!(
            matches("http://a.example.com/"),
            SchemeHostPortMatcherResult::NoMatch
        );
        assert_eq!(
            matches("https://example.org/"),
            SchemeHostPortMatcherResult::NoMatch
        );
    }

    #[test]
    fn rule_without_port_matches_any_port() {
        let rule = SubdomainMatchingRule::new("file", "", -1);
        assert_eq!(
            rule.evaluate(&url_parse_s1::gurl("file:///tmp/a")),
            SchemeHostPortMatcherResult::Include
        );
        assert_eq!(
            rule.evaluate(&url_parse_s1::gurl("https://a.com/")),
            SchemeHostPortMatcherResult::NoMatch
        );
    }

    #[test]
    fn match_all_includes_every_url() {
        assert_eq!(
            MatchAllOriginsRule::new().evaluate(&url_parse_s1::gurl("https://a.com/")),
            SchemeHostPortMatcherResult::Include
        );
    }
}
