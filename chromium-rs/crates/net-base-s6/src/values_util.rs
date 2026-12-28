// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/values_util.h` and `dbus/values_util.cc`.
//!
//! Converts D-Bus messages to and from [`Value`]. The C++ `base::ValueView`
//! parameter is `&Value` here, since `Value` has no separate view type.
//! `Value` has no binary type, so the `BlobStorage` cases of the C++ visitors
//! have no counterpart. A `Value::Null` is the C++ `monostate` (`base::Value`
//! with type NONE).

use chromium_base::value::{Dict, List, Value};
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{DataType, MessageReader, MessageWriter};
use dbus_s1::object_path::ObjectPath;

/// Returns the D-Bus type signature that a variant of `value` gets.
///
/// `Null` has none, and the C++ code logs an error and returns an empty
/// string, which is what this returns (without the log).
fn get_type_signature(value: &Value) -> &'static str {
    match value {
        Value::Null => "",
        Value::Bool(_) => "b",
        Value::Int(_) => "i",
        Value::Double(_) => "d",
        Value::String(_) => "s",
        Value::Dict(_) => "a{sv}",
        Value::List(_) => "av",
    }
}

/// Pops dict entries from `reader` and sets them in `dict`. Returns false on
/// the first error.
fn pop_dictionary_entries<L: LibDbus>(reader: &mut MessageReader<L>, dict: &mut Dict) -> bool {
    while reader.has_more_data() {
        debug_assert_eq!(reader.get_data_type(), DataType::DictEntry);
        let mut entry_reader: MessageReader<L> = MessageReader::new(None);
        if !reader.pop_dict_entry(&mut entry_reader) {
            return false;
        }
        // Get the key as a string.
        let key_string = if entry_reader.get_data_type() == DataType::String {
            // If the type of the keys is STRING, pop it directly.
            let mut key = String::new();
            if !entry_reader.pop_string(&mut key) {
                return false;
            }
            key
        } else {
            // If the type of the keys is not STRING, convert it to a string.
            let key = pop_data_as_value(&mut entry_reader);
            if key == Value::Null {
                return false;
            }
            // `WriteJson(key).value_or("")`.
            match key {
                Value::Double(number) => double_key_text(number),
                other => other.to_json(),
            }
        };
        // Get the value and set the key-value pair.
        let value = pop_data_as_value(&mut entry_reader);
        if value == Value::Null {
            return false;
        }
        dict.insert(key_string, value);
    }
    true
}

/// Pops values from `reader` and appends them to `list`. Returns false on the
/// first error.
fn pop_list_elements<L: LibDbus>(reader: &mut MessageReader<L>, list: &mut List) -> bool {
    while reader.has_more_data() {
        let element = pop_data_as_value(reader);
        if element == Value::Null {
            return false;
        }
        list.push(element);
    }
    true
}

/// Returns the text that `base::WriteJson` gives for a double, which is the
/// dictionary key of a double-typed key.
///
/// The C++ text is `NumberToString(value)` (the `double_conversion` shortest
/// form, with a `e` exponent outside `1e-6 <= |value| < 1e12`), followed by
/// `.0` when there is no `.`, `e` or `E`. The Chromium converter has no symbols
/// for NaN and the infinities, so `NumberToString` gives the empty string for
/// them, which the `.0` rule turns into `0.0`.
pub(crate) fn double_key_text(value: f64) -> String {
    if !value.is_finite() {
        return "0.0".to_string();
    }
    let mut text = String::new();
    if value.is_sign_negative() {
        text.push('-');
    }
    // Rust's `{:e}` gives the shortest digits that round-trip, as
    // `double_conversion` does, for example "1.2345e6" or "0e0".
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent_text) = scientific
        .split_once('e')
        .unwrap_or((scientific.as_str(), "0"));
    let exponent: i32 = exponent_text.parse().unwrap_or(0);
    let digits: Vec<char> = mantissa.chars().filter(char::is_ascii_digit).collect();
    let length = digits.len();
    let decimal_point = exponent + 1;
    if (-6..12).contains(&exponent) {
        if decimal_point <= 0 {
            text.push_str("0.");
            text.extend(std::iter::repeat_n(
                '0',
                decimal_point.unsigned_abs() as usize,
            ));
            text.extend(digits);
        } else if decimal_point as usize >= length {
            text.extend(digits);
            text.extend(std::iter::repeat_n('0', decimal_point as usize - length));
        } else {
            let point = decimal_point as usize;
            text.extend(digits.get(..point).unwrap_or_default());
            text.push('.');
            text.extend(digits.get(point..).unwrap_or_default());
        }
    } else {
        text.extend(digits.first());
        if length > 1 {
            text.push('.');
            text.extend(digits.get(1..).unwrap_or_default());
        }
        text.push('e');
        if exponent < 0 {
            text.push('-');
        } else {
            text.push('+');
        }
        text.push_str(&exponent.unsigned_abs().to_string());
    }
    if !text.contains(['.', 'e', 'E']) {
        text.push_str(".0");
    }
    text
}

/// Returns whether the integer `value` is exactly representable by a double.
///
/// The C++ template is `value == static_cast<T>(static_cast<double>(value))`.
/// The C++ code uses it only for a warning that is logged in debug builds,
/// which this port does not log. Here it is used by the tests, for the 64-bit
/// integers that the port converts. `i128` holds both `i64` and `u64`, so the
/// round trip is done in that type.
#[cfg(test)]
pub(crate) fn is_exactly_representable_by_double(value: i128) -> bool {
    // `as` rounds to nearest, as the C++ conversion does. A value of 2^64 or
    // more does not come back equal, so `u64::MAX` is not representable.
    (value as f64) as i128 == value
}

/// Pops a value from `reader` as a [`Value`].
///
/// Returns `Value::Null` if an error occurs. Integers larger than `i32`
/// (including `u32`) become doubles. A `u32` or `i64` that the double cannot
/// hold exactly is rounded, and the C++ warning for it is not logged here.
/// Non-string dictionary keys are converted to strings with their JSON form.
pub fn pop_data_as_value<L: LibDbus>(reader: &mut MessageReader<L>) -> Value {
    match reader.get_data_type() {
        DataType::InvalidData => Value::Null,
        DataType::Byte => {
            let mut value = 0;
            if reader.pop_byte(&mut value) {
                Value::Int(i32::from(value))
            } else {
                Value::Null
            }
        }
        DataType::Bool => {
            let mut value = false;
            if reader.pop_bool(&mut value) {
                Value::Bool(value)
            } else {
                Value::Null
            }
        }
        DataType::Int16 => {
            let mut value = 0;
            if reader.pop_int16(&mut value) {
                Value::Int(i32::from(value))
            } else {
                Value::Null
            }
        }
        DataType::Uint16 => {
            let mut value = 0;
            if reader.pop_uint16(&mut value) {
                Value::Int(i32::from(value))
            } else {
                Value::Null
            }
        }
        DataType::Int32 => {
            let mut value = 0;
            if reader.pop_int32(&mut value) {
                Value::Int(value)
            } else {
                Value::Null
            }
        }
        DataType::Uint32 => {
            let mut value = 0;
            if reader.pop_uint32(&mut value) {
                Value::Double(f64::from(value))
            } else {
                Value::Null
            }
        }
        DataType::Int64 => {
            let mut value = 0;
            if reader.pop_int64(&mut value) {
                Value::Double(value as f64)
            } else {
                Value::Null
            }
        }
        DataType::Uint64 => {
            let mut value = 0;
            if reader.pop_uint64(&mut value) {
                Value::Double(value as f64)
            } else {
                Value::Null
            }
        }
        DataType::Double => {
            let mut value = 0.0;
            if reader.pop_double(&mut value) {
                // `base::Value` stores 0.0 for a number that is not finite.
                Value::Double(if value.is_finite() { value } else { 0.0 })
            } else {
                Value::Null
            }
        }
        DataType::String => {
            let mut value = String::new();
            if reader.pop_string(&mut value) {
                Value::String(value)
            } else {
                Value::Null
            }
        }
        DataType::ObjectPath => {
            let mut value = ObjectPath::new("");
            if reader.pop_object_path(&mut value) {
                Value::String(value.value().to_string())
            } else {
                Value::Null
            }
        }
        DataType::Signature => {
            let mut value = String::new();
            if reader.pop_signature(&mut value) {
                Value::String(value)
            } else {
                Value::Null
            }
        }
        // The C++ code has NOTREACHED() for these two types, which ends the
        // process. Here they give an empty result, and the reader does not move.
        DataType::UnixFd | DataType::DictEntry => Value::Null,
        DataType::Array => {
            let mut sub_reader: MessageReader<L> = MessageReader::new(None);
            if !reader.pop_array(&mut sub_reader) {
                return Value::Null;
            }
            // If the element type is DICT_ENTRY, the result is a dictionary.
            // Otherwise it is a list.
            if sub_reader.get_data_type() == DataType::DictEntry {
                let mut dict = Dict::new();
                if pop_dictionary_entries(&mut sub_reader, &mut dict) {
                    Value::Dict(dict)
                } else {
                    Value::Null
                }
            } else {
                let mut list = List::new();
                if pop_list_elements(&mut sub_reader, &mut list) {
                    Value::List(list)
                } else {
                    Value::Null
                }
            }
        }
        DataType::Struct => {
            let mut sub_reader: MessageReader<L> = MessageReader::new(None);
            if !reader.pop_struct(&mut sub_reader) {
                return Value::Null;
            }
            let mut list = List::new();
            if pop_list_elements(&mut sub_reader, &mut list) {
                Value::List(list)
            } else {
                Value::Null
            }
        }
        DataType::Variant => {
            let mut sub_reader: MessageReader<L> = MessageReader::new(None);
            if reader.pop_variant(&mut sub_reader) {
                pop_data_as_value(&mut sub_reader)
            } else {
                Value::Null
            }
        }
    }
}

/// Appends a basic type value to `writer`. The basic types are boolean,
/// integer, double and string. For a `Null`, a list or a dictionary, nothing
/// is appended: the C++ code logs an error for those and does the same.
pub fn append_basic_type_value_data<L: LibDbus>(writer: &mut MessageWriter<L>, value: &Value) {
    match value {
        Value::Null | Value::Dict(_) | Value::List(_) => {}
        Value::Bool(value) => writer.append_bool(*value),
        Value::Int(value) => writer.append_int32(*value),
        Value::Double(value) => writer.append_double(*value),
        Value::String(value) => writer.append_string(value),
    }
}

/// Appends a basic type value to `writer` as a variant. The basic types are the
/// ones of [`append_basic_type_value_data`].
pub fn append_basic_type_value_data_as_variant<L: LibDbus>(
    writer: &mut MessageWriter<L>,
    value: &Value,
) {
    let mut variant_writer: MessageWriter<L> = MessageWriter::new(None);
    writer.open_variant(get_type_signature(value), &mut variant_writer);
    append_basic_type_value_data(&mut variant_writer, value);
    writer.close_container(&mut variant_writer);
}

/// Appends a value to `writer`. A value can be a basic type or a collection.
/// Collections are written recursively as variant containers: a dictionary as
/// `a{sv}` and a list as `av`, and so are the dictionaries and lists in them.
pub fn append_value_data<L: LibDbus>(writer: &mut MessageWriter<L>, value: &Value) {
    match value {
        Value::Null => {}
        Value::Bool(_) | Value::Int(_) | Value::Double(_) | Value::String(_) => {
            append_basic_type_value_data(writer, value);
        }
        Value::Dict(dict) => {
            let mut array_writer: MessageWriter<L> = MessageWriter::new(None);
            writer.open_array("{sv}", &mut array_writer);
            for (key, item) in dict {
                let mut entry_writer: MessageWriter<L> = MessageWriter::new(None);
                array_writer.open_dict_entry(&mut entry_writer);
                entry_writer.append_string(key);
                append_value_data_as_variant(&mut entry_writer, item);
                array_writer.close_container(&mut entry_writer);
            }
            writer.close_container(&mut array_writer);
        }
        Value::List(list) => {
            let mut array_writer: MessageWriter<L> = MessageWriter::new(None);
            writer.open_array("v", &mut array_writer);
            for item in list {
                append_value_data_as_variant(&mut array_writer, item);
            }
            writer.close_container(&mut array_writer);
        }
    }
}

/// Appends a value to `writer` as a variant. A value can be a basic type or a
/// collection, written as in [`append_value_data`].
pub fn append_value_data_as_variant<L: LibDbus>(writer: &mut MessageWriter<L>, value: &Value) {
    let mut variant_writer: MessageWriter<L> = MessageWriter::new(None);
    writer.open_variant(get_type_signature(value), &mut variant_writer);
    append_value_data(&mut variant_writer, value);
    writer.close_container(&mut variant_writer);
}
