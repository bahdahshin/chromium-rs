// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/native_messaging/native_messaging_helpers.{h,cc}`.

use chromium_base::value::{Dict, JsonOptions, List, Value};
use remoting_host_s2::native_messaging::native_messaging_constants::{
    HOST_VERSION, MESSAGE_ID, MESSAGE_TYPE, SUPPORTED_FEATURES,
};

/// `ParseNativeMessageJson`: parses a serialized JSON message from either the
/// CRD website client or a native messaging host instance.
///
/// Returns true if the message was parsed. If parsing fails, `message_type`
/// and `parsed_message` are not changed. The message is bytes, as the C++
/// `std::string` is. Bytes that are not UTF-8 are rejected here.
///
/// `message_type` is set only when the message has a string `type` field.
pub fn parse_native_message_json(
    message: &[u8],
    message_type: &mut String,
    parsed_message: &mut Dict,
) -> bool {
    let Some(text) = std::str::from_utf8(message).ok() else {
        return false;
    };
    let Some(message_value) = Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS) else {
        return false;
    };
    let Value::Dict(dict) = message_value else {
        return false;
    };

    if let Some(type_value) = dict.get(MESSAGE_TYPE).and_then(Value::as_str) {
        *message_type = type_value.to_owned();
    }

    *parsed_message = dict;
    true
}

/// `CreateNativeMessageResponse`: creates the response to `request`. Returns
/// `None` if the request has no string `type` field.
///
/// For a request like `{id: "abc", type: "hello"}`, the response is
/// `{id: "abc", type: "helloResponse"}`. The `id` is copied as it is, whether it
/// is a string or a number.
pub fn create_native_message_response(request: &Dict) -> Option<Dict> {
    let message_type = request.get(MESSAGE_TYPE).and_then(Value::as_str)?;

    let mut response = Dict::new();
    response.insert(
        MESSAGE_TYPE.to_owned(),
        Value::String(format!("{message_type}Response")),
    );

    // If the client supplies an ID, it will expect it in the response.
    if let Some(id) = request.get(MESSAGE_ID) {
        response.insert(MESSAGE_ID.to_owned(), id.clone());
    }
    Some(response)
}

/// `ProcessNativeMessageHelloResponse`: adds the hello response fields to
/// `response`, which should be created by [`create_native_message_response`].
///
/// `host_version` is the value of the C++ `STRINGIZE(VERSION)` build macro. The
/// supported features field is absent if `supported_features` is empty.
pub fn process_native_message_hello_response(
    response: &mut Dict,
    host_version: &str,
    supported_features: List,
) {
    response.insert(
        HOST_VERSION.to_owned(),
        Value::String(host_version.to_owned()),
    );
    if !supported_features.is_empty() {
        response.insert(
            SUPPORTED_FEATURES.to_owned(),
            Value::List(supported_features),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dict_and_type() {
        let mut message_type = String::new();
        let mut parsed = Dict::new();
        assert!(parse_native_message_json(
            br#"{"type": "hello", /* comment */ "id": 3}"#,
            &mut message_type,
            &mut parsed,
        ));
        assert_eq!(message_type, "hello");
        assert_eq!(parsed.get("id"), Some(&Value::Int(3)));
    }

    #[test]
    fn rejects_invalid_and_non_dict_messages() {
        let mut message_type = String::from("unchanged");
        let mut parsed = Dict::new();
        assert!(!parse_native_message_json(
            b"{",
            &mut message_type,
            &mut parsed
        ));
        assert!(!parse_native_message_json(
            b"[1]",
            &mut message_type,
            &mut parsed
        ));
        assert!(!parse_native_message_json(
            b"\xff{}",
            &mut message_type,
            &mut parsed
        ));
        assert_eq!(message_type, "unchanged");
        assert!(parsed.is_empty());
    }

    #[test]
    fn missing_or_non_string_type_is_kept_out_of_message_type() {
        let mut message_type = String::from("unchanged");
        let mut parsed = Dict::new();
        assert!(parse_native_message_json(
            br#"{"type": 5}"#,
            &mut message_type,
            &mut parsed,
        ));
        assert_eq!(message_type, "unchanged");
        assert_eq!(parsed.get("type"), Some(&Value::Int(5)));
    }

    #[test]
    fn creates_response_with_id() {
        let mut request = Dict::new();
        request.insert("type".to_owned(), Value::from("hello"));
        request.insert("id".to_owned(), Value::from("abc"));
        let response = create_native_message_response(&request);
        let mut expected = Dict::new();
        expected.insert("type".to_owned(), Value::from("helloResponse"));
        expected.insert("id".to_owned(), Value::from("abc"));
        assert_eq!(response, Some(expected));
    }

    #[test]
    fn request_without_string_type_has_no_response() {
        let mut request = Dict::new();
        request.insert("type".to_owned(), Value::Int(1));
        assert_eq!(create_native_message_response(&request), None);
        assert_eq!(create_native_message_response(&Dict::new()), None);
    }

    #[test]
    fn hello_response_fields() {
        let mut response = Dict::new();
        process_native_message_hello_response(&mut response, "1.2.3", List::new());
        assert_eq!(response.get(HOST_VERSION), Some(&Value::from("1.2.3")));
        assert!(!response.contains_key(SUPPORTED_FEATURES));

        process_native_message_hello_response(
            &mut response,
            "1.2.3",
            vec![Value::from("featureA")],
        );
        assert_eq!(
            response.get(SUPPORTED_FEATURES),
            Some(&Value::List(vec![Value::from("featureA")]))
        );
    }
}
