// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/inspect/ax_inspect_utils.{h,cc}`.
//!
//! These functions build the keys and the text of the accessibility inspector.
//! A constant is a string with a prefix. A set is a dictionary whose keys have
//! a prefix, and the formatter leaves those keys out. An ordered dictionary
//! has a position in its keys, and the formatter writes the name without it.

use chromium_base::value::{double_to_string, Value};

/// `kConstValuePrefix`.
const CONST_VALUE_PREFIX: &str = "_const_";
/// `kSetKeyPrefixDictAttr`.
const SET_KEY_PREFIX_DICT_ATTR: &str = "_setkey_";
/// `kOrderedKeyPrefixDictAttr`.
const ORDERED_KEY_PREFIX_DICT_ATTR: &str = "_index_";

/// `AXMakeConst(value)`: a string that `AXFormatValue` writes without quotes.
pub fn ax_make_const(value: &str) -> String {
    format!("{CONST_VALUE_PREFIX}{value}")
}

/// `AXMakeSetKey(key_name)`: the key of an entry of a set. The formatter writes
/// only the value of such an entry.
pub fn ax_make_set_key(key_name: &str) -> String {
    format!("{SET_KEY_PREFIX_DICT_ATTR}{key_name}")
}

/// `AXMakeOrderedKey(key_name, position)`: a key that sorts by `position`.
pub fn ax_make_ordered_key(key_name: &str, position: i32) -> String {
    format!("{ORDERED_KEY_PREFIX_DICT_ATTR}{position}{key_name}")
}

/// `AXFormatValue(value)`: the text of a value for the inspector.
///
/// Strings are in single quotes, constants without them. Lists are in square
/// brackets and dictionaries in braces. Booleans, nulls and other values have
/// no text, so they are written as nothing.
pub fn ax_format_value(value: &Value) -> String {
    match value {
        Value::String(text) => {
            if let Some(rest) = text.strip_prefix(CONST_VALUE_PREFIX) {
                return rest.to_string();
            }
            format!("'{text}'")
        }
        Value::Int(number) => number.to_string(),
        Value::Double(number) => double_to_string(*number),
        Value::List(list) => {
            let mut output = String::new();
            for item in list {
                if !output.is_empty() {
                    output.push_str(", ");
                }
                output.push_str(&ax_format_value(item));
            }
            format!("[{output}]")
        }
        Value::Dict(dict) => {
            let mut output = String::new();
            for (key, item) in dict {
                if !output.is_empty() {
                    output.push_str(", ");
                }
                if key.starts_with(SET_KEY_PREFIX_DICT_ATTR) {
                    output.push_str(&ax_format_value(item));
                } else if key.starts_with(ORDERED_KEY_PREFIX_DICT_ATTR) {
                    // Drops the prefix and the first character after it, which
                    // is the first digit of the position. The key was made by
                    // `ax_make_ordered_key`, so the bytes after the prefix are
                    // ASCII and the cut is on a character boundary.
                    let cut = (ORDERED_KEY_PREFIX_DICT_ATTR.len() + 1).min(key.len());
                    let name = key.get(cut..).unwrap_or("");
                    output.push_str(name);
                    output.push_str(": ");
                    output.push_str(&ax_format_value(item));
                } else {
                    output.push_str(key);
                    output.push_str(": ");
                    output.push_str(&ax_format_value(item));
                }
            }
            format!("{{{output}}}")
        }
        Value::Null | Value::Bool(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Dict;

    fn string(text: &str) -> Value {
        Value::String(text.to_string())
    }

    #[test]
    fn format_string() {
        assert_eq!(ax_format_value(&string("hey")), "'hey'");
    }

    #[test]
    fn format_const() {
        assert_eq!(ax_format_value(&string(&ax_make_const("hey"))), "hey");
    }

    #[test]
    fn format_integer() {
        assert_eq!(ax_format_value(&Value::Int(3)), "3");
    }

    #[test]
    fn format_double() {
        assert_eq!(ax_format_value(&Value::Double(3.3)), "3.3");
    }

    #[test]
    fn format_list() {
        let list = Value::List(vec![string("item1"), string("item2")]);
        assert_eq!(ax_format_value(&list), "['item1', 'item2']");
    }

    #[test]
    fn format_dict() {
        let mut dict = Dict::new();
        dict.insert("anchor".to_string(), string(&ax_make_const("textbox")));
        dict.insert("offset".to_string(), Value::Int(2));
        dict.insert("affinity".to_string(), string(&ax_make_const("down")));
        assert_eq!(
            ax_format_value(&Value::Dict(dict)),
            "{affinity: down, anchor: textbox, offset: 2}"
        );
    }

    #[test]
    fn format_set() {
        let mut set = Dict::new();
        set.insert(
            ax_make_set_key("index1_anchor"),
            string(&ax_make_const(":1")),
        );
        set.insert(ax_make_set_key("index2_offset"), Value::Int(2));
        set.insert(
            ax_make_set_key("index3_affinity"),
            string(&ax_make_const("down")),
        );
        assert_eq!(ax_format_value(&Value::Dict(set)), "{:1, 2, down}");
    }

    #[test]
    fn format_ordered_dict() {
        let mut ordered = Dict::new();
        ordered.insert(ax_make_ordered_key("w", 0), Value::Int(40));
        ordered.insert(ax_make_ordered_key("h", 1), Value::Int(30));
        assert_eq!(ax_format_value(&Value::Dict(ordered)), "{w: 40, h: 30}");
    }
}
