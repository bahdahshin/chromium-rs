// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/proxy_delegate.h` and `net/base/proxy_delegate.cc`.
//!
//! The HTTP headers, the proxy resolution service and the other classes that
//! the delegate uses are in other files. They are associated types of the
//! trait, which the caller supplies.

use std::rc::Weak;

use chromium_base::time::TimeDelta;
use net_base_s2::net_error_list::Error;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_proxy_resolution_s1::proxy_info::ProxyInfo;
use net_proxy_resolution_s1::proxy_retry_info::ProxyRetryInfoMap;
use url_s2::gurl::GURL;

/// The callback of [`ProxyDelegate::on_before_tunnel_request`]. It gets the
/// headers, or the error, when they are known.
pub type OnBeforeTunnelRequestCallback<H> = Box<dyn FnOnce(Result<H, Error>)>;

/// An embedder's hook into proxy resolution and proxy tunnels.
pub trait ProxyDelegate {
    /// The HTTP request headers of the tunnel request.
    type RequestHeaders;
    /// The HTTP response headers of the tunnel response.
    type ResponseHeaders;
    /// The proxy resolution service that the delegate is attached to.
    type ProxyResolutionService: ?Sized;

    /// Called as the proxy is being resolved for `url` for a `method` request.
    /// The caller may pass an empty string to get method agnostic resolution.
    /// The delegate may override the decision by modifying `result`.
    fn on_resolve_proxy(
        &mut self,
        url: &GURL,
        network_anonymization_key: &NetworkAnonymizationKey,
        method: &str,
        proxy_retry_info: &ProxyRetryInfoMap,
        result: &mut ProxyInfo,
    );

    /// Called when use of a proxy chain failed due to `net_error`. Returns
    /// whether the request should fall over to the next chain in the fallback
    /// list, or `None` for no override. The default is `None`.
    fn can_falover_to_next_proxy_override(
        &mut self,
        proxy_chain: &ProxyChain,
        net_error: Error,
    ) -> Option<bool> {
        let _ = (proxy_chain, net_error);
        None
    }

    /// Called when use of a proxy chain failed due to `net_error`, but another
    /// proxy chain in the list succeeded. The failed proxy is within
    /// `bad_chain`. `net_error` is OK if the fallback was for a reason other than
    /// a network error.
    ///
    /// This is called for each bad chain in the proxy list after a request has
    /// ultimately been successful. If the request fails for all proxies in the
    /// list, this is not called.
    fn on_fallback(&mut self, bad_chain: &ProxyChain, net_error: Error);

    /// Called when a request is successful after failing with one or more proxy
    /// chains in the list. This is called before `on_fallback` is called for
    /// each new failing proxy chain.
    fn on_successful_request_after_failures(&mut self, proxy_retry_info: &ProxyRetryInfoMap);

    /// Called immediately before a proxy tunnel request is sent. It lets the
    /// embedder add extra request headers to the request.
    ///
    /// Returns the headers if they could be computed without blocking. An empty
    /// set of headers means that none should be added. Returns `Err(ERR_IO_PENDING)`
    /// if the implementor must block to compute the headers, and then `callback`
    /// is called asynchronously with the same meaning, except that
    /// `ERR_IO_PENDING` is no longer an acceptable error. Any other error means
    /// that something went wrong.
    ///
    /// `proxy_index` identifies the proxy, within `proxy_chain`, to whom the
    /// extra headers are sent.
    fn on_before_tunnel_request(
        &mut self,
        proxy_chain: &ProxyChain,
        proxy_index: usize,
        callback: OnBeforeTunnelRequestCallback<Self::RequestHeaders>,
    ) -> Result<Self::RequestHeaders, Error>;

    /// Called when the response headers for the proxy tunnel request have been
    /// received. It lets the delegate override the net error code of the tunnel
    /// request. Returning OK causes the standard tunnel response handling to be
    /// done. `proxy_index` identifies the proxy, within `proxy_chain`, that the
    /// response headers come from. Implementations must trust that proxy before
    /// they make decisions based on `response_headers`.
    fn on_tunnel_headers_received(
        &mut self,
        proxy_chain: &ProxyChain,
        proxy_index: usize,
        response_headers: &Self::ResponseHeaders,
        callback: CompletionOnceCallback,
    ) -> Error;

    /// Associates a proxy resolution service with this delegate. The service
    /// must outlive the delegate, so the delegate keeps only a weak reference.
    fn set_proxy_resolution_service(
        &mut self,
        proxy_resolution_service: Weak<Self::ProxyResolutionService>,
    );

    /// Called after a stream creation succeeds or fails. `duration` is how long
    /// the attempt took, from when the jobs started to when the attempt succeeded
    /// or failed. `net_error` is `None` if there is no error.
    fn on_stream_creation_attempted(
        &mut self,
        proxy_chain: &ProxyChain,
        duration: TimeDelta,
        net_error: Option<Error>,
    ) {
        let _ = (proxy_chain, duration, net_error);
    }
}
