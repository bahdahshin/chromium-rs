// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cronet/metrics_util.h` and `.cc`.

use chromium_base::time::{Time, TimeTicks};
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::proxy_chain::ProxyChain;

/// The value of a time that is not set, in microseconds.
pub const NULL_TIME: i64 = -1;

/// Converts `ticks` to microseconds since the Unix epoch, as wall-clock time
/// that started at `start_time` when the ticks were `start_ticks`. Returns
/// [`NULL_TIME`] if either tick value is null.
pub fn convert_time(ticks: TimeTicks, start_ticks: TimeTicks, start_time: Time) -> i64 {
    if ticks.is_null() || start_ticks.is_null() {
        return NULL_TIME;
    }
    debug_assert!(!start_time.is_null());
    (start_time + (ticks - start_ticks) - Time::UNIX_EPOCH).in_micros()
}

/// Returns the host and port of the proxy, or the empty host and port when the
/// chain is invalid or direct.
///
/// # Panics
///
/// Panics if the chain has more than one proxy, as the C++ `CHECK` does.
pub fn get_proxy(proxy_chain: &ProxyChain) -> String {
    if !proxy_chain.is_valid() || proxy_chain.is_direct() {
        return HostPortPair::default().to_string();
    }
    assert!(
        proxy_chain.is_single_proxy(),
        "the proxy chain has more than one proxy"
    );
    let Some(first) = proxy_chain.first() else {
        panic!("a single proxy chain has a first proxy");
    };
    first.host_port_pair().to_string()
}

/// Returns true if the chain is valid and not direct.
pub fn is_proxied(proxy_chain: &ProxyChain) -> bool {
    proxy_chain.is_valid() && !proxy_chain.is_direct()
}
