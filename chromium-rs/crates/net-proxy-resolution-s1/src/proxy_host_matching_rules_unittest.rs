// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_host_matching_rules_unittest.cc`. The
//! C++ test is built on Linux, so `BYPASS_LOOPBACK` (Windows only) is not set.

use chromium_base::feature::FeatureList;
use net_base_s4::scheme_host_port_matcher_rule::{
    from_untrimmed_raw_string, SchemeHostPortMatcherRule,
};
use url_parse_s1::gurl;

use crate::proxy_host_matching_rules::ProxyHostMatchingRules;
use crate::test_deps::TestDeps;

/// The general rule parser that the C++ `ParseFromString` uses.
fn parse(raw: &str) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
    from_untrimmed_raw_string(&FeatureList::default(), &TestDeps, raw)
}

/// `rules.Matches(GURL(url))`.
fn matches(rules: &ProxyHostMatchingRules, url: &str) -> bool {
    rules.matches(&gurl(url), false)
}

/// `rules.ParseFromString(raw)`.
fn parse_from_string(rules: &mut ProxyHostMatchingRules, raw: &str) {
    rules.parse_from_string(raw, &parse);
}

/// `rules.AddRuleFromString(raw)`.
fn add_rule_from_string(rules: &mut ProxyHostMatchingRules, raw: &str) -> bool {
    rules.add_rule_from_string(raw, &parse)
}

/// `rules.rules()[index]->ToString()`.
fn rule_string(rules: &ProxyHostMatchingRules, index: usize) -> String {
    rules.rules()[index].to_string()
}

/// `ExpectRulesMatch`: checks `matches` for each name in `hosts`, for various
/// URL schemes. If the host is in `inverted_hosts`, the expectation is reversed.
fn expect_rules_match(
    rules: &ProxyHostMatchingRules,
    hosts: &[&str],
    matches_expected: bool,
    inverted_hosts: &[&str],
) {
    // The scheme of the URL shouldn't matter.
    for scheme in ["http://", "https://", "ftp://"] {
        for host in hosts {
            let mut expectation = matches_expected;
            if inverted_hosts.contains(host) {
                expectation = !expectation;
            }
            let url = format!("{scheme}{host}");
            assert_eq!(expectation, matches(rules, &url), "{url}");
        }
    }
}

/// `ExpectMatchLocalhost`.
fn expect_match_localhost(
    rules: &ProxyHostMatchingRules,
    matches_expected: bool,
    inverted_hosts: &[&str],
) {
    let hosts = [
        "localhost",
        "localhost.",
        "foo.localhost",
        "127.0.0.1",
        "127.100.0.2",
        "[::1]",
        "[::0:FFFF:127.0.0.1]",
        "[::fFfF:127.100.0.0]",
        "[0::ffff:7f00:1]",
    ];
    expect_rules_match(rules, &hosts, matches_expected, inverted_hosts);
}

/// `ExpectMatchesLinkLocal`.
fn expect_matches_link_local(rules: &ProxyHostMatchingRules, matches_expected: bool) {
    let hosts = [
        "169.254.3.2",
        "169.254.100.1",
        "[FE80::8]",
        "[fe91::1]",
        "[::ffff:169.254.3.2]",
    ];
    expect_rules_match(rules, &hosts, matches_expected, &[]);
}

/// `ExpectMatchesUnspecified`.
fn expect_matches_unspecified(rules: &ProxyHostMatchingRules, matches_expected: bool) {
    let hosts = ["0.0.0.0", "[::]", "[::ffff:0.0.0.0]", "[::ffff:0:0]"];
    expect_rules_match(rules, &hosts, matches_expected, &[]);
}

/// `ExpectMatchesMisc`: names that are neither localhost, link-local, nor
/// unspecified. Without `BYPASS_LOOPBACK`, `loopback` is one of them.
fn expect_matches_misc(
    rules: &ProxyHostMatchingRules,
    matches_expected: bool,
    inverted_hosts: &[&str],
) {
    let hosts = [
        "0.0.0.1",
        "192.168.0.1",
        "170.254.0.0",
        "128.0.0.1",
        "[::2]",
        "[FD80::1]",
        "foo",
        "www.example3.com",
        "[::ffff:0.0.0.1]",
        "[::ffff:0:0.0.0.0]",
        "[::ffff:128.0.0.1]",
        "[::ffff:126.100.0.0]",
        "[::ffff::ffff:127.0.0.1]",
        "[::ffff:0:127.0.0.1]",
        "[::127.0.0.1]",
        "loopback",
        "loopback.",
    ];
    expect_rules_match(rules, &hosts, matches_expected, inverted_hosts);
}

#[test]
fn parse_and_match_basic_host() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "wWw.gOogle.com");
    assert_eq!(rules.rules().len(), 1);
    // Hostname rules are normalized to lower-case.
    assert_eq!(rule_string(&rules, 0), "www.google.com");

    // All of these match; port, scheme, and non-hostname components don't
    // matter.
    assert!(matches(&rules, "http://www.google.com"));
    assert!(matches(&rules, "ftp://www.google.com:99"));
    assert!(matches(&rules, "https://www.google.com:81"));

    // Must be a strict host match to work.
    assert!(!matches(&rules, "http://foo.www.google.com"));
    assert!(!matches(&rules, "http://xxx.google.com"));
    assert!(!matches(&rules, "http://google.com"));
    assert!(!matches(&rules, "http://www.google.com.baz.org"));
}

#[test]
fn parse_and_match_basic_domain() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, ".gOOgle.com");
    assert_eq!(rules.rules().len(), 1);
    // Hostname rules are normalized to lower-case.
    // Note that we inferred this was an "ends with" test.
    assert_eq!(rule_string(&rules, 0), "*.google.com");

    // All of these match; port, scheme, and non-hostname components don't
    // matter.
    assert!(matches(&rules, "http://www.google.com"));
    assert!(matches(&rules, "ftp://www.google.com:99"));
    assert!(matches(&rules, "https://a.google.com:81"));
    assert!(matches(&rules, "http://foo.google.com/x/y?q"));
    assert!(matches(&rules, "http://foo:bar@baz.google.com#x"));

    // Must be a strict "ends with" to work.
    assert!(!matches(&rules, "http://google.com"));
    assert!(!matches(&rules, "http://foo.google.com.baz.org"));
}

#[test]
fn parse_and_match_basic_domain_with_port() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "*.GOOGLE.com:80");
    assert_eq!(rules.rules().len(), 1);
    // Hostname rules are normalized to lower-case.
    assert_eq!(rule_string(&rules, 0), "*.google.com:80");

    // All of these match; scheme, and non-hostname components don't matter.
    assert!(matches(&rules, "http://www.google.com"));
    assert!(matches(&rules, "ftp://www.google.com:80"));
    assert!(matches(&rules, "https://a.google.com:80?x"));

    // Must be a strict "ends with" to work.
    assert!(!matches(&rules, "http://google.com"));
    assert!(!matches(&rules, "http://foo.google.com.baz.org"));

    // The ports must match.
    assert!(!matches(&rules, "http://www.google.com:90"));
    assert!(!matches(&rules, "https://www.google.com"));
}

#[test]
fn match_all() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "*");
    assert_eq!(rules.rules().len(), 1);
    assert_eq!(rule_string(&rules, 0), "*");

    assert!(matches(&rules, "http://www.google.com"));
    assert!(matches(&rules, "ftp://www.foobar.com:99"));
    assert!(matches(&rules, "https://a.google.com:80?x"));
}

#[test]
fn wildcard_at_start() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "*.org:443");
    assert_eq!(rules.rules().len(), 1);
    assert_eq!(rule_string(&rules, 0), "*.org:443");

    assert!(matches(&rules, "http://www.google.org:443"));
    assert!(matches(&rules, "https://www.google.org"));

    assert!(!matches(&rules, "http://www.google.org"));
    assert!(!matches(&rules, "https://www.google.com"));
    assert!(!matches(&rules, "https://www.google.org.com"));
}

/// A codepath that parses hostnamepattern:port, where "port" is invalid by
/// containing a leading plus.
#[test]
fn parse_invalid_port() {
    let mut rules = ProxyHostMatchingRules::new();
    assert!(add_rule_from_string(&mut rules, "*.org:443"));
    assert!(!add_rule_from_string(&mut rules, "*.com:+443"));
    assert!(!add_rule_from_string(&mut rules, "*.com:-443"));
}

#[test]
fn ipv4_address() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "192.168.1.1");
    assert_eq!(rules.rules().len(), 1);
    assert_eq!(rule_string(&rules, 0), "192.168.1.1");

    assert!(matches(&rules, "http://192.168.1.1"));
    assert!(matches(&rules, "https://192.168.1.1:90"));

    assert!(!matches(&rules, "http://www.google.com"));
    assert!(!matches(&rules, "http://sup.192.168.1.1"));
}

#[test]
fn ipv4_address_with_port() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "192.168.1.1:33");
    assert_eq!(rules.rules().len(), 1);
    assert_eq!(rule_string(&rules, 0), "192.168.1.1:33");

    assert!(matches(&rules, "http://192.168.1.1:33"));

    assert!(!matches(&rules, "http://www.google.com"));
    assert!(!matches(&rules, "http://192.168.1.1"));
    assert!(!matches(&rules, "http://sup.192.168.1.1:33"));
}

#[test]
fn ipv6_address() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "[3ffe:2a00:100:7031:0:0::1]");
    assert_eq!(rules.rules().len(), 1);
    // Note that we canonicalized the IP address.
    assert_eq!(rule_string(&rules, 0), "[3ffe:2a00:100:7031::1]");

    assert!(matches(&rules, "http://[3ffe:2a00:100:7031::1]"));
    assert!(matches(&rules, "http://[3ffe:2a00:100:7031::1]:33"));

    assert!(!matches(&rules, "http://www.google.com"));
    assert!(!matches(&rules, "http://sup.192.168.1.1:33"));
}

#[test]
fn ipv6_address_with_port() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "[3ffe:2a00:100:7031::1]:33");
    assert_eq!(rules.rules().len(), 1);
    assert_eq!(rule_string(&rules, 0), "[3ffe:2a00:100:7031::1]:33");

    assert!(matches(&rules, "http://[3ffe:2a00:100:7031::1]:33"));

    assert!(!matches(&rules, "http://[3ffe:2a00:100:7031::1]"));
    assert!(!matches(&rules, "http://www.google.com"));
}

#[test]
fn http_only() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "http://www.google.com");
    assert_eq!(rules.rules().len(), 1);
    assert_eq!(rule_string(&rules, 0), "http://www.google.com");

    assert!(matches(&rules, "http://www.google.com/foo"));
    assert!(matches(&rules, "http://www.google.com:99"));

    assert!(!matches(&rules, "https://www.google.com"));
    assert!(!matches(&rules, "ftp://www.google.com"));
    assert!(!matches(&rules, "http://foo.www.google.com"));
    assert!(!matches(&rules, "http://www.google.com.org"));
    assert!(!matches(&rules, "https://www.google.com"));
}

#[test]
fn http_only_with_wildcard() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "http://*www.google.com");
    assert_eq!(rules.rules().len(), 1);
    assert_eq!(rule_string(&rules, 0), "http://*www.google.com");

    assert!(matches(&rules, "http://www.google.com/foo"));
    assert!(matches(&rules, "http://www.google.com:99"));
    assert!(matches(&rules, "http://foo.www.google.com"));

    assert!(!matches(&rules, "https://www.google.com"));
    assert!(!matches(&rules, "ftp://www.google.com"));
    assert!(!matches(&rules, "http://www.google.com.org"));
    assert!(!matches(&rules, "https://www.google.com"));
}

#[test]
fn does_not_use_suffix_matching() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(
        &mut rules,
        "foo1.com, .foo2.com, 192.168.1.1, *foobar.com:80, *.foo, http://baz, <local>",
    );
    assert_eq!(rules.rules().len(), 7);
    assert_eq!(rule_string(&rules, 0), "foo1.com");
    assert_eq!(rule_string(&rules, 1), "*.foo2.com");
    assert_eq!(rule_string(&rules, 2), "192.168.1.1");
    assert_eq!(rule_string(&rules, 3), "*foobar.com:80");
    assert_eq!(rule_string(&rules, 4), "*.foo");
    assert_eq!(rule_string(&rules, 5), "http://baz");
    assert_eq!(rule_string(&rules, 6), "<local>");

    assert!(matches(&rules, "http://foo1.com"));
    assert!(!matches(&rules, "http://aaafoo1.com"));
    assert!(!matches(&rules, "http://aaafoo1.com.net"));
}

#[test]
fn multiple_rules() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, ".google.com , .foobar.com:30");
    assert_eq!(rules.rules().len(), 2);

    assert!(matches(&rules, "http://baz.google.com:40"));
    assert!(!matches(&rules, "http://google.com:40"));
    assert!(matches(&rules, "http://bar.foobar.com:30"));
    assert!(!matches(&rules, "http://bar.foobar.com"));
    assert!(!matches(&rules, "http://bar.foobar.com:33"));
}

#[test]
fn bad_inputs() {
    let mut rules = ProxyHostMatchingRules::new();
    assert!(!add_rule_from_string(&mut rules, "://"));
    assert!(!add_rule_from_string(&mut rules, "  "));
    assert!(!add_rule_from_string(&mut rules, "http://"));
    assert!(!add_rule_from_string(&mut rules, "*.foo.com:-34"));
    assert_eq!(rules.rules().len(), 0);
}

#[test]
fn equals() {
    let mut rules1 = ProxyHostMatchingRules::new();
    let mut rules2 = ProxyHostMatchingRules::new();

    parse_from_string(&mut rules1, "foo1.com, .foo2.com");
    parse_from_string(&mut rules2, "foo1.com,.FOo2.com");

    assert_eq!(rules1, rules2);
    assert_eq!(rules2, rules1);

    parse_from_string(&mut rules1, ".foo2.com");
    parse_from_string(&mut rules2, "foo1.com,.FOo2.com");

    assert_ne!(rules1, rules2);
    assert_ne!(rules2, rules1);
}

#[test]
fn match_simple_hostnames() {
    // Test the simple hostnames rule in isolation, by first removing the
    // implicit rules.
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "<-loopback>; <local>");

    assert_eq!(rules.rules().len(), 2);
    assert_eq!(rule_string(&rules, 0), "<-loopback>");
    assert_eq!(rule_string(&rules, 1), "<local>");

    assert!(matches(&rules, "http://example/"));

    assert!(!matches(&rules, "http://example./"));
    assert!(!matches(&rules, "http://example.com/"));
    assert!(!matches(&rules, "http://[dead::beef]/"));
    assert!(!matches(&rules, "http://192.168.1.1/"));

    // Confusingly, <local> rule is NOT about localhost names.
    expect_match_localhost(&rules, false, &["localhost", "loopback"]);

    // Should NOT match link-local addresses.
    expect_matches_link_local(&rules, false);

    // Should NOT match unspecified addresses.
    expect_matches_unspecified(&rules, false);

    // Should not match other names either (except for the ones with no dot).
    expect_matches_misc(&rules, false, &["foo", "loopback"]);
}

#[test]
fn parse_and_match_cidr_ipv4() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "192.168.1.1/16");
    assert_eq!(rules.rules().len(), 1);
    assert_eq!(rule_string(&rules, 0), "192.168.1.1/16");

    assert!(matches(&rules, "http://192.168.1.1"));
    assert!(matches(&rules, "ftp://192.168.4.4"));
    assert!(matches(&rules, "https://192.168.0.0:81"));
    // Test that an IPv4 mapped IPv6 literal matches an IPv4 CIDR rule.
    assert!(matches(&rules, "http://[::ffff:192.168.11.11]"));

    assert!(!matches(&rules, "http://foobar.com"));
    assert!(!matches(&rules, "http://192.169.1.1"));
    assert!(!matches(&rules, "http://xxx.192.168.1.1"));
    assert!(!matches(&rules, "http://192.168.1.1.xx"));
}

#[test]
fn parse_and_match_cidr_ipv6() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "a:b:c:d::/48");
    assert_eq!(rules.rules().len(), 1);
    assert_eq!(rule_string(&rules, 0), "a:b:c:d::/48");

    assert!(matches(&rules, "http://[A:b:C:9::]"));
    assert!(!matches(&rules, "http://foobar.com"));
    assert!(!matches(&rules, "http://192.169.1.1"));

    // Test that an IPv4 literal matches an IPv4 mapped IPv6 CIDR rule.
    // This is the IPv4 mapped equivalent to 192.168.1.1/16.
    parse_from_string(&mut rules, "::ffff:192.168.1.1/112");
    assert!(matches(&rules, "http://[::ffff:192.168.1.3]"));
    assert!(matches(&rules, "http://192.168.11.11"));
    assert!(!matches(&rules, "http://10.10.1.1"));

    // Test using an IP range that is close to IPv4 mapped, but not
    // quite. Should not result in matches.
    parse_from_string(&mut rules, "::fffe:192.168.1.1/112");
    assert!(matches(&rules, "http://[::fffe:192.168.1.3]"));
    assert!(!matches(&rules, "http://[::ffff:192.168.1.3]"));
    assert!(!matches(&rules, "http://192.168.11.11"));
    assert!(!matches(&rules, "http://10.10.1.1"));
}

/// Parsing an IPv6 range given a bracketed literal is not supported. Whether
/// IPv6 literals need to be bracketed or not is a coin toss depending on the
/// context, and here it is expected to be unbracketed to match macOS.
#[test]
fn parse_bracketed_ipv6_range() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "[a:b:c:d::]/48");
    assert_eq!(rules.rules().len(), 0);
}

/// Checks which URLs an empty `ProxyHostMatchingRules` matches.
#[test]
fn default_implicit_rules() {
    let rules = ProxyHostMatchingRules::new();

    assert_eq!(rules.to_string(), "");

    // Should match all localhost and loopback names.
    expect_match_localhost(&rules, true, &[]);

    // Should match all link-local addresses.
    expect_matches_link_local(&rules, true);

    // Should match all unspecified addresses.
    expect_matches_unspecified(&rules, true);

    // Should not match other names.
    expect_matches_misc(&rules, false, &[]);
}

/// Test use of the `<-loopback>` match rule.
#[test]
fn negative_win_loopback() {
    let mut rules = ProxyHostMatchingRules::new();

    parse_from_string(&mut rules, "www.example.com;<-loopback>");
    assert_eq!(rules.rules().len(), 2);
    assert_eq!(rule_string(&rules, 0), "www.example.com");
    assert_eq!(rule_string(&rules, 1), "<-loopback>");

    // Should NOT match localhost and loopback names.
    expect_match_localhost(&rules, false, &[]);

    // Should NOT match link-local addresses.
    expect_matches_link_local(&rules, false);

    // Should NOT match unspecified addresses.
    expect_matches_unspecified(&rules, false);

    // Should not match other names either.
    expect_matches_misc(&rules, false, &[]);

    // Only www.example.com should be matched.
    assert!(matches(&rules, "http://www.example.com/"));
}

/// Verifies the evaluation order of mixing negative and positive rules. This
/// expectation comes from WinInet (which is where `<-loopback>` comes from).
#[test]
fn remove_implicit_and_add_localhost() {
    let mut rules = ProxyHostMatchingRules::new();

    parse_from_string(&mut rules, "<-loopback>; localhost");
    assert_eq!(rules.rules().len(), 2);
    assert_eq!(rule_string(&rules, 0), "<-loopback>");
    assert_eq!(rule_string(&rules, 1), "localhost");

    // Should not match localhost names because of <-loopback>. Except for
    // "localhost" which was added at the end.
    expect_match_localhost(&rules, false, &["localhost"]);

    // Should NOT match link-local addresses.
    expect_matches_link_local(&rules, false);

    // Should NOT match unspecified addresses.
    expect_matches_unspecified(&rules, false);

    // Should not match other names either.
    expect_matches_misc(&rules, false, &[]);
}

/// Verifies the evaluation order of mixing negative and positive rules. This
/// expectation comes from WinInet (which is where `<-loopback>` comes from).
#[test]
fn add_localhost_then_remove_implicit() {
    let mut rules = ProxyHostMatchingRules::new();

    parse_from_string(&mut rules, "localhost; <-loopback>");
    assert_eq!(rules.rules().len(), 2);
    assert_eq!(rule_string(&rules, 0), "localhost");
    assert_eq!(rule_string(&rules, 1), "<-loopback>");

    // Because of the ordering, localhost is not matched, because <-loopback>
    // "unmatches" it.
    expect_match_localhost(&rules, false, &[]);

    // Should NOT match link-local addresses.
    expect_matches_link_local(&rules, false);

    // Should NOT match unspecified addresses.
    expect_matches_unspecified(&rules, false);

    // Should not match other names either.
    expect_matches_misc(&rules, false, &[]);
}

#[test]
fn add_rules_to_subtract_implicit() {
    let mut rules = ProxyHostMatchingRules::new();
    parse_from_string(&mut rules, "foo");

    rules.add_rules_to_subtract_implicit();

    assert_eq!(rules.rules().len(), 2);
    assert_eq!(rule_string(&rules, 0), "foo");
    assert_eq!(rule_string(&rules, 1), "<-loopback>");
}

#[test]
fn get_rules_to_subtract_implicit() {
    assert_eq!(
        ProxyHostMatchingRules::get_rules_to_subtract_implicit(),
        "<-loopback>;"
    );
}

/// The `<local>` and `<-loopback>` rules can be specified in any case. This
/// matches how WinInet parses them.
#[test]
fn loopback_and_local_case_insensitive() {
    let mut rules = ProxyHostMatchingRules::new();

    parse_from_string(&mut rules, "<Local>; <-LoopBacK>; <LoCaL>; <-LoOpBack>");
    assert_eq!(rules.rules().len(), 4);
    assert_eq!(rule_string(&rules, 0), "<local>");
    assert_eq!(rule_string(&rules, 1), "<-loopback>");
    assert_eq!(rule_string(&rules, 2), "<local>");
    assert_eq!(rule_string(&rules, 3), "<-loopback>");
}
