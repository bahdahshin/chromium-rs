// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_resolution_service.h` and
//! `net/proxy_resolution/proxy_resolution_service.cc`.
//!
//! Differences from the C++:
//! - The C++ calls `TimeTicks::Now()` inside `DeprioritizeBadProxyChains`. This
//!   port takes `now` as a parameter, because `chromium-base` has no system
//!   clock.
//! - `ProxyDelegate*` is `Option<&mut D>` in the function that uses it, and
//!   `Option<Rc<RefCell<Self::Delegate>>>` when stored. `ProxyDelegate` has
//!   associated types, so it is not used as a trait object here.
//! - `CastToConfiguredProxyResolutionService` is not here. Its target class,
//!   `ConfiguredProxyResolutionService`, is not in a crate yet.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use chromium_base::value::{Dict, List, Value};
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::proxy_delegate::ProxyDelegate;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_proxy_resolution_s1::proxy_info::ProxyInfo;
use net_proxy_resolution_s1::proxy_resolution_request::ProxyResolutionRequest;
use net_proxy_resolution_s1::proxy_retry_info::ProxyRetryInfoMap;
use url_s2::gurl::GURL;

/// Picks a proxy for each URL, and keeps track of the proxies that failed.
pub trait ProxyResolutionService {
    /// The delegate type. It is a trait object in C++ (`ProxyDelegate*`).
    type Delegate: ProxyDelegate + ?Sized;

    /// Resolves the proxy for `url`. Returns `ERR_IO_PENDING` when `callback`
    /// gets the result later, and then `request` holds the pending request.
    #[allow(clippy::too_many_arguments)]
    fn resolve_proxy(
        &mut self,
        url: &GURL,
        method: &str,
        network_anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        results: &mut ProxyInfo,
        callback: CompletionOnceCallback,
        request: &mut Option<Box<dyn ProxyResolutionRequest>>,
        net_log: &NetLogWithSource<'_>,
        priority: RequestPriority,
    ) -> i32;

    /// Records that `proxy_info` worked.
    fn report_success(&mut self, proxy_info: &ProxyInfo);

    /// Sets the delegate that hears about proxy failures and fallbacks.
    fn set_proxy_delegate(&mut self, delegate: Option<Rc<RefCell<Self::Delegate>>>);

    /// Called when the owning context shuts down.
    fn on_shutdown(&mut self);

    /// Forgets all proxies that were marked bad.
    fn clear_bad_proxies_cache(&mut self);

    /// Returns the retry information of the proxies that failed.
    fn proxy_retry_info(&self) -> &ProxyRetryInfoMap;

    /// Returns the values for NetLog.
    fn get_proxy_net_log_values(&mut self) -> Dict;
}

/// Merges the retry information of a request into `proxy_retry_info`. The
/// delegate hears about each new proxy that failed, and about each success.
pub fn process_proxy_retry_info<D: ProxyDelegate + ?Sized>(
    new_retry_info: &ProxyRetryInfoMap,
    proxy_retry_info: &mut ProxyRetryInfoMap,
    mut proxy_delegate: Option<&mut D>,
) {
    if new_retry_info.is_empty() {
        return;
    }
    if let Some(delegate) = proxy_delegate.as_deref_mut() {
        delegate.on_successful_request_after_failures(new_retry_info);
    }
    for (proxy_chain, retry_info) in new_retry_info {
        if let Some(existing) = proxy_retry_info.get_mut(proxy_chain) {
            // Keep the later time before which the proxy is not retried.
            if existing.bad_until < retry_info.bad_until {
                existing.bad_until = retry_info.bad_until;
            }
        } else {
            proxy_retry_info.insert(proxy_chain.clone(), *retry_info);
            if let Some(delegate) = proxy_delegate.as_deref_mut() {
                debug_assert!(!proxy_chain.is_direct());
                delegate.on_fallback(proxy_chain, retry_info.net_error);
            }
        }
    }
}

/// Describes each bad proxy as a list of dictionaries, with its URI and the
/// time before which it is not retried.
pub fn build_bad_proxies_list(proxy_retry_info: &ProxyRetryInfoMap) -> List {
    proxy_retry_info
        .iter()
        .map(|(proxy_chain, retry_info)| {
            let mut dict = Dict::new();
            dict.insert(
                "proxy_chain_uri".to_string(),
                Value::String(proxy_chain.to_debug_string()),
            );
            dict.insert(
                "bad_until".to_string(),
                Value::String(NetLog::tick_count_to_string(retry_info.bad_until)),
            );
            Value::Dict(dict)
        })
        .collect()
}

/// Moves the bad proxies of `result` after the good ones. `now` is the current
/// time. Logs an event if there were bad proxies.
pub fn deprioritize_bad_proxy_chains(
    proxy_retry_info: &ProxyRetryInfoMap,
    result: &mut ProxyInfo,
    net_log: &NetLogWithSource<'_>,
    now: TimeTicks,
) {
    if !proxy_retry_info.is_empty() {
        result.deprioritize_bad_proxy_chains(proxy_retry_info, now, false);
        net_log.add_event(NetLogEventType::ProxyResolutionServiceDeprioritizedBadProxies);
    }
}
