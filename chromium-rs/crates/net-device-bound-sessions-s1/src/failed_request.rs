// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/failed_request.h` and `failed_request.cc`.

use url_s2::gurl::GURL;

/// `net::device_bound_sessions::FailedRequest`: details about a failed device
/// bound session network request, used for DevTools.
#[derive(Clone, Debug, Default)]
pub struct FailedRequest {
    pub request_url: GURL,
    pub net_error: Option<i32>,
    pub response_error: Option<i32>,
    /// The body of the response. It is bytes, as it comes from the network,
    /// and is not checked to be UTF-8.
    pub response_error_body: Option<Vec<u8>>,
}
