// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_info.h` and `proxy_info.cc`.
//!
//! The C++ `ProxyInfo::proxy_chain()` CHECKs that the list is not empty. Here
//! it returns `None` for an empty list, and the `is_direct` check is made
//! first as in C++. Methods that need `TimeTicks::Now()` take `now`, and the
//! net log that `Fallback` writes to is a trait, since `NetLogWithSource` is in
//! another slice.

use chromium_base::time::TimeTicks;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::ProxyDeps;
use net_log_s1::network_traffic_annotation::MutableNetworkTrafficAnnotationTag;

use crate::proxy_list::{ProxyList, ProxyListNetLog};
use crate::proxy_retry_info::ProxyRetryInfoMap;

/// `net::ProxyInfo`: the proxies to use for a request, with the retry state of
/// the proxies that failed before.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProxyInfo {
    proxy_list: ProxyList,
    proxy_retry_info: ProxyRetryInfoMap,
    traffic_annotation: MutableNetworkTrafficAnnotationTag,
    did_bypass_proxy: bool,
    proxy_resolve_start_time: TimeTicks,
    proxy_resolve_end_time: TimeTicks,
}

impl ProxyInfo {
    /// `ProxyInfo::Direct()`: a proxy info that uses a direct connection.
    pub fn direct() -> ProxyInfo {
        let mut proxy_info = ProxyInfo::default();
        proxy_info.use_direct();
        proxy_info
    }

    /// `ProxyInfo::ProxyInfo()`, which is the default.
    pub fn new() -> ProxyInfo {
        ProxyInfo::default()
    }

    /// `Use`: copies everything from `other`.
    pub fn use_info(&mut self, other: &ProxyInfo) {
        self.proxy_resolve_start_time = other.proxy_resolve_start_time;
        self.proxy_resolve_end_time = other.proxy_resolve_end_time;
        self.proxy_list = other.proxy_list.clone();
        self.proxy_retry_info = other.proxy_retry_info.clone();
        self.did_bypass_proxy = other.did_bypass_proxy;
    }

    /// `UseDirect`.
    pub fn use_direct(&mut self) {
        self.reset();
        self.proxy_list.set_single_proxy_chain(ProxyChain::direct());
    }

    /// `UseDirectWithBypassedProxy`.
    pub fn use_direct_with_bypassed_proxy(&mut self) {
        self.use_direct();
        self.did_bypass_proxy = true;
    }

    /// `UseNamedProxy`: a semicolon-delimited list of proxy URIs.
    pub fn use_named_proxy(&mut self, deps: &dyn ProxyDeps, proxy_uri_list: &str) {
        self.reset();
        self.proxy_list.set(deps, proxy_uri_list);
    }

    /// `UseProxyChain`.
    pub fn use_proxy_chain(&mut self, proxy_chain: ProxyChain) {
        self.reset();
        self.proxy_list.set_single_proxy_chain(proxy_chain);
    }

    /// `UsePacString`.
    pub fn use_pac_string(&mut self, deps: &dyn ProxyDeps, pac_string: &str) {
        self.reset();
        self.proxy_list.set_from_pac_string(deps, pac_string);
    }

    /// `UseProxyList`.
    pub fn use_proxy_list(&mut self, proxy_list: &ProxyList) {
        self.reset();
        self.proxy_list = proxy_list.clone();
    }

    /// `OverrideProxyList`: replaces the list, and keeps the retry state.
    pub fn override_proxy_list(&mut self, proxy_list: &ProxyList) {
        self.proxy_list = proxy_list.clone();
    }

    /// `is_direct`: the first chain is a direct connection.
    pub fn is_direct(&self) -> bool {
        if self.is_empty() {
            return false;
        }
        self.proxy_chain().is_some_and(|chain| chain.is_direct())
    }

    /// `is_direct_only`: direct, with one chain and no retry state.
    pub fn is_direct_only(&self) -> bool {
        self.is_direct() && self.proxy_list.size() == 1 && self.proxy_retry_info.is_empty()
    }

    /// `AnyProxyInChain`: true if `predicate` holds for a proxy in the first chain.
    pub fn any_proxy_in_chain(
        &self,
        predicate: impl Fn(&net_base_s2::proxy_server::ProxyServer) -> bool,
    ) -> bool {
        if self.is_empty() {
            return false;
        }
        self.proxy_chain()
            .is_some_and(|chain| chain.any_proxy(predicate))
    }

    /// `ContainsMultiProxyChain`.
    pub fn contains_multi_proxy_chain(&self) -> bool {
        self.proxy_list
            .all_chains()
            .iter()
            .any(|chain| chain.is_multi_proxy())
    }

    /// `is_empty`: the list has no chains.
    pub fn is_empty(&self) -> bool {
        self.proxy_list.is_empty()
    }

    /// `did_bypass_proxy`.
    pub fn did_bypass_proxy(&self) -> bool {
        self.did_bypass_proxy
    }

    /// `proxy_chain`: the first chain. `None` for an empty list, where C++ CHECKs.
    pub fn proxy_chain(&self) -> Option<&ProxyChain> {
        self.proxy_list.first()
    }

    /// `proxy_list`.
    pub fn proxy_list(&self) -> &ProxyList {
        &self.proxy_list
    }

    /// `ToPacString`. Returns `None` if the list has a multi-proxy chain.
    pub fn to_pac_string(&self) -> Option<String> {
        self.proxy_list.to_pac_string()
    }

    /// `ToDebugString`. Returns `None` if a chain has no valid proxy.
    pub fn to_debug_string(&self) -> Option<String> {
        self.proxy_list.to_debug_string()
    }

    /// `Fallback`: marks the first chain as bad. Returns true if another chain
    /// is left. `now` is `TimeTicks::Now()`.
    pub fn fallback(
        &mut self,
        net_error: i32,
        now: TimeTicks,
        net_log: &dyn ProxyListNetLog,
    ) -> bool {
        self.proxy_list
            .fallback(&mut self.proxy_retry_info, net_error, now, net_log)
    }

    /// `DeprioritizeBadProxyChains`. `now` is `TimeTicks::Now()`.
    pub fn deprioritize_bad_proxy_chains(
        &mut self,
        proxy_retry_info: &ProxyRetryInfoMap,
        now: TimeTicks,
        remove_bad_proxy_chains: bool,
    ) {
        self.proxy_list.deprioritize_bad_proxy_chains(
            proxy_retry_info,
            now,
            remove_bad_proxy_chains,
        );
    }

    /// `RemoveProxiesWithoutScheme`.
    pub fn remove_proxies_without_scheme(&mut self, scheme_bit_field: i32) {
        self.proxy_list
            .remove_proxies_without_scheme(scheme_bit_field);
    }

    /// `set_proxy_resolve_start_time`.
    pub fn set_proxy_resolve_start_time(&mut self, time: TimeTicks) {
        self.proxy_resolve_start_time = time;
    }

    /// `proxy_resolve_start_time`.
    pub fn proxy_resolve_start_time(&self) -> TimeTicks {
        self.proxy_resolve_start_time
    }

    /// `set_proxy_resolve_end_time`.
    pub fn set_proxy_resolve_end_time(&mut self, time: TimeTicks) {
        self.proxy_resolve_end_time = time;
    }

    /// `proxy_resolve_end_time`.
    pub fn proxy_resolve_end_time(&self) -> TimeTicks {
        self.proxy_resolve_end_time
    }

    /// `set_traffic_annotation`.
    pub fn set_traffic_annotation(
        &mut self,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.traffic_annotation = traffic_annotation;
    }

    /// `traffic_annotation`.
    pub fn traffic_annotation(&self) -> &MutableNetworkTrafficAnnotationTag {
        &self.traffic_annotation
    }

    /// `proxy_retry_info`.
    pub fn proxy_retry_info(&self) -> &ProxyRetryInfoMap {
        &self.proxy_retry_info
    }

    /// `Reset`: clears the times, the list, the retry state and the bypass flag.
    fn reset(&mut self) {
        self.proxy_resolve_start_time = TimeTicks::default();
        self.proxy_resolve_end_time = TimeTicks::default();
        self.proxy_list.clear();
        self.proxy_retry_info.clear();
        self.did_bypass_proxy = false;
    }

    /// `AllChainProxiesAreHttps`: every proxy in the first chain is HTTPS.
    /// An empty first chain is true, as in C++.
    /// `AllChainProxiesAreHttps`. It is private in C++ and is unused there.
    pub fn all_chain_proxies_are_https(&self) -> bool {
        match self.proxy_chain().and_then(|chain| chain.proxy_servers()) {
            Some(servers) => servers.iter().all(|server| server.is_https()),
            None => true,
        }
    }
}
