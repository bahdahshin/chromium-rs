// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `base/json/values_util.h` and `base/json/values_util.cc`.
//!
//! These functions store integers, time deltas, times, file paths and
//! unguessable tokens as the strings of a [`Value`], so that they survive a
//! JSON round trip. Each `value_to_*` function reads the string back and
//! returns `None` for any other value.
//!
//! The C++ overloads that take a pointer, which may be null, are the
//! `*_ptr` functions here, and the overloads that take a reference are the
//! functions without the suffix.

use std::path::{Path, PathBuf};

use chromium_base::strings::{hex_decode, hex_encode, string_to_int};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::UnguessableToken;
use chromium_base::value::Value;

/// `base::Int64ToValue`: the decimal text of `integer`.
pub fn int64_to_value(integer: i64) -> Value {
    Value::String(integer.to_string())
}

/// `base::ValueToInt64(const Value&)`. Only a string is read, and it must be a
/// whole decimal number that fits in an `i64`.
pub fn value_to_int64(value: &Value) -> Option<i64> {
    string_to_int::<i64>(value.as_str()?)
}

/// `base::ValueToInt64(const Value*)`: a null pointer gives `None`.
pub fn value_ptr_to_int64(value: Option<&Value>) -> Option<i64> {
    value.and_then(value_to_int64)
}

/// `base::TimeDeltaToValue`: the microseconds of `time_delta`, as an integer.
pub fn time_delta_to_value(time_delta: TimeDelta) -> Value {
    int64_to_value(time_delta.in_micros())
}

/// `base::ValueToTimeDelta(const Value&)`.
pub fn value_to_time_delta(value: &Value) -> Option<TimeDelta> {
    value_to_int64(value).map(TimeDelta::from_micros)
}

/// `base::ValueToTimeDelta(const Value*)`: a null pointer gives `None`.
pub fn value_ptr_to_time_delta(value: Option<&Value>) -> Option<TimeDelta> {
    value.and_then(value_to_time_delta)
}

/// `base::TimeToValue`: the time since the Windows epoch, in microseconds.
pub fn time_to_value(time: Time) -> Value {
    time_delta_to_value(time.since_origin())
}

/// `base::ValueToTime(const Value&)`.
pub fn value_to_time(value: &Value) -> Option<Time> {
    value_to_time_delta(value).map(Time::from_origin)
}

/// `base::ValueToTime(const Value*)`: a null pointer gives `None`.
pub fn value_ptr_to_time(value: Option<&Value>) -> Option<Time> {
    value.and_then(value_to_time)
}

/// `base::FilePathToValue`: the path as a string.
///
/// A [`Value`] holds only text, so a path whose bytes are not UTF-8 is
/// written with U+FFFD in place of each byte that is not valid. The C++ code
/// writes the raw bytes, which a `Value` cannot hold. See the crate
/// documentation.
pub fn file_path_to_value(file_path: &Path) -> Value {
    Value::String(file_path.to_string_lossy().into_owned())
}

/// `base::ValueToFilePath(const Value&)`.
pub fn value_to_file_path(value: &Value) -> Option<PathBuf> {
    value.as_str().map(PathBuf::from)
}

/// `base::ValueToFilePath(const Value*)`: a null pointer gives `None`.
pub fn value_ptr_to_file_path(value: Option<&Value>) -> Option<PathBuf> {
    value.and_then(value_to_file_path)
}

/// The 16 bytes of an `UnguessableToken`, as `UnguessableToken::AsBytes()`
/// gives them: the high word, then the low word, each in little-endian order.
fn token_bytes(token: UnguessableToken) -> [u8; 16] {
    let token = token.token();
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&token.high.to_le_bytes());
    bytes[8..].copy_from_slice(&token.low.to_le_bytes());
    bytes
}

/// `base::UnguessableTokenToValue`: the 32 upper-case hex digits of
/// [`UnguessableToken::AsBytes`].
pub fn unguessable_token_to_value(token: UnguessableToken) -> Value {
    Value::String(hex_encode(&token_bytes(token)))
}

/// `base::ValueToUnguessableToken(const Value&)`. The string must be 32 hex
/// digits, in either case, that decode to a token that is not zero.
pub fn value_to_unguessable_token(value: &Value) -> Option<UnguessableToken> {
    let bytes = hex_decode(value.as_str()?)?;
    let bytes: [u8; 16] = bytes.try_into().ok()?;
    let high = u64::from_le_bytes(bytes[..8].try_into().ok()?);
    let low = u64::from_le_bytes(bytes[8..].try_into().ok()?);
    UnguessableToken::deserialize(high, low)
}

/// `base::ValueToUnguessableToken(const Value*)`: a null pointer gives `None`.
pub fn value_ptr_to_unguessable_token(value: Option<&Value>) -> Option<UnguessableToken> {
    value.and_then(value_to_unguessable_token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{Time, TimeDelta};
    use chromium_base::token::Token;

    /// `ValuesUtilTest.BasicInt64Limits`.
    #[test]
    fn basic_int64_limits() {
        let cases: [(i64, &str); 5] = [
            (0, "0"),
            (-1234, "-1234"),
            (5678, "5678"),
            (i64::MIN, "-9223372036854775808"),
            (i64::MAX, "9223372036854775807"),
        ];
        for (input, expected_text) in cases {
            let expected = Value::String(expected_text.to_string());
            let time_delta_input = TimeDelta::from_micros(input);
            let time_input = Time::from_origin(time_delta_input);
            assert_eq!(int64_to_value(input), expected);
            assert_eq!(value_to_int64(&expected), Some(input));
            assert_eq!(time_delta_to_value(time_delta_input), expected);
            assert_eq!(value_to_time_delta(&expected), Some(time_delta_input));
            assert_eq!(time_to_value(time_input), expected);
            assert_eq!(value_to_time(&expected), Some(time_input));
        }
    }

    /// `ValuesUtilTest.InvalidInt64Values`. The null pointer is the first case.
    #[test]
    fn invalid_int64_values() {
        let cases = [
            Value::Null,
            Value::Int(0),
            Value::Int(1234),
            Value::Bool(true),
            Value::List(Vec::new()),
            Value::Dict(Default::default()),
            Value::String(String::new()),
            Value::String("abcd".to_string()),
            Value::String("1234.0".to_string()),
            Value::String("1234a".to_string()),
            Value::String("a1234".to_string()),
        ];
        assert_eq!(value_ptr_to_int64(None), None);
        assert_eq!(value_ptr_to_time_delta(None), None);
        assert_eq!(value_ptr_to_time(None), None);
        for case in &cases {
            assert_eq!(value_to_int64(case), None);
            assert_eq!(value_to_time_delta(case), None);
            assert_eq!(value_to_time(case), None);
        }
    }

    /// `ValuesUtilTest.FilePath`.
    #[test]
    fn file_path() {
        for text in ["/unix/\u{3a9}/path.dat", "C:\\windows\\\u{3a9}\\path.dat"] {
            let input = PathBuf::from(text);
            let expected = Value::String(text.to_string());
            assert_eq!(file_path_to_value(&input), expected);
            assert_eq!(value_to_file_path(&expected), Some(input));
        }
        assert_eq!(value_ptr_to_file_path(None), None);
    }

    /// `ValuesUtilTest.UnguessableToken`.
    #[test]
    fn unguessable_token() {
        let high = 0x123456u64;
        let low = 0x9abcu64;
        let expected = Value::String("5634120000000000BC9A000000000000".to_string());
        let input = UnguessableToken::deserialize(high, low);
        assert!(input.is_some());
        let input = input.unwrap_or_else(|| panic!("the token is not zero"));
        assert_eq!(unguessable_token_to_value(input), expected);
        assert_eq!(value_to_unguessable_token(&expected), Some(input));
        assert_eq!(value_ptr_to_unguessable_token(None), None);
    }

    /// A token of zero is not a token, so its text is refused.
    #[test]
    fn zero_unguessable_token_is_refused() {
        let zero = Value::String("0".repeat(32));
        assert_eq!(value_to_unguessable_token(&zero), None);
        assert!(Token { high: 0, low: 0 }.is_zero());
    }
}
