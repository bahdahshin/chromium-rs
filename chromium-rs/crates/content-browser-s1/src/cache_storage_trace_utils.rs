// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/cache_storage/cache_storage_trace_utils.h` and
//! `.cc`.
//!
//! The helpers that turn Cache Storage values into the arguments of the trace
//! macros. The C++ builds a `base::trace_event::TracedValue`, which is a
//! dictionary. This port builds the same dictionary, as [`TracedValue`], with
//! the same keys, in the same order. It does not record a trace event.

use std::fmt::Debug;

use chromium_mojom::services::network::public::mojom::fetch_api::{FetchResponseType, RequestMode};
use chromium_mojom::third_party::blink::public::mojom::cache_storage::cache_storage::{
    BatchOperation, CacheEntry, CacheQueryOptions, CacheStorageError, MultiCacheQueryOptions,
    OperationType,
};
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::FetchAPIRequest;
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_response::FetchAPIResponse;

/// One value of a [`TracedValue`] dictionary. These are the kinds that the
/// helpers of this file set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TracedItem {
    /// `SetString`.
    String(String),
    /// `SetInteger`.
    Integer(i64),
    /// `SetBoolean`.
    Boolean(bool),
    /// `SetValue`, a nested dictionary.
    Value(TracedValue),
}

/// A `base::trace_event::TracedValue`: a dictionary with string keys. A key set
/// again replaces its value and keeps its place, as `base::Value::Dict` does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TracedValue {
    entries: Vec<(String, TracedItem)>,
}

impl TracedValue {
    /// An empty dictionary, as `std::make_unique<TracedValue>()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SetString(name, value)`.
    pub fn set_string(&mut self, name: &str, value: &str) {
        self.set(name, TracedItem::String(value.to_string()));
    }

    /// `SetInteger(name, value)`.
    pub fn set_integer(&mut self, name: &str, value: i64) {
        self.set(name, TracedItem::Integer(value));
    }

    /// `SetBoolean(name, value)`.
    pub fn set_boolean(&mut self, name: &str, value: bool) {
        self.set(name, TracedItem::Boolean(value));
    }

    /// `SetValue(name, value)`: stores a copy of the nested dictionary.
    pub fn set_value(&mut self, name: &str, value: TracedValue) {
        self.set(name, TracedItem::Value(value));
    }

    /// The value stored under `name`, if any.
    pub fn get(&self, name: &str) -> Option<&TracedItem> {
        self.entries
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, item)| item)
    }

    /// The number of keys.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the dictionary has no keys.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn set(&mut self, name: &str, item: TracedItem) {
        match self.entries.iter_mut().find(|(key, _)| key == name) {
            Some((_, slot)) => *slot = item,
            None => self.entries.push((name.to_string(), item)),
        }
    }
}

/// `MojoEnumToString`: the text of a mojom enum. This port gives the Rust
/// variant name, as `Debug` does. The generated `operator<<` is not in the
/// source tree, so the text is not compared with it.
fn mojo_enum_to_string<T: Debug>(value: T) -> String {
    format!("{value:?}")
}

/// `CacheStorageTracedValue(blink::mojom::CacheStorageError)`.
pub fn cache_storage_traced_value_error(error: CacheStorageError) -> String {
    mojo_enum_to_string(error)
}

/// `CacheStorageTracedValue(const FetchAPIRequestPtr&)`. A null request gives
/// an empty dictionary.
pub fn cache_storage_traced_value_request(request: Option<&FetchAPIRequest>) -> TracedValue {
    let mut value = TracedValue::new();
    if let Some(request) = request {
        value.set_string("url", &request.url.url);
        value.set_string("method", &request.method);
        value.set_string("mode", &mojo_enum_to_string::<RequestMode>(request.mode));
    }
    value
}

/// `CacheStorageTracedValue(const std::vector<FetchAPIRequestPtr>&)`: the
/// count, and the first request.
pub fn cache_storage_traced_value_request_list(request_list: &[FetchAPIRequest]) -> TracedValue {
    let mut value = TracedValue::new();
    value.set_integer("count", request_list.len() as i64);
    if let Some(first) = request_list.first() {
        value.set_value("first", cache_storage_traced_value_request(Some(first)));
    }
    value
}

/// `CacheStorageTracedValue(const FetchAPIResponsePtr&)`. The URL is the last
/// entry of the URL list. A null response gives an empty dictionary.
pub fn cache_storage_traced_value_response(response: Option<&FetchAPIResponse>) -> TracedValue {
    let mut value = TracedValue::new();
    if let Some(response) = response {
        if let Some(url) = response.url_list.last() {
            value.set_string("url", &url.url);
        }
        value.set_string(
            "type",
            &mojo_enum_to_string::<FetchResponseType>(response.response_type),
        );
    }
    value
}

/// `CacheStorageTracedValue(const std::vector<FetchAPIResponsePtr>&)`: the
/// count, and the first response.
pub fn cache_storage_traced_value_response_list(response_list: &[FetchAPIResponse]) -> TracedValue {
    let mut value = TracedValue::new();
    value.set_integer("count", response_list.len() as i64);
    if let Some(first) = response_list.first() {
        value.set_value("first", cache_storage_traced_value_response(Some(first)));
    }
    value
}

/// `CacheStorageTracedValue(const CacheQueryOptionsPtr&)`. A null options gives
/// an empty dictionary.
pub fn cache_storage_traced_value_query_options(
    options: Option<&CacheQueryOptions>,
) -> TracedValue {
    let mut value = TracedValue::new();
    if let Some(options) = options {
        value.set_boolean("ignore_method", options.ignore_method);
        value.set_boolean("ignore_search", options.ignore_search);
        value.set_boolean("ignore_vary", options.ignore_vary);
    }
    value
}

/// `CacheStorageTracedValue(const MultiCacheQueryOptionsPtr&)`. A null options
/// gives an empty dictionary, without the `cache_name` key.
pub fn cache_storage_traced_value_multi_query_options(
    options: Option<&MultiCacheQueryOptions>,
) -> TracedValue {
    let Some(options) = options else {
        return TracedValue::new();
    };
    let mut value = cache_storage_traced_value_query_options(Some(&options.query_options));
    if let Some(cache_name) = &options.cache_name {
        value.set_string("cache_name", cache_name);
    }
    value
}

/// `CacheStorageTracedValue(const BatchOperationPtr&)`. A null operation gives
/// an empty dictionary.
pub fn cache_storage_traced_value_batch_operation(op: Option<&BatchOperation>) -> TracedValue {
    let mut value = TracedValue::new();
    if let Some(op) = op {
        value.set_string(
            "operation_type",
            &mojo_enum_to_string::<OperationType>(op.operation_type),
        );
        value.set_value(
            "request",
            cache_storage_traced_value_request(Some(&op.request)),
        );
        value.set_value(
            "response",
            cache_storage_traced_value_response(op.response.as_ref()),
        );
        value.set_value(
            "options",
            cache_storage_traced_value_query_options(op.match_options.as_ref()),
        );
    }
    value
}

/// `CacheStorageTracedValue(const std::vector<BatchOperationPtr>&)`: the count,
/// and the first operation.
pub fn cache_storage_traced_value_batch_operation_list(
    operation_list: &[BatchOperation],
) -> TracedValue {
    let mut value = TracedValue::new();
    value.set_integer("count", operation_list.len() as i64);
    if let Some(first) = operation_list.first() {
        value.set_value(
            "first",
            cache_storage_traced_value_batch_operation(Some(first)),
        );
    }
    value
}

/// `CacheStorageTracedValue(const std::vector<std::u16string>&)`: the count, and
/// the first string.
pub fn cache_storage_traced_value_string_list(string_list: &[String]) -> TracedValue {
    let mut value = TracedValue::new();
    value.set_integer("count", string_list.len() as i64);
    if let Some(first) = string_list.first() {
        value.set_string("first", first);
    }
    value
}

/// `CacheStorageTracedValue(const std::vector<CacheEntryPtr>&)`: the count, and
/// the request and the response of the first entry.
pub fn cache_storage_traced_value_cache_entries(entries: &[CacheEntry]) -> TracedValue {
    let mut value = TracedValue::new();
    value.set_integer("count", entries.len() as i64);
    if let Some(front) = entries.first() {
        let mut first = TracedValue::new();
        first.set_value(
            "request",
            cache_storage_traced_value_request(Some(&front.request)),
        );
        first.set_value(
            "response",
            cache_storage_traced_value_response(Some(&front.response)),
        );
        value.set_value("first", first);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::url::mojom::url::Url;

    fn request(url: &str, method: &str, mode: RequestMode) -> FetchAPIRequest {
        FetchAPIRequest {
            url: Url {
                url: url.to_string(),
            },
            method: method.to_string(),
            mode,
            ..Default::default()
        }
    }

    fn response(urls: &[&str], response_type: FetchResponseType) -> FetchAPIResponse {
        FetchAPIResponse {
            url_list: urls
                .iter()
                .map(|url| Url {
                    url: url.to_string(),
                })
                .collect(),
            response_type,
            ..Default::default()
        }
    }

    #[test]
    fn error_is_the_name_of_the_constant() {
        assert_eq!(
            cache_storage_traced_value_error(CacheStorageError::kErrorStorage),
            "kErrorStorage"
        );
        assert_eq!(
            cache_storage_traced_value_error(CacheStorageError::kSuccess),
            "kSuccess"
        );
    }

    #[test]
    fn null_request_is_an_empty_dictionary() {
        assert!(cache_storage_traced_value_request(None).is_empty());
        assert!(cache_storage_traced_value_response(None).is_empty());
        assert!(cache_storage_traced_value_query_options(None).is_empty());
        assert!(cache_storage_traced_value_multi_query_options(None).is_empty());
        assert!(cache_storage_traced_value_batch_operation(None).is_empty());
    }

    #[test]
    fn request_has_url_method_and_mode() {
        let value = cache_storage_traced_value_request(Some(&request(
            "https://example.com/a",
            "POST",
            RequestMode::kCors,
        )));
        assert_eq!(value.len(), 3);
        assert_eq!(
            value.get("url"),
            Some(&TracedItem::String("https://example.com/a".to_string()))
        );
        assert_eq!(
            value.get("method"),
            Some(&TracedItem::String("POST".to_string()))
        );
        assert_eq!(
            value.get("mode"),
            Some(&TracedItem::String("kCors".to_string()))
        );
    }

    #[test]
    fn response_uses_the_last_url_and_the_type() {
        let value = cache_storage_traced_value_response(Some(&response(
            &["https://a.example/", "https://b.example/"],
            FetchResponseType::kOpaque,
        )));
        assert_eq!(
            value.get("url"),
            Some(&TracedItem::String("https://b.example/".to_string()))
        );
        assert_eq!(
            value.get("type"),
            Some(&TracedItem::String("kOpaque".to_string()))
        );
    }

    #[test]
    fn response_without_urls_has_only_the_type() {
        let value =
            cache_storage_traced_value_response(Some(&response(&[], FetchResponseType::kDefault)));
        assert_eq!(value.len(), 1);
        assert!(value.get("url").is_none());
    }

    #[test]
    fn request_list_has_count_and_first_only_when_not_empty() {
        let empty = cache_storage_traced_value_request_list(&[]);
        assert_eq!(empty.len(), 1);
        assert_eq!(empty.get("count"), Some(&TracedItem::Integer(0)));

        let list = [
            request("https://a.example/", "GET", RequestMode::kNoCors),
            request("https://b.example/", "GET", RequestMode::kSameOrigin),
        ];
        let value = cache_storage_traced_value_request_list(&list);
        assert_eq!(value.get("count"), Some(&TracedItem::Integer(2)));
        assert_eq!(
            value.get("first"),
            Some(&TracedItem::Value(cache_storage_traced_value_request(
                Some(&list[0])
            )))
        );
    }

    #[test]
    fn response_list_has_count_and_first() {
        let list = [
            response(&["https://a.example/"], FetchResponseType::kBasic),
            response(&["https://b.example/"], FetchResponseType::kCors),
        ];
        let value = cache_storage_traced_value_response_list(&list);
        assert_eq!(value.get("count"), Some(&TracedItem::Integer(2)));
        assert_eq!(
            value.get("first"),
            Some(&TracedItem::Value(cache_storage_traced_value_response(
                Some(&list[0])
            )))
        );
    }

    #[test]
    fn query_options_keep_the_three_flags_in_order() {
        let options = CacheQueryOptions {
            ignore_search: true,
            ignore_method: false,
            ignore_vary: true,
        };
        let value = cache_storage_traced_value_query_options(Some(&options));
        let keys: Vec<&str> = value.entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["ignore_method", "ignore_search", "ignore_vary"]);
        assert_eq!(
            value.get("ignore_method"),
            Some(&TracedItem::Boolean(false))
        );
        assert_eq!(value.get("ignore_search"), Some(&TracedItem::Boolean(true)));
        assert_eq!(value.get("ignore_vary"), Some(&TracedItem::Boolean(true)));
    }

    #[test]
    fn multi_query_options_add_the_cache_name_only_when_set() {
        let query_options = CacheQueryOptions {
            ignore_search: false,
            ignore_method: true,
            ignore_vary: false,
        };
        let without_name = MultiCacheQueryOptions {
            query_options: query_options.clone(),
            cache_name: None,
        };
        assert_eq!(
            cache_storage_traced_value_multi_query_options(Some(&without_name)).len(),
            3
        );

        let with_name = MultiCacheQueryOptions {
            query_options,
            cache_name: Some("v1".to_string()),
        };
        let value = cache_storage_traced_value_multi_query_options(Some(&with_name));
        assert_eq!(value.len(), 4);
        assert_eq!(
            value.get("cache_name"),
            Some(&TracedItem::String("v1".to_string()))
        );
    }

    #[test]
    fn batch_operation_has_type_request_response_and_options() {
        let op = BatchOperation {
            operation_type: OperationType::kPut,
            request: request("https://a.example/", "PUT", RequestMode::kSameOrigin),
            response: None,
            match_options: None,
        };
        let value = cache_storage_traced_value_batch_operation(Some(&op));
        let keys: Vec<&str> = value.entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["operation_type", "request", "response", "options"]);
        assert_eq!(
            value.get("operation_type"),
            Some(&TracedItem::String("kPut".to_string()))
        );
        // A missing response and missing options are empty nested dictionaries.
        assert_eq!(
            value.get("response"),
            Some(&TracedItem::Value(TracedValue::new()))
        );
        assert_eq!(
            value.get("options"),
            Some(&TracedItem::Value(TracedValue::new()))
        );
    }

    #[test]
    fn batch_operation_list_has_count_and_first() {
        let op = || BatchOperation {
            operation_type: OperationType::kDelete,
            request: request("https://a.example/", "GET", RequestMode::kNavigate),
            response: None,
            match_options: None,
        };
        let list = [op(), op()];
        let value = cache_storage_traced_value_batch_operation_list(&list);
        assert_eq!(value.get("count"), Some(&TracedItem::Integer(2)));
        assert!(value.get("first").is_some());
    }

    #[test]
    fn string_list_has_count_and_first_string() {
        let value = cache_storage_traced_value_string_list(&["one".to_string(), "two".to_string()]);
        assert_eq!(value.get("count"), Some(&TracedItem::Integer(2)));
        assert_eq!(
            value.get("first"),
            Some(&TracedItem::String("one".to_string()))
        );
        assert_eq!(cache_storage_traced_value_string_list(&[]).len(), 1);
    }

    #[test]
    fn cache_entries_have_count_and_first_request_and_response() {
        let entries = [CacheEntry {
            request: request("https://a.example/", "GET", RequestMode::kCors),
            response: response(&["https://a.example/"], FetchResponseType::kCors),
        }];
        let value = cache_storage_traced_value_cache_entries(&entries);
        assert_eq!(value.get("count"), Some(&TracedItem::Integer(1)));
        let Some(TracedItem::Value(first)) = value.get("first") else {
            panic!("first must be a dictionary");
        };
        let keys: Vec<&str> = first.entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["request", "response"]);
        assert_eq!(cache_storage_traced_value_cache_entries(&[]).len(), 1);
    }

    #[test]
    fn set_again_replaces_the_value_and_keeps_its_place() {
        let mut value = TracedValue::new();
        value.set_integer("a", 1);
        value.set_integer("b", 2);
        value.set_integer("a", 3);
        assert_eq!(value.len(), 2);
        assert_eq!(value.get("a"), Some(&TracedItem::Integer(3)));
        assert_eq!(value.entries[0].0, "a");
    }
}
