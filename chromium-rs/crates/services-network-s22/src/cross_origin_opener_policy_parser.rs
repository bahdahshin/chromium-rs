// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cross_origin_opener_policy_parser.{h,cc}`.

use chromium_base::feature::FeatureList;
use chromium_mojom::services::network::public::mojom::cross_origin_opener_policy::CrossOriginOpenerPolicyValue;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::structured_headers::{parse_item, BareItem};
use services_network_s15::cross_origin_opener_policy::CrossOriginOpenerPolicy;
use services_network_s6::features;

const COOP_HEADER: &[u8] = b"Cross-Origin-Opener-Policy";
const COOP_REPORT_ONLY_HEADER: &[u8] = b"Cross-Origin-Opener-Policy-Report-Only";
const SAME_ORIGIN: &str = "same-origin";
const SAME_ORIGIN_ALLOW_POPUPS: &str = "same-origin-allow-popups";
const UNSAFE_NONE: &str = "unsafe-none";
const REPORT_TO: &str = "report-to";
const NOOPENER_ALLOW_POPUPS: &str = "noopener-allow-popups";

/// `ParseHeader`. Sets `value` for a known token, and `soap_by_default_value`
/// too when the caller passes it. An unknown token leaves both unchanged. The
/// first "report-to" parameter that is a string sets `endpoint`.
fn parse_header(
    header_value: &[u8],
    feature_list: &FeatureList,
    value: &mut CrossOriginOpenerPolicyValue,
    soap_by_default_value: Option<&mut CrossOriginOpenerPolicyValue>,
    endpoint: &mut Option<String>,
) {
    let Some(item) = parse_item(header_value) else {
        return;
    };
    let BareItem::Token(policy_item) = &item.item else {
        return;
    };
    let new_value = match policy_item.as_str() {
        SAME_ORIGIN => Some(CrossOriginOpenerPolicyValue::kSameOrigin),
        SAME_ORIGIN_ALLOW_POPUPS => Some(CrossOriginOpenerPolicyValue::kSameOriginAllowPopups),
        UNSAFE_NONE => Some(CrossOriginOpenerPolicyValue::kUnsafeNone),
        NOOPENER_ALLOW_POPUPS if feature_list.is_enabled(&features::COOP_NOOPENER_ALLOW_POPUPS) => {
            Some(CrossOriginOpenerPolicyValue::kNoopenerAllowPopups)
        }
        _ => None,
    };
    if let Some(new_value) = new_value {
        *value = new_value;
        if let Some(soap) = soap_by_default_value {
            *soap = new_value;
        }
    }
    // `std::ranges::find`: the first "report-to" parameter only.
    if let Some((_, BareItem::String(text))) = item.params.iter().find(|(key, _)| key == REPORT_TO)
    {
        *endpoint = Some(text.clone());
    }
}

/// `ParseCrossOriginOpenerPolicy`: reads `Cross-Origin-Opener-Policy` and its
/// report-only variant. Returns the default when the COOP feature is off.
pub fn parse_cross_origin_opener_policy(
    headers: &HttpResponseHeaders,
    feature_list: &FeatureList,
) -> CrossOriginOpenerPolicy {
    let mut coop = CrossOriginOpenerPolicy::default();
    // This is the single line of code disabling COOP globally.
    if !feature_list.is_enabled(&features::CROSS_ORIGIN_OPENER_POLICY) {
        return coop;
    }
    coop.soap_by_default_value = CrossOriginOpenerPolicyValue::kSameOriginAllowPopups;

    // Parse Cross-Origin-Opener-Policy:
    if let Some(header_value) = headers.get_normalized_header(COOP_HEADER) {
        parse_header(
            &header_value,
            feature_list,
            &mut coop.value,
            Some(&mut coop.soap_by_default_value),
            &mut coop.reporting_endpoint,
        );
    }
    if feature_list.is_enabled(&features::CROSS_ORIGIN_OPENER_POLICY_BY_DEFAULT) {
        coop.value = coop.soap_by_default_value;
    }

    // Parse Cross-Origin-Opener-Policy-Report-Only:
    if let Some(header_value) = headers.get_normalized_header(COOP_REPORT_ONLY_HEADER) {
        parse_header(
            &header_value,
            feature_list,
            &mut coop.report_only_value,
            None,
            &mut coop.report_only_reporting_endpoint,
        );
    }
    coop
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::response_headers;
    use chromium_base::feature::Feature;
    use chromium_mojom::services::network::public::mojom::cross_origin_embedder_policy::CrossOriginEmbedderPolicyValue as CoepValue;
    use services_network_s15::cross_origin_opener_policy::augment_coop_with_coep;
    use services_network_s3::cross_origin_embedder_policy::CrossOriginEmbedderPolicy;
    use CrossOriginOpenerPolicyValue::{
        kNoopenerAllowPopups, kSameOrigin, kSameOriginAllowPopups, kSameOriginPlusCoep, kUnsafeNone,
    };

    fn feature_list(enabled: &[&Feature]) -> FeatureList {
        let mut list = FeatureList::default();
        for feature in enabled {
            list.set_enabled(feature, true);
        }
        list
    }

    /// The features that the C++ test enables.
    fn test_features() -> FeatureList {
        feature_list(&[
            &features::CROSS_ORIGIN_OPENER_POLICY,
            &features::COOP_NOOPENER_ALLOW_POPUPS,
        ])
    }

    type Case = (
        Option<&'static str>,
        CoepValue,
        Option<&'static str>,
        CoepValue,
        Option<&'static str>,
        CrossOriginOpenerPolicyValue,
        CrossOriginOpenerPolicyValue,
        Option<&'static str>,
        CrossOriginOpenerPolicyValue,
    );

    #[test]
    fn parse() {
        use CoepValue::{kNone as kCoepNone, kRequireCorp as kCoepCorp};
        let cases: &[Case] = &[
            (
                Some("same-origin"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            (
                Some("same-origin-allow-popups"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kSameOriginAllowPopups,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            (
                Some("unsafe-none"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kUnsafeNone,
                kUnsafeNone,
                None,
                kUnsafeNone,
            ),
            // Leading whitespaces.
            (
                Some("   same-origin"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            // Leading character tabulation.
            (
                Some("\tsame-origin"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            // Trailing whitespaces.
            (
                Some("same-origin-allow-popups   "),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kSameOriginAllowPopups,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Empty string.
            (
                Some(""),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Only whitespaces.
            (
                Some("   "),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Invalid same-site value
            (
                Some("same-site"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Misspelling.
            (
                Some("some-origin"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Trailing line-tab.
            (
                Some("same-origin\x0B"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Adding report endpoint.
            (
                Some("same-origin; report-to=\"endpoint\""),
                kCoepNone,
                None,
                kCoepNone,
                Some("endpoint"),
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            // Extraneous parameter, ignored.
            (
                Some("same-origin; report-to=\"endpoint\"; foo=bar"),
                kCoepNone,
                None,
                kCoepNone,
                Some("endpoint"),
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            // Multiple endpoints
            (
                Some("same-origin; report-to=\"endpoint\"; report-to=\"foo\""),
                kCoepNone,
                None,
                kCoepNone,
                Some("foo"),
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            // Leading spaces in the reporting endpoint.
            (
                Some("same-origin-allow-popups;    report-to=\"endpoint\""),
                kCoepNone,
                None,
                kCoepNone,
                Some("endpoint"),
                kSameOriginAllowPopups,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Unsafe-none with endpoint.
            (
                Some("unsafe-none; report-to=\"endpoint\""),
                kCoepNone,
                None,
                kCoepNone,
                Some("endpoint"),
                kUnsafeNone,
                kUnsafeNone,
                None,
                kUnsafeNone,
            ),
            // Unknown parameters should just be ignored.
            (
                Some("same-origin; invalidparameter=\"unknown\""),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            // Non-string report-to value.
            (
                Some("same-origin; report-to=other-endpoint"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            // Malformated parameter value.
            (
                Some("same-origin-allow-popups;   foo"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kSameOriginAllowPopups,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Report to empty string endpoint.
            (
                Some("same-origin; report-to=\"\""),
                kCoepNone,
                None,
                kCoepNone,
                Some(""),
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            // Empty parameter value, parsing fails.
            (
                Some("same-origin; report-to="),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Empty parameter key, parsing fails.
            (
                Some("same-origin; =\"\""),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Report only same origin header.
            (
                None,
                kCoepNone,
                Some("same-origin"),
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kSameOrigin,
            ),
            // Report only header.
            (
                None,
                kCoepNone,
                Some("same-origin-allow-popups"),
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kSameOriginAllowPopups,
            ),
            // Report only header.
            (
                None,
                kCoepNone,
                Some("unsafe-none"),
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kUnsafeNone,
            ),
            // Report only same origin header with endpoint.
            (
                None,
                kCoepNone,
                Some("same-origin; report-to=\"endpoint\""),
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                Some("endpoint"),
                kSameOrigin,
            ),
            // Report only allow popups with endpoint.
            (
                None,
                kCoepNone,
                Some("same-origin-allow-popups; report-to=\"endpoint\""),
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                Some("endpoint"),
                kSameOriginAllowPopups,
            ),
            // Report only unsafe none with endpoint.
            (
                None,
                kCoepNone,
                Some("unsafe-none; report-to=\"endpoint\" "),
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                Some("endpoint"),
                kUnsafeNone,
            ),
            // Invalid COOP header with valid COOP report only.
            (
                Some("INVALID HEADER"),
                kCoepNone,
                Some("same-origin; report-to=\"endpoint\""),
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                Some("endpoint"),
                kSameOrigin,
            ),
            // Unsafe none COOP and allow popups COOP report only.
            (
                Some("unsafe-none"),
                kCoepNone,
                Some("same-origin-allow-popups; report-to=\"endpoint\""),
                kCoepNone,
                None,
                kUnsafeNone,
                kUnsafeNone,
                Some("endpoint"),
                kSameOriginAllowPopups,
            ),
            // Same-origin-allow-popups coop + same-origin report-only.
            (
                Some("same-origin-allow-popups"),
                kCoepNone,
                Some("same-origin; report-to=\"endpoint\" "),
                kCoepNone,
                None,
                kSameOriginAllowPopups,
                kSameOriginAllowPopups,
                Some("endpoint"),
                kSameOrigin,
            ),
            // Same-origin-allow-popups coop + same-origin report-only, with reporting on both.
            (
                Some("same-origin-allow-popups; report-to=\"endpointA\""),
                kCoepNone,
                Some("same-origin; report-to=\"endpointB\" "),
                kCoepNone,
                Some("endpointA"),
                kSameOriginAllowPopups,
                kSameOriginAllowPopups,
                Some("endpointB"),
                kSameOrigin,
            ),
            // Same endpoint on both.
            (
                Some("same-origin-allow-popups; report-to=\"endpoint\""),
                kCoepNone,
                Some("same-origin; report-to=\"endpoint\" "),
                kCoepNone,
                Some("endpoint"),
                kSameOriginAllowPopups,
                kSameOriginAllowPopups,
                Some("endpoint"),
                kSameOrigin,
            ),
            // Unsafe coop + same-origin report-only, with reporting on both.
            (
                Some("unsafe-none; report-to=\"endpoint\""),
                kCoepNone,
                Some("same-origin; report-to=\"endpoint\" "),
                kCoepNone,
                Some("endpoint"),
                kUnsafeNone,
                kUnsafeNone,
                Some("endpoint"),
                kSameOrigin,
            ),
            // Same-origin with reporting COOP, invalid COOP report-only.
            (
                Some("same-origin; report-to=\"endpoint\""),
                kCoepNone,
                Some("INVALID HEADER"),
                kCoepNone,
                Some("endpoint"),
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            // Same-origin with COEP
            (
                Some("same-origin"),
                kCoepCorp,
                None,
                kCoepNone,
                None,
                kSameOriginPlusCoep,
                kSameOriginPlusCoep,
                None,
                kUnsafeNone,
            ),
            // Same-origin with report only COEP
            (
                Some("same-origin"),
                kCoepNone,
                None,
                kCoepCorp,
                None,
                kSameOrigin,
                kSameOrigin,
                None,
                kUnsafeNone,
            ),
            // reporting Same-origin with COEP
            (
                None,
                kCoepCorp,
                Some("same-origin"),
                kCoepNone,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kSameOriginPlusCoep,
            ),
            // reporting Same-origin with reporting COEP
            (
                None,
                kCoepNone,
                Some("same-origin"),
                kCoepCorp,
                None,
                kUnsafeNone,
                kSameOriginAllowPopups,
                None,
                kSameOriginPlusCoep,
            ),
            (
                Some("noopener-allow-popups"),
                kCoepNone,
                None,
                kCoepNone,
                None,
                kNoopenerAllowPopups,
                kNoopenerAllowPopups,
                None,
                kUnsafeNone,
            ),
        ];
        let features = test_features();
        for case in cases {
            let mut headers = response_headers(b"HTTP/1.1 200 OK");
            if let Some(value) = case.0 {
                headers.add_header(b"cross-origin-Opener-policy", value.as_bytes());
            }
            if let Some(value) = case.2 {
                headers.add_header(b"cross-origin-opener-policy-report-only", value.as_bytes());
            }
            let mut coop = parse_cross_origin_opener_policy(&headers, &features);
            let coep = CrossOriginEmbedderPolicy {
                value: case.1,
                report_only_value: case.3,
                ..Default::default()
            };
            augment_coop_with_coep(&mut coop, &coep);
            assert_eq!(coop.reporting_endpoint.as_deref(), case.4, "{case:?}");
            assert_eq!(coop.value, case.5, "{case:?}");
            assert_eq!(coop.soap_by_default_value, case.6, "{case:?}");
            assert_eq!(
                coop.report_only_reporting_endpoint.as_deref(),
                case.7,
                "{case:?}"
            );
            assert_eq!(coop.report_only_value, case.8, "{case:?}");
        }
    }

    #[test]
    fn default() {
        // If no COOP header is specified, no policy is enforced by default.
        let headers = response_headers(b"HTTP/1.1 200 OK");
        let features = feature_list(&[&features::CROSS_ORIGIN_OPENER_POLICY]);
        let parsed = parse_cross_origin_opener_policy(&headers, &features);
        assert_eq!(parsed.reporting_endpoint, None);
        assert_eq!(parsed.value, kUnsafeNone);
        assert_eq!(parsed.report_only_reporting_endpoint, None);
        assert_eq!(parsed.report_only_value, kUnsafeNone);
    }

    #[test]
    fn default_with_coop_by_default() {
        // With no COOP header, same-origin-allow-popups is enforced by default,
        // but no policy is reported on by default.
        let headers = response_headers(b"HTTP/1.1 200 OK");
        let features = feature_list(&[
            &features::CROSS_ORIGIN_OPENER_POLICY,
            &features::CROSS_ORIGIN_OPENER_POLICY_BY_DEFAULT,
        ]);
        let parsed = parse_cross_origin_opener_policy(&headers, &features);
        assert_eq!(parsed.reporting_endpoint, None);
        assert_eq!(parsed.value, kSameOriginAllowPopups);
        assert_eq!(parsed.report_only_reporting_endpoint, None);
        assert_eq!(parsed.report_only_value, kUnsafeNone);
    }
}
