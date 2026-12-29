// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/proxy_chain.h` and `net/base/proxy_chain.cc`.
//!
//! A [`ProxyChain`] is a list of proxies, or a direct connection (an empty
//! list), or an invalid chain (no list). The C++ methods that crash on an
//! invalid chain return `Option` here.

use crate::host_port_pair::HostPortPair;
use crate::proxy_server::{PickleReader, PickleWriter, ProxyDeps, ProxyServer, Scheme};
use crate::proxy_string_util::proxy_server_to_proxy_uri;

/// `ENABLE_QUIC_PROXY_SUPPORT`: QUIC proxies are allowed. The value of the
/// build flag is not in this tree. It is on here, as in the Chromium default.
pub const ENABLE_QUIC_PROXY_SUPPORT: bool = true;

/// `ENABLE_BRACKETED_PROXY_URIS`: multi-proxy chains are allowed. The value of
/// the build flag is not in this tree. It is on here.
pub const ENABLE_BRACKETED_PROXY_URIS: bool = true;

/// `net::ProxyChain`: the proxies that a request goes through. Each proxy is
/// reached through the one before it.
///
/// The fields are in the order of the C++ class, so that the derived order is
/// the C++ `operator<=>`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProxyChain {
    /// `None` for an invalid chain. An empty list is a direct connection.
    proxy_server_list: Option<Vec<ProxyServer>>,
    opaque_data: Option<i32>,
}

impl ProxyChain {
    /// `net::ProxyChain::ProxyChain()`: an invalid chain.
    pub fn new() -> ProxyChain {
        ProxyChain::default()
    }

    /// `net::ProxyChain::ProxyChain(scheme, host_port_pair)`: a chain of one
    /// proxy.
    pub fn from_scheme_and_host(scheme: Scheme, host_port_pair: HostPortPair) -> ProxyChain {
        ProxyChain::from_server(ProxyServer::new(scheme, host_port_pair))
    }

    /// `net::ProxyChain::ProxyChain(ProxyServer)`: a chain of one proxy.
    pub fn from_server(proxy_server: ProxyServer) -> ProxyChain {
        ProxyChain::from_list(vec![proxy_server])
    }

    /// `net::ProxyChain::ProxyChain(std::vector<ProxyServer>)`. An invalid list
    /// gives an invalid chain.
    pub fn from_list(proxy_server_list: Vec<ProxyServer>) -> ProxyChain {
        let mut chain = ProxyChain {
            proxy_server_list: Some(proxy_server_list),
            opaque_data: None,
        };
        if !chain.is_valid_internal() {
            chain.proxy_server_list = None;
        }
        chain
    }

    /// The private constructor with opaque data. An invalid list gives the
    /// invalid chain, with no opaque data either.
    fn from_list_with_opaque(
        proxy_server_list: Vec<ProxyServer>,
        opaque_data: Option<i32>,
    ) -> ProxyChain {
        let chain = ProxyChain {
            proxy_server_list: Some(proxy_server_list),
            opaque_data,
        };
        if !chain.is_valid_internal() {
            return ProxyChain::new();
        }
        chain
    }

    /// `net::ProxyChain::FromSchemeHostAndPort` with the port as text.
    pub fn from_scheme_host_and_port_str(
        deps: &dyn ProxyDeps,
        scheme: Scheme,
        host: &str,
        port_str: &str,
    ) -> ProxyChain {
        ProxyChain::from_server(ProxyServer::from_scheme_host_and_port_str(
            deps, scheme, host, port_str,
        ))
    }

    /// `net::ProxyChain::FromSchemeHostAndPort` with the port as a number.
    pub fn from_scheme_host_and_port(
        deps: &dyn ProxyDeps,
        scheme: Scheme,
        host: &str,
        port: Option<u16>,
    ) -> ProxyChain {
        ProxyChain::from_server(ProxyServer::from_scheme_host_and_port(
            deps, scheme, host, port,
        ))
    }

    /// `net::ProxyChain::Direct`: a direct connection, which is an empty list.
    pub fn direct() -> ProxyChain {
        ProxyChain::from_list(Vec::new())
    }

    /// `net::ProxyChain::WithOpaqueData`.
    pub fn with_opaque_data(proxy_server_list: Vec<ProxyServer>, opaque_data: i32) -> ProxyChain {
        ProxyChain::from_list_with_opaque(proxy_server_list, Some(opaque_data))
    }

    /// `net::ProxyChain::InitFromPickle`. Returns `None` if the pickle is not a
    /// valid chain.
    pub fn init_from_pickle(
        deps: &dyn ProxyDeps,
        pickle_iter: &mut dyn PickleReader,
    ) -> Option<ProxyChain> {
        // The deprecated `ip_protection_chain_id` is read and discarded, to keep
        // the chains that are persisted in the HTTP cache readable.
        pickle_iter.read_int()?;
        let chain_length = pickle_iter.read_length()?;
        let mut proxy_server_list = Vec::new();
        for _ in 0..chain_length {
            let proxy_server = ProxyServer::create_from_pickle(deps, pickle_iter);
            // An invalid proxy makes the whole chain invalid. C++ reads on, and
            // a damaged length then costs memory for up to 2^31 proxies.
            if !proxy_server.is_valid() {
                return None;
            }
            proxy_server_list.push(proxy_server);
        }
        let chain = ProxyChain::from_list(proxy_server_list);
        if !chain.is_valid() {
            return None;
        }
        Some(chain)
    }

    /// `net::ProxyChain::Persist`. C++ requires a valid chain. Here an invalid
    /// chain is written as an empty chain, so that the pickle is still readable.
    pub fn persist(&self, pickle: &mut dyn PickleWriter) {
        debug_assert!(self.is_valid());
        // A dummy value (-1) for the removed `ip_protection_chain_id` field.
        pickle.write_int(-1);
        let length = self.length();
        if length > (i32::MAX as usize) - 1 {
            pickle.write_int(0);
            return;
        }
        pickle.write_int(length as i32);
        for proxy_server in self.proxy_server_list.iter().flatten() {
            proxy_server.persist(pickle);
        }
    }

    /// `net::ProxyChain::GetProxyServer`. `None` if `chain_index` is out of
    /// range, or the chain is invalid. C++ crashes in those cases.
    pub fn get_proxy_server(&self, chain_index: usize) -> Option<&ProxyServer> {
        self.proxy_server_list.as_ref()?.get(chain_index)
    }

    /// `net::ProxyChain::proxy_servers`. `None` for an invalid chain.
    pub fn proxy_servers(&self) -> Option<&[ProxyServer]> {
        self.proxy_server_list.as_deref()
    }

    /// `net::ProxyChain::SplitLast`: the chain without its last proxy, and that
    /// proxy. `None` for an invalid or empty chain.
    pub fn split_last(&self) -> Option<(ProxyChain, &ProxyServer)> {
        let list = self.proxy_server_list.as_ref()?;
        let (last, rest) = list.split_last()?;
        let new_chain = ProxyChain::from_list_with_opaque(rest.to_vec(), self.opaque_data);
        if !new_chain.is_valid() {
            return None;
        }
        Some((new_chain, last))
    }

    /// `net::ProxyChain::Prefix`: the first `len` proxies. `None` for an invalid
    /// chain, or a `len` that is too long.
    pub fn prefix(&self, len: usize) -> Option<ProxyChain> {
        let list = self.proxy_server_list.as_ref()?;
        let rest = list.get(..len)?;
        let new_chain = ProxyChain::from_list_with_opaque(rest.to_vec(), self.opaque_data);
        if !new_chain.is_valid() {
            return None;
        }
        Some(new_chain)
    }

    /// `net::ProxyChain::First`: the first proxy. `None` if there is none.
    pub fn first(&self) -> Option<&ProxyServer> {
        self.proxy_server_list.as_ref()?.first()
    }

    /// `net::ProxyChain::Last`: the last proxy. `None` if there is none.
    pub fn last(&self) -> Option<&ProxyServer> {
        self.proxy_server_list.as_ref()?.last()
    }

    /// `net::ProxyChain::proxy_servers_if_valid`.
    pub fn proxy_servers_if_valid(&self) -> Option<&Vec<ProxyServer>> {
        self.proxy_server_list.as_ref()
    }

    /// `net::ProxyChain::length`: the number of proxies. 0 for a direct or an
    /// invalid chain.
    pub fn length(&self) -> usize {
        self.proxy_server_list.as_ref().map_or(0, Vec::len)
    }

    /// `net::ProxyChain::is_multi_proxy`.
    pub fn is_multi_proxy(&self) -> bool {
        self.length() > 1
    }

    /// `net::ProxyChain::is_single_proxy`.
    pub fn is_single_proxy(&self) -> bool {
        self.length() == 1
    }

    /// `net::ProxyChain::is_direct`: a valid chain with no proxies.
    pub fn is_direct(&self) -> bool {
        self.proxy_server_list.as_ref().is_some_and(Vec::is_empty)
    }

    /// `net::ProxyChain::AnyProxy`: whether any proxy in the chain matches.
    pub fn any_proxy(&self, predicate: impl Fn(&ProxyServer) -> bool) -> bool {
        self.proxy_server_list
            .as_ref()
            .is_some_and(|list| list.iter().any(predicate))
    }

    /// `net::ProxyChain::is_get_to_proxy_allowed`: a single HTTP or HTTPS proxy.
    pub fn is_get_to_proxy_allowed(&self) -> bool {
        self.is_single_proxy()
            && self
                .first()
                .is_some_and(|first| first.is_http() || first.is_https())
    }

    /// `net::ProxyChain::IsValid`.
    pub fn is_valid(&self) -> bool {
        self.proxy_server_list.is_some()
    }

    /// `net::ProxyChain::opaque_data`.
    pub fn opaque_data(&self) -> Option<i32> {
        self.opaque_data
    }

    /// `net::ProxyChain::ToDebugString`.
    pub fn to_debug_string(&self) -> String {
        let Some(list) = self.proxy_server_list.as_ref() else {
            return "INVALID PROXY CHAIN".to_string();
        };
        let mut debug_string = if list.is_empty() {
            "direct://".to_string()
        } else {
            String::new()
        };
        for proxy_server in list {
            if !debug_string.is_empty() {
                debug_string.push_str(", ");
            }
            debug_string.push_str(&proxy_server_to_proxy_uri(proxy_server).unwrap_or_default());
        }
        let mut result = format!("[{debug_string}]");
        if let Some(opaque) = self.opaque_data {
            result.push_str(&format!(" (Opaque data {opaque})"));
        }
        result
    }

    /// `net::ProxyChain::IsValidInternal`.
    fn is_valid_internal(&self) -> bool {
        let Some(list) = self.proxy_server_list.as_ref() else {
            return false;
        };
        if list.is_empty() {
            // Direct.
            return true;
        }
        let should_allow_quic = ENABLE_QUIC_PROXY_SUPPORT;
        if let [single] = list.as_slice() {
            let is_valid = single.is_valid();
            if single.is_quic() {
                return is_valid && should_allow_quic;
            }
            return is_valid;
        }
        if !ENABLE_BRACKETED_PROXY_URIS {
            return false;
        }
        // A chain is zero or more QUIC proxies, then zero or more HTTPS proxies.
        let mut seen_quic = false;
        let mut seen_https = false;
        for proxy_server in list {
            if proxy_server.is_quic() {
                if seen_https {
                    // QUIC cannot follow HTTPS.
                    return false;
                }
                seen_quic = true;
            } else if proxy_server.is_https() {
                seen_https = true;
            } else {
                return false;
            }
        }
        !seen_quic || should_allow_quic
    }
}

impl std::fmt::Display for ProxyChain {
    /// `operator<<`: the debug string.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_debug_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host_port_pair::{Authority, UrlAuthority};
    use third_party_api::icu::Idna;

    /// Deps for the tests. The authority parser is empty, because the tests
    /// below do not parse URIs: proxies are built with `server()`. The IDNA
    /// mapping leaves ASCII hosts as they are.
    struct TestDeps;

    impl UrlAuthority for TestDeps {
        fn parse_authority(&self, _spec: &str) -> Authority {
            Authority::default()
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

    /// A test case: scheme, host, port, port text, expected host, expected port.
    type Case = (
        Scheme,
        &'static str,
        Option<u16>,
        &'static str,
        &'static str,
        u16,
    );

    /// A proxy with `scheme`, `host` and `port`. It stands for the C++
    /// `ProxyUriToProxyServer("host:port", scheme)`.
    fn server(scheme: Scheme, host: &str, port: u16) -> ProxyServer {
        ProxyServer::from_scheme_host_and_port(&TestDeps, scheme, host, Some(port))
    }

    fn chain_of(servers: Vec<ProxyServer>) -> ProxyChain {
        ProxyChain::from_list(servers)
    }

    #[test]
    fn default_constructor() {
        assert!(!ProxyChain::new().is_valid());
    }

    #[test]
    fn constructors_and_copies() {
        let servers = vec![
            server(Scheme::Https, "foo", 555),
            server(Scheme::Https, "foo", 666),
        ];
        let proxy_chain = chain_of(servers);
        let copy = proxy_chain.clone();
        assert_eq!(proxy_chain, copy);
    }

    #[test]
    fn direct_proxy() {
        let proxy_chain1 = ProxyChain::direct();
        let proxy_chain2 = ProxyChain::from_list(Vec::new());
        assert_eq!(proxy_chain1, proxy_chain2);
        assert!(proxy_chain1.is_valid());
        assert!(proxy_chain1.is_direct());
        assert!(!proxy_chain1.is_single_proxy());
        assert!(!proxy_chain1.is_multi_proxy());
        assert_eq!(proxy_chain1.length(), 0);
        assert_eq!(proxy_chain1.proxy_servers(), Some(&[][..]));
    }

    #[test]
    fn display_is_the_debug_string() {
        let proxy_chain =
            ProxyChain::from_scheme_host_and_port(&TestDeps, Scheme::Http, "foo", Some(80));
        assert_eq!(proxy_chain.to_string(), "[foo:80]");
    }

    #[test]
    fn to_debug_string() {
        let proxy_chain1 = ProxyChain::from_server(server(Scheme::Socks5, "foo", 333));
        assert_eq!(proxy_chain1.to_debug_string(), "[socks5://foo:333]");
        assert_eq!(ProxyChain::direct().to_debug_string(), "[direct://]");
        assert_eq!(ProxyChain::new().to_debug_string(), "INVALID PROXY CHAIN");
        let proxy_chain2 = chain_of(vec![
            server(Scheme::Https, "foo", 444),
            server(Scheme::Https, "foo", 555),
        ]);
        assert_eq!(
            proxy_chain2.to_debug_string(),
            "[https://foo:444, https://foo:555]"
        );
        let with_opaque =
            ProxyChain::with_opaque_data(vec![server(Scheme::Https, "foo", 555)], 123);
        assert_eq!(
            with_opaque.to_debug_string(),
            "[https://foo:555] (Opaque data 123)"
        );
    }

    #[test]
    fn from_scheme_host_and_port() {
        // (scheme, host, port, port text, expected host, expected port)
        let cases: [Case; 19] = [
            (Scheme::Http, "foopy", Some(80), "80", "foopy", 80),
            (Scheme::Http, "foopy", Some(10), "10", "foopy", 10),
            (Scheme::Http, "foopy", Some(0), "0", "foopy", 0),
            (Scheme::Http, "FoOpY", Some(80), "80", "foopy", 80),
            (Scheme::Http, "1.2.3.4", Some(80), "80", "1.2.3.4", 80),
            (
                Scheme::Http,
                "[3ffe:2a00:100:7031::1]",
                Some(80),
                "80",
                "[3ffe:2a00:100:7031::1]",
                80,
            ),
            (
                Scheme::Http,
                "3ffe:2a00:100:7031::1",
                Some(80),
                "80",
                "[3ffe:2a00:100:7031::1]",
                80,
            ),
            (
                Scheme::Http,
                "FEDC:BA98:7654:3210:FEDC:BA98:7654:3210",
                Some(80),
                "80",
                "[fedc:ba98:7654:3210:fedc:ba98:7654:3210]",
                80,
            ),
            (
                Scheme::Http,
                "::192.9.5.5",
                Some(80),
                "80",
                "[::c009:505]",
                80,
            ),
            (Scheme::Https, "foopy", Some(111), "111", "foopy", 111),
            (Scheme::Socks4, "foopy", Some(111), "111", "foopy", 111),
            (Scheme::Socks5, "foopy", Some(111), "111", "foopy", 111),
            (Scheme::Http, "foopy", None, "", "foopy", 80),
            (Scheme::Https, "foopy", None, "", "foopy", 443),
            (Scheme::Socks4, "foopy", None, "", "foopy", 1080),
            (Scheme::Socks5, "foopy", None, "", "foopy", 1080),
            (Scheme::Http, "127.1", Some(80), "80", "127.0.0.1", 80),
            (Scheme::Http, "0x7F.0x1", Some(80), "80", "127.0.0.1", 80),
            (Scheme::Http, "0177.01", Some(80), "80", "127.0.0.1", 80),
        ];
        for (scheme, host, port, port_str, expected_host, expected_port) in cases {
            let chain = ProxyChain::from_scheme_host_and_port(&TestDeps, scheme, host, port);
            let proxy = chain.first().cloned().unwrap_or_default();
            assert!(proxy.is_valid(), "{host}");
            assert_eq!(proxy.scheme(), scheme);
            assert_eq!(proxy.get_host(), expected_host);
            assert_eq!(proxy.get_port(), expected_port);
            let from_string =
                ProxyChain::from_scheme_host_and_port_str(&TestDeps, scheme, host, port_str);
            assert_eq!(from_string.first(), Some(&proxy));
        }
    }

    #[test]
    fn invalid_hostname_and_port() {
        for host in [
            "",
            "[]",
            "[foo]",
            "foo:",
            "foo:80",
            ":",
            "http://foo",
            "3ffe:2a00:100:7031::1]",
            "[3ffe:2a00:100:7031::1",
            "foo.80",
        ] {
            assert!(
                !ProxyChain::from_scheme_host_and_port(&TestDeps, Scheme::Http, host, Some(80))
                    .is_valid(),
                "{host}"
            );
        }
        for port in ["-1", "65536", "foo", "0x35"] {
            assert!(
                !ProxyChain::from_scheme_host_and_port_str(&TestDeps, Scheme::Http, "foopy", port)
                    .is_valid(),
                "{port}"
            );
        }
    }

    #[test]
    fn single_proxy_chain() {
        let proxy_server = server(Scheme::Https, "foo", 333);
        let servers = vec![proxy_server.clone()];
        let proxy = chain_of(servers.clone());
        assert!(!proxy.is_direct());
        assert!(proxy.is_single_proxy());
        assert!(!proxy.is_multi_proxy());
        assert_eq!(proxy.proxy_servers(), Some(&servers[..]));
        assert_eq!(proxy.length(), 1);
        assert_eq!(proxy.get_proxy_server(0), Some(&proxy_server));
    }

    #[test]
    fn split_last() {
        let s1 = server(Scheme::Https, "foo", 333);
        let s2 = server(Scheme::Https, "foo", 444);
        let s3 = server(Scheme::Https, "foo", 555);
        let chain1 = chain_of(vec![s1.clone()]);
        assert_eq!(chain1.split_last(), Some((ProxyChain::direct(), &s1)));
        let chain2 = chain_of(vec![s1.clone(), s2.clone()]);
        assert_eq!(chain2.split_last(), Some((chain_of(vec![s1.clone()]), &s2)));
        let chain3 = chain_of(vec![s1.clone(), s2.clone(), s3.clone()]);
        assert_eq!(chain3.split_last(), Some((chain_of(vec![s1, s2]), &s3)));
    }

    #[test]
    fn prefix() {
        let s1 = server(Scheme::Https, "foo", 333);
        let s2 = server(Scheme::Https, "foo", 444);
        let s3 = server(Scheme::Https, "foo", 555);
        let empty = ProxyChain::direct();
        assert_eq!(empty.prefix(0), Some(empty.clone()));
        let single = chain_of(vec![s1.clone()]);
        assert_eq!(single.prefix(0), Some(empty.clone()));
        assert_eq!(single.prefix(1), Some(single.clone()));
        let double = chain_of(vec![s1.clone(), s2.clone()]);
        assert_eq!(double.prefix(0), Some(empty.clone()));
        assert_eq!(double.prefix(1), Some(single.clone()));
        assert_eq!(double.prefix(2), Some(double.clone()));
        let triple = chain_of(vec![s1, s2, s3]);
        assert_eq!(triple.prefix(1), Some(single));
        assert_eq!(triple.prefix(2), Some(double));
        assert_eq!(triple.prefix(3), Some(triple.clone()));
        assert_eq!(triple.prefix(4), None);
    }

    #[test]
    fn first_and_last() {
        let s1 = server(Scheme::Https, "foo", 333);
        let s2 = server(Scheme::Https, "foo", 444);
        let chain = chain_of(vec![s1.clone()]);
        assert_eq!(chain.first(), Some(&s1));
        assert_eq!(chain.last(), Some(&s1));
        let chain = chain_of(vec![s1.clone(), s2.clone()]);
        assert_eq!(chain.first(), Some(&s1));
        assert_eq!(chain.last(), Some(&s2));
    }

    #[test]
    fn with_opaque_data() {
        assert_eq!(ProxyChain::direct().opaque_data(), None);
        let chain2 = chain_of(vec![
            server(Scheme::Https, "foo", 555),
            server(Scheme::Https, "foo", 666),
        ]);
        assert_eq!(chain2.opaque_data(), None);
        let with1 = ProxyChain::with_opaque_data(Vec::new(), 123);
        assert_eq!(with1.opaque_data(), Some(123));
        assert_eq!(
            with1.proxy_servers_if_valid().map(Vec::is_empty),
            Some(true)
        );
        assert_eq!(with1.clone(), with1.clone());
        let servers = vec![server(Scheme::Https, "foo", 555)];
        let with2 = ProxyChain::with_opaque_data(servers.clone(), 333);
        assert_eq!(with2.opaque_data(), Some(333));
        assert_eq!(with2.proxy_servers_if_valid(), Some(&servers));
    }

    #[test]
    fn is_get_to_proxy_allowed() {
        let https1 = server(Scheme::Https, "foo", 333);
        let https2 = server(Scheme::Https, "foo", 444);
        let http = server(Scheme::Http, "foo", 555);
        let socks = server(Scheme::Socks4, "foo", 666);
        assert!(!ProxyChain::direct().is_get_to_proxy_allowed());
        assert!(chain_of(vec![https1.clone()]).is_get_to_proxy_allowed());
        assert!(chain_of(vec![http]).is_get_to_proxy_allowed());
        assert!(!chain_of(vec![socks]).is_get_to_proxy_allowed());
        assert!(!chain_of(vec![https1, https2]).is_get_to_proxy_allowed());
    }

    #[test]
    fn is_valid() {
        // A direct chain is valid.
        assert!(ProxyChain::direct().is_valid());
        let https1 = server(Scheme::Https, "foo", 444);
        let https2 = server(Scheme::Https, "foo", 555);
        let quic1 = server(Scheme::Quic, "foo", 666);
        let quic2 = server(Scheme::Quic, "foo", 777);
        let socks = server(Scheme::Socks5, "foo", 777);
        assert!(chain_of(vec![https1.clone()]).is_valid());
        // Invalid chains: QUIC cannot follow HTTPS, and SOCKS is not allowed in a chain.
        assert!(!chain_of(vec![https1.clone(), quic2.clone()]).is_valid());
        assert!(!chain_of(vec![
            https1.clone(),
            https2.clone(),
            quic1.clone(),
            quic2.clone()
        ])
        .is_valid());
        assert!(!chain_of(vec![socks.clone(), https1.clone()]).is_valid());
        assert!(!chain_of(vec![socks.clone(), https1.clone(), https2.clone()]).is_valid());
        assert!(!chain_of(vec![https1.clone(), socks.clone()]).is_valid());
        assert!(!chain_of(vec![https1.clone(), https2.clone(), socks]).is_valid());
        assert_eq!(
            chain_of(vec![https1.clone(), https2.clone()]).is_valid(),
            ENABLE_BRACKETED_PROXY_URIS
        );
        assert_eq!(
            chain_of(vec![quic1.clone()]).is_valid(),
            ENABLE_QUIC_PROXY_SUPPORT
        );
        assert_eq!(
            chain_of(vec![quic1.clone(), https1.clone()]).is_valid(),
            ENABLE_QUIC_PROXY_SUPPORT && ENABLE_BRACKETED_PROXY_URIS
        );
        // With opaque data, an invalid list is still an invalid chain.
        assert!(!ProxyChain::with_opaque_data(vec![https1, quic2], 123).is_valid());
    }

    #[test]
    fn unequal_chains_are_ordered_consistently() {
        // Ordered proxy chains, as in the C++ test.
        let mut proxy_chain_list = vec![
            ProxyChain::new(),
            ProxyChain::direct(),
            ProxyChain::from_server(server(Scheme::Http, "foo", 333)),
            ProxyChain::from_server(server(Scheme::Http, "foo", 444)),
            ProxyChain::from_server(server(Scheme::Socks4, "foo", 33)),
            ProxyChain::from_server(server(Scheme::Http, "foo", 33)),
            ProxyChain::from_list(vec![server(Scheme::Http, "bar", 33)]),
        ];
        proxy_chain_list.push(chain_of(vec![
            server(Scheme::Https, "foo", 555),
            server(Scheme::Https, "foo", 666),
        ]));
        let mut sorted = proxy_chain_list.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), proxy_chain_list.len());
        for (i, a) in sorted.iter().enumerate() {
            for (j, b) in sorted.iter().enumerate() {
                assert_eq!(a < b, i < j);
                assert_eq!(a == b, i == j);
            }
        }
    }

    #[test]
    fn equal_chains() {
        let proxy_server = server(Scheme::Http, "foo", 11);
        let proxy_chain1 = ProxyChain::from_server(proxy_server.clone());
        let proxy_chain2 = chain_of(vec![proxy_server]);
        let proxy_chain3 =
            ProxyChain::from_scheme_and_host(Scheme::Http, HostPortPair::new("foo", 11));
        assert_eq!(proxy_chain1, proxy_chain2);
        assert_eq!(proxy_chain2, proxy_chain3);
        assert!(!(proxy_chain1 < proxy_chain2));
        assert!(!(proxy_chain2 < proxy_chain3));
    }

    #[test]
    fn multi_proxy_chain() {
        if !ENABLE_BRACKETED_PROXY_URIS {
            return;
        }
        let proxy_server1 = server(Scheme::Https, "foo", 333);
        let proxy_server2 = server(Scheme::Https, "foo", 444);
        let proxy_server3 = server(Scheme::Https, "foo", 555);
        let servers = vec![
            proxy_server1.clone(),
            proxy_server2.clone(),
            proxy_server3.clone(),
        ];
        let proxy = chain_of(servers.clone());
        assert!(!proxy.is_direct());
        assert!(!proxy.is_single_proxy());
        assert!(proxy.is_multi_proxy());
        assert_eq!(proxy.proxy_servers(), Some(&servers[..]));
        assert_eq!(proxy.length(), 3);
        assert_eq!(proxy.get_proxy_server(0), Some(&proxy_server1));
        assert_eq!(proxy.get_proxy_server(1), Some(&proxy_server2));
        assert_eq!(proxy.get_proxy_server(2), Some(&proxy_server3));
    }

    /// A pickle for the tests: the items in order. It stands for `base::Pickle`
    /// with the calls that proxies use. The bytes of the C++ format are not
    /// reproduced.
    #[derive(Default)]
    struct TestPickle {
        items: std::collections::VecDeque<Item>,
    }

    #[derive(Clone, Debug, PartialEq)]
    enum Item {
        Int(i32),
        Str(String),
    }

    impl PickleWriter for TestPickle {
        fn write_int(&mut self, value: i32) {
            self.items.push_back(Item::Int(value));
        }
        fn write_string(&mut self, value: &str) {
            self.items.push_back(Item::Str(value.to_string()));
        }
    }

    impl PickleReader for TestPickle {
        fn read_int(&mut self) -> Option<i32> {
            match self.items.pop_front()? {
                Item::Int(value) => Some(value),
                Item::Str(_) => None,
            }
        }
        fn read_length(&mut self) -> Option<usize> {
            usize::try_from(self.read_int()?).ok()
        }
        fn read_string(&mut self) -> Option<String> {
            match self.items.pop_front()? {
                Item::Str(value) => Some(value),
                Item::Int(_) => None,
            }
        }
    }

    #[test]
    fn pickle_direct() {
        let proxy_chain = ProxyChain::direct();
        let mut pickle = TestPickle::default();
        proxy_chain.persist(&mut pickle);
        assert_eq!(
            ProxyChain::init_from_pickle(&TestDeps, &mut pickle),
            Some(proxy_chain)
        );
    }

    /// A length that is larger than the data. Not in the C++ tests.
    #[test]
    fn unpickle_with_a_damaged_length() {
        let mut pickle = TestPickle::default();
        pickle.write_int(-1);
        pickle.write_int(i32::MAX);
        server(Scheme::Https, "foo", 443).persist(&mut pickle);
        assert_eq!(ProxyChain::init_from_pickle(&TestDeps, &mut pickle), None);
    }

    #[test]
    fn unpickle_invalid_proxy() {
        // A chain with an invalid proxy server.
        let mut pickle = TestPickle::default();
        pickle.write_int(-1);
        pickle.write_int(1);
        ProxyServer::default().persist(&mut pickle);
        assert_eq!(ProxyChain::init_from_pickle(&TestDeps, &mut pickle), None);
        assert!(pickle.items.is_empty());
    }
}
