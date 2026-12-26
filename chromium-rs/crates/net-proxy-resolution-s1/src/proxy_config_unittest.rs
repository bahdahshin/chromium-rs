// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_config_unittest.cc`. The tests with
//! `EXPECT_CHECK_DEATH` are for the builds without the flags that are on here
//! (`ENABLE_BRACKETED_PROXY_URIS` and `ENABLE_QUIC_PROXY_SUPPORT`), so they
//! are not ported.

use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::Scheme;
use url_parse_s1::{gurl, GURL};
use url_s3::scheme_host_port::SchemeHostPort;

use crate::proxy_config::{
    DnsProbeCondition, DnsProbeResult, DynamicRoutingConfig, DynamicRoutingRule, ProxyConfig,
    ProxyOverrideRule, ProxyRules, ProxyRulesType,
};
use crate::proxy_info::ProxyInfo;
use crate::proxy_list::ProxyList;
use crate::test_deps::{add_rule, multi_proxy_uris_to_chain, proxy_uri_to_server, TestDeps};

/// One row of a rule table: the rules, the type, and the PAC strings of the
/// single, http, https, ftp and fallback lists.
type ParseCase = (
    &'static str,
    ProxyRulesType,
    OptStr,
    OptStr,
    OptStr,
    OptStr,
    OptStr,
);

type OptStr = Option<&'static str>;

/// `ExpectProxyServerEquals`: `None` means the list is empty.
fn expect_proxy_server_equals(expectation: Option<&str>, proxy_list: &ProxyList) {
    match expectation {
        None => assert!(proxy_list.is_empty()),
        Some(expected) => assert_eq!(proxy_list.to_debug_string().as_deref(), Some(expected)),
    }
}

/// `rules.ParseFromString(raw)` with the default flags.
fn parse(rules: &mut ProxyRules, raw: &str) {
    rules.parse_from_string(&TestDeps, raw, false, false);
}

/// `rules.ParseFromString(raw, allow_bracketed_proxy_chains)`.
fn parse_bracketed(rules: &mut ProxyRules, raw: &str) {
    rules.parse_from_string(&TestDeps, raw, true, false);
}

/// `ToDebugString()` of a proxy info, which is `Some` for the chains here.
fn info_debug(info: &ProxyInfo) -> String {
    info.to_debug_string()
        .expect("the proxy info has a valid chain")
}

fn scheme_host_port(scheme: &str, host: &str, port: u16) -> SchemeHostPort {
    SchemeHostPort::new(&TestDeps, scheme.as_bytes(), host.as_bytes(), port)
}

#[test]
fn equals() {
    // Test |ProxyConfig::auto_detect|.

    let mut config1 = ProxyConfig::new();
    config1.set_auto_detect(true);

    let mut config2 = ProxyConfig::new();
    config2.set_auto_detect(false);

    assert!(!config1.equals(&config2));
    assert!(!config2.equals(&config1));

    config2.set_auto_detect(true);

    assert!(config1.equals(&config2));
    assert!(config2.equals(&config1));

    // Test |ProxyConfig::pac_url|.

    config2.set_pac_url(gurl("http://wpad/wpad.dat"));

    assert!(!config1.equals(&config2));
    assert!(!config2.equals(&config1));

    config1.set_pac_url(gurl("http://wpad/wpad.dat"));

    assert!(config1.equals(&config2));
    assert!(config2.equals(&config1));

    // Test |ProxyConfig::proxy_rules|.

    config2.proxy_rules_mut().ty = ProxyRulesType::ProxyList;
    config2
        .proxy_rules_mut()
        .single_proxies
        .set_single_proxy_server(proxy_uri_to_server("myproxy:80", Scheme::Http));

    assert!(!config1.equals(&config2));
    assert!(!config2.equals(&config1));

    config1.proxy_rules_mut().ty = ProxyRulesType::ProxyList;
    config1
        .proxy_rules_mut()
        .single_proxies
        .set_single_proxy_server(proxy_uri_to_server("myproxy:100", Scheme::Http));

    assert!(!config1.equals(&config2));
    assert!(!config2.equals(&config1));

    config1
        .proxy_rules_mut()
        .single_proxies
        .set_single_proxy_server(proxy_uri_to_server("myproxy", Scheme::Http));

    assert!(config1.equals(&config2));
    assert!(config2.equals(&config1));

    // Test |ProxyConfig::bypass_rules|.

    assert!(add_rule(
        &mut config2.proxy_rules_mut().bypass_rules,
        "*.google.com"
    ));

    assert!(!config1.equals(&config2));
    assert!(!config2.equals(&config1));

    assert!(add_rule(
        &mut config1.proxy_rules_mut().bypass_rules,
        "*.google.com"
    ));

    assert!(config1.equals(&config2));
    assert!(config2.equals(&config1));

    // Test |ProxyConfig::proxy_rules.reverse_bypass|.

    config2.proxy_rules_mut().reverse_bypass = true;

    assert!(!config1.equals(&config2));
    assert!(!config2.equals(&config1));

    config1.proxy_rules_mut().reverse_bypass = true;

    assert!(config1.equals(&config2));
    assert!(config2.equals(&config1));

    // Test |ProxyConfig::dynamic_routing_config|.

    let make_dynamic_config = || {
        let mut dynamic_rule = DynamicRoutingRule::default();
        assert!(add_rule(&mut dynamic_rule.destination_matchers, "*.org"));
        dynamic_rule
            .proxy_list
            .add_proxy_chain(ProxyChain::from_server(proxy_uri_to_server(
                "foo:333",
                Scheme::Https,
            )));
        DynamicRoutingConfig {
            routing_rules: vec![dynamic_rule],
            ..Default::default()
        }
    };

    config2.set_dynamic_routing_config(make_dynamic_config());

    assert!(!config1.equals(&config2));
    assert!(!config2.equals(&config1));

    config1.set_dynamic_routing_config(make_dynamic_config());

    assert!(config1.equals(&config2));
    assert!(config2.equals(&config1));
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TestCondition {
    Default,
    HostMatches,
    ResultMatches,
    NoConditions,
    NoExcludeDestinationMatchers,
}

/// `CreateOverrideRule`.
fn create_override_rule(
    include_matchers: bool,
    include_proxy_list: bool,
    test_condition: TestCondition,
) -> ProxyOverrideRule {
    let mut rule = ProxyOverrideRule::default();

    if include_matchers {
        add_rule(&mut rule.destination_matchers, "192.168.1.1");
        add_rule(
            &mut rule.destination_matchers,
            "[3ffe:2a00:100:7031:0:0::1]",
        );
        add_rule(&mut rule.destination_matchers, "*.org:443");
        add_rule(&mut rule.destination_matchers, "*google.com");

        add_rule(&mut rule.exclude_destination_matchers, "mail.google.com");
        add_rule(&mut rule.exclude_destination_matchers, "http://*.org");
    }

    if include_proxy_list {
        rule.proxy_list
            .set_from_pac_string(&TestDeps, "HTTPS foo:333; DIRECT");
    }

    let mut condition = DnsProbeCondition {
        host: scheme_host_port("http", "ads.corps", 321),
        result: DnsProbeResult::NotFound,
    };

    // Only one condition is changed in the non `Default` cases to validate the
    // entire array is evaluated for equality.
    match test_condition {
        TestCondition::Default => {}
        TestCondition::HostMatches => condition.result = DnsProbeResult::Resolved,
        TestCondition::ResultMatches => {
            condition.host = scheme_host_port("http", "other.corps", 321);
        }
        TestCondition::NoConditions => return rule,
        TestCondition::NoExcludeDestinationMatchers => rule.exclude_destination_matchers.clear(),
    }
    rule.dns_conditions = vec![
        DnsProbeCondition {
            host: scheme_host_port("https", "corp.ads", 123),
            result: DnsProbeResult::Resolved,
        },
        condition,
    ];

    rule
}

#[test]
fn proxy_config_override_rules_equality() {
    let conditions = [
        TestCondition::Default,
        TestCondition::HostMatches,
        TestCondition::ResultMatches,
        TestCondition::NoConditions,
        TestCondition::NoExcludeDestinationMatchers,
    ];
    for include_matchers in [false, true] {
        for include_proxy_list in [false, true] {
            for test_condition in conditions {
                let mut config1 = ProxyConfig::new();
                let mut config2 = ProxyConfig::new();

                config1.set_proxy_override_rules(vec![create_override_rule(
                    true,
                    true,
                    TestCondition::Default,
                )]);
                config2.set_proxy_override_rules(vec![create_override_rule(
                    include_matchers,
                    include_proxy_list,
                    test_condition,
                )]);

                let same = include_matchers
                    && include_proxy_list
                    && test_condition == TestCondition::Default;
                assert_eq!(config1.equals(&config2), same);
                assert_eq!(config2.equals(&config1), same);
            }
        }
    }
}

#[test]
fn override_rules_matches_destination() {
    let mut config = ProxyConfig::new();

    config.set_proxy_override_rules(vec![create_override_rule(
        true,
        true,
        TestCondition::Default,
    )]);
    let rule = &config.proxy_override_rules()[0];

    // Rules are set to match the following URLs:
    // - 192.168.1.1
    // - [3ffe:2a00:100:7031:0:0::1]
    // - *.org:443
    // - *google.com
    assert!(rule.matches_destination(&gurl("http://192.168.1.1")));
    assert!(rule.matches_destination(&gurl("https://192.168.1.1")));
    assert!(rule.matches_destination(&gurl("http://[3ffe:2a00:100:7031:0:0::1]")));
    assert!(rule.matches_destination(&gurl("https://[3ffe:2a00:100:7031:0:0::1]")));
    assert!(rule.matches_destination(&gurl("http://google.com")));
    assert!(rule.matches_destination(&gurl("https://google.com")));
    assert!(rule.matches_destination(&gurl("https://calendar.google.com")));
    assert!(rule.matches_destination(&gurl("https://google.org:443")));

    assert!(!rule.matches_destination(&gurl("http://192.168.1.2")));
    assert!(!rule.matches_destination(&gurl("https://192.168.1.2")));
    assert!(!rule.matches_destination(&gurl("[3ffe:ffff:100:7031:0:0::1]")));
    assert!(!rule.matches_destination(&gurl("http://gooogle.com")));
    assert!(!rule.matches_destination(&gurl("https://google.net")));
    assert!(!rule.matches_destination(&gurl("https://google.org:123")));

    // The following patterns are exceptions:
    // - mail.google.com
    // - http://*.org
    assert!(!rule.matches_destination(&gurl("http://mail.google.com")));
    assert!(!rule.matches_destination(&gurl("https://mail.google.com")));
    assert!(!rule.matches_destination(&gurl("http://google.org:443")));
}

#[test]
fn equals_multi_proxy_chains() {
    let mut config1 = ProxyConfig::new();
    let mut config2 = ProxyConfig::new();

    config2.proxy_rules_mut().ty = ProxyRulesType::ProxyListPerScheme;
    config2
        .proxy_rules_mut()
        .proxies_for_https
        .set_single_proxy_chain(multi_proxy_uris_to_chain(
            "[https://foopy:443 https://hoopy:443]",
            Scheme::Https,
        ));

    assert!(!config1.equals(&config2));
    assert!(!config2.equals(&config1));

    config1.proxy_rules_mut().ty = ProxyRulesType::ProxyListPerScheme;
    config1
        .proxy_rules_mut()
        .proxies_for_https
        .set_single_proxy_chain(multi_proxy_uris_to_chain(
            "[https://foopy:80 https://hoopy:80]",
            Scheme::Https,
        ));

    assert!(!config1.equals(&config2));
    assert!(!config2.equals(&config1));

    config1
        .proxy_rules_mut()
        .proxies_for_https
        .set_single_proxy_chain(multi_proxy_uris_to_chain(
            "[https://foopy https://hoopy]",
            Scheme::Https,
        ));

    assert!(config1.equals(&config2));
    assert!(config2.equals(&config1));
}

/// `ProxyConfigToValueTestCase`.
struct ToValueTestCase {
    config: ProxyConfig,
    expected_value_json: &'static str,
}

fn to_value_cases() -> Vec<ToValueTestCase> {
    let mut cases = Vec::new();

    cases.push(ToValueTestCase {
        config: ProxyConfig::create_direct(),
        expected_value_json: "{}",
    });

    cases.push(ToValueTestCase {
        config: ProxyConfig::create_auto_detect(),
        expected_value_json: "{\"auto_detect\":true}",
    });

    let mut config = ProxyConfig::new();
    config.set_pac_url(gurl("http://www.example.com/test.pac"));
    cases.push(ToValueTestCase {
        config,
        expected_value_json: "{\"pac_url\":\"http://www.example.com/test.pac\"}",
    });

    let mut config = ProxyConfig::new();
    config.set_pac_url(gurl("http://www.example.com/test.pac"));
    config.set_pac_mandatory(true);
    cases.push(ToValueTestCase {
        config,
        expected_value_json: "{\"pac_mandatory\":true,\"pac_url\":\"http://www.example.com/\
                              test.pac\"}",
    });

    let mut config = ProxyConfig::create_auto_detect();
    config.set_pac_url(gurl("http://www.example.com/test.pac"));
    cases.push(ToValueTestCase {
        config,
        expected_value_json:
            "{\"auto_detect\":true,\"pac_url\":\"http://www.example.com/test.pac\"}",
    });

    let mut config = ProxyConfig::new();
    parse(config.proxy_rules_mut(), "https://proxy1:8080");
    cases.push(ToValueTestCase {
        config,
        expected_value_json: "{\"single_proxy\":[\"[https://proxy1:8080]\"]}",
    });

    let mut config = ProxyConfig::new();
    parse(config.proxy_rules_mut(), "https://proxy1:8080");
    add_rule(&mut config.proxy_rules_mut().bypass_rules, "*.google.com");
    add_rule(&mut config.proxy_rules_mut().bypass_rules, "192.168.0.1/16");
    cases.push(ToValueTestCase {
        config,
        expected_value_json: "{\"bypass_list\":[\"*.google.com\",\"192.168.0.1/16\"],\
                              \"single_proxy\":[\"[https://proxy1:8080]\"]}",
    });

    let mut config = ProxyConfig::new();
    parse(config.proxy_rules_mut(), "https://proxy1:8080");
    add_rule(&mut config.proxy_rules_mut().bypass_rules, "*.google.com");
    config.proxy_rules_mut().reverse_bypass = true;
    cases.push(ToValueTestCase {
        config,
        expected_value_json: "{\"bypass_list\":[\"*.google.com\"],\"reverse_bypass\":true,\
                              \"single_proxy\":[\"[https://proxy1:8080]\"]}",
    });

    let mut config = ProxyConfig::new();
    parse(
        config.proxy_rules_mut(),
        "http=https://proxy1:8080;https=socks5://proxy2",
    );
    add_rule(&mut config.proxy_rules_mut().bypass_rules, "*.google.com");
    config.set_pac_url(gurl("http://wpad/wpad.dat"));
    config.set_auto_detect(true);
    cases.push(ToValueTestCase {
        config,
        expected_value_json: "{\"auto_detect\":true,\"bypass_list\":[\"*.google.com\"],\
                              \"pac_url\":\"http://wpad/wpad.dat\",\"proxy_per_scheme\":\
                              {\"http\":[\"[https://proxy1:8080]\"],\"https\":\
                              [\"[socks5://proxy2:1080]\"]}}",
    });

    let mut config = ProxyConfig::new();
    parse(
        config.proxy_rules_mut(),
        "https://proxy1:8080,http://proxy2,direct://",
    );
    cases.push(ToValueTestCase {
        config,
        expected_value_json: "{\"single_proxy\":[\"[https://proxy1:8080]\",\"[proxy2:80]\",\
                              \"direct://\"]}",
    });

    // Multi-proxy chains present.
    let mut config = ProxyConfig::new();
    parse_bracketed(
        config.proxy_rules_mut(),
        "http=[https://proxy1:8080 https://proxy2:8080];https=socks5://proxy2",
    );
    add_rule(&mut config.proxy_rules_mut().bypass_rules, "*.google.com");
    config.set_pac_url(gurl("http://wpad/wpad.dat"));
    config.set_auto_detect(true);
    cases.push(ToValueTestCase {
        config,
        expected_value_json: "{\"auto_detect\":true,\"bypass_list\":[\"*.google.com\"],\"pac_\
                              url\":\"http://wpad/wpad.dat\",\"proxy_per_scheme\":{\"http\":\
                              [\"[https://proxy1:8080, https://proxy2:8080]\"],\"https\":\
                              [\"[socks5://proxy2:1080]\"]}}",
    });

    let mut rule = ProxyOverrideRule::default();
    add_rule(&mut rule.destination_matchers, "http://www.example.com");
    rule.proxy_list
        .set_from_pac_string(&TestDeps, "HTTPS foo:333; DIRECT");
    rule.dns_conditions = vec![
        DnsProbeCondition {
            host: scheme_host_port("http", "ads.corps", 321),
            result: DnsProbeResult::NotFound,
        },
        DnsProbeCondition {
            host: scheme_host_port("https", "ads2.corps", 443),
            result: DnsProbeResult::Resolved,
        },
    ];
    let mut config = ProxyConfig::create_direct();
    config.set_proxy_override_rules(vec![rule]);
    cases.push(ToValueTestCase {
        config,
        expected_value_json: "{\"override_rules\":[{\"destination_matchers\":\"http://\
                              www.example.com;\",\"dns_conditions\":[{\"host\":\"http://\
                              ads.corps:321\",\"result\":\"NotFound\"},{\"host\":\"https://\
                              ads2.corps\",\"result\":\"Resolved\"}],\"proxy_list\":[\"[https://\
                              foo:333]\",\"direct://\"]}]}",
    });

    let mut rule = DynamicRoutingRule::default();
    add_rule(&mut rule.destination_matchers, "http://www.example.com");
    rule.proxy_list
        .add_proxy_chain(ProxyChain::from_server(proxy_uri_to_server(
            "foo:333",
            Scheme::Https,
        )));
    let mut config = ProxyConfig::create_direct();
    config.set_dynamic_routing_config(DynamicRoutingConfig {
        routing_rules: vec![rule],
        ..Default::default()
    });
    cases.push(ToValueTestCase {
        config,
        expected_value_json: "{\"dynamic_routing_config\":{\"routing_rules\":[{\"destination_\
                              matchers\":[\"http://www.example.com\"],\"proxy_list\":[\"[https://\
                              foo:333]\"]}]}}",
    });

    cases
}

#[test]
fn proxy_config_to_value_json() {
    for test_case in to_value_cases() {
        let value = test_case.config.to_value();
        assert_eq!(value.to_json(), test_case.expected_value_json);
    }
}

#[test]
fn parse_proxy_rules() {
    use ProxyRulesType::{ProxyList as List, ProxyListPerScheme as PerScheme};
    // (rules, type, single, http, https, ftp, fallback). The lists are PAC-style.
    let tests: [ParseCase; 17] = [
        // One HTTP proxy for all schemes.
        (
            "myproxy:80",
            List,
            Some("PROXY myproxy:80"),
            None,
            None,
            None,
            None,
        ),
        // Multiple HTTP proxies for all schemes.
        (
            "myproxy:80,https://myotherproxy",
            List,
            Some("PROXY myproxy:80;HTTPS myotherproxy:443"),
            None,
            None,
            None,
            None,
        ),
        // Only specify a proxy server for "http://" urls.
        (
            "http=myproxy:80",
            PerScheme,
            None,
            Some("PROXY myproxy:80"),
            None,
            None,
            None,
        ),
        // Specify an HTTP proxy for "ftp://" and a SOCKS proxy for "https://" urls.
        (
            "ftp=ftp-proxy ; https=socks4://foopy",
            PerScheme,
            None,
            None,
            Some("SOCKS foopy:1080"),
            Some("PROXY ftp-proxy:80"),
            None,
        ),
        // Give a scheme-specific proxy as well as a non-scheme specific. The first
        // entry "foopy" takes precedence marking this list as Type::PROXY_LIST.
        (
            "foopy ; ftp=ftp-proxy",
            List,
            Some("PROXY foopy:80"),
            None,
            None,
            None,
            None,
        ),
        // The first entry "ftp=ftp-proxy" takes precedence marking this list as
        // Type::PROXY_LIST_PER_SCHEME.
        (
            "ftp=ftp-proxy ; foopy",
            PerScheme,
            None,
            None,
            None,
            Some("PROXY ftp-proxy:80"),
            None,
        ),
        // Include a list of entries for a single scheme.
        (
            "ftp=ftp1,ftp2,ftp3",
            PerScheme,
            None,
            None,
            None,
            Some("PROXY ftp1:80;PROXY ftp2:80;PROXY ftp3:80"),
            None,
        ),
        // Include multiple entries for the same scheme -- they accumulate.
        (
            "http=http1,http2; http=http3",
            PerScheme,
            None,
            Some("PROXY http1:80;PROXY http2:80;PROXY http3:80"),
            None,
            None,
            None,
        ),
        // Include lists of entries for multiple schemes.
        (
            "ftp=ftp1,ftp2,ftp3 ; http=http1,http2; ",
            PerScheme,
            None,
            Some("PROXY http1:80;PROXY http2:80"),
            None,
            Some("PROXY ftp1:80;PROXY ftp2:80;PROXY ftp3:80"),
            None,
        ),
        // Include non-default proxy schemes.
        (
            "http=https://secure_proxy; ftp=socks4://socks_proxy; https=socks://foo",
            PerScheme,
            None,
            Some("HTTPS secure_proxy:443"),
            Some("SOCKS5 foo:1080"),
            Some("SOCKS socks_proxy:1080"),
            None,
        ),
        // Only SOCKS proxy present, others being blank.
        (
            "socks=foopy",
            PerScheme,
            None,
            None,
            None,
            None,
            Some("SOCKS foopy:1080"),
        ),
        // SOCKS proxy present along with other proxies too.
        (
            "http=httpproxy ; https=httpsproxy ; ftp=ftpproxy ; socks=foopy ",
            PerScheme,
            None,
            Some("PROXY httpproxy:80"),
            Some("PROXY httpsproxy:80"),
            Some("PROXY ftpproxy:80"),
            Some("SOCKS foopy:1080"),
        ),
        // SOCKS proxy (with modifier) present along with some proxies (FTP being blank).
        (
            "http=httpproxy ; https=httpsproxy ; socks=socks5://foopy ",
            PerScheme,
            None,
            Some("PROXY httpproxy:80"),
            Some("PROXY httpsproxy:80"),
            None,
            Some("SOCKS5 foopy:1080"),
        ),
        // Include unsupported schemes -- they are discarded.
        (
            "crazy=foopy ; foo=bar ; https=myhttpsproxy",
            PerScheme,
            None,
            None,
            Some("PROXY myhttpsproxy:80"),
            None,
            None,
        ),
        // direct:// as first option for a scheme.
        (
            "http=direct://,myhttpproxy; https=direct://",
            PerScheme,
            None,
            Some("DIRECT;PROXY myhttpproxy:80"),
            Some("DIRECT"),
            None,
            None,
        ),
        // direct:// as a second option for a scheme.
        (
            "http=myhttpproxy,direct://",
            PerScheme,
            None,
            Some("PROXY myhttpproxy:80;DIRECT"),
            None,
            None,
            None,
        ),
        // Multi-proxy bracketed URIs will result in no proxy being set.
        (
            "http=[https://proxy1:8080 https://proxy2:8080]",
            PerScheme,
            None,
            None,
            None,
            None,
            None,
        ),
    ];

    let mut config = ProxyConfig::new();

    for (rules, ty, single, http, https, ftp, fallback) in tests {
        parse(config.proxy_rules_mut(), rules);
        assert_eq!(config.proxy_rules().ty, ty, "{rules}");
        expect_proxy_server_equals(single, &config.proxy_rules().single_proxies);
        expect_proxy_server_equals(http, &config.proxy_rules().proxies_for_http);
        expect_proxy_server_equals(https, &config.proxy_rules().proxies_for_https);
        expect_proxy_server_equals(ftp, &config.proxy_rules().proxies_for_ftp);
        expect_proxy_server_equals(fallback, &config.proxy_rules().fallback_proxies);
    }
}

#[test]
fn parse_proxy_rules_quic_is_not_allowed() {
    let mut config = ProxyConfig::new();

    config
        .proxy_rules_mut()
        .parse_from_string(&TestDeps, "quic://foopy:443", false, false);

    assert_eq!(config.proxy_rules().ty, ProxyRulesType::ProxyList);
    expect_proxy_server_equals(None, &config.proxy_rules().single_proxies);
    expect_proxy_server_equals(None, &config.proxy_rules().proxies_for_http);
    expect_proxy_server_equals(None, &config.proxy_rules().proxies_for_https);
    expect_proxy_server_equals(None, &config.proxy_rules().proxies_for_ftp);
    expect_proxy_server_equals(None, &config.proxy_rules().fallback_proxies);
}

#[test]
fn parse_proxy_rules_quic_is_allowed() {
    let mut config = ProxyConfig::new();

    config
        .proxy_rules_mut()
        .parse_from_string(&TestDeps, "quic://foopy:443", false, true);

    assert_eq!(config.proxy_rules().ty, ProxyRulesType::ProxyList);
    expect_proxy_server_equals(Some("QUIC foopy:443"), &config.proxy_rules().single_proxies);
    expect_proxy_server_equals(None, &config.proxy_rules().proxies_for_http);
    expect_proxy_server_equals(None, &config.proxy_rules().proxies_for_https);
    expect_proxy_server_equals(None, &config.proxy_rules().proxies_for_ftp);
    expect_proxy_server_equals(None, &config.proxy_rules().fallback_proxies);
}

/// Tests for multi-proxy chains, which are allowed in the builds with
/// `ENABLE_BRACKETED_PROXY_URIS`.
#[test]
fn multi_proxy_chains_parse_proxy_rules() {
    use ProxyRulesType::{ProxyList as List, ProxyListPerScheme as PerScheme};
    let tests: [ParseCase; 10] = [
        // One HTTP proxy for all schemes.
        ("[https://proxy1:8080]", List, Some("HTTPS proxy1:8080"), None, None, None, None),
        // Multiple proxies for all schemes.
        (
            "[https://proxy1:8080 https://proxy2:8080],[https://proxy3:8080]",
            List,
            Some("[https://proxy1:8080, https://proxy2:8080];HTTPS proxy3:8080"),
            None,
            None,
            None,
            None,
        ),
        // Only specify a proxy chain for "http://" urls.
        (
            "http=[https://proxy1:8080 https://proxy2:8080]",
            PerScheme,
            None,
            Some("[https://proxy1:8080, https://proxy2:8080]"),
            None,
            None,
            None,
        ),
        // Specify different multi-proxy chains for different schemes.
        (
            "http=[https://proxy1:8080 https://proxy2:8080] ; https=[https://proxy3:8080 https://proxy4:8080]",
            PerScheme,
            None,
            Some("[https://proxy1:8080, https://proxy2:8080]"),
            Some("[https://proxy3:8080, https://proxy4:8080]"),
            None,
            None,
        ),
        // Give a scheme-specific proxy as well as a non-scheme specific. The first
        // entry takes precedence marking this list as Type::PROXY_LIST.
        (
            "[https://proxy1:8080 https://proxy2:8080] ; http=[https://proxy3:8080 https://proxy4:8080]",
            List,
            Some("[https://proxy1:8080, https://proxy2:8080]"),
            None,
            None,
            None,
            None,
        ),
        // The first entry takes precedence marking this list as
        // Type::PROXY_LIST_PER_SCHEME.
        (
            "http=[https://proxy3:8080 https://proxy4:8080] ; [https://proxy1:8080 https://proxy2:8080]",
            PerScheme,
            None,
            Some("[https://proxy3:8080, https://proxy4:8080]"),
            None,
            None,
            None,
        ),
        // Include a list of entries for a single scheme.
        (
            "ftp=[https://proxy1:80 https://proxy2:80],[https://proxy3:80 https://proxy4:80],[https://proxy5:80 https://proxy6:80]",
            PerScheme,
            None,
            None,
            None,
            Some("[https://proxy1:80, https://proxy2:80];[https://proxy3:80, https://proxy4:80];[https://proxy5:80, https://proxy6:80]"),
            None,
        ),
        // Include multiple entries for the same scheme -- they accumulate.
        (
            "http=[https://proxy1:80 https://proxy2:80]; http=[https://proxy3:80 https://proxy4:80],[https://proxy5:80 https://proxy6:80]",
            PerScheme,
            None,
            Some("[https://proxy1:80, https://proxy2:80];[https://proxy3:80, https://proxy4:80];[https://proxy5:80, https://proxy6:80]"),
            None,
            None,
            None,
        ),
        // Include lists of entries for multiple schemes.
        (
            "http=[https://proxy1:80 https://proxy2:80]; ftp=[https://proxy3:80 https://proxy4:80],[https://proxy5:80 https://proxy6:80]",
            PerScheme,
            None,
            Some("[https://proxy1:80, https://proxy2:80]"),
            None,
            Some("[https://proxy3:80, https://proxy4:80];[https://proxy5:80, https://proxy6:80]"),
            None,
        ),
        // Include unsupported schemes -- they are discarded.
        (
            "crazy=[https://proxy1:80 https://proxy2:80] ; foo=bar ; https=[https://proxy3:80 https://proxy4:80]",
            PerScheme,
            None,
            None,
            Some("[https://proxy3:80, https://proxy4:80]"),
            None,
            None,
        ),
    ];

    let mut config = ProxyConfig::new();

    for (rules, ty, single, http, https, ftp, fallback) in tests {
        parse_bracketed(config.proxy_rules_mut(), rules);
        assert_eq!(config.proxy_rules().ty, ty, "{rules}");
        expect_proxy_server_equals(single, &config.proxy_rules().single_proxies);
        expect_proxy_server_equals(http, &config.proxy_rules().proxies_for_http);
        expect_proxy_server_equals(https, &config.proxy_rules().proxies_for_https);
        expect_proxy_server_equals(ftp, &config.proxy_rules().proxies_for_ftp);
        expect_proxy_server_equals(fallback, &config.proxy_rules().fallback_proxies);
    }
}

#[test]
fn proxy_rules_set_bypass_flag() {
    // Test whether the did_bypass_proxy() flag is set in proxy info correctly.
    let mut rules = ProxyRules::new();
    let mut result = ProxyInfo::new();

    parse(&mut rules, "http=httpproxy:80");
    add_rule(&mut rules.bypass_rules, ".com");

    rules.apply(&gurl("http://example.com"), &mut result);
    assert!(result.is_direct_only());
    assert!(result.did_bypass_proxy());

    rules.apply(&gurl("http://example.org"), &mut result);
    assert!(!result.is_direct());
    assert!(!result.did_bypass_proxy());

    // Try with reversed bypass rules.
    rules.reverse_bypass = true;

    rules.apply(&gurl("http://example.org"), &mut result);
    assert!(result.is_direct_only());
    assert!(result.did_bypass_proxy());

    rules.apply(&gurl("http://example.com"), &mut result);
    assert!(!result.is_direct());
    assert!(!result.did_bypass_proxy());
}

const WS_URL: &str = "ws://example.com/echo";
const WSS_URL: &str = "wss://example.com/echo";

/// The `ProxyConfigWebSocketTest` fixture.
#[derive(Default)]
struct WebSocketFixture {
    rules: ProxyRules,
    info: ProxyInfo,
}

impl WebSocketFixture {
    fn parse_from_string(&mut self, rules: &str) {
        parse(&mut self.rules, rules);
    }

    fn apply(&mut self, url: &GURL) {
        self.rules.apply(url, &mut self.info);
    }

    fn to_debug_string(&self) -> String {
        info_debug(&self.info)
    }
}

// If a single proxy is set for all protocols, WebSocket uses it.
#[test]
fn websocket_uses_proxy() {
    let mut f = WebSocketFixture::default();
    f.parse_from_string("proxy:3128");
    f.apply(&gurl(WS_URL));
    assert_eq!(f.to_debug_string(), "PROXY proxy:3128");
}

// See RFC6455 Section 4.1. item 3, "_Proxy Usage_". Note that this favors a
// SOCKSv4 proxy (although technically the spec only notes SOCKSv5).
#[test]
fn websocket_prefers_socks_v4() {
    let mut f = WebSocketFixture::default();
    f.parse_from_string("http=proxy:3128 ; https=sslproxy:3128 ; socks=socksproxy:1080");
    f.apply(&gurl(WS_URL));
    assert_eq!(f.to_debug_string(), "SOCKS socksproxy:1080");
}

// See RFC6455 Section 4.1. item 3, "_Proxy Usage_".
#[test]
fn websocket_prefers_socks_v5() {
    let mut f = WebSocketFixture::default();
    f.parse_from_string("http=proxy:3128 ; https=sslproxy:3128 ; socks=socks5://socksproxy:1080");
    f.apply(&gurl(WS_URL));
    assert_eq!(f.to_debug_string(), "SOCKS5 socksproxy:1080");
}

#[test]
fn websocket_prefers_https_to_http() {
    let mut f = WebSocketFixture::default();
    f.parse_from_string("http=proxy:3128 ; https=sslproxy:3128");
    f.apply(&gurl(WSS_URL));
    assert_eq!(f.to_debug_string(), "PROXY sslproxy:3128");
}

// Tests when a proxy-per-url-scheme configuration was used, and proxies are
// specified for http://, https://, and a fallback proxy (non-SOCKS). Even
// though the fallback proxy is not SOCKS, it is still favored over the proxy
// for http://* and https://*.
#[test]
fn websocket_prefers_non_socks_fallback_over_https() {
    let mut f = WebSocketFixture::default();
    // The notation for "socks=" is abused to set the "fallback proxy".
    f.parse_from_string("http=proxy:3128 ; https=sslproxy:3128; socks=https://httpsproxy");
    assert_eq!(
        f.rules.fallback_proxies.to_debug_string().as_deref(),
        Some("HTTPS httpsproxy:443")
    );
    f.apply(&gurl(WSS_URL));
    assert_eq!(f.to_debug_string(), "HTTPS httpsproxy:443");
}

// Tests when a proxy-per-url-scheme configuration was used, and the fallback
// proxy is a non-SOCKS proxy, and no proxy was given for https://* or http://*.
// The fallback proxy is used.
#[test]
fn websocket_uses_non_socks_fallback_proxy() {
    let mut f = WebSocketFixture::default();
    // The notation for "socks=" is abused to set the "fallback proxy".
    f.parse_from_string("ftp=ftpproxy:3128; socks=https://httpsproxy");
    assert_eq!(
        f.rules.fallback_proxies.to_debug_string().as_deref(),
        Some("HTTPS httpsproxy:443")
    );
    f.apply(&gurl(WSS_URL));
    assert_eq!(f.to_debug_string(), "HTTPS httpsproxy:443");
}

#[test]
fn websocket_prefers_https_even_for_ws() {
    let mut f = WebSocketFixture::default();
    f.parse_from_string("http=proxy:3128 ; https=sslproxy:3128");
    f.apply(&gurl(WS_URL));
    assert_eq!(f.to_debug_string(), "PROXY sslproxy:3128");
}

#[test]
fn websocket_prefers_http_to_direct() {
    let mut f = WebSocketFixture::default();
    f.parse_from_string("http=proxy:3128");
    f.apply(&gurl(WSS_URL));
    assert_eq!(f.to_debug_string(), "PROXY proxy:3128");
}

#[test]
fn websocket_ignores_ftp_proxy() {
    let mut f = WebSocketFixture::default();
    f.parse_from_string("ftp=ftpproxy:3128");
    f.apply(&gurl(WSS_URL));
    assert_eq!(f.to_debug_string(), "DIRECT");
}

#[test]
fn websocket_obeys_bypass_rules() {
    let mut f = WebSocketFixture::default();
    f.parse_from_string("http=proxy:3128 ; https=sslproxy:3128");
    add_rule(&mut f.rules.bypass_rules, ".chromium.org");
    f.apply(&gurl("wss://codereview.chromium.org/feed"));
    assert_eq!(f.to_debug_string(), "DIRECT");
}

#[test]
fn websocket_obeys_local_bypass() {
    let mut f = WebSocketFixture::default();
    f.parse_from_string("http=proxy:3128 ; https=sslproxy:3128");
    add_rule(&mut f.rules.bypass_rules, "<local>");
    f.apply(&gurl("ws://localhost/feed"));
    assert_eq!(f.to_debug_string(), "DIRECT");
}
