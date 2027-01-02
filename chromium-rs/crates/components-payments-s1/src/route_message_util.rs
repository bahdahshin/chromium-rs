// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Conversions between media route messages and presentation connection
//! messages, from `components/media_router/browser/route_message_util.h` and
//! `.cc`.
//!
//! No crate has `media_router::mojom::RouteMessage` or
//! `blink::mojom::PresentationConnectionMessage`. [`RouteMessage`] and
//! [`PresentationConnectionMessage`] are the fields that these functions use,
//! with the same meaning as the mojom types.

use chromium_base::value::Value;

/// `media_router::mojom::RouteMessage::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteMessageType {
    Text,
    Binary,
}

/// `media_router::mojom::RouteMessage`. A text message has `message`, a binary
/// message has `data`. The other field is not set.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RouteMessage {
    pub kind: Option<RouteMessageType>,
    pub message: Option<String>,
    pub data: Option<Vec<u8>>,
}

/// `blink::mojom::PresentationConnectionMessage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresentationConnectionMessage {
    Message(String),
    Data(Vec<u8>),
}

/// The maximum depth of the JSON writer with its default argument,
/// `json_internal::kAbsoluteMaxDepth` in C++.
const JSON_WRITER_MAX_DEPTH: usize = 200;

/// The deepest nesting of lists and dictionaries in `value`. A scalar has
/// depth 0, and a list or dictionary has one more than its deepest member.
fn container_depth(value: &Value) -> usize {
    match value {
        Value::List(list) => 1 + list.iter().map(container_depth).max().unwrap_or(0),
        Value::Dict(dict) => 1 + dict.values().map(container_depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// C++ `RouteMessageFromValue`: writes the value as JSON text.
///
/// # Panics
///
/// Panics where the C++ CHECKs that `JSONWriter::Write` succeeds. The writer
/// fails when lists and dictionaries nest 200 levels deep or more.
pub fn route_message_from_value(message: Value) -> RouteMessage {
    assert!(
        container_depth(&message) < JSON_WRITER_MAX_DEPTH,
        "JSONWriter::Write failed: nesting is too deep"
    );
    route_message_from_string(message.to_json())
}

/// C++ `RouteMessageFromString`.
pub fn route_message_from_string(message: String) -> RouteMessage {
    RouteMessage {
        kind: Some(RouteMessageType::Text),
        message: Some(message),
        data: None,
    }
}

/// C++ `RouteMessageFromData`.
pub fn route_message_from_data(data: Vec<u8>) -> RouteMessage {
    RouteMessage {
        kind: Some(RouteMessageType::Binary),
        message: None,
        data: Some(data),
    }
}

/// C++ `PresentationConnectionFromRouteMessage`.
///
/// # Panics
///
/// Panics where the C++ CHECKs: a text message without `message`, or a binary
/// message without `data`. A message with no type is a C++ NOTREACHED, and
/// panics too.
pub fn presentation_connection_from_route_message(
    route_message: RouteMessage,
) -> PresentationConnectionMessage {
    match route_message.kind {
        Some(RouteMessageType::Text) => match route_message.message {
            Some(message) => PresentationConnectionMessage::Message(message),
            None => panic!("text route message has no message"),
        },
        Some(RouteMessageType::Binary) => match route_message.data {
            Some(data) => PresentationConnectionMessage::Data(data),
            None => panic!("binary route message has no data"),
        },
        None => panic!("unknown RouteMessageType"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_value_writes_json_text() {
        let value = Value::Dict([("a".to_owned(), Value::Int(1))].into_iter().collect());
        let message = route_message_from_value(value);
        assert_eq!(Some(RouteMessageType::Text), message.kind);
        assert_eq!(Some("{\"a\":1}".to_owned()), message.message);
        assert_eq!(None, message.data);
    }

    fn nested_lists(levels: usize) -> Value {
        let mut value = Value::Int(1);
        for _ in 0..levels {
            value = Value::List(vec![value]);
        }
        value
    }

    #[test]
    fn from_value_accepts_depth_below_the_writer_limit() {
        // 199 nested lists are written; the writer fails at 200.
        let message = route_message_from_value(nested_lists(199));
        assert_eq!(Some(RouteMessageType::Text), message.kind);
        assert!(message.message.is_some_and(|text| text.starts_with("[[[")));
    }

    #[test]
    #[should_panic(expected = "nesting is too deep")]
    fn from_value_rejects_depth_of_the_writer_limit() {
        let _ = route_message_from_value(nested_lists(200));
    }

    #[test]
    fn from_string_and_data() {
        let text = route_message_from_string("hi".to_owned());
        assert_eq!(Some(RouteMessageType::Text), text.kind);
        assert_eq!(Some("hi".to_owned()), text.message);
        let binary = route_message_from_data(vec![0, 255]);
        assert_eq!(Some(RouteMessageType::Binary), binary.kind);
        assert_eq!(Some(vec![0, 255]), binary.data);
        assert_eq!(None, binary.message);
    }

    #[test]
    fn converts_to_presentation_message() {
        assert_eq!(
            PresentationConnectionMessage::Message("hi".to_owned()),
            presentation_connection_from_route_message(route_message_from_string("hi".to_owned()))
        );
        assert_eq!(
            PresentationConnectionMessage::Data(vec![1, 2]),
            presentation_connection_from_route_message(route_message_from_data(vec![1, 2]))
        );
    }

    #[test]
    #[should_panic(expected = "no message")]
    fn text_without_message_panics() {
        let _ = presentation_connection_from_route_message(RouteMessage {
            kind: Some(RouteMessageType::Text),
            ..RouteMessage::default()
        });
    }
}
