// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/wire_message.{h,cc}`.
//!
//! A message is sent as a one-byte protocol version, a big-endian body length
//! (2 bytes for version 3, 4 bytes for version 4), and a JSON body with a
//! `feature` and a base64url `payload`. Features that were released before
//! version 4 are sent as version 3.

use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};
use chromium_base::value::{JsonOptions, Value};

const HEADER_VERSION_BYTES: usize = 1;
const V3_HEADER_SIZE_BYTES: usize = 2;
const V4_HEADER_SIZE_BYTES: usize = 4;
const V3_HEADER_VERSION: u8 = 0x03;
const V4_HEADER_VERSION: u8 = 0x04;
const PAYLOAD_KEY: &str = "payload";
const FEATURE_KEY: &str = "feature";
/// Used when a message has no feature. Before version 4 the protocol did not
/// send the feature, and Smart Lock was the only feature in use.
const DEFAULT_FEATURE: &str = "easy_unlock";

/// `kV3Features`, with the entries that the C++ array yields: adjacent string
/// literals are joined, so the first entry is `"autheasy_unlock"`.
const V3_FEATURES: [&str; 2] = ["autheasy_unlock", "magic_tether"];

/// A message sent over SecureChannel, with a feature name and a payload.
///
/// `payload` and `body` are bytes, as the C++ strings are: they may hold data
/// that is not UTF-8. `feature` is text. The C++ keeps `sequence_number` as
/// `-1` when it is not set, which the port writes as `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WireMessage {
    payload: Vec<u8>,
    feature: String,
    body: Vec<u8>,
    sequence_number: Option<i32>,
}

/// Returned by [`WireMessage::deserialize`] when the bytes do not form a
/// message. `is_incomplete` says whether more bytes could still complete it.
#[derive(Debug, PartialEq, Eq)]
pub struct DeserializeResult {
    /// The message, or `None` when the bytes are malformed.
    pub message: Option<WireMessage>,
    /// True when the message does not have enough data yet.
    pub is_incomplete: bool,
}

impl WireMessage {
    /// Creates a message with `payload` for `feature` and `sequence_number`.
    pub fn with_sequence_number(
        payload: impl Into<Vec<u8>>,
        feature: impl Into<String>,
        sequence_number: i32,
    ) -> Self {
        Self {
            payload: payload.into(),
            feature: feature.into(),
            body: Vec::new(),
            sequence_number: Some(sequence_number),
        }
    }

    /// Creates a message with `payload` for `feature`.
    pub fn new(payload: impl Into<Vec<u8>>, feature: impl Into<String>) -> Self {
        Self {
            payload: payload.into(),
            feature: feature.into(),
            body: Vec::new(),
            sequence_number: None,
        }
    }

    /// Creates a message whose body is `body`, a serialized JSON object.
    /// `payload` and `feature` stay empty.
    pub fn from_body(body: impl Into<Vec<u8>>) -> Self {
        Self {
            payload: Vec::new(),
            feature: String::new(),
            body: body.into(),
            sequence_number: None,
        }
    }

    /// `WireMessage::Deserialize`. Returns `None` in `message` when the bytes
    /// are malformed, and sets `is_incomplete` when they are too short.
    pub fn deserialize(serialized_message: &[u8]) -> DeserializeResult {
        let Some(&protocol_version) = serialized_message.first() else {
            return DeserializeResult {
                message: None,
                is_incomplete: true,
            };
        };
        if protocol_version == V3_HEADER_VERSION || protocol_version == V4_HEADER_VERSION {
            return deserialize_v3_or_v4(serialized_message, protocol_version == V3_HEADER_VERSION);
        }
        DeserializeResult {
            message: None,
            is_incomplete: false,
        }
    }

    /// `WireMessage::Serialize`. Returns an empty vector when the message
    /// cannot be serialized: it has neither a payload nor a body, or the body
    /// is too long for a version 3 header.
    pub fn serialize(&self) -> Vec<u8> {
        let json_body: Vec<u8> = if self.body.is_empty() {
            if self.payload.is_empty() {
                return Vec::new();
            }
            let mut object = chromium_base::value::Dict::new();
            object.insert(
                PAYLOAD_KEY.to_string(),
                Value::String(base64url_encode(&self.payload, true)),
            );
            object.insert(FEATURE_KEY.to_string(), Value::String(self.feature.clone()));
            Value::Dict(object).to_json().into_bytes()
        } else {
            self.body.clone()
        };

        let use_v3_encoding = self.body.is_empty()
            || self.feature.is_empty()
            || V3_FEATURES.contains(&self.feature.as_str());
        let body_size = json_body.len();
        if use_v3_encoding && body_size > usize::from(u16::MAX) {
            return Vec::new();
        }

        let mut out = Vec::with_capacity(
            HEADER_VERSION_BYTES
                + if use_v3_encoding {
                    V3_HEADER_SIZE_BYTES
                } else {
                    V4_HEADER_SIZE_BYTES
                }
                + body_size,
        );
        if use_v3_encoding {
            out.push(V3_HEADER_VERSION);
            // The size was checked above, so the truncating cast is exact.
            out.extend_from_slice(&(body_size as u16).to_be_bytes());
        } else {
            out.push(V4_HEADER_VERSION);
            // A 32-bit length, truncated as the C++ static_cast does.
            out.extend_from_slice(&(body_size as u32).to_be_bytes());
        }
        out.extend_from_slice(&json_body);
        out
    }

    /// The decoded payload. Empty when the message has a body instead.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    /// The feature. Empty when the message has a body instead.
    pub fn feature(&self) -> &str {
        &self.feature
    }

    /// The serialized JSON body. Empty unless the message was created from one.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// The sequence number, or `None` when the message was created without one.
    pub fn sequence_number(&self) -> Option<i32> {
        self.sequence_number
    }
}

/// `DeserializeV3OrV4Message`.
fn deserialize_v3_or_v4(serialized_message: &[u8], is_v3: bool) -> DeserializeResult {
    let length_bytes = if is_v3 {
        V3_HEADER_SIZE_BYTES
    } else {
        V4_HEADER_SIZE_BYTES
    };
    let header_size = HEADER_VERSION_BYTES + length_bytes;
    let incomplete = DeserializeResult {
        message: None,
        is_incomplete: true,
    };
    if serialized_message.len() < header_size {
        return incomplete;
    }
    let length_field = &serialized_message[HEADER_VERSION_BYTES..header_size];
    let body_length: usize = if is_v3 {
        usize::from(u16::from_be_bytes([length_field[0], length_field[1]]))
    } else {
        // The length is a 32-bit value; `usize` holds it on every target
        // this crate builds for.
        u32::from_be_bytes([
            length_field[0],
            length_field[1],
            length_field[2],
            length_field[3],
        ]) as usize
    };
    let expected_message_length = header_size + body_length;
    let message_length = serialized_message.len();
    if message_length != expected_message_length {
        return DeserializeResult {
            message: None,
            is_incomplete: message_length < expected_message_length,
        };
    }
    DeserializeResult {
        message: deserialize_json_message_body(&serialized_message[header_size..]),
        is_incomplete: false,
    }
}

/// `DeserializeJsonMessageBody`.
fn deserialize_json_message_body(serialized_message_body: &[u8]) -> Option<WireMessage> {
    // The JSON reader works on text. A body that is not UTF-8 is not JSON here.
    let text = std::str::from_utf8(serialized_message_body).ok()?;
    let value = Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)?;
    let Value::Dict(dict) = value else {
        return None;
    };
    let Some(payload_base64) = dict.get(PAYLOAD_KEY).and_then(Value::as_str) else {
        // Legacy case: a message without a payload is kept as its body.
        return Some(WireMessage::from_body(serialized_message_body));
    };
    if payload_base64.is_empty() {
        return None;
    }
    let payload = base64url_decode(payload_base64, Base64UrlDecodePolicy::RequirePadding)?;
    let feature = match dict.get(FEATURE_KEY).and_then(Value::as_str) {
        Some(feature) if !feature.is_empty() => feature,
        _ => DEFAULT_FEATURE,
    };
    Some(WireMessage::new(payload, feature))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A header for `version` with `length` as the body length.
    fn header(version: u8, length: u32) -> Vec<u8> {
        let mut out = vec![version];
        if version == V3_HEADER_VERSION {
            out.extend_from_slice(&(length as u16).to_be_bytes());
        } else {
            out.extend_from_slice(&length.to_be_bytes());
        }
        out
    }

    fn with_body(version: u8, body: &[u8]) -> Vec<u8> {
        let mut out = header(version, body.len() as u32);
        out.extend_from_slice(body);
        out
    }

    fn bytes(text: &[u8]) -> Vec<u8> {
        text.to_vec()
    }

    #[test]
    fn deserialize_empty_message() {
        let result = WireMessage::deserialize(&[]);
        assert!(result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_incomplete_header_v3() {
        let result = WireMessage::deserialize(&[3]);
        assert!(result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_incomplete_header_v4() {
        let result = WireMessage::deserialize(&[4]);
        assert!(result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_unexpected_message_format_version() {
        // Version 2 is below the minimum supported version.
        let result = WireMessage::deserialize(&[2, 1, 1]);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_body_of_size_zero_v3() {
        let result = WireMessage::deserialize(&[3, 0, 0]);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_body_of_size_zero_v4() {
        let result = WireMessage::deserialize(&[4, 0, 0, 0, 0]);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_incomplete_body_v3() {
        let result = WireMessage::deserialize(&[3, 0, 5]);
        assert!(result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_incomplete_body_v4() {
        let result = WireMessage::deserialize(&[4, 0, 0, 0, 5]);
        assert!(result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_body_longer_than_specified_in_header_v3() {
        let data = [bytes(&[3, 0, 5]), bytes(b"123456")].concat();
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_body_longer_than_specified_in_header_v4() {
        let data = [bytes(&[4, 0, 0, 0, 5]), bytes(b"123456")].concat();
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_body_is_not_valid_json_v3() {
        let data = [bytes(&[3, 0, 5]), bytes(b"12345")].concat();
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_body_is_not_valid_json_v4() {
        let data = [bytes(&[4, 0, 0, 0, 5]), bytes(b"12345")].concat();
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_body_is_not_a_dictionary_v3() {
        let data = with_body(3, b"[{\"payload\": \"YQ==\"}]");
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_body_is_not_a_dictionary_v4() {
        let data = with_body(4, b"[{\"payload\": \"YQ==\"}]");
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_non_encrypted_message_v3() {
        let result = WireMessage::deserialize(&with_body(3, b"{}"));
        assert!(!result.is_incomplete);
        let message = result.message.expect("message");
        assert_eq!(b"{}", message.body());
    }

    #[test]
    fn deserialize_non_encrypted_message_v4() {
        let result = WireMessage::deserialize(&with_body(4, b"{}"));
        assert!(!result.is_incomplete);
        let message = result.message.expect("message");
        assert_eq!(b"{}", message.body());
    }

    #[test]
    fn deserialize_body_has_empty_payload_v3() {
        let data = with_body(3, b"{\"payload\": \"\", \"feature\": \"testFeature\"}");
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_body_has_empty_payload_v4() {
        let data = with_body(4, b"{\"payload\": \"\", \"feature\": \"testFeature\"}");
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_payload_is_not_base64_encoded_v3() {
        let data = with_body(
            3,
            b"{\"payload\": \"garbage\", \"feature\": \"testFeature\"}",
        );
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_payload_is_not_base64_encoded_v4() {
        let data = with_body(
            4,
            b"{\"payload\": \"garbage\", \"feature\": \"testFeature\"}",
        );
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        assert!(result.message.is_none());
    }

    #[test]
    fn deserialize_valid_message_v3() {
        let data = with_body(3, b"{\"payload\": \"YQ==\", \"feature\": \"testFeature\"}");
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        let message = result.message.expect("message");
        assert_eq!(b"a", message.payload());
        assert_eq!("testFeature", message.feature());
    }

    #[test]
    fn deserialize_valid_message_v4() {
        let data = with_body(4, b"{\"payload\": \"YQ==\", \"feature\": \"testFeature\"}");
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        let message = result.message.expect("message");
        assert_eq!(b"a", message.payload());
        assert_eq!("testFeature", message.feature());
    }

    #[test]
    fn deserialize_valid_message_with_base64url_encoding_v3() {
        let data = with_body(3, b"{\"payload\": \"_-Y=\", \"feature\": \"testFeature\"}");
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        let message = result.message.expect("message");
        assert_eq!(&[0xFF, 0xE6], message.payload());
        assert_eq!("testFeature", message.feature());
    }

    #[test]
    fn deserialize_valid_message_with_base64url_encoding_v4() {
        let data = with_body(4, b"{\"payload\": \"_-Y=\", \"feature\": \"testFeature\"}");
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        let message = result.message.expect("message");
        assert_eq!(&[0xFF, 0xE6], message.payload());
        assert_eq!("testFeature", message.feature());
    }

    #[test]
    fn deserialize_valid_message_with_extra_unknown_fields_v3() {
        let body = b"{  \"payload\": \"YQ==\",  \"feature\": \"testFeature\",  \"unexpected\": \"surprise!\"}";
        let result = WireMessage::deserialize(&with_body(3, body));
        assert!(!result.is_incomplete);
        let message = result.message.expect("message");
        assert_eq!(b"a", message.payload());
        assert_eq!("testFeature", message.feature());
    }

    #[test]
    fn deserialize_valid_message_with_extra_unknown_fields_v4() {
        let body = b"{  \"payload\": \"YQ==\",  \"feature\": \"testFeature\",  \"unexpected\": \"surprise!\"}";
        let result = WireMessage::deserialize(&with_body(4, body));
        assert!(!result.is_incomplete);
        let message = result.message.expect("message");
        assert_eq!(b"a", message.payload());
        assert_eq!("testFeature", message.feature());
    }

    #[test]
    fn deserialize_size_equals_0x01ff() {
        // A message with a body of 0x01FF bytes, to check that the size in the
        // header is read correctly.
        let header_bytes = [3u8, 0x01, 0xff];
        let prefix = "{  \"payload\":\"YQ==\",  \"feature\": \"testFeature\",  \"filler\":\"";
        let suffix = "\"}";
        // The body must be exactly 0x01FF bytes long.
        let filler_len = 0x01ff - prefix.len() - suffix.len();
        let body = format!("{prefix}{}{suffix}", "F".repeat(filler_len));
        assert_eq!(0x01ff, body.len());
        let data = [&header_bytes[..], body.as_bytes()].concat();
        let result = WireMessage::deserialize(&data);
        assert!(!result.is_incomplete);
        let message = result.message.expect("message");
        assert_eq!(b"a", message.payload());
        assert_eq!("testFeature", message.feature());
    }

    #[test]
    fn deserialize_without_feature_uses_default() {
        let result = WireMessage::deserialize(&with_body(3, b"{\"payload\": \"YQ==\"}"));
        assert!(!result.is_incomplete);
        let message = result.message.expect("message");
        assert_eq!(b"a", message.payload());
        // If unspecified, the default feature is "easy_unlock" for backwards
        // compatibility.
        assert_eq!("easy_unlock", message.feature());
    }

    #[test]
    fn serialize_fails_without_payload() {
        let message = WireMessage::new(Vec::new(), "example id");
        assert!(message.serialize().is_empty());
    }

    #[test]
    fn serialize_round_trip_uses_v3_for_payload_messages() {
        let message = WireMessage::new(b"a".to_vec(), "testFeature");
        let bytes = message.serialize();
        assert_eq!(3, bytes[0]);
        let parsed = WireMessage::deserialize(&bytes).message.expect("message");
        assert_eq!(b"a", parsed.payload());
        assert_eq!("testFeature", parsed.feature());
    }

    #[test]
    fn serialize_body_without_feature_uses_v3() {
        let with_body = WireMessage::from_body(b"{}".to_vec());
        assert_eq!(vec![3, 0, 2, b'{', b'}'], with_body.serialize());
    }

    #[test]
    fn serialize_body_with_feature_outside_v3_list_uses_v4() {
        let mut message = WireMessage::from_body(b"{}".to_vec());
        message.feature = "newFeature".to_string();
        assert_eq!(vec![4, 0, 0, 0, 2, b'{', b'}'], message.serialize());
    }

    #[test]
    fn serialize_body_with_v3_feature_uses_v3() {
        let mut message = WireMessage::from_body(b"{}".to_vec());
        message.feature = "magic_tether".to_string();
        assert_eq!(vec![3, 0, 2, b'{', b'}'], message.serialize());
    }

    #[test]
    fn serialize_payload_message_keeps_sequence_number_out_of_bytes() {
        let message = WireMessage::with_sequence_number(b"a".to_vec(), "f", 7);
        assert_eq!(Some(7), message.sequence_number());
        assert_eq!(None, WireMessage::new(b"a".to_vec(), "f").sequence_number());
        let parsed = WireMessage::deserialize(&message.serialize());
        assert_eq!(None, parsed.message.expect("message").sequence_number());
    }
}
