// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_handshake_response_info.h` and `.cc`.

use std::sync::Arc;

use chromium_base::time::Time;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use url_s2::gurl::GURL;

/// The response of a WebSocket handshake, `WebSocketHandshakeResponseInfo`.
///
/// The C++ `scoped_refptr` may be null, so `headers` is an `Option`.
#[derive(Clone, Debug)]
pub struct WebSocketHandshakeResponseInfo {
    pub url: GURL,
    pub headers: Option<Arc<HttpResponseHeaders>>,
    pub remote_endpoint: IPEndPoint,
    pub response_time: Time,
}

impl WebSocketHandshakeResponseInfo {
    /// Makes the info, as the C++ constructor does.
    pub fn new(
        url: GURL,
        headers: Option<Arc<HttpResponseHeaders>>,
        remote_endpoint: IPEndPoint,
        response_time: Time,
    ) -> Self {
        WebSocketHandshakeResponseInfo {
            url,
            headers,
            remote_endpoint,
            response_time,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_keeps_fields() {
        let url = url_parse_s1::gurl("wss://example.com/chat");
        let endpoint = IPEndPoint::default();
        let info =
            WebSocketHandshakeResponseInfo::new(url, None, endpoint.clone(), Time::UNIX_EPOCH);
        assert_eq!(info.url.spec(), b"wss://example.com/chat".as_slice());
        assert!(info.headers.is_none());
        assert_eq!(info.remote_endpoint, endpoint);
        assert_eq!(info.response_time, Time::UNIX_EPOCH);
    }
}
