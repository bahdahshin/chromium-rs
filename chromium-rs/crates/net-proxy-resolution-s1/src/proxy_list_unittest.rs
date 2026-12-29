// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_list_unittest.cc`.

use chromium_base::time::TimeDelta;
use chromium_base::value::Value;
use net_base_s2::net_error_list::{ERR_PROXY_CONNECTION_FAILED, OK};
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::{ProxyServer, Scheme};

use crate::proxy_list::ProxyList;
use crate::proxy_retry_info::{ProxyRetryInfo, ProxyRetryInfoMap};
use crate::test_deps::{now, proxy_uri_to_chain, NoopNetLog, TestDeps};

/// `GetProxyRetryInfo`: marks a proxy as bad for a very long time.
fn get_proxy_retry_info() -> ProxyRetryInfo {
    ProxyRetryInfo {
        bad_until: now() + TimeDelta::from_days(1),
        net_error: 0,
    }
}

/// `ToDebugString()` of a list, which must not be `None` in these tests.
fn debug(list: &ProxyList) -> String {
    list.to_debug_string()
        .expect("the list has no multi-proxy chain")
}

fn http(uri: &str) -> ProxyChain {
    proxy_uri_to_chain(uri, Scheme::Http)
}

fn scheme_host_port(scheme: Scheme, host: &str, port: u16) -> ProxyChain {
    ProxyChain::from_scheme_host_and_port(&TestDeps, scheme, host, Some(port))
}

fn three_proxies() -> ProxyList {
    let mut list = ProxyList::new();
    list.set_from_pac_string(&TestDeps, "PROXY foopy1:80;PROXY foopy2:80;PROXY foopy3:80");
    list
}

#[test]
fn set_from_pac_string() {
    let tests = [
        // Valid inputs:
        ("PROXY foopy:10", "PROXY foopy:10"),
        (" DIRECT", "DIRECT"), // leading space.
        (
            "PROXY foopy1 ; proxy foopy2;\t DIRECT",
            "PROXY foopy1:80;PROXY foopy2:80;DIRECT",
        ),
        (
            "proxy foopy1 ; SOCKS foopy2",
            "PROXY foopy1:80;SOCKS foopy2:1080",
        ),
        // Try putting DIRECT first.
        (
            "DIRECT ; proxy foopy1 ; DIRECT ; SOCKS5 foopy2;DIRECT ",
            "DIRECT;PROXY foopy1:80;DIRECT;SOCKS5 foopy2:1080;DIRECT",
        ),
        // Try putting DIRECT consecutively.
        (
            "DIRECT ; proxy foopy1:80; DIRECT ; DIRECT",
            "DIRECT;PROXY foopy1:80;DIRECT;DIRECT",
        ),
        // Invalid inputs (parts which aren't understood get silently
        // discarded). If the proxy list string parsed to empty, automatically
        // fall-back to DIRECT.
        ("PROXY-foopy:10", "DIRECT"),
        ("PROXY", "DIRECT"),
        (
            "PROXY foopy1 ; JUNK ; JUNK ; SOCKS5 foopy2 ; ;",
            "PROXY foopy1:80;SOCKS5 foopy2:1080",
        ),
    ];

    for (pac_input, debug_output) in tests {
        let mut list = ProxyList::new();
        list.set_from_pac_string(&TestDeps, pac_input);
        assert_eq!(debug(&list), debug_output, "input {pac_input:?}");
        assert!(!list.is_empty());
    }
}

#[test]
fn remove_proxies_without_scheme() {
    let tests = [
        (
            "PROXY foopy:10 ; SOCKS5 foopy2 ; SOCKS foopy11 ; PROXY foopy3 ; DIRECT",
            // Remove anything that isn't HTTP.
            Scheme::Http as i32,
            "PROXY foopy:10;PROXY foopy3:80;DIRECT",
        ),
        (
            "PROXY foopy:10 ; SOCKS5 foopy2",
            // Remove anything that isn't HTTP or SOCKS5.
            Scheme::Socks4 as i32,
            "",
        ),
    ];

    for (pac_input, filter, filtered_debug_output) in tests {
        let mut list = ProxyList::new();
        list.set_from_pac_string(&TestDeps, pac_input);
        list.remove_proxies_without_scheme(filter);
        assert_eq!(debug(&list), filtered_debug_output);
    }
}

#[test]
fn deprioritize_bad_proxy_chains_empty_map() {
    // Call DeprioritizeBadProxyChains with an empty map -- should have no effect.
    let mut list = three_proxies();
    let retry_info_map = ProxyRetryInfoMap::new();
    list.deprioritize_bad_proxy_chains(&retry_info_map, now(), false);
    assert_eq!(
        debug(&list),
        "PROXY foopy1:80;PROXY foopy2:80;PROXY foopy3:80"
    );
}

#[test]
fn deprioritize_bad_proxy_chains_some_bad() {
    // Call DeprioritizeBadProxyChains with 2 of the three chains marked as bad.
    // These proxies should be retried last.
    let mut list = three_proxies();
    let mut retry_info_map = ProxyRetryInfoMap::new();
    retry_info_map.insert(http("foopy1:80"), get_proxy_retry_info());
    retry_info_map.insert(http("foopy3:80"), get_proxy_retry_info());

    list.deprioritize_bad_proxy_chains(&retry_info_map, now(), false);

    assert_eq!(
        debug(&list),
        "PROXY foopy2:80;PROXY foopy1:80;PROXY foopy3:80"
    );
}

#[test]
fn deprioritize_bad_proxy_chains_all_bad() {
    // Call DeprioritizeBadProxyChains where ALL of the chains are marked as bad.
    // This should have no effect on the order.
    let mut list = three_proxies();
    let mut retry_info_map = ProxyRetryInfoMap::new();
    retry_info_map.insert(http("foopy1:80"), get_proxy_retry_info());
    retry_info_map.insert(http("foopy2:80"), get_proxy_retry_info());
    retry_info_map.insert(http("foopy3:80"), get_proxy_retry_info());

    list.deprioritize_bad_proxy_chains(&retry_info_map, now(), false);

    assert_eq!(
        debug(&list),
        "PROXY foopy1:80;PROXY foopy2:80;PROXY foopy3:80"
    );
}

#[test]
fn deprioritize_bad_proxy_chains_remove_bad() {
    // Call DeprioritizeBadProxyChains with 2 of the three chains marked as bad.
    // These proxies should be removed from the list.
    let mut list = three_proxies();
    let mut retry_info_map = ProxyRetryInfoMap::new();
    retry_info_map.insert(http("foopy1:80"), get_proxy_retry_info());
    retry_info_map.insert(http("foopy3:80"), get_proxy_retry_info());

    list.deprioritize_bad_proxy_chains(&retry_info_map, now(), true);

    assert_eq!(debug(&list), "PROXY foopy2:80");
}

#[test]
fn fallback_basic() {
    // Falling back should put the first proxy on the retry list.
    let mut list = three_proxies();
    let mut retry_info_map = ProxyRetryInfoMap::new();
    let proxy_chain = http("foopy1:80");
    list.fallback(
        &mut retry_info_map,
        ERR_PROXY_CONNECTION_FAILED,
        now(),
        &NoopNetLog,
    );
    assert!(retry_info_map.contains_key(&proxy_chain));
    assert_eq!(
        retry_info_map[&proxy_chain].net_error,
        ERR_PROXY_CONNECTION_FAILED
    );
    assert!(!retry_info_map.contains_key(&http("foopy2:80")));
    assert!(!retry_info_map.contains_key(&http("foopy3:80")));
}

#[test]
fn fallback_no_network_error() {
    // Falling back should put the first proxy on the retry list, even if there
    // was no network error.
    let mut list = three_proxies();
    let mut retry_info_map = ProxyRetryInfoMap::new();
    let proxy_chain = http("foopy1:80");
    list.fallback(&mut retry_info_map, OK, now(), &NoopNetLog);
    assert!(retry_info_map.contains_key(&proxy_chain));
    assert_eq!(retry_info_map[&proxy_chain].net_error, OK);
    assert!(!retry_info_map.contains_key(&http("foopy2:80")));
    assert!(!retry_info_map.contains_key(&http("foopy3:80")));
}

#[test]
fn fallback_direct() {
    // If the first proxy is DIRECT, nothing is added to the retry list.
    let mut list = ProxyList::new();
    let mut retry_info_map = ProxyRetryInfoMap::new();
    list.set_from_pac_string(&TestDeps, "DIRECT;PROXY foopy2:80;PROXY foopy3:80");
    list.fallback(&mut retry_info_map, OK, now(), &NoopNetLog);
    assert!(!retry_info_map.contains_key(&http("foopy2:80")));
    assert!(!retry_info_map.contains_key(&http("foopy3:80")));
}

#[test]
fn fallback_retry_info_exists() {
    // The mock clock of the C++ test is `now`, advanced by hand.
    let mut retry_info_map = ProxyRetryInfoMap::new();
    let proxy_chain = http("foopy1:80");
    let default_retry_delay = TimeDelta::from_minutes(5);
    let start = now();

    // If the bad proxy is already on the retry list, and the newly specified
    // retry info would cause the proxy to be retried later than the old retry
    // info, then the old retry info should be replaced with the new retry info.
    {
        let mut list = three_proxies();
        // First, mark the proxy as bad.
        list.fallback(&mut retry_info_map, OK, start, &NoopNetLog);
        let later = start + TimeDelta::from_minutes(1);
        assert_eq!(
            retry_info_map[&proxy_chain].bad_until,
            later + default_retry_delay - TimeDelta::from_minutes(1)
        );
    }

    let mut list = three_proxies();
    // Next, mark the same proxy as bad. This call should replace the existing
    // retry info with the new retry info.
    let later = start + TimeDelta::from_minutes(1);
    list.fallback(
        &mut retry_info_map,
        ERR_PROXY_CONNECTION_FAILED,
        later,
        &NoopNetLog,
    );
    assert!(retry_info_map.contains_key(&proxy_chain));
    assert_eq!(
        retry_info_map[&proxy_chain].net_error,
        ERR_PROXY_CONNECTION_FAILED
    );
    assert_eq!(
        retry_info_map[&proxy_chain].bad_until,
        later + default_retry_delay
    );
    assert!(!retry_info_map.contains_key(&http("foopy2:80")));
    assert!(!retry_info_map.contains_key(&http("foopy3:80")));
}

#[test]
fn to_pac_string() {
    let mut list = ProxyList::new();
    list.add_proxy_chain(scheme_host_port(Scheme::Https, "foo", 443));
    assert_eq!(list.to_pac_string().as_deref(), Some("HTTPS foo:443"));
}

#[test]
fn to_debug_string() {
    let mut list = ProxyList::new();
    list.add_proxy_chain(scheme_host_port(Scheme::Https, "foo", 443));
    assert_eq!(debug(&list), "HTTPS foo:443");
}

#[test]
fn to_value() {
    let mut list = ProxyList::new();
    list.add_proxy_chain(scheme_host_port(Scheme::Https, "foo", 443));

    let expected = Value::List(vec![Value::String("[https://foo:443]".to_string())]);

    assert_eq!(list.to_value(), expected);
}

// The following tests are for builds where multi-proxy chains are permitted
// (`ENABLE_BRACKETED_PROXY_URIS`), and where QUIC proxies are supported.

fn multi_chain(servers: Vec<ProxyServer>) -> ProxyChain {
    ProxyChain::from_list(servers)
}

fn server(scheme: Scheme, host: &str, port: u16) -> ProxyServer {
    ProxyServer::new(
        scheme,
        net_base_s2::host_port_pair::HostPortPair::new(host, port),
    )
}

#[test]
fn multi_proxy_chain_remove_proxies_without_scheme_with_proxy_chains() {
    let proxy_chain_foo_https = multi_chain(vec![
        server(Scheme::Https, "foo-a", 443),
        server(Scheme::Https, "foo-b", 443),
    ]);
    let proxy_chain_bar_mixed = multi_chain(vec![
        server(Scheme::Quic, "bar-a", 443),
        server(Scheme::Https, "bar-b", 443),
    ]);
    let proxy_chain_grault_socks = scheme_host_port(Scheme::Socks4, "grault", 443);

    let mut list = ProxyList::new();
    list.add_proxy_chain(proxy_chain_foo_https.clone());
    list.add_proxy_chain(proxy_chain_bar_mixed);
    list.add_proxy_chain(proxy_chain_grault_socks);
    list.add_proxy_chain(ProxyChain::direct());

    // Remove anything that isn't entirely HTTPS.
    list.remove_proxies_without_scheme(Scheme::Https as i32);

    let expected = vec![proxy_chain_foo_https, ProxyChain::direct()];
    assert_eq!(list.all_chains(), expected.as_slice());
}

/// `ToPacString` should only be called if the list contains no multi-proxy
/// chains. In C++ it CHECKs. Here it returns `None` instead.
#[test]
fn multi_proxy_chain_to_pac_string() {
    let mut list = ProxyList::new();
    list.add_proxy_chain(scheme_host_port(Scheme::Https, "foo", 443));
    assert_eq!(list.to_pac_string().as_deref(), Some("HTTPS foo:443"));
    // ToPacString should fail for proxy chains.
    list.add_proxy_chain(multi_chain(vec![
        server(Scheme::Https, "foo-a", 443),
        server(Scheme::Https, "foo-b", 443),
    ]));
    assert_eq!(list.to_pac_string(), None);
}

#[test]
fn multi_proxy_chain_to_debug_string() {
    let mut list = ProxyList::new();
    list.add_proxy_chain(scheme_host_port(Scheme::Https, "foo", 443));
    list.add_proxy_chain(multi_chain(vec![
        server(Scheme::Https, "foo-a", 443),
        server(Scheme::Https, "foo-b", 443),
    ]));

    assert_eq!(
        debug(&list),
        "HTTPS foo:443;[https://foo-a:443, https://foo-b:443]"
    );
}

#[test]
fn multi_proxy_chain_to_value() {
    let mut list = ProxyList::new();
    list.add_proxy_chain(scheme_host_port(Scheme::Https, "foo", 443));
    list.add_proxy_chain(multi_chain(vec![
        server(Scheme::Https, "foo-a", 443),
        server(Scheme::Https, "foo-b", 443),
    ]));

    let expected = Value::List(vec![
        Value::String("[https://foo:443]".to_string()),
        Value::String("[https://foo-a:443, https://foo-b:443]".to_string()),
    ]);

    assert_eq!(list.to_value(), expected);
}
