// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/declarative_performance_observer_parser.h`
//! and `.cc`: the parser of the `Declarative-Performance-Observer` header.

use chromium_mojom::services::network::public::mojom::declarative_performance_observer as wire;
use net_http_s1::sfv::{BareItem, Dictionary, ParameterizedItem, ParameterizedMember};
use net_http_s1::structured_headers::parse_dictionary;

const K_REPORT_TO: &str = "report-to";
const K_ENTRY_TYPES: &str = "entry-types";
const K_INCLUDE_USER_TIMING: &str = "include-user-timing";
const K_CAPTURE_EARLY_FAILURES: &str = "capture-early-failures";
const K_ENTRY_TYPE_NAVIGATION: &str = "navigation";
const K_ENTRY_TYPE_MARK: &str = "mark";
const K_ENTRY_TYPE_VISIBILITY_STATE: &str = "visibility-state";
const K_ENTRY_TYPE_LARGEST_CONTENTFUL_PAINT: &str = "largest-contentful-paint";

/// `ParseEntryType`: the performance entry type of a name, if it is one.
fn parse_entry_type(type_str: &str) -> Option<wire::PerformanceEntryType> {
    match type_str {
        K_ENTRY_TYPE_NAVIGATION => Some(wire::PerformanceEntryType::kNavigation),
        K_ENTRY_TYPE_MARK => Some(wire::PerformanceEntryType::kMark),
        K_ENTRY_TYPE_VISIBILITY_STATE => Some(wire::PerformanceEntryType::kVisibilityState),
        K_ENTRY_TYPE_LARGEST_CONTENTFUL_PAINT => {
            Some(wire::PerformanceEntryType::kLargestContentfulPaint)
        }
        _ => None,
    }
}

/// `FindItem`: the parameterized item of a member, if the member is an item.
fn find_item<'a>(dict: &'a Dictionary, key: &str) -> Option<&'a ParameterizedItem> {
    let (_, member) = dict.members.iter().find(|(name, _)| name == key)?;
    match member {
        ParameterizedMember::Item(item) => Some(item),
        ParameterizedMember::InnerList(_) => None,
    }
}

/// `FindInnerList`: the items of a member, if the member is an inner list.
fn find_inner_list<'a>(dict: &'a Dictionary, key: &str) -> Option<&'a [ParameterizedItem]> {
    let (_, member) = dict.members.iter().find(|(name, _)| name == key)?;
    match member {
        ParameterizedMember::InnerList(inner_list) => Some(inner_list.items.as_slice()),
        ParameterizedMember::Item(_) => None,
    }
}

/// `ParseDeclarativePerformanceObserverPolicy`. `None` where the C++ returns a
/// null pointer, that is when the header is not a valid dictionary.
pub fn parse_declarative_performance_observer_policy(
    header: &[u8],
) -> Option<wire::DeclarativePerformanceObserverPolicy> {
    let dict = parse_dictionary(header)?;
    let mut policy = wire::DeclarativePerformanceObserverPolicy::default();

    if let Some(BareItem::String(endpoint)) = find_item(&dict, K_REPORT_TO).map(|item| &item.item) {
        policy.reporting_endpoint = Some(endpoint.clone());
    }

    if let Some(items) = find_inner_list(&dict, K_ENTRY_TYPES) {
        for item in items {
            let type_str = match &item.item {
                BareItem::Token(token) => Some(token.as_str()),
                BareItem::String(string) => Some(string.as_str()),
                _ => None,
            };
            if let Some(entry_type) = type_str.and_then(parse_entry_type) {
                policy.entry_types.push(entry_type);
            }
        }
    }

    if let Some(items) = find_inner_list(&dict, K_INCLUDE_USER_TIMING) {
        let user_timing: Vec<String> = items
            .iter()
            .filter_map(|item| match &item.item {
                BareItem::String(string) => Some(string.clone()),
                _ => None,
            })
            .collect();
        policy.include_user_timing = Some(user_timing);
    }

    if let Some(item) = find_item(&dict, K_CAPTURE_EARLY_FAILURES) {
        if let BareItem::Boolean(value) = item.item {
            policy.capture_early_failures = value;
        }
    }

    Some(policy)
}

/// `DoesDeclarativePerformanceObserverHeaderObserveNavigation`: whether the
/// policy has a non-empty reporting endpoint and the navigation entry type.
pub fn does_declarative_performance_observer_header_observe_navigation(header: &[u8]) -> bool {
    parse_declarative_performance_observer_policy(header).is_some_and(|policy| {
        policy
            .reporting_endpoint
            .as_deref()
            .is_some_and(|endpoint| !endpoint.is_empty())
            && policy
                .entry_types
                .contains(&wire::PerformanceEntryType::kNavigation)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy_of(header: &str) -> Option<wire::DeclarativePerformanceObserverPolicy> {
        parse_declarative_performance_observer_policy(header.as_bytes())
    }

    #[test]
    fn parse_valid() {
        let header =
            "report-to=\"default\", entry-types=(\"navigation\" \"visibility-state\" \"mark\")";
        let policy = policy_of(header);
        assert!(policy.is_some());
        let policy = policy.unwrap_or_default();
        assert_eq!(policy.reporting_endpoint.as_deref(), Some("default"));
        assert_eq!(
            policy.entry_types,
            vec![
                wire::PerformanceEntryType::kNavigation,
                wire::PerformanceEntryType::kVisibilityState,
                wire::PerformanceEntryType::kMark,
            ]
        );
    }

    #[test]
    fn parse_invalid() {
        assert!(policy_of("invalid-header-@@").is_none());
    }

    #[test]
    fn parse_user_timing() {
        let policy = policy_of(r#"include-user-timing=("my-mark")"#).unwrap_or_default();
        assert_eq!(policy.include_user_timing, Some(vec!["my-mark".to_owned()]));
    }

    #[test]
    fn parse_early_failures() {
        let policy = policy_of("capture-early-failures=?1").unwrap_or_default();
        assert!(policy.capture_early_failures);
    }

    #[test]
    fn parse_early_failures_implicit_true() {
        // In Structured Headers (RFC 8941 Dictionary), a dictionary member with no
        // value (i.e., just the key name) is implicitly treated as boolean true.
        let policy = policy_of("report-to=\"default\", capture-early-failures").unwrap_or_default();
        assert!(policy.capture_early_failures);
    }

    #[test]
    fn ignore_unknown_fields() {
        let policy =
            policy_of(r#"unknown-field="value", report-to="my-endpoint""#).unwrap_or_default();
        assert_eq!(policy.reporting_endpoint.as_deref(), Some("my-endpoint"));
    }

    #[test]
    fn parse_empty() {
        // structured_headers::ParseDictionary returns an empty dictionary for an
        // empty string, which is valid but results in a policy with no fields.
        let policy = policy_of("");
        assert!(policy.is_some());
        let policy = policy.unwrap_or_default();
        assert!(policy.reporting_endpoint.is_none());
        assert!(policy.entry_types.is_empty());
        assert!(policy.include_user_timing.is_none());
        assert!(!policy.capture_early_failures);
    }

    #[test]
    fn skip_invalid_enum_values() {
        let policy =
            policy_of("entry-types=(\"navigation\" \"invalid-type\" \"mark\")").unwrap_or_default();
        assert_eq!(
            policy.entry_types,
            vec![
                wire::PerformanceEntryType::kNavigation,
                wire::PerformanceEntryType::kMark,
            ]
        );
    }

    #[test]
    fn type_mismatches() {
        // report-to as a token (should be string)
        // capture-early-failures as a string (should be boolean)
        let policy = policy_of("report-to=default, capture-early-failures=\"true\"");
        assert!(policy.is_some());
        let policy = policy.unwrap_or_default();
        assert!(policy.reporting_endpoint.is_none());
        assert!(!policy.capture_early_failures);
    }

    #[test]
    fn does_header_observe_navigation() {
        assert!(
            does_declarative_performance_observer_header_observe_navigation(
                br#"report-to="sink", entry-types=(navigation)"#
            )
        );
        assert!(
            does_declarative_performance_observer_header_observe_navigation(
                br#"report-to="sink", entry-types=("mark" "navigation")"#
            )
        );
        assert!(
            !does_declarative_performance_observer_header_observe_navigation(
                br#"entry-types=(navigation)"#
            )
        );
        assert!(
            !does_declarative_performance_observer_header_observe_navigation(
                br#"report-to="", entry-types=(navigation)"#
            )
        );
        assert!(
            !does_declarative_performance_observer_header_observe_navigation(
                br#"report-to="sink", entry-types=(mark largest-contentful-paint)"#
            )
        );
        assert!(
            !does_declarative_performance_observer_header_observe_navigation(b"invalid-header-@@")
        );
        assert!(!does_declarative_performance_observer_header_observe_navigation(b""));
    }
}
