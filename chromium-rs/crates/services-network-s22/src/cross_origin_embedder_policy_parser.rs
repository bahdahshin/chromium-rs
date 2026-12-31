// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cross_origin_embedder_policy_parser.{h,cc}`.

use chromium_mojom::services::network::public::mojom::cross_origin_embedder_policy::CrossOriginEmbedderPolicyValue;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::structured_headers::{parse_item, BareItem};
use services_network_s3::cross_origin_embedder_policy::CrossOriginEmbedderPolicy;

const HEADER_NAME: &[u8] = b"cross-origin-embedder-policy";
const REPORT_ONLY_HEADER_NAME: &[u8] = b"cross-origin-embedder-policy-report-only";

fn parse(header_value: &[u8]) -> (CrossOriginEmbedderPolicyValue, Option<String>) {
    let Some(item) = parse_item(header_value) else {
        return (CrossOriginEmbedderPolicyValue::kNone, None);
    };
    let BareItem::Token(token) = &item.item else {
        return (CrossOriginEmbedderPolicyValue::kNone, None);
    };
    // Every "report-to" parameter that is a string is kept: the last one wins.
    let mut endpoint = None;
    for (key, value) in &item.params {
        if let BareItem::String(text) = value {
            if key == "report-to" {
                endpoint = Some(text.clone());
            }
        }
    }
    match token.as_str() {
        "require-corp" => (CrossOriginEmbedderPolicyValue::kRequireCorp, endpoint),
        "credentialless" => (CrossOriginEmbedderPolicyValue::kCredentialless, endpoint),
        _ => (CrossOriginEmbedderPolicyValue::kNone, None),
    }
}

/// `ParseCrossOriginEmbedderPolicy`: reads `Cross-Origin-Embedder-Policy` and
/// its report-only variant.
pub fn parse_cross_origin_embedder_policy(
    headers: &HttpResponseHeaders,
) -> CrossOriginEmbedderPolicy {
    let mut coep = CrossOriginEmbedderPolicy::default();
    if let Some(header_value) = headers.get_normalized_header(HEADER_NAME) {
        (coep.value, coep.reporting_endpoint) = parse(&header_value);
    }
    if let Some(header_value) = headers.get_normalized_header(REPORT_ONLY_HEADER_NAME) {
        (coep.report_only_value, coep.report_only_reporting_endpoint) = parse(&header_value);
    }
    coep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::response_headers;
    use CrossOriginEmbedderPolicyValue::{kCredentialless, kNone, kRequireCorp};

    type Case = (
        Option<&'static str>,
        Option<&'static str>,
        CrossOriginEmbedderPolicyValue,
        Option<&'static str>,
        CrossOriginEmbedderPolicyValue,
        Option<&'static str>,
    );

    fn check(case: &Case) {
        let mut headers = response_headers(b"HTTP/1.1 200 OK\n");
        if let Some(value) = case.0 {
            headers.add_header(b"cross-origin-embedder-policy", value.as_bytes());
        }
        if let Some(value) = case.1 {
            headers.add_header(
                b"cross-origin-embedder-policy-report-only",
                value.as_bytes(),
            );
        }
        let coep = parse_cross_origin_embedder_policy(&headers);
        assert_eq!(coep.value, case.2, "{case:?}");
        assert_eq!(coep.reporting_endpoint.as_deref(), case.3, "{case:?}");
        assert_eq!(coep.report_only_value, case.4, "{case:?}");
        assert_eq!(
            coep.report_only_reporting_endpoint.as_deref(),
            case.5,
            "{case:?}"
        );
    }

    #[test]
    fn parse() {
        let cases: &[Case] = &[
            // No headers
            (None, None, kNone, None, kNone, None),
            // COEP: none
            (Some("none"), None, kNone, None, kNone, None),
            // COEP-RO: none
            (None, Some("none"), kNone, None, kNone, None),
            // COEP: none with reporting endpoint
            (
                Some("none; report-to=\"endpoint\""),
                None,
                kNone,
                None,
                kNone,
                None,
            ),
            // COEP-RO: none with reporting endpoint
            (
                None,
                Some("none; report-to=\"endpoint\""),
                kNone,
                None,
                kNone,
                None,
            ),
            // COEP: require-corp
            (Some("require-corp"), None, kRequireCorp, None, kNone, None),
            // COEP: credentialless
            (
                Some("credentialless"),
                None,
                kCredentialless,
                None,
                kNone,
                None,
            ),
            // COEP-RO: require-corp
            (None, Some("require-corp"), kNone, None, kRequireCorp, None),
            // COEP-RO: credentialless
            (
                None,
                Some("credentialless"),
                kNone,
                None,
                kCredentialless,
                None,
            ),
            // COEP: require-corp with reporting-endpoint
            (
                Some("require-corp; report-to=\"endpoint\""),
                None,
                kRequireCorp,
                Some("endpoint"),
                kNone,
                None,
            ),
            // COEP: credentialless with reporting endpoint
            (
                Some("credentialless; report-to=\"endpoint\""),
                None,
                kCredentialless,
                Some("endpoint"),
                kNone,
                None,
            ),
            // COEP-RO: require-corp with reporting-endpoint
            (
                None,
                Some("require-corp; report-to=\"endpoint\""),
                kNone,
                None,
                kRequireCorp,
                Some("endpoint"),
            ),
            // COEP-RO: credentialless with reporting endpoint
            (
                None,
                Some("credentialless; report-to=\"endpoint\""),
                kNone,
                None,
                kCredentialless,
                Some("endpoint"),
            ),
            // COEP:require-corp, with both headers
            (
                Some("require-corp; report-to=\"endpoint1\""),
                Some("require-corp; report-to=\"endpoint2\""),
                kRequireCorp,
                Some("endpoint1"),
                kRequireCorp,
                Some("endpoint2"),
            ),
            // COEP:credentialless, with both headers
            (
                Some("credentialless; report-to=\"endpoint1\""),
                Some("credentialless; report-to=\"endpoint2\""),
                kCredentialless,
                Some("endpoint1"),
                kCredentialless,
                Some("endpoint2"),
            ),
            // With random spaces
            (
                Some("  require-corp; report-to=\"endpoint1\"  "),
                Some(" require-corp; report-to=\"endpoint2\""),
                kRequireCorp,
                Some("endpoint1"),
                kRequireCorp,
                Some("endpoint2"),
            ),
            // With unrelated params
            (
                Some("require-corp; foo; report-to=\"x\"; bar=piyo"),
                None,
                kRequireCorp,
                Some("x"),
                kNone,
                None,
            ),
            // With duplicate reporting endpoints
            (
                Some("require-corp; report-to=\"x\"; report-to=\"y\""),
                None,
                kRequireCorp,
                Some("y"),
                kNone,
                None,
            ),
            // Errors
            (Some("REQUIRE-CORP"), None, kNone, None, kNone, None),
            (Some("CREDENTIALLESS"), None, kNone, None, kNone, None),
            (
                Some(" require-corp; REPORT-TO=\"endpoint\""),
                None,
                kNone,
                None,
                kNone,
                None,
            ),
            (
                Some("foobar; report-to=\"endpoint\""),
                None,
                kNone,
                None,
                kNone,
                None,
            ),
            (Some("\"require-corp\""), None, kNone, None, kNone, None),
            (
                Some("require-corp; report-to=endpoint"),
                None,
                kRequireCorp,
                None,
                kNone,
                None,
            ),
            (
                Some("require-corp; report-to=3"),
                None,
                kRequireCorp,
                None,
                kNone,
                None,
            ),
            (
                Some("require-corp; report-to"),
                None,
                kRequireCorp,
                None,
                kNone,
                None,
            ),
            (
                Some("require-corp; report-to=\"x\""),
                Some("TOTALLY BLOKEN"),
                kRequireCorp,
                Some("x"),
                kNone,
                None,
            ),
            (
                Some("TOTALLY BLOKEN"),
                Some("require-corp; report-to=\"x\""),
                kNone,
                None,
                kRequireCorp,
                Some("x"),
            ),
        ];
        for case in cases {
            check(case);
        }
    }
}
