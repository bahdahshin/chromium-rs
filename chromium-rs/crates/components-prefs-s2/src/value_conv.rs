// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Conversions between C++ values and `Value`, from `base/values_util.h`,
//! `base/strings/string_number_conversions.h` and `base/i18n/language_tag.h`.
//! They are not in the `base` stand-in crate, so they are written here. They
//! are not ports, and do not count in `PORTED.tsv`.
//!
//! Times, deltas and 64-bit integers are stored as decimal strings, as in
//! Chromium. Paths are stored as strings.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Value;

/// `base::StringToInt64` for the stored form. `None` when the string is not a
/// number.
fn parse_i64(text: &str) -> Option<i64> {
    text.parse::<i64>().ok()
}

/// The number that `base::StringToUint64` writes for `text`, also when it
/// reports a failure: the digits before the first other character, 0 without
/// any, and `u64::MAX` for a value that is too large. Leading white space and
/// one `+` are skipped.
pub fn string_to_uint64(text: &str) -> u64 {
    let text = text.trim_start_matches(['\t', '\n', '\x0C', '\r', ' ']);
    let digits = text.strip_prefix('+').unwrap_or(text);
    let mut value: u64 = 0;
    for digit in digits.chars().map_while(|c| c.to_digit(10)) {
        match value
            .checked_mul(10)
            .and_then(|value| value.checked_add(u64::from(digit)))
        {
            Some(next) => value = next,
            None => return u64::MAX,
        }
    }
    value
}

/// `base::Int64ToValue`.
pub fn int64_to_value(value: i64) -> Value {
    Value::String(value.to_string())
}

/// `base::ValueToInt64`: `None` unless the value is a string with a number.
pub fn value_to_int64(value: &Value) -> Option<i64> {
    match value {
        Value::String(text) => parse_i64(text),
        _ => None,
    }
}

/// `base::TimeToValue`: the microseconds since the origin, as a string.
pub fn time_to_value(time: Time) -> Value {
    Value::String(time.since_origin().in_micros().to_string())
}

/// `base::ValueToTime`: `None` unless the value is a string with a number.
pub fn value_to_time(value: &Value) -> Option<Time> {
    value_to_int64(value).map(|micros| Time::from_origin(TimeDelta::from_micros(micros)))
}

/// `base::TimeDeltaToValue`: the microseconds, as a string.
pub fn time_delta_to_value(delta: TimeDelta) -> Value {
    Value::String(delta.in_micros().to_string())
}

/// `base::ValueToTimeDelta`: `None` unless the value is a string with a number.
pub fn value_to_time_delta(value: &Value) -> Option<TimeDelta> {
    value_to_int64(value).map(TimeDelta::from_micros)
}

/// `base::FilePathToValue`. Gives `None` when the path is not UTF-8, since a
/// stored string must be UTF-8.
pub fn file_path_to_value(path: &Path) -> Option<Value> {
    path.to_str().map(|text| Value::String(text.to_string()))
}

/// `base::ValueToFilePath`: `None` unless the value is a string.
pub fn value_to_file_path(value: &Value) -> Option<PathBuf> {
    match value {
        Value::String(text) => Some(PathBuf::from(OsString::from_vec(text.clone().into_bytes()))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uint64_keeps_what_the_cpp_parser_writes_on_failure() {
        assert_eq!(0, string_to_uint64(""));
        assert_eq!(0, string_to_uint64("-1"));
        assert_eq!(0, string_to_uint64("x12"));
        assert_eq!(12, string_to_uint64("12x"));
        assert_eq!(7, string_to_uint64(" +7"));
        assert_eq!(0, string_to_uint64("++7"));
        assert_eq!(u64::MAX, string_to_uint64("18446744073709551615"));
        assert_eq!(42, string_to_uint64("42"));
        assert_eq!(u64::MAX, string_to_uint64("18446744073709551616"));
    }

    #[test]
    fn int64_round_trips_through_a_string() {
        let value = int64_to_value(-5);
        assert_eq!(Some(-5), value_to_int64(&value));
        assert_eq!(None, value_to_int64(&Value::Int(3)));
    }

    #[test]
    fn time_round_trips_in_microseconds() {
        let time = Time::from_origin(TimeDelta::from_micros(1234));
        assert_eq!(Some(time), value_to_time(&time_to_value(time)));
        let delta = TimeDelta::from_micros(-9);
        assert_eq!(
            Some(delta),
            value_to_time_delta(&time_delta_to_value(delta))
        );
    }

    #[test]
    fn file_path_needs_utf8_on_the_way_in() {
        let path = Path::new("/tmp/a");
        let value = file_path_to_value(path).unwrap_or(Value::Null);
        assert_eq!(Some(path.to_path_buf()), value_to_file_path(&value));
        assert_eq!(None, value_to_file_path(&Value::Int(1)));
    }
}
