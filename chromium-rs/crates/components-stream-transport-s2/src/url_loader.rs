// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `network::SimpleURLLoader` that the upstream message client
//! uses: one POST with a body, and the response headers.
//!
//! In C++ the client creates the loader, sets its options one by one, and
//! calls `DownloadHeadersOnly()` on the shared URL loader factory. Here the
//! whole request is one value, [`UploadRequest`], and the factory sends it.
//! The loader's own retry policy is `RETRY_ON_5XX` in C++; the only policy
//! that the client uses, so it is the `max_5xx_retries` field.

use std::sync::Arc;

use chromium_base::time::TimeDelta;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s6::resource_request::ResourceRequest;

/// One upload, as the client configures a `network::SimpleURLLoader`.
pub struct UploadRequest {
    /// The request. Its headers hold the `Authorization` header.
    pub request: ResourceRequest,
    /// `traffic_annotation` of `SimpleURLLoader::Create()`.
    pub traffic_annotation: NetworkTrafficAnnotationTag,
    /// `AttachStringForUpload(data, content_type)`.
    pub upload_body: Vec<u8>,
    /// The content type of `upload_body`.
    pub upload_content_type: &'static str,
    /// `SetRetryOptions(max_retries, RETRY_ON_5XX)`.
    pub max_5xx_retries: i32,
    /// `SetTimeoutDuration()`.
    pub timeout: TimeDelta,
    /// `SetAllowHttpErrorResults(true)` when true.
    pub allow_http_error_results: bool,
}

/// What `DownloadHeadersOnly()` reports: the network error of the loader, and
/// the response headers, which are null when no response was received.
pub struct UploadResult {
    /// `NetError()`, a `net::Error` value.
    pub net_error: i32,
    /// The headers of the response.
    pub headers: Option<Arc<HttpResponseHeaders>>,
}

/// The URL loader factory of the embedder, the `SharedURLLoaderFactory` of
/// the client.
pub trait UpstreamUrlLoaderFactory {
    /// `SimpleURLLoader::DownloadHeadersOnly()`. Calls `on_complete` once, when
    /// the response headers or an error have arrived. Dropping the factory's
    /// pending state cancels the request without calling `on_complete`.
    fn download_headers_only(
        &self,
        upload: UploadRequest,
        on_complete: Box<dyn FnOnce(UploadResult)>,
    );
}
