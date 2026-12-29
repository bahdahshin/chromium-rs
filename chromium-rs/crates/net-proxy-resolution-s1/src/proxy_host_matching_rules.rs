// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_host_matching_rules.h` and
//! `proxy_host_matching_rules.cc`.
//!
//! The C++ copy constructor and copy assignment re-parse the rules. The rule
//! parser for general rules is in no slice, so the caller supplies it, and
//! [`ProxyHostMatchingRules::copy_from`] takes its place of the copy.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use chromium_base::feature::Feature;
use chromium_base::strings::trim_ascii_whitespace;
use net_base_s4::scheme_host_port_matcher::{
    SchemeHostPortMatcher, PARSE_RULE_LIST_DELIMITER_LIST,
};
use net_base_s4::scheme_host_port_matcher_result::SchemeHostPortMatcherResult;
use net_base_s4::scheme_host_port_matcher_rule::SchemeHostPortMatcherRule;
use url_s2::gurl::GURL;

/// `kBypassProxyForUnspecifiedIpAddresses`, enabled by default.
const BYPASS_PROXY_FOR_UNSPECIFIED_IP_ADDRESSES: Feature = Feature {
    name: "BypassProxyForUnspecifiedIpAddresses",
    enabled_by_default: true,
};

/// The `<local>` rule bypasses any hostname that has no dots (and is not an IP
/// literal). The name is misleading, as it has nothing to do with loopback. It
/// is the name that Windows uses.
const BYPASS_SIMPLE_HOSTNAMES: &str = "<local>";

/// `ProxyHostMatchingRules::kBypassListDelimeter`.
pub const BYPASS_LIST_DELIMITER: &str = ";";

/// `ProxyHostMatchingRules::kSubtractImplicitBypasses`: the rule string that
/// cancels out the implicit bypass rules, as WinInet's `<-loopback>`.
pub const SUBTRACT_IMPLICIT_BYPASSES: &str = "<-loopback>";

/// The parser for general rules: `SchemeHostPortMatcherRule::FromUntrimmedRawString`.
/// It gets the untrimmed text and returns `None` for text that is not a rule.
pub type RuleParser<'a> = &'a dyn Fn(&str) -> Option<Box<dyn SchemeHostPortMatcherRule>>;

/// `net::ProxyHostMatchingRules`: an ordered list of rules that says which URLs
/// bypass a proxy. Rules later in the list win over earlier ones.
#[derive(Default)]
pub struct ProxyHostMatchingRules {
    matcher: SchemeHostPortMatcher,
}

impl fmt::Display for ProxyHostMatchingRules {
    /// `ToString()`: the rules, each followed by `;`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.matcher)
    }
}

/// Matches the `<local>` rule.
struct BypassSimpleHostnamesRule;

impl SchemeHostPortMatcherRule for BypassSimpleHostnamesRule {
    fn evaluate(&self, url: &GURL) -> SchemeHostPortMatcherResult {
        let host = host_of(url);
        if !host.contains('.') && !is_ip_literal_host(&host) {
            SchemeHostPortMatcherResult::Include
        } else {
            SchemeHostPortMatcherResult::NoMatch
        }
    }

    fn to_string(&self) -> String {
        BYPASS_SIMPLE_HOSTNAMES.to_string()
    }
}

/// Matches the `<-loopback>` rule, which cancels out the implicit rules.
struct SubtractImplicitBypassesRule;

impl SchemeHostPortMatcherRule for SubtractImplicitBypassesRule {
    fn evaluate(&self, url: &GURL) -> SchemeHostPortMatcherResult {
        if ProxyHostMatchingRules::matches_implicit_rules(url) {
            SchemeHostPortMatcherResult::Exclude
        } else {
            SchemeHostPortMatcherResult::NoMatch
        }
    }

    fn to_string(&self) -> String {
        SUBTRACT_IMPLICIT_BYPASSES.to_string()
    }
}

/// `ParseRule`: the two special rules, and otherwise the caller's parser.
fn parse_rule(
    raw_untrimmed: &str,
    parse: RuleParser,
) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
    let raw = trim_ascii_whitespace(raw_untrimmed);

    // <local> and <-loopback> are special syntax used by WinInet's bypass list.
    // They are allowed on all platforms and read the same way.
    if raw.eq_ignore_ascii_case(BYPASS_SIMPLE_HOSTNAMES) {
        return Some(Box::new(BypassSimpleHostnamesRule));
    }
    if raw.eq_ignore_ascii_case(SUBTRACT_IMPLICIT_BYPASSES) {
        return Some(Box::new(SubtractImplicitBypassesRule));
    }

    parse(raw_untrimmed)
}

/// The host of `url`, as `GURL::host()` gives it: IPv6 literals keep brackets.
fn host_of(url: &GURL) -> String {
    String::from_utf8_lossy(url.host()).into_owned()
}

/// Parses a host without brackets as an IP literal. Like
/// `IPAddress::AssignFromIPLiteral`, only literals are accepted.
fn parse_ip_literal(host_no_brackets: &str) -> Option<IpAddr> {
    host_no_brackets.parse::<IpAddr>().ok()
}

/// True if the host is an IP literal, with or without brackets.
fn is_ip_literal_host(host: &str) -> bool {
    parse_ip_literal(
        host.strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .unwrap_or(host),
    )
    .is_some()
}

/// True if the IPv4 address is in 169.254.0.0/16, the IPv4-mapped IPv6 address
/// is in ::ffff:169.254.0.0/112, or the IPv6 address is in fe80::/10. This is
/// `IPAddress::IsLinkLocal`.
fn is_link_local(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.octets()[0] == 169 && v4.octets()[1] == 254,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(mapped) => mapped.octets()[0] == 169 && mapped.octets()[1] == 254,
            None => v6.segments()[0] & 0xffc0 == 0xfe80,
        },
    }
}

/// `IsLinkLocalIP`.
fn is_link_local_ip(url: &GURL) -> bool {
    // Quick fail if definitely not link-local, to avoid doing unnecessary work
    // in the common case.
    let host = host_of(url);
    if !(host.starts_with("169.254.") || host.starts_with('[')) {
        return false;
    }
    match parse_ip_literal(url_host_no_brackets(url).as_str()) {
        Some(ip) => is_link_local(&ip),
        None => false,
    }
}

/// `GURL::HostNoBracketsPiece()` as a string.
fn url_host_no_brackets(url: &GURL) -> String {
    String::from_utf8_lossy(url.host_no_brackets_piece()).into_owned()
}

/// `IsIPv4MappedLoopback`: an IPv6 literal in ::ffff:127.0.0.0/104.
///
/// `net::IsLocalhost()` does not return true for these addresses. For proxy
/// resolving they should bypass the PAC script, since the destination is
/// local.
fn is_ipv4_mapped_loopback(url: &GURL) -> bool {
    if !host_of(url).starts_with("[::ffff") {
        return false;
    }
    match parse_ip_literal(url_host_no_brackets(url).as_str()) {
        Some(IpAddr::V6(v6)) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.octets()[0] == 127,
            None => false,
        },
        _ => false,
    }
}

/// True if the IP is 0.0.0.0, ::, or ::ffff:0.0.0.0. This is `IsZero`, and
/// `ConvertIPv4MappedIPv6ToIPv4(...).IsZero()` for the mapped form.
fn is_zero_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.octets() == [0; 4],
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(mapped) => mapped.octets() == [0; 4],
            None => v6.octets() == [0; 16],
        },
    }
}

/// `IsUnspecifiedIP`: 0.0.0.0, [::], or [::ffff:0.0.0.0]. These route to
/// loopback on POSIX systems, so they bypass the proxy implicitly.
fn is_unspecified_ip(url: &GURL) -> bool {
    // Quick fail if definitely not an unspecified IP, to avoid doing
    // unnecessary work in the common case.
    let host = host_of(url);
    if !(host.starts_with("0.") || host.starts_with('[')) {
        return false;
    }
    match parse_ip_literal(url_host_no_brackets(url).as_str()) {
        Some(ip) => is_zero_ip(&ip),
        None => false,
    }
}

/// `net::IsLocalhost`: the host is a loopback IP literal, or `localhost`.
/// `localhost` is also matched with a trailing dot and as a `.localhost` name.
fn is_localhost(url: &GURL) -> bool {
    let host = url_host_no_brackets(url);
    match parse_ip_literal(&host) {
        Some(IpAddr::V4(v4)) => v4 == Ipv4Addr::LOCALHOST || v4.octets()[0] == 127,
        Some(IpAddr::V6(v6)) => v6 == Ipv6Addr::LOCALHOST,
        None => {
            let name = host.strip_suffix('.').unwrap_or(&host);
            let lower = name.to_ascii_lowercase();
            lower == "localhost" || lower.ends_with(".localhost")
        }
    }
}

impl ProxyHostMatchingRules {
    /// `ProxyHostMatchingRules()`: no rules.
    pub fn new() -> ProxyHostMatchingRules {
        ProxyHostMatchingRules::default()
    }

    /// The C++ copy constructor and copy assignment, which re-parse
    /// `rhs.to_string()`. `parse` is the general rule parser.
    pub fn copy_from(&mut self, rhs: &ProxyHostMatchingRules, parse: RuleParser) {
        self.parse_from_string(&rhs.to_string(), parse);
    }

    /// `rules()`: the current list of rules, in order.
    pub fn rules(&self) -> &[Box<dyn SchemeHostPortMatcherRule>] {
        self.matcher.rules()
    }

    /// `ReplaceRule`: replaces the rule at `index`.
    pub fn replace_rule(&mut self, index: usize, rule: Box<dyn SchemeHostPortMatcherRule>) {
        self.matcher.replace_rule(index, rule);
    }

    /// `Matches`: true if the rules say `url` should bypass the proxy. The
    /// implicit rules are used when no explicit rule matches. With `reverse`,
    /// the list is inverted, which is nearly the negation of the result except
    /// for implicit matches.
    pub fn matches(&self, url: &GURL, reverse: bool) -> bool {
        match self.matcher.evaluate(url) {
            SchemeHostPortMatcherResult::Include => return !reverse,
            SchemeHostPortMatcherResult::Exclude => return reverse,
            SchemeHostPortMatcherResult::NoMatch => {}
        }

        // If none of the explicit rules matched, fall back to the implicit rules.
        if Self::matches_implicit_rules(url) {
            return true;
        }

        reverse
    }

    /// `operator==`: true if both lists have the same serialized rules.
    pub fn equals(&self, other: &ProxyHostMatchingRules) -> bool {
        let (a, b) = (self.rules(), other.rules());
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_string() == y.to_string())
    }

    /// `ParseFromString`: replaces the rules with those in `raw`, a comma or
    /// semicolon separated list.
    pub fn parse_from_string(&mut self, raw: &str, parse: RuleParser) {
        self.clear();
        for entry in raw.split(|c| PARSE_RULE_LIST_DELIMITER_LIST.contains(c)) {
            if entry.is_empty() {
                continue;
            }
            self.add_rule_from_string(entry, parse);
        }
    }

    /// `PrependRuleToBypassSimpleHostnames`: adds the `<local>` rule first.
    pub fn prepend_rule_to_bypass_simple_hostnames(&mut self) {
        self.matcher
            .add_as_first_rule(Box::new(BypassSimpleHostnamesRule));
    }

    /// `AddRuleFromString`. Returns true if the rule was added.
    pub fn add_rule_from_string(&mut self, raw_untrimmed: &str, parse: RuleParser) -> bool {
        match parse_rule(raw_untrimmed, parse) {
            Some(rule) => {
                self.matcher.add_as_last_rule(rule);
                true
            }
            None => false,
        }
    }

    /// `AddRulesToSubtractImplicit`: appends `<-loopback>`.
    pub fn add_rules_to_subtract_implicit(&mut self) {
        self.matcher
            .add_as_last_rule(Box::new(SubtractImplicitBypassesRule));
    }

    /// `GetRulesToSubtractImplicit`: the serialized rules that cancel out the
    /// implicit rules, with the trailing delimiter.
    pub fn get_rules_to_subtract_implicit() -> String {
        let mut rules = ProxyHostMatchingRules::new();
        rules.add_rules_to_subtract_implicit();
        rules.to_string()
    }

    /// `Clear`: removes all the rules.
    pub fn clear(&mut self) {
        self.matcher.clear();
    }

    /// `MatchesImplicitRules`: true if `url` is localhost, a loopback
    /// IPv4-mapped address, a link-local IP, or an unspecified IP address.
    ///
    /// The unspecified IP rule depends on a feature that is enabled by default.
    /// This uses the default state, as there is no feature list here.
    pub fn matches_implicit_rules(url: &GURL) -> bool {
        is_localhost(url)
            || is_ipv4_mapped_loopback(url)
            || is_link_local_ip(url)
            || (is_unspecified_ip(url)
                && BYPASS_PROXY_FOR_UNSPECIFIED_IP_ADDRESSES.enabled_by_default)
    }
}

impl PartialEq for ProxyHostMatchingRules {
    /// `operator==`.
    fn eq(&self, other: &Self) -> bool {
        self.equals(other)
    }
}

impl fmt::Debug for ProxyHostMatchingRules {
    /// Shows the serialized rules.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ProxyHostMatchingRules({self})")
    }
}
