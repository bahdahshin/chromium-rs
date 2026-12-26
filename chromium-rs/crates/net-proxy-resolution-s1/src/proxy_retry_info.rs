// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_retry_info.h`.

use std::collections::BTreeMap;

use net_base_s2::proxy_chain::ProxyChain;

/// `net::ProxyRetryInfo`: when to retry a particular proxy chain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProxyRetryInfo {
    /// `bad_until`: the time before which the proxy is not retried.
    pub bad_until: chromium_base::time::TimeTicks,
    /// `net_error`: the network error received when this proxy failed, or OK
    /// (0) if the proxy was added for a reason that is not a network error.
    pub net_error: i32,
}

/// `net::ProxyRetryInfoMap`: the failed proxy chains, with their retry info.
pub type ProxyRetryInfoMap = BTreeMap<ProxyChain, ProxyRetryInfo>;
