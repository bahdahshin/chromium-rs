// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/document_isolation_policy_parser.{h,cc}`.

use chromium_mojom::services::network::public::mojom::document_isolation_policy::DocumentIsolationPolicyValue;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::structured_headers::{parse_item, BareItem};
use services_network_s6::document_isolation_policy::DocumentIsolationPolicy;

const HEADER_NAME: &[u8] = b"document-isolation-policy";
const REPORT_ONLY_HEADER_NAME: &[u8] = b"document-isolation-policy-report-only";

fn parse(header_value: &[u8]) -> (DocumentIsolationPolicyValue, Option<String>) {
    let Some(item) = parse_item(header_value) else {
        return (DocumentIsolationPolicyValue::kNone, None);
    };
    let BareItem::Token(token) = &item.item else {
        return (DocumentIsolationPolicyValue::kNone, None);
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
        "isolate-and-require-corp" => (
            DocumentIsolationPolicyValue::kIsolateAndRequireCorp,
            endpoint,
        ),
        "isolate-and-credentialless" => (
            DocumentIsolationPolicyValue::kIsolateAndCredentialless,
            endpoint,
        ),
        _ => (DocumentIsolationPolicyValue::kNone, None),
    }
}

/// `ParseDocumentIsolationPolicy`: reads `Document-Isolation-Policy` and its
/// report-only variant.
pub fn parse_document_isolation_policy(headers: &HttpResponseHeaders) -> DocumentIsolationPolicy {
    let mut dip = DocumentIsolationPolicy::default();
    if let Some(header_value) = headers.get_normalized_header(HEADER_NAME) {
        (dip.value, dip.reporting_endpoint) = parse(&header_value);
    }
    if let Some(header_value) = headers.get_normalized_header(REPORT_ONLY_HEADER_NAME) {
        (dip.report_only_value, dip.report_only_reporting_endpoint) = parse(&header_value);
    }
    dip
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::response_headers;
    use DocumentIsolationPolicyValue::{kIsolateAndCredentialless, kIsolateAndRequireCorp, kNone};

    type Case = (
        Option<&'static str>,
        Option<&'static str>,
        DocumentIsolationPolicyValue,
        Option<&'static str>,
        DocumentIsolationPolicyValue,
        Option<&'static str>,
    );

    fn check(case: &Case) {
        let mut headers = response_headers(b"HTTP/1.1 200 OK\n");
        if let Some(value) = case.0 {
            headers.add_header(b"document-isolation-policy", value.as_bytes());
        }
        if let Some(value) = case.1 {
            headers.add_header(b"document-isolation-policy-report-only", value.as_bytes());
        }
        let dip = parse_document_isolation_policy(&headers);
        assert_eq!(dip.value, case.2, "{case:?}");
        assert_eq!(dip.reporting_endpoint.as_deref(), case.3, "{case:?}");
        assert_eq!(dip.report_only_value, case.4, "{case:?}");
        assert_eq!(
            dip.report_only_reporting_endpoint.as_deref(),
            case.5,
            "{case:?}"
        );
    }

    #[test]
    fn parse() {
        let cases: &[Case] = &[
            // No headers
            (None, None, kNone, None, kNone, None),
            // DIP: none
            (Some("none"), None, kNone, None, kNone, None),
            // DIP-RO: none
            (None, Some("none"), kNone, None, kNone, None),
            // DIP: none with reporting endpoint
            (
                Some("none; report-to=\"endpoint\""),
                None,
                kNone,
                None,
                kNone,
                None,
            ),
            // DIP-RO: none with reporting endpoint
            (
                None,
                Some("none; report-to=\"endpoint\""),
                kNone,
                None,
                kNone,
                None,
            ),
            // DIP: isolate-and-require-corp
            (
                Some("isolate-and-require-corp"),
                None,
                kIsolateAndRequireCorp,
                None,
                kNone,
                None,
            ),
            // DIP: isolate-and-credentialless
            (
                Some("isolate-and-credentialless"),
                None,
                kIsolateAndCredentialless,
                None,
                kNone,
                None,
            ),
            // DIP-RO: isolate-and-require-corp
            (
                None,
                Some("isolate-and-require-corp"),
                kNone,
                None,
                kIsolateAndRequireCorp,
                None,
            ),
            // DIP-RO: isolate-and-credentialless
            (
                None,
                Some("isolate-and-credentialless"),
                kNone,
                None,
                kIsolateAndCredentialless,
                None,
            ),
            // DIP: isolate-and-require-corp with reporting-endpoint
            (
                Some("isolate-and-require-corp; report-to=\"endpoint\""),
                None,
                kIsolateAndRequireCorp,
                Some("endpoint"),
                kNone,
                None,
            ),
            // DIP: isolate-and-credentialless with reporting endpoint
            (
                Some("isolate-and-credentialless; report-to=\"endpoint\""),
                None,
                kIsolateAndCredentialless,
                Some("endpoint"),
                kNone,
                None,
            ),
            // DIP-RO: isolate-and-require-corp with reporting-endpoint
            (
                None,
                Some("isolate-and-require-corp; report-to=\"endpoint\""),
                kNone,
                None,
                kIsolateAndRequireCorp,
                Some("endpoint"),
            ),
            // DIP-RO: isolate-and-credentialless with reporting endpoint
            (
                None,
                Some("isolate-and-credentialless; report-to=\"endpoint\""),
                kNone,
                None,
                kIsolateAndCredentialless,
                Some("endpoint"),
            ),
            // DIP:isolate-and-require-corp, with both headers
            (
                Some("isolate-and-require-corp; report-to=\"endpoint1\""),
                Some("isolate-and-require-corp; report-to=\"endpoint2\""),
                kIsolateAndRequireCorp,
                Some("endpoint1"),
                kIsolateAndRequireCorp,
                Some("endpoint2"),
            ),
            // DIP:isolate-and-credentialless, with both headers
            (
                Some("isolate-and-credentialless; report-to=\"endpoint1\""),
                Some("isolate-and-credentialless; report-to=\"endpoint2\""),
                kIsolateAndCredentialless,
                Some("endpoint1"),
                kIsolateAndCredentialless,
                Some("endpoint2"),
            ),
            // With random spaces
            (
                Some("  isolate-and-require-corp; report-to=\"endpoint1\"  "),
                Some(" isolate-and-require-corp; report-to=\"endpoint2\""),
                kIsolateAndRequireCorp,
                Some("endpoint1"),
                kIsolateAndRequireCorp,
                Some("endpoint2"),
            ),
            // With unrelated params
            (
                Some("isolate-and-require-corp; foo; report-to=\"x\"; bar=piyo"),
                None,
                kIsolateAndRequireCorp,
                Some("x"),
                kNone,
                None,
            ),
            // With duplicate reporting endpoints
            (
                Some("isolate-and-require-corp; report-to=\"x\"; report-to=\"y\""),
                None,
                kIsolateAndRequireCorp,
                Some("y"),
                kNone,
                None,
            ),
            // Errors
            (Some("REQUIRE-CORP"), None, kNone, None, kNone, None),
            (Some("CREDENTIALLESS"), None, kNone, None, kNone, None),
            (
                Some(" isolate-and-require-corp; REPORT-TO=\"endpoint\""),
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
            (
                Some("\"isolate-and-require-corp\""),
                None,
                kNone,
                None,
                kNone,
                None,
            ),
            (
                Some("isolate-and-require-corp; report-to=endpoint"),
                None,
                kIsolateAndRequireCorp,
                None,
                kNone,
                None,
            ),
            (
                Some("isolate-and-require-corp; report-to=3"),
                None,
                kIsolateAndRequireCorp,
                None,
                kNone,
                None,
            ),
            (
                Some("isolate-and-require-corp; report-to"),
                None,
                kIsolateAndRequireCorp,
                None,
                kNone,
                None,
            ),
            (
                Some("isolate-and-require-corp; report-to=\"x\""),
                Some("TOTALLY BROKEN"),
                kIsolateAndRequireCorp,
                Some("x"),
                kNone,
                None,
            ),
            (
                Some("TOTALLY BROKEN"),
                Some("isolate-and-require-corp; report-to=\"x\""),
                kNone,
                None,
                kIsolateAndRequireCorp,
                Some("x"),
            ),
        ];
        for case in cases {
            check(case);
        }
    }
}
