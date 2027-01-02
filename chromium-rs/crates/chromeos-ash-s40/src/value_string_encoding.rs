// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/value_string_encoding.{h,cc}`.
//!
//! The encoding is persisted in preferences, so it must not change.

use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};
use chromium_base::value::Value;
use chromium_proto::wire::Message;

/// `util::EncodeAsString()`: Base64Url with padding. The input is bytes, which
/// need not be UTF-8.
pub fn encode_as_string(unencoded: &[u8]) -> String {
    base64url_encode(unencoded, true)
}

/// `util::DecodeFromString()`: requires padding. Returns `None` if the text
/// cannot be decoded.
pub fn decode_from_string(encoded: &str) -> Option<Vec<u8>> {
    base64url_decode(encoded, Base64UrlDecodePolicy::RequirePadding)
}

/// `util::EncodeAsValueString()`: the encoded string as a `base::Value` string.
pub fn encode_as_value_string(unencoded: &[u8]) -> Value {
    Value::String(encode_as_string(unencoded))
}

/// `util::DecodeFromValueString()`. Returns `None` if the value is absent (the
/// C++ null pointer), is not a string, or cannot be decoded.
pub fn decode_from_value_string(encoded_value_string: Option<&Value>) -> Option<Vec<u8>> {
    match encoded_value_string {
        Some(Value::String(encoded)) => decode_from_string(encoded),
        _ => None,
    }
}

/// `util::EncodeProtoMessageAsValueString()`: the serialized message, encoded.
pub fn encode_proto_message_as_value_string<T: Message>(unencoded_message: &T) -> Value {
    encode_as_value_string(&unencoded_message.encode())
}

/// `util::DecodeProtoMessageFromValueString<T>()`. Returns `None` if the value
/// cannot be decoded or the bytes do not parse as a `T`.
pub fn decode_proto_message_from_value_string<T: Message>(
    encoded_value_string: Option<&Value>,
) -> Option<T> {
    let decoded = decode_from_value_string(encoded_value_string)?;
    T::decode(&decoded).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_bytes_including_non_utf8() {
        let data: &[u8] = &[0x00, 0xff, 0xfe, b'a', 0x80];
        let encoded = encode_as_string(data);
        assert_eq!(decode_from_string(&encoded), Some(data.to_vec()));
    }

    #[test]
    fn decode_requires_padding() {
        // "YQ" is "a" without the padding "==".
        assert_eq!(decode_from_string("YQ"), None);
        assert_eq!(decode_from_string("YQ=="), Some(b"a".to_vec()));
    }

    #[test]
    fn value_string_round_trip() {
        let value = encode_as_value_string(b"hello");
        assert_eq!(value, Value::String("aGVsbG8=".to_owned()));
        assert_eq!(
            decode_from_value_string(Some(&value)),
            Some(b"hello".to_vec())
        );
    }

    #[test]
    fn decode_from_value_string_rejects_absent_and_non_string() {
        assert_eq!(decode_from_value_string(None), None);
        assert_eq!(decode_from_value_string(Some(&Value::Int(3))), None);
        assert_eq!(
            decode_from_value_string(Some(&Value::String("!!!!".to_owned()))),
            None
        );
    }
}
