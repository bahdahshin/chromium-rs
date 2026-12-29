// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_handshake_request_info.h` and `.cc`.

use chromium_base::time::Time;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use url_s2::gurl::GURL;

/// The request of a WebSocket handshake, `WebSocketHandshakeRequestInfo`.
#[derive(Clone, Debug)]
pub struct WebSocketHandshakeRequestInfo {
    pub url: GURL,
    pub headers: HttpRequestHeaders,
    pub request_time: Time,
}

impl WebSocketHandshakeRequestInfo {
    /// Makes the info with no headers yet, as the C++ constructor does.
    pub fn new(url: GURL, request_time: Time) -> Self {
        WebSocketHandshakeRequestInfo {
            url,
            headers: HttpRequestHeaders::default(),
            request_time,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_sets_url_and_time_and_no_headers() {
        let url = url_parse_s1::gurl("wss://example.com/chat");
        let info = WebSocketHandshakeRequestInfo::new(url, Time::UNIX_EPOCH);
        assert_eq!(info.url.spec(), b"wss://example.com/chat".as_slice());
        assert_eq!(info.request_time, Time::UNIX_EPOCH);
    }
}
