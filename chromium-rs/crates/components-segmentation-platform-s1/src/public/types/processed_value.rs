// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/types/processed_value.h`
//! and `processed_value.cc`.

use std::fmt;

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use url_s2::gurl::GURL;

/// `ProcessedValue::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProcessedValueType {
    #[default]
    Unknown = 0,
    Bool = 1,
    Int = 2,
    Float = 3,
    Double = 4,
    String = 5,
    Time = 6,
    Int64 = 7,
    Url = 8,
}

/// `segmentation_platform::processing::ProcessedValue`: one value of one type,
/// with the fields of every type. Only the field of `type` is meaningful.
#[derive(Clone, Debug)]
pub struct ProcessedValue {
    pub r#type: ProcessedValueType,
    pub bool_val: bool,
    pub int_val: i32,
    pub float_val: f32,
    pub double_val: f64,
    pub str_val: String,
    pub time_val: Time,
    pub int64_val: i64,
    /// `std::unique_ptr<GURL>`: set for `Url` values.
    pub url: Option<Box<GURL>>,
}

/// `ProcessedValue` with `type` set to `value_type` and every other field at
/// its default, as the C++ member initializers give.
fn unset(value_type: ProcessedValueType) -> ProcessedValue {
    ProcessedValue {
        r#type: value_type,
        bool_val: false,
        int_val: 0,
        float_val: 0.0,
        double_val: 0.0,
        str_val: String::new(),
        time_val: Time::default(),
        int64_val: 0,
        url: None,
    }
}

/// `ProcessedValue(bool)`.
impl From<bool> for ProcessedValue {
    fn from(val: bool) -> Self {
        ProcessedValue {
            bool_val: val,
            ..unset(ProcessedValueType::Bool)
        }
    }
}

/// `ProcessedValue(int)`.
impl From<i32> for ProcessedValue {
    fn from(val: i32) -> Self {
        ProcessedValue {
            int_val: val,
            ..unset(ProcessedValueType::Int)
        }
    }
}

/// `ProcessedValue(float)`.
impl From<f32> for ProcessedValue {
    fn from(val: f32) -> Self {
        ProcessedValue {
            float_val: val,
            ..unset(ProcessedValueType::Float)
        }
    }
}

/// `ProcessedValue(double)`.
impl From<f64> for ProcessedValue {
    fn from(val: f64) -> Self {
        ProcessedValue {
            double_val: val,
            ..unset(ProcessedValueType::Double)
        }
    }
}

/// `ProcessedValue(const std::string&)`. The string is UTF-8 here, since
/// `base::Value` strings are; a caller with bytes must check them first.
impl From<&str> for ProcessedValue {
    fn from(val: &str) -> Self {
        ProcessedValue {
            str_val: val.to_string(),
            ..unset(ProcessedValueType::String)
        }
    }
}

/// `ProcessedValue(base::Time)`.
impl From<Time> for ProcessedValue {
    fn from(val: Time) -> Self {
        ProcessedValue {
            time_val: val,
            ..unset(ProcessedValueType::Time)
        }
    }
}

/// `ProcessedValue(int64_t)`.
impl From<i64> for ProcessedValue {
    fn from(val: i64) -> Self {
        ProcessedValue {
            int64_val: val,
            ..unset(ProcessedValueType::Int64)
        }
    }
}

/// `ProcessedValue(const GURL&)`: the URL is copied.
impl From<&GURL> for ProcessedValue {
    fn from(url: &GURL) -> Self {
        ProcessedValue {
            url: Some(Box::new(url.clone())),
            ..unset(ProcessedValueType::Url)
        }
    }
}

impl ProcessedValue {
    /// `ProcessedValue::FromFloat`.
    pub fn from_float(val: f32) -> Self {
        ProcessedValue::from(val)
    }

    /// `ProcessedValue::ToDebugValue`: a dictionary with `type` and `value`.
    pub fn to_debug_value(&self) -> Value {
        let mut dict = Dict::new();
        let type_name = match self.r#type {
            ProcessedValueType::Unknown => "UNKNOWN",
            ProcessedValueType::Bool => "BOOL",
            ProcessedValueType::Int => "INT",
            ProcessedValueType::Float => "FLOAT",
            ProcessedValueType::Double => "DOUBLE",
            ProcessedValueType::String => "STRING",
            ProcessedValueType::Time => "TIME",
            ProcessedValueType::Int64 => "INT64",
            ProcessedValueType::Url => "URL",
        };
        dict.insert("type".to_string(), Value::from(type_name));
        let value = match self.r#type {
            ProcessedValueType::Unknown => None,
            ProcessedValueType::Bool => Some(Value::from(self.bool_val)),
            ProcessedValueType::Int => Some(Value::from(self.int_val)),
            // A float is stored as a double in `base::Value`.
            ProcessedValueType::Float => Some(Value::from(f64::from(self.float_val))),
            ProcessedValueType::Double => Some(Value::from(self.double_val)),
            ProcessedValueType::String => Some(Value::from(self.str_val.as_str())),
            ProcessedValueType::Time => Some(Value::from(time_format_http(self.time_val))),
            // `base::Int64ToValue` stores the decimal text.
            ProcessedValueType::Int64 => Some(Value::from(self.int64_val.to_string())),
            ProcessedValueType::Url => Some(Value::from(match &self.url {
                None => "(not set)".to_string(),
                Some(url) if url.is_empty() => "(empty)".to_string(),
                Some(url) if !url.is_valid() => "(invalid)".to_string(),
                // A valid URL is canonical ASCII, so the bytes are UTF-8.
                Some(url) => String::from_utf8_lossy(url.spec()).into_owned(),
            })),
        };
        if let Some(value) = value {
            dict.insert("value".to_string(), value);
        }
        Value::Dict(dict)
    }
}

/// `ProcessedValue::operator==`. Two `Unknown` values are not equal, as in
/// C++. Two `Url` values with no URL are not equal either.
impl PartialEq for ProcessedValue {
    fn eq(&self, rhs: &Self) -> bool {
        if self.r#type != rhs.r#type {
            return false;
        }
        match self.r#type {
            ProcessedValueType::Unknown => false,
            ProcessedValueType::Bool => self.bool_val == rhs.bool_val,
            ProcessedValueType::Int => self.int_val == rhs.int_val,
            ProcessedValueType::Float => self.float_val == rhs.float_val,
            ProcessedValueType::Double => self.double_val == rhs.double_val,
            ProcessedValueType::String => self.str_val == rhs.str_val,
            ProcessedValueType::Time => self.time_val == rhs.time_val,
            ProcessedValueType::Int64 => self.int64_val == rhs.int64_val,
            ProcessedValueType::Url => match (&self.url, &rhs.url) {
                (Some(a), Some(b)) => a.spec() == b.spec(),
                _ => false,
            },
        }
    }
}

/// `operator<<` for logging: the debug value as JSON.
impl fmt::Display for ProcessedValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_debug_value().to_json())
    }
}

/// `Tensor`: values that are inputs or outputs of a model.
pub type Tensor = Vec<ProcessedValue>;

/// `base::TimeFormatHTTP`: `Sun, 06 Nov 1994 08:49:37 GMT`, in UTC.
///
/// The C++ goes through `base::Time::Exploded`. Here the calendar date is
/// computed from the microseconds since 1601-01-01, which is the origin of
/// `base::Time`, with the days-from-civil algorithm.
fn time_format_http(time: Time) -> String {
    const MICROS_PER_DAY: i64 = 86_400_000_000;
    // Days from 1601-01-01 to 1970-01-01.
    const DAYS_1601_TO_1970: i64 = 134_774;
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let micros = time.since_origin().in_micros();
    let days_1601 = micros.div_euclid(MICROS_PER_DAY);
    let micros_of_day = micros.rem_euclid(MICROS_PER_DAY);
    let days = days_1601 - DAYS_1601_TO_1970;
    let secs_of_day = micros_of_day / 1_000_000;
    // 1970-01-01 was a Thursday.
    let weekday = (days + 4).rem_euclid(7) as usize;
    let (year, month, day) = civil_from_days(days);
    let month_name = usize::try_from(month - 1)
        .ok()
        .and_then(|index| MONTHS.get(index))
        .copied()
        .unwrap_or("Jan");
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        WEEKDAYS.get(weekday).copied().unwrap_or("Sun"),
        day,
        month_name,
        year,
        secs_of_day / 3600,
        (secs_of_day / 60) % 60,
        secs_of_day % 60,
    )
}

/// Year, month (1 to 12) and day (1 to 31) of `days` after 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_debug_value_for_each_type() {
        let value = ProcessedValue::from(true).to_debug_value();
        assert_eq!(value.to_json(), r#"{"type":"BOOL","value":true}"#);
        let value = ProcessedValue::from(3).to_debug_value();
        assert_eq!(value.to_json(), r#"{"type":"INT","value":3}"#);
        let value = ProcessedValue::from(7_i64).to_debug_value();
        assert_eq!(value.to_json(), r#"{"type":"INT64","value":"7"}"#);
        let value = ProcessedValue::from("abc").to_debug_value();
        assert_eq!(value.to_json(), r#"{"type":"STRING","value":"abc"}"#);
        let value = unset(ProcessedValueType::Unknown).to_debug_value();
        assert_eq!(value.to_json(), r#"{"type":"UNKNOWN"}"#);
    }

    #[test]
    fn float_is_stored_as_double() {
        let value = ProcessedValue::from_float(0.5).to_debug_value();
        assert_eq!(value.to_json(), r#"{"type":"FLOAT","value":0.5}"#);
    }

    #[test]
    fn time_is_formatted_as_http_date() {
        // The null time is 1601-01-01, a Monday.
        assert_eq!(
            time_format_http(Time::default()),
            "Mon, 01 Jan 1601 00:00:00 GMT"
        );
        let time = Time::from_time_t(784_111_777);
        assert_eq!(time_format_http(time), "Sun, 06 Nov 1994 08:49:37 GMT");
    }

    #[test]
    fn equality_follows_the_active_field() {
        assert_eq!(ProcessedValue::from(1_i32), ProcessedValue::from(1_i32));
        assert_ne!(ProcessedValue::from(1_i32), ProcessedValue::from(2_i32));
        assert_ne!(ProcessedValue::from(1_i32), ProcessedValue::from(1_i64));
        assert_ne!(
            ProcessedValue::from(true),
            unset(ProcessedValueType::Unknown)
        );
    }

    #[test]
    fn unknown_values_are_never_equal() {
        let unknown = unset(ProcessedValueType::Unknown);
        assert_ne!(unknown.clone(), unknown);
    }

    #[test]
    fn url_values_compare_by_spec() {
        let a = url_parse_s1::gurl("https://a.com/");
        let b = url_parse_s1::gurl("https://a.com/");
        let c = url_parse_s1::gurl("https://b.com/");
        assert_eq!(ProcessedValue::from(&a), ProcessedValue::from(&b));
        assert_ne!(ProcessedValue::from(&a), ProcessedValue::from(&c));
        let value = ProcessedValue::from(&a).to_debug_value();
        assert_eq!(
            value.to_json(),
            r#"{"type":"URL","value":"https://a.com/"}"#
        );
    }
}
