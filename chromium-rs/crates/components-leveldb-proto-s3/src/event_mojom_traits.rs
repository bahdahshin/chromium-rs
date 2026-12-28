// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/mojom/event_mojom_traits.{h,cc}`:
//! the conversion between the structured metrics `Event` and its mojom form.
//!
//! The C++ traits are the functions that the mojo serializer calls to read
//! the fields of the C++ object (`UnionTraits` and `StructTraits`). Here the
//! mojom types are plain Rust values, so the serializer side is
//! [`to_mojom_event`] and [`to_mojom_metric_value`], and the deserializer side
//! is [`read_event`] and [`read_metric_value`]. A `Read` that fails in C++
//! returns `false`, which is `None` here.

use std::collections::BTreeMap;

use chromium_base::time::TimeDelta;
use chromium_base::value::Value;
use chromium_mojom::components::metrics::structured::mojom::event as mojom;
use components_metrics_s2::structured::event::{Event, MetricType, MetricValue};

/// `MetricValueDataView::Tag`: which member of the mojom union a metric value
/// is. Its variants are the tags of the C++ union.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricValueTag {
    HmacValue,
    LongValue,
    IntValue,
    DoubleValue,
    RawStrValue,
    BoolValue,
}

/// `UnionTraits::GetTag`: the tag of the union that `metric_value` is sent as.
pub fn metric_value_tag(metric_value: &MetricValue) -> MetricValueTag {
    match metric_value.metric_type {
        MetricType::Hmac => MetricValueTag::HmacValue,
        MetricType::Long => MetricValueTag::LongValue,
        MetricType::Int => MetricValueTag::IntValue,
        MetricType::Double => MetricValueTag::DoubleValue,
        MetricType::RawString => MetricValueTag::RawStrValue,
        MetricType::Boolean => MetricValueTag::BoolValue,
    }
}

/// The string of a metric value, as `base::Value::GetString` gives it.
///
/// # Panics
///
/// Panics if the value is not a string, as the C++ `CHECK` does.
fn string_of(metric_value: &MetricValue) -> &str {
    match metric_value.value.as_str() {
        Some(text) => text,
        None => panic!("metric value is not a string"),
    }
}

/// `UnionTraits::hmac_value`.
///
/// # Panics
///
/// Panics if the value is not a string.
pub fn hmac_value(metric_value: &MetricValue) -> &str {
    string_of(metric_value)
}

/// `UnionTraits::long_value`. The C++ code ignores the result of
/// `base::StringToInt64`, which writes its value even when the text is not a
/// whole number. The value written is the one returned here: see
/// [`string_to_int64_partial`].
///
/// # Panics
///
/// Panics if the value is not a string.
pub fn long_value(metric_value: &MetricValue) -> i64 {
    string_to_int64_partial(string_of(metric_value))
}

/// `UnionTraits::int_value`.
///
/// # Panics
///
/// Panics if the value is not an int.
pub fn int_value(metric_value: &MetricValue) -> i32 {
    match metric_value.value.as_int() {
        Some(number) => number,
        None => panic!("metric value is not an int"),
    }
}

/// `UnionTraits::double_value`. `GetDouble` also accepts whole numbers.
///
/// # Panics
///
/// Panics if the value is neither a double nor an int.
pub fn double_value(metric_value: &MetricValue) -> f64 {
    match metric_value.value.as_double() {
        Some(number) => number,
        None => panic!("metric value is not a double"),
    }
}

/// `UnionTraits::raw_str_value`.
///
/// # Panics
///
/// Panics if the value is not a string.
pub fn raw_str_value(metric_value: &MetricValue) -> &str {
    string_of(metric_value)
}

/// `UnionTraits::bool_value`.
///
/// # Panics
///
/// Panics if the value is not a bool.
pub fn bool_value(metric_value: &MetricValue) -> bool {
    match metric_value.value.as_bool() {
        Some(flag) => flag,
        None => panic!("metric value is not a bool"),
    }
}

/// `base::StringToInt64` as the traits call it. The C++ function always writes
/// its output, and the traits use the output even when the call fails:
///
/// - Leading ASCII whitespace is skipped, and the number is then not valid.
/// - A '-' or '+' sign is accepted before the digits.
/// - At the first byte that is not a digit, the digits read so far are the
///   value.
/// - A number out of the range of `i64` is clamped to its limit.
/// - Text with no digits gives 0.
fn string_to_int64_partial(text: &str) -> i64 {
    let mut rest = text.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        if !is_ascii_whitespace(*first) {
            break;
        }
        rest = tail;
    }
    match rest.split_first() {
        Some((b'-', tail)) => parse_digits_negative(tail),
        Some((b'+', tail)) => parse_digits_positive(tail),
        _ => parse_digits_positive(rest),
    }
}

/// The ASCII whitespace of `base::IsAsciiWhitespace`.
fn is_ascii_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// The digits of a non-negative number, with the clamping of `StringToNumber`.
fn parse_digits_positive(digits: &[u8]) -> i64 {
    let mut value: i64 = 0;
    for (index, &byte) in digits.iter().enumerate() {
        if !byte.is_ascii_digit() {
            return value;
        }
        let digit = i64::from(byte - b'0');
        if index != 0 {
            if value > i64::MAX / 10 || (value == i64::MAX / 10 && digit > i64::MAX % 10) {
                return i64::MAX;
            }
            value *= 10;
        }
        value += digit;
    }
    value
}

/// The digits of a negative number, with the clamping of `StringToNumber`.
fn parse_digits_negative(digits: &[u8]) -> i64 {
    let mut value: i64 = 0;
    for (index, &byte) in digits.iter().enumerate() {
        if !byte.is_ascii_digit() {
            return value;
        }
        let digit = i64::from(byte - b'0');
        if index != 0 {
            if value < i64::MIN / 10 || (value == i64::MIN / 10 && digit > -(i64::MIN % 10)) {
                return i64::MIN;
            }
            value *= 10;
        }
        value -= digit;
    }
    value
}

/// `base::Value(double)`: NaN and the infinities are stored as 0.0.
fn double_to_value(number: f64) -> Value {
    if number.is_finite() {
        Value::Double(number)
    } else {
        Value::Double(0.0)
    }
}

/// `StructTraits::project_name`.
pub fn project_name(event: &Event) -> &str {
    event.project_name()
}

/// `StructTraits::event_name`.
pub fn event_name(event: &Event) -> &str {
    event.event_name()
}

/// `StructTraits::metrics`.
pub fn metrics(event: &Event) -> &BTreeMap<String, MetricValue> {
    event.metric_values()
}

/// `StructTraits::system_uptime`: the time since boot, for an event that is
/// part of a sequence.
///
/// # Panics
///
/// Panics for a sequence event whose time since boot is not set, as the C++
/// `CHECK` in `recorded_time_since_boot` does.
pub fn system_uptime(event: &Event) -> Option<TimeDelta> {
    if event.is_event_sequence_type() {
        Some(event.recorded_time_since_boot())
    } else {
        None
    }
}

/// `StructTraits::is_event_sequence`.
pub fn is_event_sequence(event: &Event) -> bool {
    event.is_event_sequence_type()
}

/// `UnionTraits::Read` for `MetricValue`: the value of a mojom metric value.
/// Returns `None` where the C++ `Read` returns `false`.
pub fn read_metric_value(metric: &mojom::MetricValue) -> Option<MetricValue> {
    Some(match metric {
        mojom::MetricValue::HmacValue(hmac) => MetricValue {
            metric_type: MetricType::Hmac,
            value: Value::String(hmac.clone()),
        },
        mojom::MetricValue::LongValue(long) => MetricValue {
            metric_type: MetricType::Long,
            value: Value::String(long.to_string()),
        },
        mojom::MetricValue::IntValue(int) => MetricValue {
            metric_type: MetricType::Int,
            value: Value::Int(*int),
        },
        mojom::MetricValue::DoubleValue(double) => MetricValue {
            metric_type: MetricType::Double,
            value: double_to_value(*double),
        },
        mojom::MetricValue::RawStrValue(raw) => MetricValue {
            metric_type: MetricType::RawString,
            value: Value::String(raw.clone()),
        },
        mojom::MetricValue::BoolValue(flag) => MetricValue {
            metric_type: MetricType::Boolean,
            value: Value::Bool(*flag),
        },
    })
}

/// `StructTraits::Read` for `Event`: builds the event from its mojom form.
/// Returns `None` where the C++ `Read` returns `false`, which is when a metric
/// cannot be read or added to the event.
pub fn read_event(event: &mojom::Event) -> Option<Event> {
    let mut out = Event::new_with_sequence(
        &event.project_name,
        &event.event_name,
        event.is_event_sequence,
    );
    if let Some(uptime) = event.system_uptime {
        out.set_recorded_time_since_boot(uptime);
    }
    for (name, metric) in &event.metrics {
        let metric = read_metric_value(metric)?;
        if !out.add_metric(name, metric.metric_type, metric.value) {
            return None;
        }
    }
    Some(out)
}

/// The mojom form of a metric value, with the tag and the getters of the C++
/// `UnionTraits`.
///
/// # Panics
///
/// Panics where the value does not have the type of its metric type, as the
/// C++ getters do.
pub fn to_mojom_metric_value(metric_value: &MetricValue) -> mojom::MetricValue {
    match metric_value_tag(metric_value) {
        MetricValueTag::HmacValue => {
            mojom::MetricValue::HmacValue(hmac_value(metric_value).to_string())
        }
        MetricValueTag::LongValue => mojom::MetricValue::LongValue(long_value(metric_value)),
        MetricValueTag::IntValue => mojom::MetricValue::IntValue(int_value(metric_value)),
        MetricValueTag::DoubleValue => mojom::MetricValue::DoubleValue(double_value(metric_value)),
        MetricValueTag::RawStrValue => {
            mojom::MetricValue::RawStrValue(raw_str_value(metric_value).to_string())
        }
        MetricValueTag::BoolValue => mojom::MetricValue::BoolValue(bool_value(metric_value)),
    }
}

/// The mojom form of an event, with the `StructTraits` getters.
///
/// # Panics
///
/// Panics for a sequence event without a time since boot, and where a metric
/// value does not have the type of its metric type.
pub fn to_mojom_event(event: &Event) -> mojom::Event {
    mojom::Event {
        project_name: project_name(event).to_string(),
        event_name: event_name(event).to_string(),
        metrics: metrics(event)
            .iter()
            .map(|(name, value)| (name.clone(), to_mojom_metric_value(value)))
            .collect(),
        system_uptime: system_uptime(event),
        is_event_sequence: is_event_sequence(event),
    }
}

#[cfg(test)]
mod tests;
