// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/scheme_host_port_matcher_rule.h` and
//! `net/base/scheme_host_port_matcher_rule.cc`.
//!
//! The header declares the rule interface, [`SchemeHostPortMatcherRule`], and
//! four rule classes. The four classes are the hostname pattern rule
//! ([`SchemeHostPortMatcherHostnamePatternRule`]), the IP host rule
//! ([`SchemeHostPortMatcherIPHostRule`]) and the IP block rule
//! ([`SchemeHostPortMatcherIPBlockRule`]). The parser of a rule from text is
//! [`from_untrimmed_raw_string`], the C++ static
//! `SchemeHostPortMatcherRule::FromUntrimmedRawString`.
//!
//! The C++ `base::MatchPattern`, `base::ToLowerASCII`,
//! `base::TrimWhitespaceASCII` and `ParseInt32` are not in a crate yet, so the
//! small versions that these functions need are written here.
//!
//! The C++ `GURL::EffectiveIntPort` and `GURL::HostIsIPAddress` need the URL
//! functions as a parameter. Here they are computed from the canonical URL, as
//! the C++ does, using the default port function and the host bytes; see the
//! functions below.

use chromium_base::feature::FeatureList;
use net_base_s1::ip_address::{ip_address_matches_prefix, parse_cidr_block, IPAddress};
use net_base_s2::host_port_pair::{parse_host_and_port, UrlAuthority};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s3::features::IP_BLOCK_RULE_SCHEME_FIXES;
use url_s2::gurl::GURL;
use url_s3::url_canon_stdurl::default_port_for_scheme;

use crate::scheme_host_port_matcher_result::SchemeHostPortMatcherResult;

/// `SchemeHostPortMatcherRule`: one rule of a matcher.
pub trait SchemeHostPortMatcherRule {
    /// Evaluates the rule against `url`.
    fn evaluate(&self, url: &GURL) -> SchemeHostPortMatcherResult;

    /// Returns a string representation of this rule. For rules created by
    /// parsing, passing the string to [`from_untrimmed_raw_string`] creates an
    /// equivalent rule.
    fn to_string(&self) -> String;

    /// Whether this is a hostname pattern rule. The C++ default is `false`.
    fn is_hostname_pattern_rule(&self) -> bool {
        false
    }
}

/// Parses one rule from `raw_untrimmed`, as the C++
/// `SchemeHostPortMatcherRule::FromUntrimmedRawString` does. Returns `None` if
/// the text is not a rule.
///
/// `feature_list` gives `IPBlockRuleSchemeFixes`, which the IP block rules read
/// when they are made. `authority` splits `host[:port]`, as
/// `net::ParseHostAndPort` needs.
pub fn from_untrimmed_raw_string(
    feature_list: &FeatureList,
    authority: &dyn UrlAuthority,
    raw_untrimmed: &str,
) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
    let mut raw = trim_whitespace_ascii(raw_untrimmed);

    // Extract any scheme restriction.
    let mut scheme = String::new();
    if let Some(scheme_pos) = raw.find("://") {
        scheme = raw[..scheme_pos].to_string();
        raw = &raw[scheme_pos + 3..];
        if scheme.is_empty() {
            return None;
        }
    }
    if raw.is_empty() {
        return None;
    }

    // If there is a forward slash in the input, it is probably a CIDR style
    // mask.
    if raw.contains('/') {
        let mut ip_prefix = IPAddress::default();
        let mut prefix_length_in_bits = 0usize;
        if !parse_cidr_block(raw, &mut ip_prefix, &mut prefix_length_in_bits) {
            return None;
        }
        return Some(Box::new(SchemeHostPortMatcherIPBlockRule::new(
            feature_list,
            &scheme,
            ip_prefix,
            prefix_length_in_bits,
        )));
    }

    // Check if there is an <ip-address>[:port] input. The IP literal may not be
    // in a canonical form, so it is parsed as it is.
    if let Some((host, port)) = parse_host_and_port(raw, authority) {
        let mut ip_address = IPAddress::default();
        if ip_address.assign_from_ip_literal(&host) {
            // Instead of -1, 0 is invalid for IPEndPoint.
            let adjusted_port = if port == -1 { 0 } else { port };
            if let Ok(adjusted_port) = u16::try_from(adjusted_port) {
                let ip_end_point = IPEndPoint::new(ip_address, adjusted_port, None);
                return Some(Box::new(SchemeHostPortMatcherIPHostRule::new(
                    &scheme,
                    &ip_end_point,
                )));
            }
        }
    }

    // Otherwise assume there is a <hostname-pattern>[:port].
    let mut port = -1;
    if let Some(pos_colon) = raw.rfind(':') {
        let parsed_port = parse_int32_non_negative(&raw[pos_colon + 1..])?;
        if parsed_port > 0xFFFF {
            return None; // Port was invalid.
        }
        port = parsed_port;
        raw = &raw[..pos_colon];
    }

    // Special-case hostnames that begin with a period. For example, ".google.com"
    // is remapped to "*.google.com".
    let hostname_pattern = if raw.starts_with('.') {
        format!("*{raw}")
    } else {
        raw.to_string()
    };
    Some(Box::new(SchemeHostPortMatcherHostnamePatternRule::new(
        &scheme,
        &hostname_pattern,
        port,
    )))
}

/// A rule for a hostname pattern, with an optional scheme and port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemeHostPortMatcherHostnamePatternRule {
    optional_scheme: String,
    hostname_pattern: String,
    /// The port, or -1 when the rule has none.
    optional_port: i32,
}

impl SchemeHostPortMatcherHostnamePatternRule {
    /// Makes a rule. The scheme and the pattern are lower-cased. The pattern
    /// must not be an IP address; the C++ `DCHECK` of that is left out.
    pub fn new(optional_scheme: &str, hostname_pattern: &str, optional_port: i32) -> Self {
        Self {
            optional_scheme: to_lower_ascii(optional_scheme),
            hostname_pattern: to_lower_ascii(hostname_pattern),
            optional_port,
        }
    }

    /// Returns a rule that matches the hostname and its subdomains: the same
    /// rule, with a `*` in front of the pattern if it has none.
    pub fn generate_suffix_matching_rule(&self) -> Self {
        let pattern = if self.hostname_pattern.starts_with('*') {
            self.hostname_pattern.clone()
        } else {
            format!("*{}", self.hostname_pattern)
        };
        Self::new(&self.optional_scheme, &pattern, self.optional_port)
    }
}

impl SchemeHostPortMatcherRule for SchemeHostPortMatcherHostnamePatternRule {
    fn evaluate(&self, url: &GURL) -> SchemeHostPortMatcherResult {
        if self.optional_port != -1 && effective_int_port(url) != self.optional_port {
            // Did not match the port expectation.
            return SchemeHostPortMatcherResult::NoMatch;
        }
        if !self.optional_scheme.is_empty() && url.get_scheme() != self.optional_scheme.as_bytes() {
            // Did not match the scheme expectation.
            return SchemeHostPortMatcherResult::NoMatch;
        }
        // The host is lower-cased in the pattern, and GURL uses capital letters
        // for percent-escaped characters, so the match is case-sensitive.
        if match_pattern(&url.get_host(), self.hostname_pattern.as_bytes()) {
            SchemeHostPortMatcherResult::Include
        } else {
            SchemeHostPortMatcherResult::NoMatch
        }
    }

    fn to_string(&self) -> String {
        let mut text = String::new();
        if !self.optional_scheme.is_empty() {
            text.push_str(&self.optional_scheme);
            text.push_str("://");
        }
        text.push_str(&self.hostname_pattern);
        if self.optional_port != -1 {
            text.push_str(&format!(":{}", self.optional_port));
        }
        text
    }

    fn is_hostname_pattern_rule(&self) -> bool {
        true
    }
}

/// A rule for one IP address, with an optional scheme and port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemeHostPortMatcherIPHostRule {
    optional_scheme: String,
    /// The address as a host, in brackets if it is IPv6.
    ip_host: String,
    /// The port, or 0 when the rule has none.
    optional_port: i32,
}

impl SchemeHostPortMatcherIPHostRule {
    /// Makes a rule for `ip_end_point`. The scheme is lower-cased.
    pub fn new(optional_scheme: &str, ip_end_point: &IPEndPoint) -> Self {
        Self {
            optional_scheme: to_lower_ascii(optional_scheme),
            ip_host: add_brackets_if_ipv6(ip_end_point.address()),
            optional_port: i32::from(ip_end_point.port()),
        }
    }
}

impl SchemeHostPortMatcherRule for SchemeHostPortMatcherIPHostRule {
    fn evaluate(&self, url: &GURL) -> SchemeHostPortMatcherResult {
        if self.optional_port != 0 && effective_int_port(url) != self.optional_port {
            // Did not match the port expectation.
            return SchemeHostPortMatcherResult::NoMatch;
        }
        if !self.optional_scheme.is_empty() && url.get_scheme() != self.optional_scheme.as_bytes() {
            // Did not match the scheme expectation.
            return SchemeHostPortMatcherResult::NoMatch;
        }
        if match_pattern(&url.get_host(), self.ip_host.as_bytes()) {
            SchemeHostPortMatcherResult::Include
        } else {
            SchemeHostPortMatcherResult::NoMatch
        }
    }

    fn to_string(&self) -> String {
        let mut text = String::new();
        if !self.optional_scheme.is_empty() {
            text.push_str(&self.optional_scheme);
            text.push_str("://");
        }
        text.push_str(&self.ip_host);
        if self.optional_port != 0 {
            text.push_str(&format!(":{}", self.optional_port));
        }
        text
    }
}

/// A rule for a block of addresses, given by a prefix and its length in bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemeHostPortMatcherIPBlockRule {
    optional_scheme: String,
    ip_prefix: IPAddress,
    prefix_length_in_bits: usize,
    /// Whether `IPBlockRuleSchemeFixes` was enabled when the rule was made. The
    /// C++ rule reads the feature again in `ToString()`; the port keeps the value
    /// from the time the rule was made, since a rule has no feature list.
    scheme_fixes_enabled: bool,
}

impl SchemeHostPortMatcherIPBlockRule {
    /// Makes a rule. With `IPBlockRuleSchemeFixes` the scheme is lower-cased;
    /// without it the scheme is kept as it is.
    pub fn new(
        feature_list: &FeatureList,
        optional_scheme: &str,
        ip_prefix: IPAddress,
        prefix_length_in_bits: usize,
    ) -> Self {
        let scheme_fixes_enabled = feature_list.is_enabled(&IP_BLOCK_RULE_SCHEME_FIXES);
        let optional_scheme = if scheme_fixes_enabled {
            to_lower_ascii(optional_scheme)
        } else {
            optional_scheme.to_string()
        };
        Self {
            optional_scheme,
            ip_prefix,
            prefix_length_in_bits,
            scheme_fixes_enabled,
        }
    }
}

impl SchemeHostPortMatcherRule for SchemeHostPortMatcherIPBlockRule {
    fn evaluate(&self, url: &GURL) -> SchemeHostPortMatcherResult {
        if !host_is_ip_address(&url.get_host()) {
            return SchemeHostPortMatcherResult::NoMatch;
        }
        if !self.optional_scheme.is_empty() && url.get_scheme() != self.optional_scheme.as_bytes() {
            // Did not match the scheme expectation.
            return SchemeHostPortMatcherResult::NoMatch;
        }

        // Parse the input IP literal to a number.
        let Ok(host) = std::str::from_utf8(url.host_no_brackets_piece()) else {
            return SchemeHostPortMatcherResult::NoMatch;
        };
        let mut ip_address = IPAddress::default();
        if !ip_address.assign_from_ip_literal(host) {
            return SchemeHostPortMatcherResult::NoMatch;
        }

        // Test whether it has the expected prefix.
        if ip_address_matches_prefix(&ip_address, &self.ip_prefix, self.prefix_length_in_bits) {
            SchemeHostPortMatcherResult::Include
        } else {
            SchemeHostPortMatcherResult::NoMatch
        }
    }

    fn to_string(&self) -> String {
        // IPv6 prefixes are intentionally not bracketed, since
        // `from_untrimmed_raw_string` does not accept bracketed CIDR blocks.
        let mut text = String::new();
        if !self.optional_scheme.is_empty() && self.scheme_fixes_enabled {
            text.push_str(&self.optional_scheme);
            text.push_str("://");
        }
        text.push_str(&self.ip_prefix.to_string());
        text.push('/');
        text.push_str(&self.prefix_length_in_bits.to_string());
        text
    }
}

/// `AddBracketsIfIPv6`: the address, in brackets if it is IPv6.
fn add_brackets_if_ipv6(ip_address: &IPAddress) -> String {
    let ip_host = ip_address.to_string();
    if ip_address.is_ipv6() {
        format!("[{ip_host}]")
    } else {
        ip_host
    }
}

/// `GURL::EffectiveIntPort`: the explicit port, or the default port of a
/// standard scheme. `-1` when there is neither.
fn effective_int_port(url: &GURL) -> i32 {
    let int_port = url.int_port();
    // `PORT_UNSPECIFIED` is -1.
    if int_port == -1 && url.is_standard() {
        return default_port_for_scheme(url.scheme());
    }
    int_port
}

/// `HostIsIPAddress` for the host of a canonical URL. A canonical IPv6 host is
/// in brackets, and a canonical IPv4 host is a dotted decimal address.
fn host_is_ip_address(host: &[u8]) -> bool {
    if host.first() == Some(&b'[') {
        return true;
    }
    std::str::from_utf8(host).is_ok_and(|text| {
        let mut ip_address = IPAddress::default();
        ip_address.assign_from_ip_literal(text)
    })
}

/// `base::TrimWhitespaceASCII` with `TRIM_ALL`: removes the ASCII whitespace at
/// both ends.
fn trim_whitespace_ascii(text: &str) -> &str {
    text.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r'))
}

/// `base::ToLowerASCII`.
fn to_lower_ascii(text: &str) -> String {
    text.to_ascii_lowercase()
}

/// `ParseInt32` with `ParseIntFormat::NON_NEGATIVE`: `1*DIGIT`, with no sign.
/// Overflow fails.
fn parse_int32_non_negative(text: &str) -> Option<i32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<i32>().ok()
}

/// `base::MatchPattern`: whether `text` matches `pattern`, where `*` matches any
/// sequence of bytes and `?` matches one byte. The match is case-sensitive.
fn match_pattern(text: &[u8], pattern: &[u8]) -> bool {
    let (mut t, mut p) = (0usize, 0usize);
    // The last `*` seen, and the text position that it has consumed up to.
    let mut star: Option<usize> = None;
    let mut star_text = 0usize;
    while let Some(&byte) = text.get(t) {
        match pattern.get(p) {
            Some(b'*') => {
                star = Some(p);
                star_text = t;
                p += 1;
            }
            Some(&c) if c == b'?' || c == byte => {
                t += 1;
                p += 1;
            }
            _ => match star {
                Some(star_pos) => {
                    // Let the last `*` consume one more byte, and try again.
                    p = star_pos + 1;
                    star_text += 1;
                    t = star_text;
                }
                None => return false,
            },
        }
    }
    pattern.get(p..).unwrap_or(&[]).iter().all(|&c| c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_pattern_handles_wildcards() {
        assert!(match_pattern(b"", b""));
        assert!(match_pattern(b"", b"*"));
        assert!(!match_pattern(b"", b"?"));
        assert!(match_pattern(b"a.example.com", b"*.example.com"));
        assert!(match_pattern(b"example.com", b"*example.com"));
        assert!(match_pattern(b"abc", b"a?c"));
        assert!(!match_pattern(b"ac", b"a?c"));
        assert!(!match_pattern(b"ABC", b"abc"));
        assert!(match_pattern(b"xaybz", b"*a*b*"));
        assert!(!match_pattern(b"xaybz", b"*a*c*"));
    }

    #[test]
    fn parse_int32_non_negative_takes_only_digits() {
        assert_eq!(parse_int32_non_negative("0080"), Some(80));
        assert_eq!(parse_int32_non_negative(""), None);
        assert_eq!(parse_int32_non_negative("+80"), None);
        assert_eq!(parse_int32_non_negative("-1"), None);
        assert_eq!(parse_int32_non_negative("99999999999"), None);
    }

    #[test]
    fn trim_whitespace_ascii_trims_both_ends() {
        assert_eq!(trim_whitespace_ascii(" \t a b\r\n"), "a b");
        assert_eq!(trim_whitespace_ascii("\u{0B}\u{0C}x"), "x");
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use net_base_s2::host_port_pair::{Authority, UrlAuthority};
    use url_4::component::Component;
    use url_parse_s1::url_parse::{parse_authority, ParserMode};

    /// The authority parser of the URL parser, over the whole input.
    pub(crate) struct TestAuthority;

    impl UrlAuthority for TestAuthority {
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
}

#[cfg(test)]
mod rule_tests {
    use chromium_base::feature::FeatureList;
    use net_base_s1::ip_address::IPAddress;
    use net_base_s3::features::IP_BLOCK_RULE_SCHEME_FIXES;
    use url_parse_s1::gurl;

    use super::test_support::TestAuthority;
    use super::*;
    use SchemeHostPortMatcherResult::{Include, NoMatch};

    /// The rule that `raw` parses to, with `IPBlockRuleSchemeFixes` disabled.
    fn rule(raw: &str) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
        rule_with(&FeatureList::default(), raw)
    }

    fn rule_with(features: &FeatureList, raw: &str) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
        from_untrimmed_raw_string(features, &TestAuthority, raw)
    }

    fn scheme_fixes() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&IP_BLOCK_RULE_SCHEME_FIXES, true);
        features
    }

    fn scheme_fixes_disabled() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&IP_BLOCK_RULE_SCHEME_FIXES, false);
        features
    }

    /// The result of evaluating `rule` on `url`.
    fn eval(rule: &dyn SchemeHostPortMatcherRule, url: &str) -> SchemeHostPortMatcherResult {
        rule.evaluate(&gurl(url))
    }

    /// The rule for `raw`, which must parse.
    fn parsed(raw: &str) -> Box<dyn SchemeHostPortMatcherRule> {
        rule(raw).unwrap_or_else(|| panic!("{raw} does not parse"))
    }

    #[test]
    fn hostname_pattern_host_only_rule() {
        let rule = parsed("wWw.gOogle.com");
        assert_eq!(rule.to_string(), "www.google.com");
        // Non-hostname components do not matter.
        assert_eq!(eval(&*rule, "http://www.google.com"), Include);
        assert_eq!(eval(&*rule, "https://www.google.com:81"), Include);
        assert_eq!(eval(&*rule, "ftp://www.google.com:99"), Include);
        assert_eq!(eval(&*rule, "http://www.google.com/x/y?q#h"), Include);
        // The hostname must match.
        assert_eq!(eval(&*rule, "http://foo.www.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://xxx.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://google.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://www.google.com.baz.org"), NoMatch);
    }

    #[test]
    fn hostname_pattern_basic_domain() {
        let rule = parsed(".gOOgle.com");
        assert_eq!(rule.to_string(), "*.google.com");
        // Non-hostname components do not matter.
        assert_eq!(eval(&*rule, "http://www.google.com"), Include);
        assert_eq!(eval(&*rule, "https://a.google.com:81"), Include);
        assert_eq!(eval(&*rule, "ftp://www.google.com:99"), Include);
        assert_eq!(eval(&*rule, "http://foo.google.com/x/y?q"), Include);
        assert_eq!(eval(&*rule, "http://foo:bar@baz.google.com#x"), Include);
        // The hostname must be a strict "ends with" match.
        assert_eq!(eval(&*rule, "http://google.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://www.google.com.baz.org"), NoMatch);
    }

    #[test]
    fn hostname_pattern_basic_domain_with_port() {
        let rule = parsed("*.GOOGLE.com:80");
        assert_eq!(rule.to_string(), "*.google.com:80");
        // Non-hostname components do not matter.
        assert_eq!(eval(&*rule, "http://www.google.com"), Include);
        assert_eq!(eval(&*rule, "https://a.google.com:80?x"), Include);
        assert_eq!(eval(&*rule, "https://a.google.com:80/x/y?q#f"), Include);
        assert_eq!(eval(&*rule, "ftp://www.google.com:80"), Include);
        // The hostname must be a strict "ends with" match.
        assert_eq!(eval(&*rule, "http://google.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://www.google.com.baz.org"), NoMatch);
        // The port must match.
        assert_eq!(eval(&*rule, "http://www.google.com:90"), NoMatch);
        assert_eq!(eval(&*rule, "https://www.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "https://ftp.google.com"), NoMatch);
    }

    #[test]
    fn hostname_pattern_match_all() {
        let rule = parsed("*");
        assert_eq!(rule.to_string(), "*");
        assert_eq!(eval(&*rule, "http://www.google.com"), Include);
        assert_eq!(eval(&*rule, "ftp://www.foobar.com:99"), Include);
        assert_eq!(eval(&*rule, "https://a.google.com:80/?x"), Include);
    }

    #[test]
    fn hostname_pattern_http_scheme() {
        let rule = parsed("http://www.google.com");
        assert_eq!(rule.to_string(), "http://www.google.com");
        assert_eq!(eval(&*rule, "http://www.google.com"), Include);
        assert_eq!(eval(&*rule, "http://www.google.com/foo"), Include);
        assert_eq!(eval(&*rule, "http://www.google.com:99"), Include);
        assert_eq!(eval(&*rule, "http://foo.www.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "https://www.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "ftp://www.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://www.google.com.org"), NoMatch);
    }

    #[test]
    fn hostname_pattern_http_only_with_wildcard() {
        let rule = parsed("http://*www.GOOGLE.com");
        assert_eq!(rule.to_string(), "http://*www.google.com");
        assert_eq!(eval(&*rule, "http://www.google.com/foo"), Include);
        assert_eq!(eval(&*rule, "http://www.google.com:99"), Include);
        assert_eq!(eval(&*rule, "http://foo.www.google.com"), Include);
        assert_eq!(eval(&*rule, "https://www.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "ftp://www.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://www.google.com.org"), NoMatch);
    }

    #[test]
    fn hostname_pattern_punycode_hostname() {
        // The C++ test uses the Unicode host "www.谷歌.cn", which needs IDNA, and
        // no IDNA is set up here. The rule is checked against the punycode host.
        let rule = parsed("*.xn--flw351e.cn");
        assert_eq!(rule.to_string(), "*.xn--flw351e.cn");
        assert_eq!(eval(&*rule, "http://www.xn--flw351e.cn"), Include);
    }

    #[test]
    fn suffix_matching() {
        // foo1.com: the suffix matching rule matches www.foo1.com, but the original
        // rule does not.
        let rule1 = SchemeHostPortMatcherHostnamePatternRule::new("", "foo1.com", -1);
        let suffix_matching_rule = rule1.generate_suffix_matching_rule();
        assert_eq!(rule1.to_string(), "foo1.com");
        assert_eq!(suffix_matching_rule.to_string(), "*foo1.com");
        assert_eq!(eval(&rule1, "http://www.foo1.com"), NoMatch);
        assert_eq!(eval(&suffix_matching_rule, "http://www.foo1.com"), Include);

        // .foo2.com: the suffix matching rule matches www.foo2.com, but the original
        // rule does not.
        let rule2 = SchemeHostPortMatcherHostnamePatternRule::new("", ".foo2.com", -1);
        let suffix_matching_rule = rule2.generate_suffix_matching_rule();
        assert_eq!(rule2.to_string(), ".foo2.com");
        assert_eq!(suffix_matching_rule.to_string(), "*.foo2.com");
        assert_eq!(eval(&rule2, "http://www.foo2.com"), NoMatch);
        assert_eq!(eval(&suffix_matching_rule, "http://www.foo2.com"), Include);

        // *foobar.com:80 is already a suffix matching rule.
        let rule3 = SchemeHostPortMatcherHostnamePatternRule::new("", "*foobar.com", 80);
        let suffix_matching_rule = rule3.generate_suffix_matching_rule();
        assert_eq!(rule3.to_string(), "*foobar.com:80");
        assert_eq!(suffix_matching_rule.to_string(), "*foobar.com:80");
        assert_eq!(eval(&rule3, "http://www.foobar.com:80"), Include);
        assert_eq!(
            eval(&suffix_matching_rule, "http://www.foobar.com:80"),
            Include
        );

        // *.foo is already a suffix matching rule.
        let rule4 = SchemeHostPortMatcherHostnamePatternRule::new("", "*.foo", -1);
        let suffix_matching_rule = rule4.generate_suffix_matching_rule();
        assert_eq!(rule4.to_string(), "*.foo");
        assert_eq!(suffix_matching_rule.to_string(), "*.foo");
        assert_eq!(eval(&rule4, "http://www.foo"), Include);
        assert_eq!(eval(&suffix_matching_rule, "http://www.foo"), Include);

        // http://baz: suffix matching works for the host part only.
        let rule5 = SchemeHostPortMatcherHostnamePatternRule::new("http", "baz", -1);
        let suffix_matching_rule = rule5.generate_suffix_matching_rule();
        assert_eq!(rule5.to_string(), "http://baz");
        assert_eq!(suffix_matching_rule.to_string(), "http://*baz");
        assert_eq!(eval(&rule5, "http://foobaz"), NoMatch);
        assert_eq!(eval(&suffix_matching_rule, "http://foobaz"), Include);
    }

    #[test]
    fn ip_host_ipv4() {
        let rule = parsed("192.168.1.1");
        assert_eq!(rule.to_string(), "192.168.1.1");
        assert_eq!(eval(&*rule, "http://192.168.1.1"), Include);
        assert_eq!(eval(&*rule, "http://192.168.1.1:90"), Include);
        assert_eq!(eval(&*rule, "http://192.168.1.1:90/x/y?q"), Include);
        assert_eq!(eval(&*rule, "http://192.168.1.1:90/x/y?q#h"), Include);
        assert_eq!(eval(&*rule, "http://www.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://sup.192.168.1.1"), NoMatch);
    }

    #[test]
    fn ip_host_ipv4_with_port() {
        let rule = parsed("192.168.1.1:33");
        assert_eq!(rule.to_string(), "192.168.1.1:33");
        assert_eq!(eval(&*rule, "http://192.168.1.1:33"), Include);
        assert_eq!(eval(&*rule, "http://192.168.1.1:33/x/y?q#h"), Include);
        assert_eq!(eval(&*rule, "http://192.168.1.1"), NoMatch);
        assert_eq!(eval(&*rule, "http://192.168.1.1:90"), NoMatch);
        assert_eq!(eval(&*rule, "http://www.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://sup.192.168.1.1"), NoMatch);
    }

    #[test]
    fn ip_host_ipv4_with_scheme() {
        let rule = parsed("http://192.168.1.1");
        assert_eq!(rule.to_string(), "http://192.168.1.1");
        assert_eq!(eval(&*rule, "http://192.168.1.1"), Include);
        assert_eq!(eval(&*rule, "http://192.168.1.1:90"), Include);
        assert_eq!(eval(&*rule, "http://192.168.1.1:90/x/y?q#h"), Include);
        assert_eq!(eval(&*rule, "ftp://192.168.1.1"), NoMatch);
        assert_eq!(eval(&*rule, "https://192.168.1.1"), NoMatch);
    }

    #[test]
    fn ip_host_ipv6() {
        let rule = parsed("[3ffe:2a00:100:7031:0:0::1]");
        // The IPv6 address is canonicalized.
        assert_eq!(rule.to_string(), "[3ffe:2a00:100:7031::1]");
        assert_eq!(eval(&*rule, "http://[3ffe:2a00:100:7031::1]"), Include);
        assert_eq!(eval(&*rule, "http://[3ffe:2a00:100:7031::1]:33"), Include);
        assert_eq!(
            eval(&*rule, "http://[3ffe:2a00:100:7031::1]:33/x/y?q#h"),
            Include
        );
        assert_eq!(eval(&*rule, "http://192.168.1.1"), NoMatch);
        assert_eq!(eval(&*rule, "http://192.168.1.1:90"), NoMatch);
        assert_eq!(eval(&*rule, "http://www.google.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://sup.192.168.1.1"), NoMatch);
    }

    #[test]
    fn ip_host_ipv6_with_port() {
        let rule = parsed("[3ffe:2a00:100:7031:0:0::1]:33");
        // The IPv6 address is canonicalized.
        assert_eq!(rule.to_string(), "[3ffe:2a00:100:7031::1]:33");
        assert_eq!(eval(&*rule, "http://[3ffe:2a00:100:7031::1]:33"), Include);
        assert_eq!(
            eval(&*rule, "http://[3ffe:2a00:100:7031::1]:33/x/y?q#h"),
            Include
        );
        assert_eq!(eval(&*rule, "http://[3ffe:2a00:100:7031::1]"), NoMatch);
        assert_eq!(eval(&*rule, "http://192.168.1.1"), NoMatch);
        assert_eq!(eval(&*rule, "http://192.168.1.1:90"), NoMatch);
        assert_eq!(eval(&*rule, "http://www.google.com"), NoMatch);
    }

    #[test]
    fn ip_host_ipv6_with_scheme() {
        let rule = parsed("https://[3ffe:2a00:100:7031:0:0::1]");
        // The IPv6 address is canonicalized.
        assert_eq!(rule.to_string(), "https://[3ffe:2a00:100:7031::1]");
        assert_eq!(eval(&*rule, "https://[3ffe:2a00:100:7031::1]"), Include);
        assert_eq!(eval(&*rule, "https://[3ffe:2a00:100:7031::1]:33"), Include);
        assert_eq!(
            eval(&*rule, "https://[3ffe:2a00:100:7031::1]:33/x/y?q#h"),
            Include
        );
        assert_eq!(eval(&*rule, "http://[3ffe:2a00:100:7031::1]"), NoMatch);
        assert_eq!(eval(&*rule, "ftp://[3ffe:2a00:100:7031::1]"), NoMatch);
    }

    #[test]
    fn ip_block_ipv4() {
        let rule = parsed("192.168.1.1/16");
        assert_eq!(rule.to_string(), "192.168.1.1/16");
        assert_eq!(eval(&*rule, "http://192.168.1.1"), Include);
        assert_eq!(eval(&*rule, "http://192.168.4.4"), Include);
        assert_eq!(eval(&*rule, "http://192.168.0.0:81"), Include);
        // An IPv4 mapped IPv6 literal matches an IPv4 CIDR rule.
        assert_eq!(eval(&*rule, "http://[::ffff:192.168.11.11]"), Include);
        assert_eq!(eval(&*rule, "http://foobar.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://192.169.1.1"), NoMatch);
        assert_eq!(eval(&*rule, "http://xxx.192.168.1.1"), NoMatch);
        assert_eq!(eval(&*rule, "http://192.168.1.1.xx"), NoMatch);
    }

    #[test]
    fn ip_block_ipv6() {
        let rule = parsed("a:b:c:d::/48");
        assert_eq!(rule.to_string(), "a:b:c:d::/48");
        assert_eq!(eval(&*rule, "http://[A:b:C:9::]"), Include);
        assert_eq!(eval(&*rule, "http://foobar.com"), NoMatch);
        assert_eq!(eval(&*rule, "http://192.168.1.1"), NoMatch);

        // An IPv4 literal matches an IPv4 mapped IPv6 CIDR rule. This is the IPv4
        // mapped equivalent of 192.168.1.1/16.
        let rule = IPAddress::new(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 192, 168, 1, 1]);
        let rule = SchemeHostPortMatcherIPBlockRule::new(&FeatureList::default(), "", rule, 112);
        assert_eq!(rule.to_string(), "::ffff:c0a8:101/112");
        assert_eq!(eval(&rule, "http://[::ffff:192.168.1.3]"), Include);
        assert_eq!(eval(&rule, "http://192.168.11.11"), Include);
        assert_eq!(eval(&rule, "http://10.10.1.1"), NoMatch);

        // An IP range that is close to IPv4 mapped, but not quite. It must not
        // match the IPv4 mapped addresses.
        let rule = IPAddress::new(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xfe, 192, 168, 1, 1]);
        let rule = SchemeHostPortMatcherIPBlockRule::new(&FeatureList::default(), "", rule, 112);
        assert_eq!(eval(&rule, "http://[::fffe:192.168.1.3]"), Include);
        assert_eq!(eval(&rule, "http://[::ffff:192.168.1.3]"), NoMatch);
        assert_eq!(eval(&rule, "http://192.168.11.11"), NoMatch);
        assert_eq!(eval(&rule, "http://10.10.1.1"), NoMatch);
    }

    #[test]
    fn ip_block_ipv6_canonicalized() {
        let rule = parsed("FE80:0::/10");
        assert_eq!(rule.to_string(), "fe80::/10");
        assert_eq!(eval(&*rule, "http://[fe80::1]"), Include);
        assert_eq!(eval(&*rule, "http://[fec0::1]"), NoMatch);
    }

    #[test]
    fn ip_block_scheme_restriction() {
        let features = scheme_fixes();
        let rule = rule_with(&features, "http://192.168.1.1/16").expect("parses");
        assert_eq!(rule.to_string(), "http://192.168.1.1/16");
        assert_eq!(eval(&*rule, "http://192.168.4.4"), Include);
        assert_eq!(eval(&*rule, "https://192.168.4.4"), NoMatch);
        assert_eq!(eval(&*rule, "http://192.169.1.1"), NoMatch);

        let rule = rule_with(&features, "https://a:b::/32").expect("parses");
        assert_eq!(rule.to_string(), "https://a:b::/32");
        assert_eq!(eval(&*rule, "https://[a:b:c::1]"), Include);
        assert_eq!(eval(&*rule, "http://[a:b:c::1]"), NoMatch);

        // Uppercase schemes are lowercased.
        let rule = rule_with(&features, "HTTP://192.168.1.1/16").expect("parses");
        assert_eq!(rule.to_string(), "http://192.168.1.1/16");
        assert_eq!(eval(&*rule, "http://192.168.4.4"), Include);
        assert_eq!(eval(&*rule, "https://192.168.4.4"), NoMatch);
    }

    /// With `IPBlockRuleSchemeFixes` disabled, `to_string` omits the scheme, though
    /// the rule still enforces the scheme restriction. Uppercase schemes are not
    /// lowercased, so rules with them never match.
    #[test]
    fn ip_block_scheme_restriction_feature_disabled() {
        let features = scheme_fixes_disabled();
        let rule = rule_with(&features, "http://192.168.1.1/16").expect("parses");
        assert_eq!(rule.to_string(), "192.168.1.1/16");
        assert_eq!(eval(&*rule, "http://192.168.4.4"), Include);
        assert_eq!(eval(&*rule, "https://192.168.4.4"), NoMatch);

        let rule = rule_with(&features, "https://a:b::/32").expect("parses");
        assert_eq!(rule.to_string(), "a:b::/32");
        assert_eq!(eval(&*rule, "https://[a:b:c::1]"), Include);
        assert_eq!(eval(&*rule, "http://[a:b:c::1]"), NoMatch);

        let rule = rule_with(&features, "HTTP://192.168.1.1/16").expect("parses");
        assert_eq!(rule.to_string(), "192.168.1.1/16");
        assert_eq!(eval(&*rule, "http://192.168.4.4"), NoMatch);
        assert_eq!(eval(&*rule, "https://192.168.4.4"), NoMatch);
    }

    /// Parsing the output of `to_string` gives an equivalent rule.
    #[test]
    fn to_string_round_trip() {
        let features = scheme_fixes();
        let raw_rules = [
            // Hostname pattern rules.
            "www.google.com",
            "WWW.Google.com",
            ".google.com",
            "*.google.com:80",
            "http://www.google.com",
            "https://*.google.com:443",
            "HTTP://www.google.com",
            "*",
            "www.google.com:0",
            ":80",
            "http://:80",
            // IP host rules.
            "192.168.1.1",
            "192.168.1.1:33",
            "http://192.168.1.1",
            "[3ffe:2a00:100:7031::1]",
            "[3FFE:2a00:100:7031:0::1]",
            "https://[3ffe:2a00:100:7031::1]:33",
            "HTTPS://[3ffe:2a00:100:7031::1]",
            "192.168.1.1:0",
            "[::ffff:192.168.1.1]",
            // IP block rules.
            "192.168.1.1/16",
            "http://192.168.1.1/16",
            "HTTP://192.168.1.1/16",
            "a:b:c:d::/48",
            "FE80:0::/10",
            "https://a:b:c:d::/48",
            "::ffff:192.168.1.1/112",
            "0.0.0.0/0",
            "192.168.1.1/32",
            "::/0",
            "::1/128",
            "a:://192.168.1.1/16",
        ];
        let urls = [
            "http://www.google.com",
            "https://www.google.com",
            "ftp://www.google.com",
            "http://foo.google.com:80",
            "https://foo.google.com:443",
            "http://192.168.1.1",
            "https://192.168.1.1",
            "http://192.168.4.4:33",
            "http://[3ffe:2a00:100:7031::1]",
            "https://[3ffe:2a00:100:7031::1]:33",
            "http://[a:b:c:d::1]",
            "https://[a:b:c:d::1]",
            "http://[fe80::1]",
            "http://[::ffff:192.168.1.3]",
        ];
        for raw in raw_rules {
            let rule = rule_with(&features, raw).unwrap_or_else(|| panic!("{raw} parses"));
            let round_tripped = rule_with(&features, &rule.to_string())
                .unwrap_or_else(|| panic!("{} parses", rule.to_string()));
            assert_eq!(rule.to_string(), round_tripped.to_string(), "{raw}");
            assert_eq!(
                rule.is_hostname_pattern_rule(),
                round_tripped.is_hostname_pattern_rule(),
                "{raw}"
            );
            for url in urls {
                assert_eq!(
                    eval(&*rule, url),
                    eval(&*round_tripped, url),
                    "{raw} on {url}"
                );
            }
        }
    }

    #[test]
    fn parse_wildcard_at_start() {
        let rule = parsed("*.org:443");
        assert_eq!(rule.to_string(), "*.org:443");
        assert_eq!(eval(&*rule, "https://example.org:443"), Include);
        assert_eq!(eval(&*rule, "https://example.org"), Include);
        assert_eq!(eval(&*rule, "http://foo.org:443"), Include);
        assert_eq!(eval(&*rule, "https://example.org:80"), NoMatch);
        assert_eq!(eval(&*rule, "https://example.com:80"), NoMatch);
        assert_eq!(eval(&*rule, "https://example.orgg:80"), NoMatch);
    }

    #[test]
    fn parse_invalid_port() {
        assert!(rule("*.com:+443").is_none());
        assert!(rule("*.com:-443").is_none());
        assert!(rule("*.com:0x443").is_none());
    }

    /// Parsing an IPv6 range given as a bracketed literal is not supported. The
    /// range is expected unbracketed, to match macOS.
    #[test]
    fn parse_bracketed_cidr_ipv6() {
        assert!(rule("[a:b:c:d::]/48").is_none());
    }

    #[test]
    fn bad_inputs() {
        assert!(rule("://").is_none());
        assert!(rule("  ").is_none());
        assert!(rule("http://").is_none());
        assert!(rule("*.foo.com:-34").is_none());
    }
}
