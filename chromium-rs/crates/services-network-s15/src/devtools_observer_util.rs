// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/devtools_observer_util.h` and `.cc`:
//! the copies of a response head and of a request that DevTools observes.
//!
//! The C++ `New` of the mojom struct takes a non-null `headers` for the
//! response. The response head holds the headers as a nullable field, so when
//! they are absent the copy cannot be made, and the result is `None`. The C++
//! would send a null for a non-null field, which the mojo serialization refuses.
//!
//! The request copy converts three values with traits of other slices, which
//! no crate has: the referrer policy, the request priority and the trust token
//! parameters. The caller gives those conversions.

use chromium_mojom::services::network::public::mojom::devtools_observer::{
    URLRequestDevToolsInfo, URLResponseHeadDevToolsInfo,
};
use chromium_mojom::services::network::public::mojom::referrer_policy::URLRequestReferrerPolicy;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority as WireRequestPriority;
use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenParams;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::request_priority::RequestPriority;
use net_extras_s1::referrer_policy::ReferrerPolicy;
use services_network_s5::public::cpp::optional_trust_token_params::OptionalTrustTokenParams;
use services_network_s6::resource_request::ResourceRequest;

use crate::reporting_api_endpoint_mojom_traits::url_to_mojom;

/// `ExtractDevToolsInfo(const mojom::URLResponseHead&)`. `None` if the head has
/// no headers, see the module comment.
pub fn extract_dev_tools_info_from_response_head(
    head: &URLResponseHead,
) -> Option<URLResponseHeadDevToolsInfo> {
    Some(URLResponseHeadDevToolsInfo {
        response_time: head.response_time,
        headers: head.headers.clone()?,
        mime_type: head.mime_type.clone(),
        charset: head.charset.clone(),
        load_timing: head.load_timing.clone(),
        cert_status: head.cert_status,
        encoded_data_length: head.encoded_data_length,
        was_in_prefetch_cache: head.was_in_prefetch_cache,
        was_fetched_via_service_worker: head.was_fetched_via_service_worker,
        cache_storage_cache_name: head.cache_storage_cache_name.clone(),
        alpn_negotiated_protocol: head.alpn_negotiated_protocol.clone(),
        alternate_protocol_usage: head.alternate_protocol_usage,
        was_fetched_via_spdy: head.was_fetched_via_spdy,
        service_worker_response_source: head.service_worker_response_source,
        service_worker_router_info: head.service_worker_router_info.clone(),
        ssl_info: head.ssl_info.clone(),
        remote_endpoint: head.remote_endpoint.clone(),
        emitted_extra_info: head.emitted_extra_info,
    })
}

/// The conversions of a request that the C++ `ExtractDevToolsInfo` makes with
/// the traits of other slices.
pub struct RequestConversions<R, P, T>
where
    R: Fn(ReferrerPolicy) -> URLRequestReferrerPolicy,
    P: Fn(RequestPriority) -> WireRequestPriority,
    T: Fn(&OptionalTrustTokenParams) -> Option<TrustTokenParams>,
{
    /// The `request.referrer_policy` of the C++ struct, as the mojom enum.
    pub referrer_policy: R,
    /// The `request.priority` of the C++ struct, as the mojom enum.
    pub priority: P,
    /// `request.trust_token_params ? request.trust_token_params->Clone() : nullptr`.
    pub trust_token_params: T,
}

/// `ExtractDevToolsInfo(const ResourceRequest&)`. `None` if the method is not
/// UTF-8, since a mojo string must be UTF-8.
pub fn extract_dev_tools_info_from_request<R, P, T>(
    request: &ResourceRequest,
    conversions: RequestConversions<R, P, T>,
) -> Option<URLRequestDevToolsInfo>
where
    R: Fn(ReferrerPolicy) -> URLRequestReferrerPolicy,
    P: Fn(RequestPriority) -> WireRequestPriority,
    T: Fn(&OptionalTrustTokenParams) -> Option<TrustTokenParams>,
{
    Some(URLRequestDevToolsInfo {
        method: String::from_utf8(request.method.clone()).ok()?,
        url: url_to_mojom(&request.url),
        priority: (conversions.priority)(request.priority),
        referrer_policy: (conversions.referrer_policy)(request.referrer_policy),
        trust_token_params: (conversions.trust_token_params)(&request.trust_token_params),
        has_user_gesture: request.has_user_gesture,
        // The C++ `int` is stored as a `uint32` in the mojom struct.
        resource_type: request.resource_type as u32,
        is_ad_related: request.is_ad_tagged,
    })
}
