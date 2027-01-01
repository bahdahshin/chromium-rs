// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/server/http_server_request_info.{h,cc}`.
//!
//! The request comes from the network, so every string of it is kept as bytes
//! (`Vec<u8>`), as the C++ `std::string` keeps them.

use std::collections::BTreeMap;

use net_base_s2::ip_endpoint::IPEndPoint;

/// `net::HttpServerRequestInfo`: one HTTP request that a server received.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpServerRequestInfo {
    /// The peer address of the request.
    pub peer: IPEndPoint,
    /// The request method.
    pub method: Vec<u8>,
    /// The request path (the request line).
    pub path: Vec<u8>,
    /// The request body.
    pub data: Vec<u8>,
    /// The HTTP headers. The names are lower case.
    pub headers: HeadersMap,
}

/// `HttpServerRequestInfo::HeadersMap`: the names and values of the headers,
/// ordered by name.
pub type HeadersMap = BTreeMap<Vec<u8>, Vec<u8>>;

impl HttpServerRequestInfo {
    /// `GetHeaderValue`: the value of a header, or an empty value if the
    /// header is not there. `header_name` must be lower case.
    pub fn get_header_value(&self, header_name: &[u8]) -> Vec<u8> {
        debug_assert_eq!(header_name.to_ascii_lowercase(), header_name);
        self.headers.get(header_name).cloned().unwrap_or_default()
    }

    /// `HasHeaderValue`: true if one item of the comma-separated value of the
    /// header is `header_value`. Spaces and tabs around an item are ignored.
    /// Both arguments must be lower case.
    pub fn has_header_value(&self, header_name: &[u8], header_value: &[u8]) -> bool {
        debug_assert_eq!(header_value.to_ascii_lowercase(), header_value);
        let complete_value = self.get_header_value(header_name).to_ascii_lowercase();
        complete_value
            .split(|&byte| byte == b',')
            .filter(|piece| !piece.is_empty())
            .any(|piece| trim_space_and_tab(piece) == header_value)
    }
}

/// `base::TrimString(cur, " \t", base::TRIM_ALL)`.
fn trim_space_and_tab(text: &[u8]) -> &[u8] {
    let start = text
        .iter()
        .position(|&byte| byte != b' ' && byte != b'\t')
        .unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|&byte| byte != b' ' && byte != b'\t')
        .map_or(start, |last| last + 1);
    &text[start..end.max(start)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request_with_headers(pairs: &[(&str, &str)]) -> HttpServerRequestInfo {
        let mut request = HttpServerRequestInfo::default();
        for (name, value) in pairs {
            request
                .headers
                .insert(name.as_bytes().to_vec(), value.as_bytes().to_vec());
        }
        request
    }

    #[test]
    fn get_header_value_returns_value_or_empty() {
        let request = request_with_headers(&[("connection", "Upgrade")]);
        assert_eq!(request.get_header_value(b"connection"), b"Upgrade".to_vec());
        assert!(request.get_header_value(b"missing").is_empty());
    }

    #[test]
    fn has_header_value_finds_items_of_a_comma_list() {
        let request = request_with_headers(&[("connection", "Keep-Alive, Upgrade")]);
        assert!(request.has_header_value(b"connection", b"upgrade"));
        assert!(request.has_header_value(b"connection", b"keep-alive"));
        assert!(!request.has_header_value(b"connection", b"close"));
    }

    #[test]
    fn has_header_value_ignores_empty_items_and_surrounding_blanks() {
        let request = request_with_headers(&[("x", " ,\t websocket\t ,,")]);
        assert!(request.has_header_value(b"x", b"websocket"));
        // An empty item is one that is blank, so an empty value matches it, as in C++.
        assert!(request.has_header_value(b"x", b""));
    }

    #[test]
    fn has_header_value_on_a_missing_header_is_false() {
        let request = HttpServerRequestInfo::default();
        assert!(!request.has_header_value(b"upgrade", b"websocket"));
    }

    #[test]
    fn binary_header_bytes_are_kept() {
        let mut request = HttpServerRequestInfo::default();
        request
            .headers
            .insert(b"x-bin".to_vec(), vec![0xff, b',', 0x80]);
        assert_eq!(request.get_header_value(b"x-bin"), vec![0xff, b',', 0x80]);
        assert!(request.has_header_value(b"x-bin", &[0x80]));
    }
}
