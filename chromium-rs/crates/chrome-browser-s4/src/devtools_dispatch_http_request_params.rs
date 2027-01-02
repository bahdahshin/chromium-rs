// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/devtools/devtools_dispatch_http_request_params.{h,cc}`:
//! the parameters of the DevTools "dispatch HTTP request" command.

use std::collections::BTreeMap;

use chromium_base::value::{Dict, Value};

/// `DevToolsDispatchHttpRequestParams::QueryParams`.
pub type QueryParams = BTreeMap<String, Vec<String>>;

/// `DevToolsDispatchHttpRequestParams::Headers`.
pub type Headers = BTreeMap<String, String>;

/// `DevToolsDispatchHttpRequestParams`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DevToolsDispatchHttpRequestParams {
    pub service: String,
    pub path: String,
    pub method: String,
    pub body: Option<String>,
    pub stream_id: Option<i32>,
    pub headers: Headers,
    pub query_params: QueryParams,
}

impl DevToolsDispatchHttpRequestParams {
    /// `DevToolsDispatchHttpRequestParams::FromDict`. Returns `None` when
    /// `service`, `path` or `method` is missing or is not a string. Other
    /// entries with the wrong type are skipped.
    pub fn from_dict(dict: &Dict) -> Option<Self> {
        let service = dict.get("service").and_then(Value::as_str)?;
        let path = dict.get("path").and_then(Value::as_str)?;
        let method = dict.get("method").and_then(Value::as_str)?;

        let mut params = Self {
            service: service.to_owned(),
            path: path.to_owned(),
            method: method.to_owned(),
            ..Self::default()
        };

        params.body = dict.get("body").and_then(Value::as_str).map(str::to_owned);

        if let Some(query_params) = dict.get("queryParams").and_then(Value::as_dict) {
            for (key, value) in query_params {
                if let Some(text) = value.as_str() {
                    params
                        .query_params
                        .entry(key.clone())
                        .or_default()
                        .push(text.to_owned());
                } else if let Some(list) = value.as_list() {
                    // The entry is created only when an item is a string, as the
                    // C++ `operator[]` is inside the item loop.
                    for item in list {
                        if let Some(item_text) = item.as_str() {
                            params
                                .query_params
                                .entry(key.clone())
                                .or_default()
                                .push(item_text.to_owned());
                        }
                    }
                }
            }
        }

        if let Some(headers) = dict.get("headers").and_then(Value::as_dict) {
            for (key, value) in headers {
                if let Some(text) = value.as_str() {
                    params.headers.insert(key.clone(), text.to_owned());
                }
            }
        }

        params.stream_id = dict.get("streamId").and_then(Value::as_int);
        Some(params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(json: &str) -> Dict {
        match Value::from_json(json) {
            Some(Value::Dict(dict)) => dict,
            other => panic!("not a dictionary: {other:?}"),
        }
    }

    #[test]
    fn required_fields_only() {
        let params = DevToolsDispatchHttpRequestParams::from_dict(&dict(
            r#"{"service": "svc", "path": "/p", "method": "GET"}"#,
        ))
        .expect("parsed");
        assert_eq!(params.service, "svc");
        assert_eq!(params.path, "/p");
        assert_eq!(params.method, "GET");
        assert_eq!(params.body, None);
        assert_eq!(params.stream_id, None);
        assert!(params.headers.is_empty());
        assert!(params.query_params.is_empty());
    }

    #[test]
    fn missing_required_field_fails() {
        assert!(DevToolsDispatchHttpRequestParams::from_dict(&dict(
            r#"{"path": "/p", "method": "GET"}"#
        ))
        .is_none());
        assert!(DevToolsDispatchHttpRequestParams::from_dict(&dict(
            r#"{"service": "s", "method": "GET"}"#
        ))
        .is_none());
        assert!(DevToolsDispatchHttpRequestParams::from_dict(&dict(
            r#"{"service": "s", "path": "/p"}"#
        ))
        .is_none());
    }

    #[test]
    fn required_field_of_wrong_type_fails() {
        assert!(DevToolsDispatchHttpRequestParams::from_dict(&dict(
            r#"{"service": 1, "path": "/p", "method": "GET"}"#
        ))
        .is_none());
    }

    #[test]
    fn full_dictionary() {
        let params = DevToolsDispatchHttpRequestParams::from_dict(&dict(
            r#"{
                "service": "svc", "path": "/p", "method": "POST",
                "body": "{}", "streamId": 7,
                "headers": {"a": "1", "b": 2, "c": "3"},
                "queryParams": {
                    "q": "x",
                    "l": ["y", 5, "z"],
                    "n": 3,
                    "empty": []
                }
            }"#,
        ))
        .expect("parsed");
        assert_eq!(params.body.as_deref(), Some("{}"));
        assert_eq!(params.stream_id, Some(7));
        let headers: Vec<(&str, &str)> = params
            .headers
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(headers, vec![("a", "1"), ("c", "3")]);
        assert_eq!(params.query_params.get("q"), Some(&vec!["x".to_owned()]));
        assert_eq!(
            params.query_params.get("l"),
            Some(&vec!["y".to_owned(), "z".to_owned()])
        );
        // A list without strings creates no entry: the C++ `operator[]` runs
        // only for a string item.
        assert!(!params.query_params.contains_key("empty"));
        // A number is neither a string nor a list: no entry.
        assert!(!params.query_params.contains_key("n"));
    }

    #[test]
    fn stream_id_must_be_an_integer() {
        let params = DevToolsDispatchHttpRequestParams::from_dict(&dict(
            r#"{"service": "s", "path": "/p", "method": "GET", "streamId": "7"}"#,
        ))
        .expect("parsed");
        assert_eq!(params.stream_id, None);
    }

    #[test]
    fn body_of_wrong_type_is_ignored() {
        let params = DevToolsDispatchHttpRequestParams::from_dict(&dict(
            r#"{"service": "s", "path": "/p", "method": "GET", "body": 1}"#,
        ))
        .expect("parsed");
        assert_eq!(params.body, None);
    }
}
