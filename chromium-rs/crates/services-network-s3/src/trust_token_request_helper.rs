// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/trust_tokens/trust_token_request_helper.h`.
//!
//! The C++ header is a class with only pure virtual methods, so it is a trait.
//! The implementations are in other files of the network service.

use chromium_mojom::services::network::public::mojom::trust_tokens::{
    TrustTokenOperationResult, TrustTokenOperationStatus,
};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use url_s2::gurl::GURL;

/// `network::TrustTokenRequestHelper`. A request helper coordinates the
/// externally visible, high-level Trust Token logic and state changes. It runs
/// the pre- and post-request logic of one Trust Token operation: issuance,
/// redemption, or signing and attaching cached redemption records.
pub trait TrustTokenRequestHelper {
    /// Checks the preconditions for a request to `url` and the operation. This
    /// completes asynchronously, because it can take a long time: issuance and
    /// redemption send a network request. `done` gets the headers to add, or
    /// `None`, and the status.
    fn begin(
        &mut self,
        url: &GURL,
        done: Box<dyn FnOnce(Option<HttpRequestHeaders>, TrustTokenOperationStatus)>,
    );

    /// Checks `response_headers` for issuance response headers. If they are
    /// present and valid, removes them and updates the internal protocol state.
    /// `done` gets the status.
    fn finalize(
        &mut self,
        response_headers: &mut HttpResponseHeaders,
        done: Box<dyn FnOnce(TrustTokenOperationStatus)>,
    );

    /// Provides the operation-specific information for DevTools. The status of
    /// the operation is passed to `done` inline, and is not stored in the helper,
    /// so it is given here.
    fn collect_operation_result_with_status(
        &mut self,
        status: TrustTokenOperationStatus,
    ) -> TrustTokenOperationResult;
}
