// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/progress_marker_map.h` and `.cc`.

use std::collections::BTreeMap;

use chromium_base::strings::base64_encode;
use chromium_base::value::{Dict, Value};
use components_sync_base_2::{data_type_to_debug_string, DataType};

/// `ProgressMarkerMap`: the progress marker of each data type. The markers are
/// bytes, since a `std::string` may hold any bytes.
pub type ProgressMarkerMap = BTreeMap<DataType, Vec<u8>>;

/// `base::EscapeJSONString` without quotes, on bytes.
///
/// The input is read as UTF-8. Each invalid sequence becomes U+FFFD, as the
/// C++ function replaces a character that `ReadUnicodeCharacter` rejects.
fn escape_json_bytes(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                escape_json_str(valid, &mut out);
                break;
            }
            Err(error) => {
                let valid_up_to = error.valid_up_to();
                if let Some(valid) = rest.get(..valid_up_to) {
                    if let Ok(valid) = std::str::from_utf8(valid) {
                        escape_json_str(valid, &mut out);
                    }
                }
                out.extend_from_slice("\u{FFFD}".as_bytes());
                let invalid_len = error.error_len().unwrap_or(rest.len() - valid_up_to);
                rest = rest.get(valid_up_to + invalid_len..).unwrap_or(&[]);
            }
        }
    }
    out
}

/// Escapes the characters of valid UTF-8 text, as `EscapeSpecialCodePoint`
/// and the control character rule of `EscapeJSONStringImpl` do.
fn escape_json_str(text: &str, out: &mut Vec<u8>) {
    for c in text.chars() {
        match c {
            '\u{08}' => out.extend_from_slice(b"\\b"),
            '\u{0C}' => out.extend_from_slice(b"\\f"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\r' => out.extend_from_slice(b"\\r"),
            '\t' => out.extend_from_slice(b"\\t"),
            '\\' => out.extend_from_slice(b"\\\\"),
            '"' => out.extend_from_slice(b"\\\""),
            '<' => out.extend_from_slice(b"\\u003C"),
            '\u{2028}' => out.extend_from_slice(b"\\u2028"),
            '\u{2029}' => out.extend_from_slice(b"\\u2029"),
            c if (c as u32) < 0x20 => {
                out.extend_from_slice(format!("\\u{:04X}", c as u32).as_bytes());
            }
            c => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
}

/// `ProgressMarkerMapToValueDict`: the markers as base64 text of their escaped
/// bytes, keyed by the debug name of the data type.
pub fn progress_marker_map_to_value_dict(marker_map: &ProgressMarkerMap) -> Dict {
    let mut value = Dict::new();
    for (data_type, progress_marker) in marker_map {
        let printable_payload = base64_encode(&escape_json_bytes(progress_marker));
        value.insert(
            data_type_to_debug_string(*data_type).to_string(),
            Value::String(printable_payload),
        );
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_like_escape_json_string() {
        assert_eq!(
            escape_json_bytes(b"a\"b\\c\n\x01<"),
            b"a\\\"b\\\\c\\n\\u0001\\u003C"
        );
        assert_eq!(escape_json_bytes("x\u{2028}y".as_bytes()), b"x\\u2028y");
        // Bytes that are not UTF-8 become U+FFFD.
        assert_eq!(escape_json_bytes(&[0xFF, 0x41]), "\u{FFFD}A".as_bytes());
        // A truncated sequence is one invalid unit, then the rest is escaped.
        assert_eq!(
            escape_json_bytes(&[0xE2, 0x80, b'"']),
            "\u{FFFD}\\\"".as_bytes()
        );
    }

    #[test]
    fn marker_is_base64_of_escaped_bytes() {
        let mut map = ProgressMarkerMap::new();
        map.insert(DataType::Preferences, b"a\"b".to_vec());
        let dict = progress_marker_map_to_value_dict(&map);
        let key = data_type_to_debug_string(DataType::Preferences);
        assert_eq!(
            dict.get(key),
            Some(&Value::String(base64_encode(b"a\\\"b")))
        );
    }
}
