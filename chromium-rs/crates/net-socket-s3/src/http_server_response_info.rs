// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/server/http_server_response_info.h` and
//! `net/server/http_server_response_info.cc`.
//!
//! Header names and values and the body are bytes, as in the C++ `std::string`,
//! so they are `Vec<u8>` here. `serialize` returns the bytes of the response.

use net_http_s1::http_request_headers::{CONTENT_LENGTH, CONTENT_TYPE};
use net_http_s1::http_status_code::{
    get_http_reason_phrase, HttpStatusCode, UNKNOWN_STATUS_CODE_REASON,
};

/// An HTTP response that an HTTP server sends: status line, headers and body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpServerResponseInfo {
    status_code: HttpStatusCode,
    headers: Vec<(Vec<u8>, Vec<u8>)>,
    body: Vec<u8>,
}

impl Default for HttpServerResponseInfo {
    /// Creates a 200 OK response.
    fn default() -> Self {
        Self::new(HttpStatusCode::HTTP_OK)
    }
}

impl HttpServerResponseInfo {
    /// Creates a response with `status_code`, no headers and no body.
    pub fn new(status_code: HttpStatusCode) -> Self {
        Self {
            status_code,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Creates a 404 Not Found response with an empty HTML body.
    pub fn create_for_404() -> Self {
        let mut response = Self::new(HttpStatusCode::HTTP_NOT_FOUND);
        response.set_body(b"", b"text/html");
        response
    }

    /// Creates a 500 Internal Server Error response with an HTML `body`.
    pub fn create_for_500(body: &[u8]) -> Self {
        let mut response = Self::new(HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR);
        response.set_body(body, b"text/html");
        response
    }

    /// Appends a header. The same name may appear more than once.
    pub fn add_header(&mut self, name: &[u8], value: &[u8]) {
        self.headers.push((name.to_vec(), value.to_vec()));
    }

    /// Sets the body and adds an appropriate Content-Length header.
    pub fn set_body(&mut self, body: &[u8], content_type: &[u8]) {
        debug_assert!(self.body.is_empty());
        self.body = body.to_vec();
        self.set_content_headers(body.len(), content_type);
    }

    /// Sets the Content-Length and Content-Type headers. The body is sent
    /// separately.
    pub fn set_content_headers(&mut self, content_length: usize, content_type: &[u8]) {
        self.add_header(CONTENT_LENGTH, content_length.to_string().as_bytes());
        self.add_header(CONTENT_TYPE, content_type);
    }

    /// The status line, the headers and the body, with CRLF line endings.
    pub fn serialize(&self) -> Vec<u8> {
        let reason = get_http_reason_phrase(self.status_code, UNKNOWN_STATUS_CODE_REASON);
        let mut response = format!("HTTP/1.1 {} {}\r\n", self.status_code.0, reason).into_bytes();
        for (name, value) in &self.headers {
            response.extend_from_slice(name);
            response.push(b':');
            response.extend_from_slice(value);
            response.extend_from_slice(b"\r\n");
        }
        response.extend_from_slice(b"\r\n");
        response.extend_from_slice(&self.body);
        response
    }

    /// The status code of the response.
    pub fn status_code(&self) -> HttpStatusCode {
        self.status_code
    }

    /// The body of the response.
    pub fn body(&self) -> &[u8] {
        &self.body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_line() {
        let response = HttpServerResponseInfo::default();
        assert_eq!(HttpStatusCode::HTTP_OK, response.status_code());
        assert_eq!(b"HTTP/1.1 200 OK\r\n\r\n".as_slice(), response.serialize());
    }

    #[test]
    fn headers() {
        let mut response = HttpServerResponseInfo::default();
        response.add_header(b"A", b"1");
        response.add_header(b"A", b"2");
        assert_eq!(
            b"HTTP/1.1 200 OK\r\nA:1\r\nA:2\r\n\r\n".as_slice(),
            response.serialize()
        );
    }

    #[test]
    fn body() {
        let mut response = HttpServerResponseInfo::default();
        assert!(response.body().is_empty());
        response.set_body(b"body", b"type");
        assert_eq!(b"body".as_slice(), response.body());
        assert_eq!(
            b"HTTP/1.1 200 OK\r\nContent-Length:4\r\nContent-Type:type\r\n\r\nbody".as_slice(),
            response.serialize()
        );
    }

    #[test]
    fn body_bytes_are_not_text() {
        let mut response = HttpServerResponseInfo::new(HttpStatusCode::HTTP_OK);
        response.set_body(&[0xff, 0x00], b"application/octet-stream");
        let bytes = response.serialize();
        assert!(bytes.ends_with(&[0xff, 0x00]));
    }

    #[test]
    fn create_for_404() {
        let response = HttpServerResponseInfo::create_for_404();
        assert_eq!(
            b"HTTP/1.1 404 Not Found\r\nContent-Length:0\r\nContent-Type:text/html\r\n\r\n"
                .as_slice(),
            response.serialize()
        );
    }

    #[test]
    fn create_for_500() {
        let response = HttpServerResponseInfo::create_for_500(b"mess");
        assert_eq!(
            b"HTTP/1.1 500 Internal Server Error\r\nContent-Length:4\r\nContent-Type:text/html\r\n\r\nmess"
                .as_slice(),
            response.serialize()
        );
    }
}
