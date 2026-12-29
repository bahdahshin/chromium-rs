// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/feed_network.{h,cc}`: the interface that
//! sends the feed requests.
//!
//! The C++ `FeedNetwork` calls `MetricsReporter::NetworkRequestComplete()`,
//! a static function of `metrics_reporter.h`, which is in no crate. Here that
//! call is the trait [`NetworkRequestMetrics`], which the implementation of
//! [`FeedNetwork`] provides through [`FeedNetwork::metrics`].
//!
//! Callbacks are `Box<dyn FnOnce(..)>`. The C++ `base::OnceCallback` is run at
//! most once, and is dropped without being run when the request is canceled.

use std::rc::Rc;

use chromium_proto::components::feed::core::proto::v2::wire::request::Request;
use chromium_proto::components::feed::core::proto::v2::wire::response::Response;
use chromium_proto::components::feed::core::proto::v2::wire::upload_actions_request::UploadActionsRequest;
use chromium_proto::components::feed::core::proto::v2::wire::upload_actions_response::UploadActionsResponse;
use chromium_proto::wire::Message;
use components_signin_s3::enums::NetworkRequestType;
use components_signin_s6::types::{AccountInfo, NetworkResponseInfo};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use url_s2::gurl::GURL;

use crate::types::RequestMetadata;

/// `feed::DiscoverApi`-style type: describes one discover API for
/// [`FeedNetwork::send_api_request`].
///
/// The C++ structs have static members. Here the same members are the
/// associated items of this trait.
pub trait DiscoverApi: 'static {
    /// The request message.
    type Request: chromium_proto::wire::Message;
    /// The response message.
    type Response: chromium_proto::wire::Message;

    /// `kRequestType`.
    const REQUEST_TYPE: NetworkRequestType;

    /// `Method()`.
    fn method() -> &'static str;

    /// `RequestPath(const Request&)`.
    fn request_path(request: &Self::Request) -> &'static str;

    /// `SendRequestMetadata()`: whether the request metadata is sent with the
    /// request. The metadata is already in the `Request` proto for the others.
    fn send_request_metadata() -> bool;
}

/// `QueryInteractiveFeedDiscoverApi`.
pub struct QueryInteractiveFeedDiscoverApi;

impl DiscoverApi for QueryInteractiveFeedDiscoverApi {
    type Request = Request;
    type Response = Response;
    const REQUEST_TYPE: NetworkRequestType = NetworkRequestType::QueryInteractiveFeed;

    fn method() -> &'static str {
        "POST"
    }

    fn request_path(_request: &Request) -> &'static str {
        "v1:queryInteractiveFeed"
    }

    fn send_request_metadata() -> bool {
        false
    }
}

/// `QueryBackgroundFeedDiscoverApi`.
pub struct QueryBackgroundFeedDiscoverApi;

impl DiscoverApi for QueryBackgroundFeedDiscoverApi {
    type Request = Request;
    type Response = Response;
    const REQUEST_TYPE: NetworkRequestType = NetworkRequestType::QueryBackgroundFeed;

    fn method() -> &'static str {
        "POST"
    }

    fn request_path(_request: &Request) -> &'static str {
        "v1:queryBackgroundFeed"
    }

    fn send_request_metadata() -> bool {
        false
    }
}

/// `QueryNextPageDiscoverApi`.
pub struct QueryNextPageDiscoverApi;

impl DiscoverApi for QueryNextPageDiscoverApi {
    type Request = Request;
    type Response = Response;
    const REQUEST_TYPE: NetworkRequestType = NetworkRequestType::QueryNextPage;

    fn method() -> &'static str {
        "POST"
    }

    fn request_path(_request: &Request) -> &'static str {
        "v1:queryNextPage"
    }

    fn send_request_metadata() -> bool {
        false
    }
}

/// `UploadActionsDiscoverApi`.
pub struct UploadActionsDiscoverApi;

impl DiscoverApi for UploadActionsDiscoverApi {
    type Request = UploadActionsRequest;
    type Response = UploadActionsResponse;
    const REQUEST_TYPE: NetworkRequestType = NetworkRequestType::UploadActions;

    fn method() -> &'static str {
        "POST"
    }

    fn request_path(_request: &UploadActionsRequest) -> &'static str {
        "v1/actions:upload"
    }

    fn send_request_metadata() -> bool {
        true
    }
}

/// `MetricsReporter::NetworkRequestComplete`, the static function of the
/// metrics reporter that the network calls when a response arrives.
pub trait NetworkRequestMetrics {
    /// `NetworkRequestComplete(type, response_info)`.
    fn network_request_complete(
        &self,
        request_type: NetworkRequestType,
        response_info: &NetworkResponseInfo,
    );
}

/// `FeedNetwork::QueryRequestResult`: the result of a `SendQueryRequest`.
#[derive(Debug, Default)]
pub struct QueryRequestResult {
    pub response_info: NetworkResponseInfo,
    /// Response body if one was received.
    pub response_body: Option<Box<Response>>,
    /// Whether the request was signed in.
    pub was_signed_in: bool,
}

/// `FeedNetwork::RawResponse`: the response body as it was received.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawResponse {
    /// HTTP response body.
    pub response_bytes: Vec<u8>,
    pub response_info: NetworkResponseInfo,
}

/// `FeedNetwork::ApiResult<RESPONSE_MESSAGE>`.
#[derive(Debug)]
pub struct ApiResult<ResponseMessage> {
    pub response_info: NetworkResponseInfo,
    /// Response body if one was received.
    pub response_body: Option<Box<ResponseMessage>>,
}

impl<ResponseMessage> Default for ApiResult<ResponseMessage> {
    fn default() -> Self {
        Self {
            response_info: NetworkResponseInfo::default(),
            response_body: None,
        }
    }
}

/// `FeedNetwork`: sends the feed requests and forwards the responses.
pub trait FeedNetwork {
    /// The metrics reporter that receives the completed requests.
    fn metrics(&self) -> Rc<dyn NetworkRequestMetrics>;

    /// Send a `feedwire::Request`, and receive the response in `callback`.
    /// If [`FeedNetwork::cancel_requests`] is called, the callback may never
    /// run.
    fn send_query_request(
        &self,
        request_type: NetworkRequestType,
        request: &Request,
        account_info: &AccountInfo,
        callback: Box<dyn FnOnce(QueryRequestResult)>,
    );

    /// Send a Discover API request. Usage:
    /// `send_api_request::<UploadActionsDiscoverApi>(...)`.
    fn send_api_request<API: DiscoverApi>(
        &self,
        request: &API::Request,
        account_info: &AccountInfo,
        request_metadata: RequestMetadata,
        callback: Box<dyn FnOnce(ApiResult<API::Response>)>,
    ) where
        Self: Sized,
    {
        let binary_proto = request.encode();
        let optional_request_metadata = if API::send_request_metadata() {
            Some(request_metadata)
        } else {
            None
        };
        let metrics = self.metrics();
        self.send_discover_api_request(
            API::REQUEST_TYPE,
            API::request_path(request),
            API::method(),
            binary_proto,
            account_info,
            optional_request_metadata,
            Box::new(move |raw_response| {
                parse_and_forward_api_response::<API>(metrics.as_ref(), callback, raw_response);
            }),
        );
    }

    /// Send an HTTP request with the given body, and receive the raw response.
    fn send_async_data_request(
        &self,
        url: &GURL,
        request_method: &str,
        request_headers: HttpRequestHeaders,
        request_body: Vec<u8>,
        account_info: &AccountInfo,
        callback: Box<dyn FnOnce(RawResponse)>,
    );

    /// Cancels all pending requests immediately. This could be used, for
    /// example, if there are pending requests for a user who just signed out.
    fn cancel_requests(&self);

    /// `SendDiscoverApiRequest`: the request that [`FeedNetwork::send_api_request`]
    /// sends, with the serialized request body.
    #[allow(clippy::too_many_arguments)]
    fn send_discover_api_request(
        &self,
        request_type: NetworkRequestType,
        api_path: &str,
        method: &str,
        request_bytes: Vec<u8>,
        account_info: &AccountInfo,
        request_metadata: Option<RequestMetadata>,
        callback: Box<dyn FnOnce(RawResponse)>,
    );
}

/// `FeedNetwork::ParseAndForwardApiResponseStarted`: reports the completed
/// request to the metrics.
pub fn parse_and_forward_api_response_started(
    metrics: &dyn NetworkRequestMetrics,
    request_type: NetworkRequestType,
    raw_response: &RawResponse,
) {
    metrics.network_request_complete(request_type, &raw_response.response_info);
}

/// `FeedNetwork::ParseAndForwardApiResponse<API>`: parses the body of a
/// successful response, and runs `result_callback` with the result.
///
/// A body is parsed only when the status code is 200. When the parse fails,
/// the body is empty and the callback still runs.
pub fn parse_and_forward_api_response<API: DiscoverApi>(
    metrics: &dyn NetworkRequestMetrics,
    result_callback: Box<dyn FnOnce(ApiResult<API::Response>)>,
    raw_response: RawResponse,
) {
    parse_and_forward_api_response_started(metrics, API::REQUEST_TYPE, &raw_response);
    let mut result = ApiResult::<API::Response> {
        response_info: raw_response.response_info.clone(),
        response_body: None,
    };
    if result.response_info.status_code == 200 {
        if let Ok(response_message) =
            <API::Response as Message>::decode(&raw_response.response_bytes)
        {
            result.response_body = Some(Box::new(response_message));
        }
    }
    result_callback(result);
}
