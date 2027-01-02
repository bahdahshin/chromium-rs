// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `network::SimpleURLLoader` and `network::ResourceRequest` that
//! the XHR sender and the help content provider use.
//!
//! The network is taken as the trait [`SimpleUrlLoaderFactory`]. The factory
//! starts a request with the options that the C++ sets on the loader, and it
//! calls back once with the body, the response code and the net error.

use std::any::Any;

use url_s2::gurl::GURL;

/// `net::ResourceRequest` with the fields that these files set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceRequest {
    pub url: GURL,
    pub method: String,
    /// `redirect_mode = kError`: the request fails on any redirect.
    pub redirect_error: bool,
    /// `credentials_mode = kInclude` when true, `kOmit` when false.
    pub include_credentials: bool,
    /// The headers in the order they were set, with unique names.
    pub headers: Vec<(String, String)>,
}

impl ResourceRequest {
    /// `HttpRequestHeaders::SetHeader`: replaces a header of the same name,
    /// compared without case, or adds it.
    pub fn set_header(&mut self, name: &str, value: &str) {
        match self
            .headers
            .iter_mut()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
        {
            Some(entry) => entry.1 = value.to_string(),
            None => self.headers.push((name.to_string(), value.to_string())),
        }
    }
}

/// `net::NetworkTrafficAnnotationTag`: the unique name of the annotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficAnnotation(pub &'static str);

/// A body that is attached to a request for upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upload {
    pub data: Vec<u8>,
    pub content_type: &'static str,
}

/// The options that the C++ sets on a `SimpleURLLoader`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderOptions {
    pub annotation: TrafficAnnotation,
    /// `SetAllowHttpErrorResults`: a non-2xx response still gives its body.
    pub allow_http_error_results: bool,
    pub upload: Option<Upload>,
    /// `SetRetryOptions(max_retries, ...)`.
    pub max_retries: i32,
    /// `RETRY_ON_5XX`.
    pub retry_on_5xx: bool,
    /// `RETRY_MODE::RETRY_ON_NETWORK_CHANGE`.
    pub retry_on_network_change: bool,
    /// `max_body_size` of `DownloadToString`. `None` is the unbounded
    /// `DownloadToStringOfUnboundedSizeUntilCrashAndDie`. The factory must
    /// stop reading at this size and give no body then.
    pub max_body_size: Option<usize>,
}

/// The result of a download: `DownloadToString` or its unbounded form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadResult {
    /// `std::optional<std::string>`: `None` when the body was not read.
    pub response_body: Option<Vec<u8>>,
    /// `ResponseInfo()->headers->response_code()`, or `None` without headers.
    pub response_code: Option<i32>,
    /// `NetError()`.
    pub net_error: i32,
}

/// Starts a request with the network. The returned handle keeps the request
/// alive until the owner drops it.
pub trait SimpleUrlLoaderFactory {
    /// Starts the request and calls `on_complete` once with the result.
    fn download_to_string(
        &self,
        request: ResourceRequest,
        options: LoaderOptions,
        on_complete: Box<dyn FnOnce(LoadResult)>,
    ) -> Box<dyn Any>;
}
