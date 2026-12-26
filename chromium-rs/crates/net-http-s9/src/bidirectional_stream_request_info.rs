// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/bidirectional_stream_request_info.{h,cc}`.

use chromium_base::time::TimeDelta;
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_socket_s1::socket_tag::SocketTag;
use url_s2::gurl::GURL;

/// Information needed to request a BidirectionalStream.
#[derive(Clone, Debug)]
pub struct BidirectionalStreamRequestInfo {
    /// The requested URL.
    pub url: GURL,
    /// The method to use (GET, POST, etc.).
    pub method: String,
    /// Whether to allow early data to be used with this request, overriding the
    /// early data based on the `method` semantics.
    pub allow_early_data_override: bool,
    /// Request priority.
    pub priority: RequestPriority,
    /// Socket tag to apply to sockets used to process this request.
    pub socket_tag: SocketTag,
    /// Any extra request headers (including User-Agent).
    pub extra_headers: HttpRequestHeaders,
    /// Whether END_STREAM should be set on the request HEADER frame.
    pub end_stream_on_headers: bool,
    /// Whether the implementor of the BidirectionalStream should monitor the
    /// status of the connection for the lifetime of this stream.
    pub detect_broken_connection: bool,
    /// Suggests the period the broken connection detector should use to check
    /// the status of the connection.
    pub heartbeat_interval: TimeDelta,
    /// The target network to bind this stream to, or `INVALID_NETWORK_HANDLE`
    /// to use the default network.
    pub target_network: NetworkHandle,
}

impl BidirectionalStreamRequestInfo {
    /// Same as the C++ default constructor.
    pub fn new() -> Self {
        Self {
            url: GURL::default(),
            method: String::new(),
            allow_early_data_override: false,
            priority: RequestPriority::Low,
            socket_tag: SocketTag,
            extra_headers: HttpRequestHeaders::new(),
            end_stream_on_headers: false,
            detect_broken_connection: false,
            heartbeat_interval: TimeDelta::ZERO,
            target_network: INVALID_NETWORK_HANDLE,
        }
    }
}

impl Default for BidirectionalStreamRequestInfo {
    fn default() -> Self {
        Self::new()
    }
}
