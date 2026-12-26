// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/proxy_resolver/public/cpp/proxy_resolver_mojom_traits.h` and `.cc`:
//! how a `net::ProxyInfo` is sent as `proxy_resolver.mojom.ProxyInfo`.
//!
//! The mojo encoding itself is generated code. The traits for the
//! `ProxyChain` elements are in `network_param_mojom_traits`, which is not in
//! this slice, so [`read`] takes the decoded chains.

use net_base_s2::proxy_chain::ProxyChain;
use net_proxy_resolution_s1::proxy_info::ProxyInfo;
use net_proxy_resolution_s1::proxy_list::ProxyList;

/// `StructTraits<ProxyInfoDataView, net::ProxyInfo>::proxy_chains`: the chains
/// that are sent, in order.
pub fn proxy_chains(info: &ProxyInfo) -> &[ProxyChain] {
    info.proxy_list().all_chains()
}

/// `StructTraits<ProxyInfoDataView, net::ProxyInfo>::Read`.
///
/// `proxy_chains` is the result of `ReadProxyChains`: `None` if the chains could
/// not be decoded, which makes `Read` fail. Otherwise the chains are added to a
/// new proxy list, in order, and that list is used.
pub fn read(proxy_chains: Option<Vec<ProxyChain>>) -> Option<ProxyInfo> {
    let chains = proxy_chains?;

    let mut proxy_list = ProxyList::new();
    for chain in chains {
        proxy_list.add_proxy_chain(chain);
    }

    let mut out = ProxyInfo::new();
    out.use_proxy_list(&proxy_list);
    Some(out)
}
