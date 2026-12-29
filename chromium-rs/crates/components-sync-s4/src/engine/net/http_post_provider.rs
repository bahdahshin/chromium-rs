// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/net/http_post_provider.h`.
//!
//! The C++ class is `RefCountedThreadSafe`, so that implementations can post
//! tasks. Here an implementation is shared with `Arc` if it needs to be.

use net_http_s1::http_request_headers::HttpRequestHeaders;
use url_s2::gurl::GURL;

/// The interface that the embedding application implements to give the syncer
/// its HTTP POST.
pub trait HttpPostProvider {
    /// Adds extra headers to the request.
    fn set_extra_request_headers(&mut self, headers: &HttpRequestHeaders);

    /// Sets the URL to POST to.
    fn set_url(&mut self, url: &GURL);

    /// Sets the MIME type and the content of the POST payload. The content is
    /// binary: it is not read as a string.
    fn set_post_payload(&mut self, content_type: &str, content: &[u8]);

    /// Returns true if the URL request succeeded. If it failed, the error codes
    /// may still hold more information.
    fn make_synchronous_post(
        &mut self,
        net_error_code: &mut i32,
        http_status_code: &mut i32,
    ) -> bool;

    /// The length of the content returned in the HTTP response.
    fn get_response_content_length(&self) -> usize;

    /// The content returned in the HTTP response.
    fn get_response_content(&self) -> &[u8];

    /// The value of a header returned in the HTTP response. The empty string if
    /// the header is not present.
    fn get_response_header_value(&self, name: &str) -> String;

    /// Abandons any pending POST and unblocks the caller of
    /// `make_synchronous_post`. It must be safe to call from any thread, so
    /// it takes `&self`.
    fn abort(&self);
}
