// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers that the files of this crate share: the response code of a response
//! head, as `response_info()->headers->response_code()` gives it.

use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;

/// The parts of the response-header parser that the callers here do not use:
/// time and content-type parsing return empty results, and no histogram is
/// recorded.
struct RawHeaderDeps;

impl ResponseHeadersDeps for RawHeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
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

/// The response code of a response head. A head without headers gives -1,
/// which is what a malformed header block gives.
pub fn response_code_of(head: Option<&URLResponseHead>) -> i32 {
    match head.and_then(|head| head.headers.as_ref()) {
        Some(headers) => HttpResponseHeaders::new(&RawHeaderDeps, &headers.headers).response_code(),
        None => -1,
    }
}
