// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers from `base` that are not in `chromium-base` yet, for the values of
//! this crate: the pretty JSON of `base::Value::DebugString()` and
//! `base::TimeFormatAsIso8601()`.

use chromium_base::time::Time;
use chromium_base::value::Value;

/// `base::Value::DebugString()`: the JSON that `JSONWriter` writes with
/// `OPTIONS_PRETTY_PRINT`. A line break follows each `{`, and each member is on
/// its own line, indented by three spaces per level. A list is written on one
/// line with a space inside the brackets. Scalars are written by
/// `Value::to_json`, which escapes and formats them as the C++ writer does.
pub fn debug_string(value: &Value) -> String {
    let mut out = String::new();
    write_pretty(value, 0, &mut out);
    out
}

fn indent_line(depth: usize, out: &mut String) {
    out.extend(std::iter::repeat_n(' ', depth * 3));
}

fn write_pretty(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Dict(dict) => {
            out.push('{');
            out.push('\n');
            let mut first_value_has_been_output = false;
            for (key, member) in dict {
                if first_value_has_been_output {
                    out.push(',');
                    out.push('\n');
                }
                indent_line(depth + 1, out);
                out.push_str(&Value::String(key.clone()).to_json());
                out.push(':');
                out.push(' ');
                write_pretty(member, depth + 1, out);
                first_value_has_been_output = true;
            }
            if first_value_has_been_output {
                out.push('\n');
            }
            indent_line(depth, out);
            out.push('}');
        }
        Value::List(list) => {
            out.push('[');
            out.push(' ');
            let mut first_value_has_been_output = false;
            for member in list {
                if first_value_has_been_output {
                    out.push(',');
                    out.push(' ');
                }
                write_pretty(member, depth, out);
                first_value_has_been_output = true;
            }
            out.push(' ');
            out.push(']');
        }
        scalar => out.push_str(&scalar.to_json()),
    }
}

/// `base::TimeFormatAsIso8601()` in UTC, with milliseconds:
/// `2026-01-31T23:59:59.123Z`. The year is at least four digits, with a sign
/// before the year if it is negative.
pub fn time_format_as_iso8601(time: Time) -> String {
    let micros_since_unix_epoch = time
        .since_origin()
        .in_micros()
        .wrapping_sub(Time::UNIX_EPOCH.since_origin().in_micros());
    let secs = micros_since_unix_epoch.div_euclid(1_000_000);
    let micro = micros_since_unix_epoch.rem_euclid(1_000_000);
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year,
        month,
        day,
        secs_of_day / 3600,
        secs_of_day % 3600 / 60,
        secs_of_day % 60,
        micro / 1000
    )
}

/// The proleptic Gregorian date of the day `days` after 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;

    use super::*;

    #[test]
    fn debug_string_pretty_prints_dicts_and_lists() {
        let mut dict = chromium_base::value::Dict::new();
        dict.insert("a".to_string(), Value::Int(1));
        assert_eq!(debug_string(&Value::Dict(dict)), "{\n   \"a\": 1\n}");

        assert_eq!(debug_string(&Value::Dict(Default::default())), "{\n}");
        assert_eq!(debug_string(&Value::List(Vec::new())), "[  ]");

        let mut nested = chromium_base::value::Dict::new();
        nested.insert(
            "l".to_string(),
            Value::List(vec![Value::Int(1), Value::Int(2)]),
        );
        assert_eq!(
            debug_string(&Value::Dict(nested)),
            "{\n   \"l\": [ 1, 2 ]\n}"
        );
    }

    #[test]
    fn iso8601_is_utc_with_milliseconds() {
        assert_eq!(
            time_format_as_iso8601(Time::UNIX_EPOCH),
            "1970-01-01T00:00:00.000Z"
        );
        assert_eq!(
            time_format_as_iso8601(Time::UNIX_EPOCH + TimeDelta::from_millis(1_500)),
            "1970-01-01T00:00:01.500Z"
        );
        assert_eq!(
            time_format_as_iso8601(Time::UNIX_EPOCH - TimeDelta::from_secs(1)),
            "1969-12-31T23:59:59.000Z"
        );
        assert_eq!(
            time_format_as_iso8601(Time::from_time_t(1_700_000_000)),
            "2023-11-14T22:13:20.000Z"
        );
        assert_eq!(
            time_format_as_iso8601(Time::from_time_t(1_709_164_800)),
            "2024-02-29T00:00:00.000Z"
        );
    }
}
