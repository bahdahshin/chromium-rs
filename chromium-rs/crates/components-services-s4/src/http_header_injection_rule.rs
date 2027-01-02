// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/network_header_injection/core/http_header_injection_rule.{h,cc}`.

use chromium_base::value::{Dict, Value};

/// `kKeyPatterns`.
pub const KEY_PATTERNS: &str = "patterns";
/// `kKeyHeaders`.
pub const KEY_HEADERS: &str = "headers";
/// `kKeyHeaderName`.
pub const KEY_HEADER_NAME: &str = "name";
/// `kKeyHeaderValue`.
pub const KEY_HEADER_VALUE: &str = "value";

/// `enterprise_custom_headers::HttpHeaderInjectionRule`: a structured
/// representation of a policy rule for HTTP header injection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpHeaderInjectionRule {
    /// The URL patterns that the headers are injected into.
    pub url_patterns: Vec<String>,
    /// The (name, value) pairs of the headers to inject.
    pub headers: Vec<(String, String)>,
}

impl HttpHeaderInjectionRule {
    /// `HttpHeaderInjectionRule::FromValue`. Returns `None` if the value does
    /// not represent a valid rule: a rule needs at least one string pattern
    /// and at least one complete header.
    pub fn from_value(value: &Value) -> Option<Self> {
        let rule_dict: &Dict = value.as_dict()?;
        let policy_patterns = rule_dict.get(KEY_PATTERNS).and_then(Value::as_list)?;
        let headers = rule_dict.get(KEY_HEADERS).and_then(Value::as_list)?;

        let url_patterns: Vec<String> = policy_patterns
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();

        let mut rule_headers: Vec<(String, String)> = Vec::new();
        for header_value in headers {
            let Some(header_dict) = header_value.as_dict() else {
                continue;
            };
            let name = header_dict.get(KEY_HEADER_NAME).and_then(Value::as_str);
            let val = header_dict.get(KEY_HEADER_VALUE).and_then(Value::as_str);
            if let (Some(name), Some(val)) = (name, val) {
                rule_headers.push((name.to_string(), val.to_string()));
            }
        }

        if url_patterns.is_empty() || rule_headers.is_empty() {
            return None;
        }
        Some(Self {
            url_patterns,
            headers: rule_headers,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A header dictionary with a name and a value.
    fn header(name: &str, value: &str) -> Dict {
        let mut dict = Dict::new();
        dict.insert(KEY_HEADER_NAME.to_string(), Value::from(name));
        dict.insert(KEY_HEADER_VALUE.to_string(), Value::from(value));
        dict
    }

    #[test]
    fn parse_valid_value() {
        let mut rule_dict = Dict::new();
        rule_dict.insert(
            KEY_PATTERNS.to_string(),
            Value::from(vec![Value::from("example.com"), Value::from("google.com")]),
        );
        rule_dict.insert(
            KEY_HEADERS.to_string(),
            Value::from(vec![
                Value::from(header("X-Header-1", "Value1")),
                Value::from(header("X-Header-2", "Value2")),
            ]),
        );

        let rule = HttpHeaderInjectionRule::from_value(&Value::from(rule_dict));

        let rule = rule.expect("the rule is valid");
        assert_eq!(2, rule.url_patterns.len());
        assert_eq!("example.com", rule.url_patterns[0]);
        assert_eq!("google.com", rule.url_patterns[1]);
        assert_eq!(2, rule.headers.len());
        assert_eq!("X-Header-1", rule.headers[0].0);
        assert_eq!("Value1", rule.headers[0].1);
        assert_eq!("X-Header-2", rule.headers[1].0);
        assert_eq!("Value2", rule.headers[1].1);
    }

    #[test]
    fn parse_invalid_dict() {
        // Non-dict value should fail.
        assert!(HttpHeaderInjectionRule::from_value(&Value::Int(42)).is_none());

        // Empty dict should fail.
        assert!(HttpHeaderInjectionRule::from_value(&Value::from(Dict::new())).is_none());
    }

    #[test]
    fn parse_missing_keys() {
        let mut rule_dict = Dict::new();
        // Missing headers list.
        rule_dict.insert(
            KEY_PATTERNS.to_string(),
            Value::from(vec![Value::from("example.com")]),
        );
        assert!(HttpHeaderInjectionRule::from_value(&Value::from(rule_dict.clone())).is_none());

        // Missing patterns list.
        let mut rule_dict = Dict::new();
        rule_dict.insert(
            KEY_HEADERS.to_string(),
            Value::from(vec![Value::from(header("X-Header", "Value"))]),
        );
        assert!(HttpHeaderInjectionRule::from_value(&Value::from(rule_dict)).is_none());
    }

    #[test]
    fn parse_malformed_headers() {
        let mut rule_dict = Dict::new();
        rule_dict.insert(
            KEY_PATTERNS.to_string(),
            Value::from(vec![Value::from("example.com")]),
        );
        // Headers list contains non-dict or dicts without name/value keys.
        let mut incomplete_header = Dict::new();
        incomplete_header.insert(KEY_HEADER_NAME.to_string(), Value::from("X-Header"));
        rule_dict.insert(
            KEY_HEADERS.to_string(),
            Value::from(vec![
                // Invalid type, should be skipped.
                Value::Int(42),
                Value::from(incomplete_header),
                Value::from(header("X-Test", "Ok")),
            ]),
        );

        let rule = HttpHeaderInjectionRule::from_value(&Value::from(rule_dict));

        // The parsing should still succeed because there is at least one valid
        // header.
        let rule = rule.expect("the rule is valid");
        assert_eq!(1, rule.headers.len());
        assert_eq!("X-Test", rule.headers[0].0);
        assert_eq!("Ok", rule.headers[0].1);
    }

    #[test]
    fn parse_no_valid_patterns() {
        let mut rule_dict = Dict::new();
        // Invalid pattern type.
        rule_dict.insert(KEY_PATTERNS.to_string(), Value::from(vec![Value::Int(42)]));
        rule_dict.insert(
            KEY_HEADERS.to_string(),
            Value::from(vec![Value::from(header("X-Test", "Value"))]),
        );

        // Should fail because there are no valid patterns parsed.
        assert!(HttpHeaderInjectionRule::from_value(&Value::from(rule_dict)).is_none());
    }
}
