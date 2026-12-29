// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cbor/diagnostic_writer.h` and `diagnostic_writer.cc`.
//!
//! The output follows the "Diagnostic Notation" of RFC 7049, section 6.

use chromium_base::strings::hex_encode;
use components_cbor_s1::values::ValueView;

/// The default of `rough_max_output_bytes`.
pub const DEFAULT_ROUGH_MAX_OUTPUT_BYTES: usize = 4096;

/// Escapes `text` as a JSON string, with quotes. It follows
/// `base::EscapeJSONString` with `put_in_quotes`: `<` and the two line
/// separators are escaped as well.
fn escape_json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\u{8}' => out.push_str("\\b"),
            '\u{C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '<' | '\u{2028}' | '\u{2029}' | '\0'..='\u{1F}' => {
                out.push_str(&format!("\\u{:04X}", u32::from(c)));
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Appends `bytes` as hex with the prefix `type_char`, or as their length if the
/// hex string would be too long. Returns true if the output may go on.
#[must_use]
fn append_hex(
    bytes: &[u8],
    type_char: char,
    rough_max_output_bytes: usize,
    s: &mut String,
) -> bool {
    if s.len() > rough_max_output_bytes {
        return false;
    }

    let hex_size = bytes.len().saturating_mul(2);
    // If the hex string would be longer than 87.5% of the total output space,
    // or if it would cause the current string to be too long, replace it with
    // an indication of its length. (87.5% was chosen because it's easy to
    // calculate and is reasonable.)
    if hex_size > rough_max_output_bytes.saturating_sub(rough_max_output_bytes >> 3)
        || s.len().saturating_add(hex_size) >= rough_max_output_bytes
    {
        s.push_str(&format!("({} bytes)", bytes.len()));
    } else {
        s.push(type_char);
        s.push('\'');
        s.push_str(&hex_encode(bytes));
        s.push('\'');
    }

    s.len() < rough_max_output_bytes
}

/// Appends the diagnostic notation of `node` to `s`. Returns false if the
/// output has reached `rough_max_output_bytes`.
#[must_use]
fn serialize(node: ValueView<'_>, rough_max_output_bytes: usize, s: &mut String) -> bool {
    match node {
        ValueView::Integer(v) => {
            s.push_str(&v.to_string());
            true
        }
        ValueView::InvalidUtf8(v) => append_hex(v, 's', rough_max_output_bytes, s),
        ValueView::ByteString(v) => append_hex(v, 'h', rough_max_output_bytes, s),
        ValueView::String(v) => {
            let quoted_and_escaped = escape_json_string(v);
            if s.len().saturating_add(quoted_and_escaped.len()) > rough_max_output_bytes {
                return false;
            }
            s.push_str(&quoted_and_escaped);
            true
        }
        ValueView::Array(nodes) => {
            s.push('[');

            for (index, subnode) in nodes.iter().enumerate() {
                if index > 0 {
                    s.push_str(", ");
                }
                if !serialize(ValueView::from(subnode), rough_max_output_bytes, s)
                    || s.len() > rough_max_output_bytes
                {
                    return false;
                }
            }

            s.push(']');
            true
        }
        ValueView::Map(nodes) => {
            s.push('{');

            for (index, (key, value)) in nodes.iter().enumerate() {
                if index > 0 {
                    s.push_str(", ");
                }
                if !serialize(ValueView::from(key), rough_max_output_bytes, s) {
                    return false;
                }
                s.push_str(": ");
                if !serialize(ValueView::from(value), rough_max_output_bytes, s)
                    || s.len() > rough_max_output_bytes
                {
                    return false;
                }
            }

            s.push('}');
            true
        }
        ValueView::Bool(v) => {
            s.push_str(if v { "true" } else { "false" });
            true
        }
        ValueView::Null => {
            s.push_str("null");
            true
        }
        ValueView::Undefined => {
            s.push_str("undefined");
            true
        }
    }
}

/// Converts the given CBOR value to a compact string, following the
/// "Diagnostic Notation" format for CBOR. `rough_max_output_bytes` provides a
/// loose upper bound on the size of the result and the result may be truncated
/// if it exceeds this size.
pub fn write_diagnostic(node: ValueView<'_>, rough_max_output_bytes: usize) -> String {
    let mut ret = String::new();
    // The result of `serialize` is not used: the output is what was written.
    let _ = serialize(node, rough_max_output_bytes, &mut ret);
    ret
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_cbor_s1::reader::{Config, Reader};
    use components_cbor_s1::values::{ArrayValue, MapValue, Value};

    #[test]
    fn basic() {
        let mut map = MapValue::new();
        map.insert(Value::from(1), Value::from(1));
        map.insert(Value::from(2), Value::from(-2));
        map.insert(Value::from(3), Value::from("test"));
        map.insert(Value::from(4), Value::from([1u8, 2, 3, 4].as_slice()));

        let mut submap = MapValue::new();
        submap.insert(Value::from(5), Value::from(true));
        submap.insert(Value::from(6), Value::from(false));
        map.insert(Value::from(5), Value::from(submap));

        let array: ArrayValue = vec![
            Value::from(1),
            Value::from(2),
            Value::from(3),
            Value::from("foo"),
        ];
        map.insert(Value::from(6), Value::from(array));

        map.insert(Value::from(7), Value::from("es'cap\\in\ng"));

        assert_eq!(
            "{1: 1, 2: -2, 3: \"test\", 4: h'01020304', 5: {5: true, 6: false}, 6: \
             [1, 2, 3, \"foo\"], 7: \"es'cap\\\\in\\ng\"}",
            write_diagnostic(
                ValueView::from(&Value::from(map)),
                DEFAULT_ROUGH_MAX_OUTPUT_BYTES
            )
        );
    }

    #[test]
    fn size_limit() {
        let array = Value::from(vec![Value::from(1), Value::from(2), Value::from(3)]);
        assert_eq!(
            "[1, 2, 3]",
            write_diagnostic(ValueView::from(&array), DEFAULT_ROUGH_MAX_OUTPUT_BYTES)
        );
        // A limit of zero is set, but it's only rough, so a few bytes might be
        // produced.
        assert!(write_diagnostic(ValueView::from(&array), 0).len() < 3);

        let bytes = Value::from(vec![0u8; 100].as_slice());
        assert!(write_diagnostic(ValueView::from(&bytes), 0).len() < 20);
    }

    #[test]
    fn large_bytestrings() {
        let cases: [(usize, bool); 6] = [
            (0, false),
            (1, false),
            // Just under the 87.5% threshold.
            (56, false),
            // Just over the 87.5% threshold.
            (57, true),
            // 100% of the output limit.
            (64, true),
            // Over the output limit.
            (65, true),
        ];

        for (length, should_be_truncated) in cases {
            let array = Value::from(vec![
                Value::from(1),
                Value::from(vec![0u8; length].as_slice()),
                Value::from(3),
            ]);

            let expected = if should_be_truncated {
                format!("[1, ({length} bytes), 3]")
            } else {
                format!("[1, h'{}', 3]", "0".repeat(length * 2))
            };

            assert_eq!(
                expected,
                write_diagnostic(ValueView::from(&array), 128),
                "length {length}"
            );
        }
    }

    #[test]
    fn invalid_utf8() {
        static INVALID_UTF8: [u8; 3] = [0x62, 0xe2, 0x80];
        let mut config = Config {
            allow_invalid_utf8: true,
            ..Config::default()
        };
        let value = Reader::read_with_config(&INVALID_UTF8, &mut config);

        let Some(value) = value else {
            panic!("the value should be read");
        };
        assert_eq!(
            "s'E280'",
            write_diagnostic(ValueView::from(&value), DEFAULT_ROUGH_MAX_OUTPUT_BYTES)
        );
    }
}
