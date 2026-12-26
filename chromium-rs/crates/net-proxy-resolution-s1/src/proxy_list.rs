// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_list.h` and `proxy_list.cc`.

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::Value;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::{ProxyDeps, ProxyServer, Scheme};
use net_base_s2::proxy_string_util::{
    pac_result_element_to_proxy_chain, proxy_server_to_pac_result_element, proxy_uri_to_proxy_chain,
};
use net_log_s1::net_log_event_type::NetLogEventType;

use crate::proxy_retry_info::{ProxyRetryInfo, ProxyRetryInfoMap};

/// The net log calls that `ProxyList::Fallback` makes, which the caller
/// supplies. `NetLogWithSource` is in another slice.
pub trait ProxyListNetLog {
    /// `NetLogWithSource::AddEventWithStringParams`.
    fn add_event_with_string_params(&self, event_type: NetLogEventType, name: &str, value: &str);
}

/// `net::ProxyList`: a prioritized list of proxy chains. It handles fallback
/// to lower-priority chains when more than one chain is given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProxyList {
    /// List of proxy chains.
    proxy_chains: Vec<ProxyChain>,
}

/// The default time before a failed chain is retried: 5 minutes.
const DEFAULT_RETRY_DELAY: TimeDelta = TimeDelta::from_minutes(5);

impl ProxyList {
    /// `ProxyList::ProxyList()`: an empty list.
    pub fn new() -> ProxyList {
        ProxyList::default()
    }

    /// `ProxyList::Set`: initializes the list from a semicolon-delimited list
    /// of proxy URIs. Multi-proxy chains cannot be represented in this format.
    pub fn set(&mut self, deps: &dyn ProxyDeps, proxy_uri_list: &str) {
        self.clear();
        for token in proxy_uri_list.split(';') {
            if token.is_empty() {
                continue;
            }
            let chain = proxy_uri_to_proxy_chain(deps, token, Scheme::Http, false);
            self.add_proxy_chain(chain);
        }
    }

    /// `ProxyList::SetSingleProxyChain`.
    pub fn set_single_proxy_chain(&mut self, proxy_chain: ProxyChain) {
        self.clear();
        self.add_proxy_chain(proxy_chain);
    }

    /// `ProxyList::SetSingleProxyServer`.
    pub fn set_single_proxy_server(&mut self, proxy_server: ProxyServer) {
        self.clear();
        self.add_proxy_server(proxy_server);
    }

    /// `ProxyList::AddProxyChain`. Malformed chains are silently discarded.
    pub fn add_proxy_chain(&mut self, proxy_chain: ProxyChain) {
        if proxy_chain.is_valid() {
            self.proxy_chains.push(proxy_chain);
        }
    }

    /// `ProxyList::AddProxyServer`.
    pub fn add_proxy_server(&mut self, proxy_server: ProxyServer) {
        self.add_proxy_chain(ProxyChain::from_server(proxy_server));
    }

    /// `ProxyList::DeprioritizeBadProxyChains`. `now` is `TimeTicks::Now()`.
    /// Known bad chains that are not yet due for a retry move to the end of
    /// the list, or are removed when `remove_bad_proxy_chains` is set.
    pub fn deprioritize_bad_proxy_chains(
        &mut self,
        proxy_retry_info: &ProxyRetryInfoMap,
        now: TimeTicks,
        remove_bad_proxy_chains: bool,
    ) {
        // Partition the proxy list in two:
        //   (1) the known bad proxy chains
        //   (2) everything else
        let mut good_chains: Vec<ProxyChain> = Vec::new();
        let mut bad_chains_to_try: Vec<ProxyChain> = Vec::new();

        for proxy_chain in &self.proxy_chains {
            let is_bad = proxy_retry_info
                .get(proxy_chain)
                .is_some_and(|bad_info| bad_info.bad_until >= now);
            if is_bad {
                // This proxy is bad and it's not time to retry.
                bad_chains_to_try.push(proxy_chain.clone());
            } else {
                good_chains.push(proxy_chain.clone());
            }
        }

        // "proxy_chains_ = good_chains + bad_proxies"
        self.proxy_chains = good_chains;
        if !remove_bad_proxy_chains {
            self.proxy_chains.extend(bad_chains_to_try);
        }
    }

    /// `ProxyList::RemoveProxiesWithoutScheme`. Removes each chain that has a
    /// server whose scheme is not in `scheme_bit_field`, a bit field of
    /// `Scheme` values.
    pub fn remove_proxies_without_scheme(&mut self, scheme_bit_field: i32) {
        self.proxy_chains.retain(|chain| {
            // Remove the chain if any of the component servers does not match
            // at least one scheme in `scheme_bit_field`.
            match chain.proxy_servers() {
                Some(servers) => servers
                    .iter()
                    .all(|server| scheme_bit_field & (server.scheme() as i32) != 0),
                None => true,
            }
        });
    }

    /// `ProxyList::Clear`.
    pub fn clear(&mut self) {
        self.proxy_chains.clear();
    }

    /// `ProxyList::IsEmpty`.
    pub fn is_empty(&self) -> bool {
        self.proxy_chains.is_empty()
    }

    /// `ProxyList::size`: the number of proxy chains.
    pub fn size(&self) -> usize {
        self.proxy_chains.len()
    }

    /// `ProxyList::Equals`: true if the two lists have the same chains.
    pub fn equals(&self, other: &ProxyList) -> bool {
        self.size() == other.size() && self.proxy_chains == other.proxy_chains
    }

    /// `ProxyList::First`. Panics in C++ on an empty list, so it returns
    /// `None` here.
    pub fn first(&self) -> Option<&ProxyChain> {
        self.proxy_chains.first()
    }

    /// `ProxyList::AllChains`.
    pub fn all_chains(&self) -> &[ProxyChain] {
        &self.proxy_chains
    }

    /// `ProxyList::SetFromPacString`. Parses a PAC result such as `"DIRECT"`,
    /// `"PROXY foopy1"` or `"PROXY foopy1; SOCKS4 foopy2:1188"`. Errors are
    /// discarded. An empty result becomes DIRECT.
    pub fn set_from_pac_string(&mut self, deps: &dyn ProxyDeps, pac_string: &str) {
        self.clear();
        for token in pac_string.split(';') {
            if token.is_empty() {
                continue;
            }
            let proxy_chain = pac_result_element_to_proxy_chain(deps, token);
            if proxy_chain.is_valid() {
                self.proxy_chains.push(proxy_chain);
            }
        }

        // If we failed to parse anything from the PAC results list, fall back
        // to DIRECT (this basically means an error in the PAC script).
        if self.proxy_chains.is_empty() {
            self.proxy_chains.push(ProxyChain::direct());
        }
    }

    /// `ProxyList::ToPacString`. Returns a PAC-style list such as
    /// `"PROXY xxx.xxx.xxx.xxx:xx; SOCKS yyy.yyy.yyy:yy"`. Only valid for lists
    /// without multi-proxy chains. Returns `None` for such a chain, where C++
    /// crashes.
    pub fn to_pac_string(&self) -> Option<String> {
        let mut proxy_list = String::new();
        for proxy_chain in &self.proxy_chains {
            if !proxy_list.is_empty() {
                proxy_list += ";";
            }
            if proxy_chain.is_multi_proxy() {
                return None;
            }
            if proxy_chain.is_direct() {
                proxy_list += "DIRECT";
            } else {
                let first = proxy_chain.first()?;
                proxy_list += &proxy_server_to_pac_result_element(first)?;
            }
        }
        Some(proxy_list)
    }

    /// `ProxyList::ToDebugString`: the PAC form for single-proxy chains, and
    /// `ProxyChain::ToDebugString` for multi-proxy chains.
    pub fn to_debug_string(&self) -> Option<String> {
        let mut proxy_list = String::new();
        for proxy_chain in &self.proxy_chains {
            if !proxy_list.is_empty() {
                proxy_list += ";";
            }
            if proxy_chain.is_multi_proxy() {
                proxy_list += &proxy_chain.to_debug_string();
            } else if proxy_chain.is_direct() {
                proxy_list += "DIRECT";
            } else {
                proxy_list += &proxy_server_to_pac_result_element(proxy_chain.first()?)?;
            }
        }
        Some(proxy_list)
    }

    /// `ProxyList::ToValue`: a list of the chains. Direct is `direct://`.
    pub fn to_value(&self) -> Value {
        Value::List(
            self.proxy_chains
                .iter()
                .map(|chain| {
                    if chain.is_direct() {
                        Value::String("direct://".to_string())
                    } else {
                        Value::String(chain.to_debug_string())
                    }
                })
                .collect(),
        )
    }

    /// `ProxyList::Fallback`. Marks the first chain as bad and removes it from
    /// the list. Returns true if another chain is left. `now` is
    /// `TimeTicks::Now()`. Panics in C++ on an empty list, so an empty list
    /// is left alone and returns false.
    pub fn fallback(
        &mut self,
        proxy_retry_info: &mut ProxyRetryInfoMap,
        net_error: i32,
        now: TimeTicks,
        net_log: &dyn ProxyListNetLog,
    ) -> bool {
        if self.proxy_chains.is_empty() {
            return false;
        }
        let first_chain = self.proxy_chains.remove(0);

        if !first_chain.is_direct() {
            net_log.add_event_with_string_params(
                NetLogEventType::ProxyListFallback,
                "bad_proxy_chain",
                &first_chain.to_debug_string(),
            );

            // By default, proxy chains are not retried for 5 minutes.
            let bad_until = now + DEFAULT_RETRY_DELAY;
            let replace = match proxy_retry_info.get(&first_chain) {
                None => true,
                Some(existing) => bad_until > existing.bad_until,
            };
            if replace {
                proxy_retry_info.insert(
                    first_chain,
                    ProxyRetryInfo {
                        bad_until,
                        net_error,
                    },
                );
            }
        }

        !self.proxy_chains.is_empty()
    }
}
