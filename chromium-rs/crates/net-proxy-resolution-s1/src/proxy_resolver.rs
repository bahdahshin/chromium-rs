// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_resolver.h`.
//!
//! The C++ `Request` class is the [`ProxyResolverRequest`] trait. Its owner
//! cancels it by dropping it. The callback is a `CompletionOnceCallback`.
//! `NetLogWithSource` is in another slice, so the caller supplies the net log
//! through [`crate::proxy_list::ProxyListNetLog`].

use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::load_states::LoadState;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use url_s2::gurl::GURL;

use crate::proxy_info::ProxyInfo;
use crate::proxy_list::ProxyListNetLog;

/// `ProxyResolver::Request`. Dropping it cancels the request.
pub trait ProxyResolverRequest {
    /// `GetLoadState`.
    fn get_load_state(&mut self) -> LoadState;
}

/// `net::ProxyResolver`: fills in the proxies to use for a URL. It is usually
/// a PAC script, but need not be. It can serve many requests at once.
pub trait ProxyResolver {
    /// `GetProxyForURL`. Returns `ERR_IO_PENDING` (-997) if the result is
    /// asynchronous, and then runs `callback` with the result. A result code
    /// of OK means `results` has the proxies. `request` is written for an
    /// asynchronous result. Dropping it cancels the request.
    ///
    /// `network_anonymization_key` is used for DNS lookups, if the net host
    /// resolver is used. A platform that does its own proxy resolution ignores
    /// it.
    fn get_proxy_for_url(
        &mut self,
        url: &GURL,
        network_anonymization_key: &NetworkAnonymizationKey,
        results: &mut ProxyInfo,
        callback: CompletionOnceCallback,
        request: &mut Option<Box<dyn ProxyResolverRequest>>,
        net_log: &dyn ProxyListNetLog,
    ) -> i32;
}
