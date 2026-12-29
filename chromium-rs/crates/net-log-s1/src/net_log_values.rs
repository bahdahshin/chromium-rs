// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/log/net_log_values.h` and `.cc`: the values that go into NetLog
//! parameters.
//!
//! Strings in `base::Value` are UTF-8 in `chromium-base`, so the functions that
//! take raw bytes escape them, as the C++ does. The escaping is
//! `base::EscapeNonASCIIAndPercent`, which is not in a crate, so it is here.

use chromium_base::strings::base64_encode;
use chromium_base::value::{Dict, Value};

/// `NetLogParamsWithInt`: a dictionary with the one entry `name`.
pub fn net_log_params_with_int(name: &str, value: i32) -> Dict {
    let mut params = Dict::new();
    params.insert(name.to_owned(), Value::Int(value));
    params
}

/// `NetLogParamsWithInt64`. The value goes through [`net_log_number_value`].
pub fn net_log_params_with_int64(name: &str, value: i64) -> Dict {
    let mut params = Dict::new();
    params.insert(name.to_owned(), net_log_number_value(value));
    params
}

/// `NetLogParamsWithBool`.
pub fn net_log_params_with_bool(name: &str, value: bool) -> Dict {
    let mut params = Dict::new();
    params.insert(name.to_owned(), Value::Bool(value));
    params
}

/// `NetLogParamsWithString`.
pub fn net_log_params_with_string(name: &str, value: &str) -> Dict {
    let mut params = Dict::new();
    params.insert(name.to_owned(), Value::String(value.to_owned()));
    params
}

/// `NetLogStringValue`. ASCII is kept as it is. Anything else is percent
/// escaped, with a prefix that marks the value as escaped. The prefix contains
/// U+200B, so that the escaped value is not ASCII, and a reader can tell.
pub fn net_log_string_value(raw: &[u8]) -> Value {
    if raw.is_ascii() {
        return Value::String(raw.iter().map(|&byte| char::from(byte)).collect());
    }
    Value::String(format!(
        "%ESCAPED:\u{200B} {}",
        escape_non_ascii_and_percent(raw)
    ))
}

/// `NetLogBinaryValue`: the bytes in base 64. The span and the pointer with
/// length of C++ are both a slice here.
pub fn net_log_binary_value(bytes: &[u8]) -> Value {
    Value::String(base64_encode(bytes))
}

/// `NetLogNumberValue`, for the 64-bit and 32-bit unsigned and signed integers.
pub fn net_log_number_value(num: impl Into<i128>) -> Value {
    number_value_helper(num.into())
}

/// `NetLogNumberValueHelper`. An integer in the 32-bit range is an int. One in
/// the range of an exact double is a double. Anything else is a string.
fn number_value_helper(num: i128) -> Value {
    const MAX_SAFE_INTEGER: i128 = 9_007_199_254_740_991;
    if (i128::from(i32::MIN)..=i128::from(i32::MAX)).contains(&num) {
        Value::Int(num as i32)
    } else if (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&num) {
        Value::Double(num as f64)
    } else {
        Value::String(num.to_string())
    }
}

/// `base::EscapeNonASCIIAndPercent`: escapes the bytes that are not ASCII, and
/// `%`, as `%XX` in upper case hex.
fn escape_non_ascii_and_percent(input: &[u8]) -> String {
    let mut escaped = String::with_capacity(input.len());
    for &byte in input {
        if byte >= 0x80 || byte == b'%' {
            escaped.push_str(&format!("%{byte:02X}"));
        } else {
            escaped.push(char::from(byte));
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get_net_log_string(raw: &[u8]) -> String {
        match net_log_string_value(raw) {
            Value::String(text) => text,
            other => panic!("not a string: {other:?}"),
        }
    }

    fn serialized_number(value: Value) -> String {
        match value {
            Value::Int(n) => n.to_string(),
            Value::Double(n) if n.fract() == 0.0 => format!("{n:.0}"),
            Value::Double(n) => n.to_string(),
            Value::String(text) => format!("\"{text}\""),
            other => panic!("not a number: {other:?}"),
        }
    }

    #[test]
    fn ascii_string_values_are_not_transformed() {
        assert_eq!(get_net_log_string(b"ascii\nstrin"), "ascii\nstrin");
    }

    #[test]
    fn non_ascii_utf8_strings_are_escaped() {
        assert_eq!(
            get_net_log_string("utf-8 string \u{2603}".as_bytes()),
            "%ESCAPED:\u{200B} utf-8 string %E2%98%83"
        );
    }

    #[test]
    fn percent_alone_does_not_trigger_escaping() {
        assert_eq!(get_net_log_string(b"%20"), "%20");
    }

    #[test]
    fn percent_in_a_non_ascii_value_is_escaped() {
        assert_eq!(
            get_net_log_string("\u{2603} %20".as_bytes()),
            "%ESCAPED:\u{200B} %E2%98%83 %2520"
        );
    }

    #[test]
    fn no_ascii_byte_is_escaped_except_percent() {
        for c in 0..=0x7Fu8 {
            if c == b'%' {
                continue;
            }
            let s = vec![c];
            let mut raw = b"\xE2 ".to_vec();
            raw.extend_from_slice(&s);
            let mut expected = "%ESCAPED:\u{200B} %E2 ".to_owned();
            expected.push(char::from(c));
            assert_eq!(get_net_log_string(&raw), expected);
        }
    }

    #[test]
    fn binary_values_are_base64() {
        assert_eq!(net_log_binary_value(&[]), Value::String(String::new()));
        assert_eq!(
            net_log_binary_value(&[0x00, 0xF3, 0xF8, 0xFF]),
            Value::String("APP4/w==".to_owned())
        );
    }

    #[test]
    fn number_values_use_the_smallest_exact_form() {
        let min_int: i64 = i32::MIN.into();
        let max_int: i64 = i32::MAX.into();
        assert_eq!(serialized_number(net_log_number_value(0_i64)), "0");
        assert_eq!(serialized_number(net_log_number_value(0_u64)), "0");
        assert_eq!(serialized_number(net_log_number_value(-1_i64)), "-1");
        assert_eq!(
            serialized_number(net_log_number_value(min_int)),
            "-2147483648"
        );
        assert_eq!(
            serialized_number(net_log_number_value(max_int)),
            "2147483647"
        );

        assert_eq!(
            serialized_number(net_log_number_value(min_int - 1)),
            "-2147483649"
        );
        assert_eq!(
            serialized_number(net_log_number_value(max_int + 1)),
            "2147483648"
        );
        assert_eq!(
            serialized_number(net_log_number_value(0xFFFF_FFFF_i64 - 1)),
            "4294967294"
        );

        let max_safe: i64 = 9_007_199_254_740_991;
        assert_eq!(
            serialized_number(net_log_number_value(-max_safe)),
            "-9007199254740991"
        );
        assert_eq!(
            serialized_number(net_log_number_value(max_safe)),
            "9007199254740991"
        );
        assert_eq!(
            serialized_number(net_log_number_value(max_safe as u64)),
            "9007199254740991"
        );

        assert_eq!(
            serialized_number(net_log_number_value(-max_safe - 1)),
            "\"-9007199254740992\""
        );
        assert_eq!(
            serialized_number(net_log_number_value(max_safe + 1)),
            "\"9007199254740992\""
        );
        assert_eq!(
            serialized_number(net_log_number_value((max_safe + 1) as u64)),
            "\"9007199254740992\""
        );
        assert_eq!(
            serialized_number(net_log_number_value(i64::MAX)),
            "\"9223372036854775807\""
        );
        assert_eq!(
            serialized_number(net_log_number_value(u64::MAX)),
            "\"18446744073709551615\""
        );
    }

    #[test]
    fn params_hold_the_named_value() {
        assert_eq!(
            net_log_params_with_int("a", 3).get("a"),
            Some(&Value::Int(3))
        );
        assert_eq!(
            net_log_params_with_bool("b", true).get("b"),
            Some(&Value::Bool(true))
        );
        assert_eq!(
            net_log_params_with_string("c", "x").get("c"),
            Some(&Value::String("x".to_owned()))
        );
        assert_eq!(
            net_log_params_with_int64("d", 4).get("d"),
            Some(&Value::Int(4))
        );
    }
}
