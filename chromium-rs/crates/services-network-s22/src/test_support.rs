// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers shared by the modules of this crate.

use chromium_base::time::Time;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;

/// Dependencies for the header parser that record nothing. The functions
/// under test do not read dates or content types.
pub struct TestDeps;

impl ResponseHeadersDeps for TestDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        mime_type: &mut Vec<u8>,
        charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        mime_type.clear();
        charset.clear();
        *had_charset = false;
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// Parses a raw header block with the test dependencies.
pub fn response_headers(raw: &[u8]) -> HttpResponseHeaders {
    HttpResponseHeaders::new(&TestDeps, raw)
}
