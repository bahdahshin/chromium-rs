// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/integrity_policy_parser.{h,cc}`: the
//! `Integrity-Policy` and `Integrity-Policy-Report-Only` response headers.

use chromium_base::feature::FeatureList;
use chromium_mojom::services::network::public::mojom::integrity_policy::{
    IntegrityPolicy_Destination, IntegrityPolicy_Source,
};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::sfv::{serialize_bare_item, Dictionary, ParameterizedMember};
use net_http_s1::structured_headers::parse_dictionary;
use services_network_s6::features::INTEGRITY_POLICY_SCRIPT;
use services_network_s6::integrity_policy::IntegrityPolicy;

/// `network::IntegrityPolicyHeaderType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegrityPolicyHeaderType {
    /// `kEnforce`: the `Integrity-Policy` header.
    Enforce,
    /// `kReportOnly`: the `Integrity-Policy-Report-Only` header.
    ReportOnly,
}

/// The text of a header value for a message. The C++ strings may hold any
/// bytes, but a message is a `std::string` that is shown to developers, so
/// bytes that are not UTF-8 are replaced.
fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `HandleKeyValue`: handles one member of the dictionary.
fn handle_key_value(
    key: &str,
    value: &ParameterizedMember,
    header_name: &str,
    policy: &mut IntegrityPolicy,
) {
    if key != "blocked-destinations" && key != "sources" && key != "endpoints" {
        policy
            .parsing_errors
            .push(format!("Unrecognized {key} in {header_name} header."));
        return;
    }

    let Some(inner_list) = value.get_if_inner_list() else {
        policy
            .parsing_errors
            .push(format!("The {header_name} value is not a list."));
        return;
    };
    for parameter in &inner_list.items {
        let Some(parameter_value) = parameter.item.get_if_token() else {
            let serialized = serialize_bare_item(&parameter.item).unwrap_or_default();
            policy.parsing_errors.push(format!(
                "The {header_name} item '{serialized}' is not a token."
            ));
            continue;
        };
        if key == "blocked-destinations" {
            if parameter_value == "script" {
                policy
                    .blocked_destinations
                    .push(IntegrityPolicy_Destination::kScript);
            } else {
                policy.parsing_errors.push(format!(
                    "The {header_name} destination '{parameter_value}' is not supported."
                ));
            }
        } else if key == "sources" {
            if parameter_value == "inline" {
                policy.sources.push(IntegrityPolicy_Source::kInline);
            } else {
                policy.parsing_errors.push(format!(
                    "The {header_name} source '{parameter_value}' is not supported."
                ));
            }
        } else {
            // DCHECK(key == "endpoints").
            policy.endpoints.push(parameter_value.to_owned());
        }
    }
}

/// `ParseIntegrityPolicyFromHeaders`.
///
/// # Panics
///
/// Panics if `kIntegrityPolicyScript` is not enabled in `features`, as the C++
/// `CHECK` does.
pub fn parse_integrity_policy_from_headers(
    features: &FeatureList,
    headers: &HttpResponseHeaders,
    header_type: IntegrityPolicyHeaderType,
) -> IntegrityPolicy {
    assert!(
        features.is_enabled(&INTEGRITY_POLICY_SCRIPT),
        "kIntegrityPolicyScript must be enabled"
    );
    let mut parsed_policy = IntegrityPolicy::default();
    let header_name = match header_type {
        IntegrityPolicyHeaderType::Enforce => "Integrity-Policy",
        IntegrityPolicyHeaderType::ReportOnly => "Integrity-Policy-Report-Only",
    };

    let integrity_policy_header = headers
        .get_normalized_header(header_name.as_bytes())
        .unwrap_or_default();
    if integrity_policy_header.is_empty() {
        return parsed_policy;
    }

    let Some(dictionary) = parse_dictionary(&integrity_policy_header) else {
        parsed_policy.parsing_errors.push(format!(
            "The {header_name} value \"{}\" is not a dictionary.",
            text_of(&integrity_policy_header)
        ));
        return parsed_policy;
    };

    handle_dictionary(&dictionary, header_name, &mut parsed_policy);
    parsed_policy
}

/// The loop over the policy dictionary, and the default source.
fn handle_dictionary(dictionary: &Dictionary, header_name: &str, policy: &mut IntegrityPolicy) {
    let mut has_sources_key = false;
    // https://w3c.github.io/webappsec-subresource-integrity/#processing-an-integrity-policy
    for (key, value) in &dictionary.members {
        if key == "sources" {
            has_sources_key = true;
        }
        handle_key_value(key, value, header_name, policy);
    }
    if !has_sources_key {
        // A missing `sources` key means "inline", so that future sources can be
        // added without every developer naming the one that exists today.
        policy.sources.push(IntegrityPolicy_Source::kInline);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use net_http_s1::http_response_headers::Builder;
    use net_http_s1::http_version::HttpVersion;

    struct TestCase {
        integrity_policy_header: Option<&'static str>,
        blocked_destinations: Vec<IntegrityPolicy_Destination>,
        sources: Vec<IntegrityPolicy_Source>,
        endpoints: Vec<&'static str>,
        parsing_errors: Vec<&'static str>,
        header_type: IntegrityPolicyHeaderType,
    }

    fn case(
        integrity_policy_header: Option<&'static str>,
        blocked_destinations: Vec<IntegrityPolicy_Destination>,
        sources: Vec<IntegrityPolicy_Source>,
        endpoints: Vec<&'static str>,
        parsing_errors: Vec<&'static str>,
    ) -> TestCase {
        TestCase {
            integrity_policy_header,
            blocked_destinations,
            sources,
            endpoints,
            parsing_errors,
            header_type: IntegrityPolicyHeaderType::Enforce,
        }
    }

    fn none() -> Vec<IntegrityPolicy_Destination> {
        Vec::new()
    }

    fn no_sources() -> Vec<IntegrityPolicy_Source> {
        Vec::new()
    }

    fn inline() -> Vec<IntegrityPolicy_Source> {
        vec![IntegrityPolicy_Source::kInline]
    }

    fn script() -> Vec<IntegrityPolicy_Destination> {
        vec![IntegrityPolicy_Destination::kScript]
    }

    fn no_strings() -> Vec<&'static str> {
        Vec::new()
    }

    #[test]
    fn parse() {
        let mut features = FeatureList::default();
        features.set_enabled(&INTEGRITY_POLICY_SCRIPT, true);

        let mut test_cases = vec![
            case(None, none(), no_sources(), no_strings(), no_strings()),
            case(Some(""), none(), no_sources(), no_strings(), no_strings()),
            case(
                Some("not a dictionary"),
                none(),
                no_sources(),
                no_strings(),
                vec!["The Integrity-Policy value \"not a dictionary\" is not a dictionary."],
            ),
            case(
                Some("wrongkey=(something)"),
                none(),
                inline(),
                no_strings(),
                vec!["Unrecognized wrongkey in Integrity-Policy header."],
            ),
            case(
                Some("wrongkey=()"),
                none(),
                inline(),
                no_strings(),
                vec!["Unrecognized wrongkey in Integrity-Policy header."],
            ),
            case(
                Some("wrongkey=(something other)"),
                none(),
                inline(),
                no_strings(),
                vec!["Unrecognized wrongkey in Integrity-Policy header."],
            ),
            case(
                Some("wrongkey=something"),
                none(),
                inline(),
                no_strings(),
                vec!["Unrecognized wrongkey in Integrity-Policy header."],
            ),
            case(
                Some("blocked-destinations=script"),
                none(),
                inline(),
                no_strings(),
                vec!["The Integrity-Policy value is not a list."],
            ),
            case(
                Some("wrongkey=(something), blocked-destinations=(script)"),
                script(),
                inline(),
                no_strings(),
                vec!["Unrecognized wrongkey in Integrity-Policy header."],
            ),
            case(
                Some("wrongkey=(something), blocked-destinations=(wrongdestination script)"),
                script(),
                inline(),
                no_strings(),
                vec![
                    "Unrecognized wrongkey in Integrity-Policy header.",
                    "The Integrity-Policy destination 'wrongdestination' is not supported.",
                ],
            ),
            case(
                Some("blocked-destinations=(unsupported)"),
                none(),
                inline(),
                no_strings(),
                vec!["The Integrity-Policy destination 'unsupported' is not supported."],
            ),
            case(
                Some("sources=(inline)"),
                none(),
                inline(),
                no_strings(),
                no_strings(),
            ),
            case(
                Some("blocked-destinations=(script)"),
                script(),
                inline(),
                no_strings(),
                no_strings(),
            ),
            case(
                Some("blocked-destinations=(script), sources=(inline)"),
                script(),
                inline(),
                no_strings(),
                no_strings(),
            ),
            case(
                Some("blocked-destinations=(script), sources=(inline other)"),
                script(),
                inline(),
                no_strings(),
                vec!["The Integrity-Policy source 'other' is not supported."],
            ),
            case(
                Some("blocked-destinations=(script), sources=(other)"),
                script(),
                no_sources(),
                no_strings(),
                vec!["The Integrity-Policy source 'other' is not supported."],
            ),
            case(
                Some("endpoints=(https://example.com/api)"),
                none(),
                inline(),
                vec!["https://example.com/api"],
                no_strings(),
            ),
            case(
                Some("sources=(inline), blocked-destinations=(script), endpoints=(https://example.com/api)"),
                script(),
                inline(),
                vec!["https://example.com/api"],
                no_strings(),
            ),
            case(
                Some("blocked-destinations=(script), endpoints=(endpoint1 endpoint2)"),
                script(),
                inline(),
                vec!["endpoint1", "endpoint2"],
                no_strings(),
            ),
            case(
                Some("blocked-destinations=(script), endpoints=(invalid1, invalid2)"),
                none(),
                no_sources(),
                no_strings(),
                vec![
                    "The Integrity-Policy value \"blocked-destinations=(script), endpoints=(invalid1, invalid2)\" is not a dictionary.",
                ],
            ),
            case(
                Some("sources=(other), blocked-destinations=(script)"),
                script(),
                no_sources(),
                no_strings(),
                vec!["The Integrity-Policy source 'other' is not supported."],
            ),
            case(
                Some("sources=(inline), blocked-destinations=[], endpoints=[]"),
                none(),
                no_sources(),
                no_strings(),
                vec![
                    "The Integrity-Policy value \"sources=(inline), blocked-destinations=[], endpoints=[]\" is not a dictionary.",
                ],
            ),
            case(
                Some("sources=(\"inline\")"),
                none(),
                no_sources(),
                no_strings(),
                vec!["The Integrity-Policy item '\"inline\"' is not a token."],
            ),
            case(
                Some("sources=(123)"),
                none(),
                no_sources(),
                no_strings(),
                vec!["The Integrity-Policy item '123' is not a token."],
            ),
        ];
        // The report-only case.
        let mut report_only = case(
            Some("not a dictionary"),
            none(),
            no_sources(),
            no_strings(),
            vec![
                "The Integrity-Policy-Report-Only value \"not a dictionary\" is not a dictionary.",
            ],
        );
        report_only.header_type = IntegrityPolicyHeaderType::ReportOnly;
        test_cases.push(report_only);

        for test_case in &test_cases {
            let mut builder = Builder::new(HttpVersion::new(1, 1), b"200 OK");
            if let Some(value) = test_case.integrity_policy_header {
                let name: &[u8] = match test_case.header_type {
                    IntegrityPolicyHeaderType::Enforce => b"Integrity-Policy",
                    IntegrityPolicyHeaderType::ReportOnly => b"Integrity-Policy-Report-Only",
                };
                builder.add_header(name, value.as_bytes());
            }
            let headers = builder.build();
            let policy =
                parse_integrity_policy_from_headers(&features, &headers, test_case.header_type);

            assert_eq!(policy.blocked_destinations, test_case.blocked_destinations);
            assert_eq!(policy.sources, test_case.sources);
            let endpoints: Vec<&str> = policy.endpoints.iter().map(String::as_str).collect();
            assert_eq!(endpoints, test_case.endpoints);
            let errors: Vec<&str> = policy.parsing_errors.iter().map(String::as_str).collect();
            assert_eq!(errors, test_case.parsing_errors);
        }
    }
}
