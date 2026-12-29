// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_model_execution_proto_value_utils.h`
//! and `.cc`.
//!
//! `base::NumberToString(double)` is `double_conversion`'s shortest form. The
//! layout of [`number_to_string`] (fixed or exponential, the thresholds -6 and
//! 12, the `e` and `+` of the exponent, and the empty result for non-finite
//! values) was compared with `double-to-string.cc` and the converter of
//! `string_number_conversions_internal.h`. The shortest digits come from Rust's
//! `{:e}` formatting, which is not compared with the library's digit generation.
//! A `float` value is widened to `f64` first, as in C++, so the text is that of
//! the widened value.

use chromium_proto::components::optimization_guide::proto::descriptors::{Value, Value_TypeOneof};

/// The `decimal_in_shortest_low` and `decimal_in_shortest_high` of the
/// converter of `base::NumberToString(double)`.
const DECIMAL_IN_SHORTEST_LOW: i32 = -6;
const DECIMAL_IN_SHORTEST_HIGH: i32 = 12;

/// `base::NumberToString(double)`: the shortest text that reads back as the
/// same number. Exponential form is used outside the range of the converter.
/// The converter of `base` has no infinity or NaN symbol, so `ToShortest`
/// writes nothing for a non-finite value, and the result is the empty string.
pub fn number_to_string(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let mut out = String::new();
    if value.is_sign_negative() {
        out.push('-');
    }
    // `{:e}` gives the shortest digits that read back, like the converter.
    let sci = format!("{:e}", value.abs());
    let (mantissa, exponent) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|&c| c != '.').collect();
    let length = digits.len() as i32;
    // The position of the decimal point, counted from the first digit.
    let decimal_point = exponent + 1;
    if DECIMAL_IN_SHORTEST_LOW < decimal_point && decimal_point <= DECIMAL_IN_SHORTEST_HIGH {
        if decimal_point <= 0 {
            out.push_str("0.");
            out.extend(std::iter::repeat_n('0', (-decimal_point) as usize));
            out.push_str(&digits);
        } else if decimal_point >= length {
            out.push_str(&digits);
            out.extend(std::iter::repeat_n('0', (decimal_point - length) as usize));
        } else {
            let split = decimal_point as usize;
            out.push_str(digits.get(..split).unwrap_or_default());
            out.push('.');
            out.push_str(digits.get(split..).unwrap_or_default());
        }
    } else {
        out.push_str(digits.get(..1).unwrap_or_default());
        if length > 1 {
            out.push('.');
            out.push_str(digits.get(1..).unwrap_or_default());
        }
        out.push('e');
        out.push(if exponent < 0 { '-' } else { '+' });
        out.push_str(&exponent.unsigned_abs().to_string());
    }
    out
}

/// `GetStringFromValue`. A value with no type set reaches `NOTREACHED` in C++,
/// which has no defined result. Here it is the empty string.
pub fn get_string_from_value(value: &Value) -> String {
    match &value.r#type {
        Some(Value_TypeOneof::StringValue(s)) => s.clone(),
        Some(Value_TypeOneof::BooleanValue(b)) => b.to_string(),
        Some(Value_TypeOneof::Int32Value(v)) => v.to_string(),
        Some(Value_TypeOneof::Int64Value(v)) => v.to_string(),
        Some(Value_TypeOneof::FloatValue(v)) => number_to_string(*v),
        None => String::new(),
    }
}

/// `AreValuesEqual`. Values with different kinds are not equal. Two values with
/// no type set are treated as equal, as the C++ kinds are.
pub fn are_values_equal(a: &Value, b: &Value) -> bool {
    match (&a.r#type, &b.r#type) {
        (None, None) => true,
        (Some(Value_TypeOneof::StringValue(x)), Some(Value_TypeOneof::StringValue(y))) => x == y,
        (Some(Value_TypeOneof::BooleanValue(x)), Some(Value_TypeOneof::BooleanValue(y))) => x == y,
        (Some(Value_TypeOneof::Int32Value(x)), Some(Value_TypeOneof::Int32Value(y))) => x == y,
        (Some(Value_TypeOneof::Int64Value(x)), Some(Value_TypeOneof::Int64Value(y))) => x == y,
        (Some(Value_TypeOneof::FloatValue(x)), Some(Value_TypeOneof::FloatValue(y))) => x == y,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(kind: Value_TypeOneof) -> Value {
        Value {
            r#type: Some(kind),
            ..Default::default()
        }
    }

    #[test]
    fn get_string_from_value_kinds() {
        assert_eq!(
            get_string_from_value(&value(Value_TypeOneof::StringValue("hello".to_string()))),
            "hello"
        );
        assert_eq!(
            get_string_from_value(&value(Value_TypeOneof::BooleanValue(true))),
            "true"
        );
        assert_eq!(
            get_string_from_value(&value(Value_TypeOneof::Int32Value(123))),
            "123"
        );
        assert_eq!(
            get_string_from_value(&value(Value_TypeOneof::Int64Value(12345))),
            "12345"
        );
        assert_eq!(
            get_string_from_value(&value(Value_TypeOneof::FloatValue(0.5))),
            "0.5"
        );
    }

    #[test]
    fn number_to_string_uses_shortest_form() {
        assert_eq!(number_to_string(1.0), "1");
        assert_eq!(number_to_string(-2.5), "-2.5");
        assert_eq!(number_to_string(0.0), "0");
        assert_eq!(number_to_string(100.0), "100");
        assert_eq!(number_to_string(0.001), "0.001");
    }

    #[test]
    fn number_to_string_non_finite_is_empty() {
        // `DoubleToStringConverter` has no symbols for infinity and NaN here, so
        // `ToShortest` writes nothing.
        assert_eq!(number_to_string(f64::NAN), "");
        assert_eq!(number_to_string(f64::INFINITY), "");
        assert_eq!(number_to_string(f64::NEG_INFINITY), "");
        assert_eq!(
            get_string_from_value(&value(Value_TypeOneof::FloatValue(f64::INFINITY))),
            ""
        );
    }

    #[test]
    fn number_to_string_exponent_thresholds() {
        // Fixed form for exponents from -6 to 11, exponential form outside.
        assert_eq!(number_to_string(1e-6), "0.000001");
        assert_eq!(number_to_string(1e-7), "1e-7");
        assert_eq!(number_to_string(1e11), "100000000000");
        assert_eq!(number_to_string(1e12), "1e+12");
        assert_eq!(number_to_string(1.5e12), "1.5e+12");
        assert_eq!(number_to_string(-0.0), "-0");
    }

    #[test]
    fn are_values_equal_case_different() {
        let a = value(Value_TypeOneof::StringValue("hello".to_string()));
        let b = value(Value_TypeOneof::Int32Value(123));
        assert!(!are_values_equal(&a, &b));
    }

    #[test]
    fn are_values_equal_strings() {
        let a = value(Value_TypeOneof::StringValue("hello".to_string()));
        let b = value(Value_TypeOneof::StringValue("whatever".to_string()));
        assert!(!are_values_equal(&a, &b));
        let c = value(Value_TypeOneof::StringValue("hello".to_string()));
        assert!(are_values_equal(&a, &c));
    }

    #[test]
    fn are_values_equal_bool() {
        assert!(!are_values_equal(
            &value(Value_TypeOneof::BooleanValue(true)),
            &value(Value_TypeOneof::BooleanValue(false))
        ));
        assert!(are_values_equal(
            &value(Value_TypeOneof::BooleanValue(false)),
            &value(Value_TypeOneof::BooleanValue(false))
        ));
    }

    #[test]
    fn are_values_equal_int32() {
        assert!(!are_values_equal(
            &value(Value_TypeOneof::Int32Value(1)),
            &value(Value_TypeOneof::Int32Value(123))
        ));
        assert!(are_values_equal(
            &value(Value_TypeOneof::Int32Value(123)),
            &value(Value_TypeOneof::Int32Value(123))
        ));
    }

    #[test]
    fn are_values_equal_int64() {
        assert!(!are_values_equal(
            &value(Value_TypeOneof::Int64Value(3)),
            &value(Value_TypeOneof::Int64Value(123))
        ));
        assert!(are_values_equal(
            &value(Value_TypeOneof::Int64Value(123)),
            &value(Value_TypeOneof::Int64Value(123))
        ));
    }

    #[test]
    fn are_values_equal_float() {
        assert!(!are_values_equal(
            &value(Value_TypeOneof::FloatValue(0.1)),
            &value(Value_TypeOneof::FloatValue(0.2))
        ));
        assert!(are_values_equal(
            &value(Value_TypeOneof::FloatValue(0.2)),
            &value(Value_TypeOneof::FloatValue(0.2))
        ));
    }
}
