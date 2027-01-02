// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/proto_extras/proto_extras_lib.{h,cc}`: helpers for
//! writing protocol buffer messages as `base::Value`.
//!
//! The C++ templates take any message type. Here the message is given as its
//! fields: the unknown fields, and for the numeric helper the value itself.

use chromium_base::strings::base64_encode;
use chromium_base::value::{double_to_string, Dict, Value};

/// `SerializeUnknownFields`: stores the unknown fields of a message, base64
/// encoded under `unknown_fields`. Nothing is stored when there are none.
pub fn serialize_unknown_fields(unknown_fields: &[u8], dict: &mut Dict) {
    if unknown_fields.is_empty() {
        return;
    }
    dict.insert(
        "unknown_fields".to_string(),
        Value::String(base64_encode(unknown_fields)),
    );
}

/// `ToNumericTypeForValue`: the value of a number, as an `int` when the type
/// fits in one (`base::strict_cast<int>` accepts it), and otherwise as text.
pub trait ToNumericTypeForValue {
    /// `int` for the types that fit, and `String` for the others.
    type Output;

    /// Converts the value to its output form.
    fn to_numeric_type_for_value(self) -> Self::Output;
}

macro_rules! fits_in_int {
    ($($type:ty),*) => {$(
        impl ToNumericTypeForValue for $type {
            type Output = i32;
            fn to_numeric_type_for_value(self) -> i32 {
                i32::from(self)
            }
        }
    )*};
}

macro_rules! text_value {
    ($($type:ty),*) => {$(
        impl ToNumericTypeForValue for $type {
            type Output = String;
            fn to_numeric_type_for_value(self) -> String {
                self.to_string()
            }
        }
    )*};
}

fits_in_int!(bool, i8, i16, i32, u8, u16);
text_value!(i64, u32, u64, usize, isize);

impl ToNumericTypeForValue for f64 {
    type Output = String;
    /// `base::NumberToString(double)`.
    fn to_numeric_type_for_value(self) -> String {
        double_to_string(self)
    }
}

impl ToNumericTypeForValue for f32 {
    type Output = String;
    /// A `float` is converted to `double` before `base::NumberToString`.
    fn to_numeric_type_for_value(self) -> String {
        double_to_string(f64::from(self))
    }
}

/// `Base64EncodeCord`: the base64 text of the bytes of a cord.
pub fn base64_encode_cord(cord: &[u8]) -> String {
    base64_encode(cord)
}

/// `ToValueForDebugRedact` for a `std::string`: its size, without its content.
pub fn to_value_for_debug_redact_string(value: &str) -> String {
    format!("<{}-byte secret>", value.len())
}

/// `ToValueForDebugRedact` for the other types: a fixed text.
pub fn to_value_for_debug_redact_other() -> &'static str {
    "<secret>"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_fields_are_stored_base64_encoded() {
        let mut dict = Dict::new();
        serialize_unknown_fields(&[], &mut dict);
        assert!(dict.is_empty());
        serialize_unknown_fields(&[0x08, 0x01, 0xff], &mut dict);
        assert_eq!(
            dict.get("unknown_fields"),
            Some(&Value::String("CAH/".to_string()))
        );
    }

    #[test]
    fn numeric_values() {
        assert_eq!(7i8.to_numeric_type_for_value(), 7);
        assert_eq!((-7i16).to_numeric_type_for_value(), -7);
        assert_eq!(i32::MIN.to_numeric_type_for_value(), i32::MIN);
        assert_eq!(255u8.to_numeric_type_for_value(), 255);
        assert_eq!(65535u16.to_numeric_type_for_value(), 65535);
        assert_eq!(true.to_numeric_type_for_value(), 1);
        assert_eq!(i64::MIN.to_numeric_type_for_value(), i64::MIN.to_string());
        assert_eq!(u32::MAX.to_numeric_type_for_value(), "4294967295");
        assert_eq!(1.5f64.to_numeric_type_for_value(), "1.5");
        assert_eq!(2.0f32.to_numeric_type_for_value(), "2");
    }

    #[test]
    fn cords_and_redaction() {
        assert_eq!(base64_encode_cord(b"abc"), "YWJj");
        assert_eq!(
            to_value_for_debug_redact_string("secret"),
            "<6-byte secret>"
        );
        assert_eq!(to_value_for_debug_redact_other(), "<secret>");
    }
}
