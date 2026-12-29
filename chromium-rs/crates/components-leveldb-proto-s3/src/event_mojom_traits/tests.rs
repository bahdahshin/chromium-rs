// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `event_mojom_traits.rs`. The two TESTs of
//! `mojom_traits_unittest.cc` (`ValidEvent` and `EventWithUptime`) are ported
//! first. The other tests are written from `event_mojom_traits.cc` and
//! `base/strings/string_number_conversions.cc`.

use chromium_base::time::TimeDelta;
use chromium_base::value::Value;
use chromium_mojom::components::metrics::structured::mojom::event as mojom;
use components_metrics_s2::structured::event::{Event, MetricType, MetricValue};

use super::*;

fn metric(metric_type: MetricType, value: Value) -> MetricValue {
    MetricValue { metric_type, value }
}

#[test]
fn long_value_keeps_the_partial_result_of_string_to_int64() {
    let long = |text: &str| long_value(&metric(MetricType::Long, Value::String(text.into())));
    assert_eq!(long("42"), 42);
    assert_eq!(long("+7"), 7);
    assert_eq!(long("-42"), -42);
    assert_eq!(long("12x"), 12);
    assert_eq!(long("abc"), 0);
    assert_eq!(long(""), 0);
    assert_eq!(long("-"), 0);
    // Leading whitespace is skipped, and the number is still read.
    assert_eq!(long("  5"), 5);
    assert_eq!(long("9223372036854775807"), i64::MAX);
    assert_eq!(long("9223372036854775808"), i64::MAX);
    assert_eq!(long("-9223372036854775808"), i64::MIN);
    assert_eq!(long("-9223372036854775809"), i64::MIN);
}

#[test]
fn tags_follow_the_metric_type() {
    assert_eq!(
        metric_value_tag(&metric(MetricType::Hmac, Value::String("h".into()))),
        MetricValueTag::HmacValue
    );
    assert_eq!(
        metric_value_tag(&metric(MetricType::Boolean, Value::Bool(true))),
        MetricValueTag::BoolValue
    );
}

#[test]
fn metric_values_convert_to_mojom_and_back() {
    let cases = [
        (
            metric(MetricType::Hmac, Value::String("abc".into())),
            mojom::MetricValue::HmacValue("abc".into()),
        ),
        (
            metric(MetricType::Long, Value::String("-9".into())),
            mojom::MetricValue::LongValue(-9),
        ),
        (
            metric(MetricType::Int, Value::Int(3)),
            mojom::MetricValue::IntValue(3),
        ),
        (
            metric(MetricType::Double, Value::Double(2.5)),
            mojom::MetricValue::DoubleValue(2.5),
        ),
        (
            metric(MetricType::RawString, Value::String("raw".into())),
            mojom::MetricValue::RawStrValue("raw".into()),
        ),
        (
            metric(MetricType::Boolean, Value::Bool(false)),
            mojom::MetricValue::BoolValue(false),
        ),
    ];
    for (value, mojom_value) in cases {
        assert_eq!(to_mojom_metric_value(&value), mojom_value);
        assert_eq!(read_metric_value(&mojom_value), Some(value));
    }
}

#[test]
fn double_read_stores_zero_for_non_finite_numbers() {
    let nan = read_metric_value(&mojom::MetricValue::DoubleValue(f64::NAN));
    assert_eq!(nan, Some(metric(MetricType::Double, Value::Double(0.0))));
    let infinite = read_metric_value(&mojom::MetricValue::DoubleValue(f64::INFINITY));
    assert_eq!(
        infinite,
        Some(metric(MetricType::Double, Value::Double(0.0)))
    );
}

#[test]
fn double_value_accepts_whole_numbers() {
    assert_eq!(
        double_value(&metric(MetricType::Double, Value::Int(4))),
        4.0
    );
}

#[test]
#[should_panic]
fn int_value_panics_for_a_string() {
    let _ = int_value(&metric(MetricType::Int, Value::String("1".into())));
}

#[test]
fn event_round_trips_through_mojom() {
    let mut event = Event::new_with_sequence("Project", "Event", true);
    event.set_recorded_time_since_boot(TimeDelta::from_micros(1234));
    assert!(event.add_metric("b", MetricType::Int, Value::Int(2)));
    assert!(event.add_metric("a", MetricType::Boolean, Value::Bool(true)));

    let mojom_event = to_mojom_event(&event);
    assert_eq!(mojom_event.project_name, "Project");
    assert_eq!(mojom_event.event_name, "Event");
    assert!(mojom_event.is_event_sequence);
    assert_eq!(
        mojom_event.system_uptime,
        Some(TimeDelta::from_micros(1234))
    );
    assert_eq!(
        mojom_event.metrics.keys().collect::<Vec<_>>(),
        vec!["a", "b"]
    );

    let back = read_event(&mojom_event).expect("read");
    assert_eq!(back.project_name(), "Project");
    assert!(back.is_event_sequence_type());
    assert_eq!(
        back.recorded_time_since_boot(),
        TimeDelta::from_micros(1234)
    );
    assert_eq!(back.metric_values(), event.metric_values());
}

#[test]
fn system_uptime_is_only_for_event_sequences() {
    let plain = Event::new("Project", "Event");
    assert_eq!(system_uptime(&plain), None);
    assert!(!is_event_sequence(&plain));
    assert!(!to_mojom_event(&plain).is_event_sequence);
}

#[test]
#[should_panic]
fn system_uptime_panics_for_a_sequence_without_uptime() {
    let event = Event::new_with_sequence("Project", "Event", true);
    let _ = system_uptime(&event);
}

/// `EventStructTraitsTest.ValidEvent` in `mojom_traits_unittest.cc`: every
/// metric type goes through the mojom form and back.
#[test]
fn valid_event_round_trips() {
    let mut test_event = Event::new("project_name", "event_name");
    assert!(test_event.add_metric("hmac", MetricType::Hmac, Value::String("1234".into())));
    assert!(test_event.add_metric("long", MetricType::Long, Value::String("123456789".into())));
    assert!(test_event.add_metric("int", MetricType::Int, Value::Int(123)));
    assert!(test_event.add_metric("double", MetricType::Double, Value::Double(123.4)));
    assert!(test_event.add_metric(
        "string",
        MetricType::RawString,
        Value::String("string".into())
    ));
    assert!(test_event.add_metric("boolean", MetricType::Boolean, Value::Bool(false)));

    let output = read_event(&to_mojom_event(&test_event)).expect("read");
    assert_eq!(output.project_name(), test_event.project_name());
    assert_eq!(output.event_name(), test_event.event_name());
    assert_eq!(
        output.is_event_sequence_type(),
        test_event.is_event_sequence_type()
    );
    assert_eq!(output.metric_values(), test_event.metric_values());
}

/// `EventStructTraitsTest.EventWithUptime` in `mojom_traits_unittest.cc`: a
/// sequence event keeps its time since boot through the mojom form.
#[test]
fn event_with_uptime_round_trips() {
    let mut sequence_event = Event::new_with_sequence("project_name", "event_name", true);
    sequence_event.set_recorded_time_since_boot(TimeDelta::from_micros(500));
    assert!(sequence_event.add_metric("double", MetricType::Double, Value::Double(1.0)));

    let output = read_event(&to_mojom_event(&sequence_event)).expect("read");
    assert_eq!(output.project_name(), "project_name");
    assert_eq!(output.event_name(), "event_name");
    assert!(output.is_event_sequence_type());
    assert_eq!(
        output.recorded_time_since_boot(),
        sequence_event.recorded_time_since_boot()
    );
    assert_eq!(
        output.recorded_time_since_boot(),
        TimeDelta::from_micros(500)
    );
    assert_eq!(output.metric_values(), sequence_event.metric_values());
}
