// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/trust_token_http_headers.h` and `.cc`.

use std::sync::OnceLock;

/// The header of a Trust Tokens request or response.
pub const kTrustTokensSecTrustTokenHeader: &str = "Sec-Private-State-Token";

/// The header that gives the version of Trust Token used in
/// `kTrustTokensSecTrustTokenHeader`.
pub const kTrustTokensSecTrustTokenVersionHeader: &str = "Sec-Private-State-Token-Crypto-Version";

/// A request header with the timestamp of a signature-bearing request.
pub const kTrustTokensRequestHeaderSecTime: &str = "Sec-Time";

/// A request header with the signature over the canonical request record.
pub const kTrustTokensRequestHeaderSecSignature: &str = "Sec-Signature";

/// A request header with a Redemption Record from a prior issuance-and-redemption.
pub const kTrustTokensRequestHeaderSecRedemptionRecord: &str = "Sec-Redemption-Record";

/// A request header with the list of headers in the signing data. An absent
/// header denotes an empty list.
pub const kTrustTokensRequestHeaderSignedHeaders: &str = "Signed-Headers";

/// A request header with optional client-specified signing data.
pub const kTrustTokensRequestHeaderSecTrustTokensAdditionalSigningData: &str =
    "Sec-Private-State-Tokens-Additional-Signing-Data";

/// A response header with the lifetime of a Trust Token response, in seconds
/// since the redemption.
pub const kTrustTokensResponseHeaderSecTrustTokenLifetime: &str =
    "Sec-Private-State-Token-Lifetime";

/// `network::TrustTokensRequestHeaders()`: all the Trust Tokens-internal request
/// headers. Clients must not provide these on requests with Trust Tokens
/// operations. `Signed-Headers` is not in the list, as in C++.
pub fn trust_tokens_request_headers() -> &'static [&'static str] {
    static HEADERS: OnceLock<Vec<&'static str>> = OnceLock::new();
    HEADERS.get_or_init(|| {
        vec![
            kTrustTokensRequestHeaderSecSignature,
            kTrustTokensRequestHeaderSecRedemptionRecord,
            kTrustTokensRequestHeaderSecTime,
            kTrustTokensSecTrustTokenHeader,
            kTrustTokensSecTrustTokenVersionHeader,
            kTrustTokensRequestHeaderSecTrustTokensAdditionalSigningData,
            kTrustTokensResponseHeaderSecTrustTokenLifetime,
        ]
    })
}
