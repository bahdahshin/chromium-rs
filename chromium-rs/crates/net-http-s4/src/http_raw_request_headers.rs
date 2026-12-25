// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_raw_request_headers.{h,cc}`.

use std::sync::Arc;

/// `HttpRawRequestHeaders::HeaderPair`: a name and a value, as bytes.
pub type HeaderPair = (Vec<u8>, Vec<u8>);

/// `HttpRawRequestHeaders`: the request line and the headers as they were
/// sent. C++ strings can hold any bytes, so these are byte vectors.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpRawRequestHeaders {
    headers: Vec<HeaderPair>,
    request_line: Vec<u8>,
}

/// `RequestHeadersCallback`: a repeating callback that receives the raw
/// request headers.
pub type RequestHeadersCallback = Arc<dyn Fn(HttpRawRequestHeaders)>;

impl HttpRawRequestHeaders {
    /// `HttpRawRequestHeaders::HttpRawRequestHeaders`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Assign`: replaces this object with `other`.
    pub fn assign(&mut self, other: HttpRawRequestHeaders) {
        *self = other;
    }

    /// `Add`: appends one header.
    pub fn add(&mut self, key: &[u8], value: &[u8]) {
        self.headers.push((key.to_vec(), value.to_vec()));
    }

    /// `set_request_line`.
    pub fn set_request_line(&mut self, line: &[u8]) {
        self.request_line = line.to_vec();
    }

    /// `headers()`.
    pub fn headers(&self) -> &[HeaderPair] {
        &self.headers
    }

    /// `request_line()`.
    pub fn request_line(&self) -> &[u8] {
        &self.request_line
    }

    /// `FindHeaderForTest`: the value of the first header named `key`. The
    /// names are compared exactly, as in C++.
    pub fn find_header_for_test(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.headers
            .iter()
            .find(|(name, _)| name.as_slice() == key)
            .map(|(_, value)| value.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_and_find() {
        let mut headers = HttpRawRequestHeaders::new();
        headers.set_request_line(b"GET / HTTP/1.1");
        headers.add(b"Host", b"example.com");
        headers.add(b"Host", b"second.example");
        assert_eq!(b"GET / HTTP/1.1", headers.request_line());
        assert_eq!(2, headers.headers().len());
        assert_eq!(
            Some(b"example.com".to_vec()),
            headers.find_header_for_test(b"Host")
        );
        assert_eq!(None, headers.find_header_for_test(b"host"));
    }

    #[test]
    fn assign_replaces_the_object() {
        let mut headers = HttpRawRequestHeaders::new();
        headers.add(b"A", b"1");
        let mut other = HttpRawRequestHeaders::new();
        other.add(b"B", b"2");
        headers.assign(other);
        assert_eq!(None, headers.find_header_for_test(b"A"));
        assert_eq!(Some(b"2".to_vec()), headers.find_header_for_test(b"B"));
    }
}
