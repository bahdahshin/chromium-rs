// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/values_util_unittest.cc`: the 17 `TEST` cases of
//! `ValuesUtilTest`, with the same inputs and expected values. The tests write
//! a message and read it back, so they run on the in-memory libdbus of
//! [`crate::libdbus_fake`].

use chromium_base::value::{Dict, List, Value};
use dbus_s1::message::{MessageReader, MessageWriter, Response};
use dbus_s1::object_path::ObjectPath;

use crate::libdbus_fake::FakeBus;
use crate::values_util::{
    append_basic_type_value_data, append_basic_type_value_data_as_variant, append_value_data,
    append_value_data_as_variant, is_exactly_representable_by_double, pop_data_as_value,
};

/// Pops a value and checks that it is not an error, as `ASSERT_FALSE(
/// value.is_none())` does.
fn pop_next(reader: &mut MessageReader<FakeBus>) -> Value {
    let value = pop_data_as_value(reader);
    assert_ne!(value, Value::Null);
    value
}

#[test]
fn pop_basic_types() {
    let mut response = Response::<FakeBus>::create_empty();
    // Append basic type values.
    let mut writer = MessageWriter::new(Some(&mut **response));
    let k_byte_value: u8 = 42;
    writer.append_byte(k_byte_value);
    let k_bool_value = true;
    writer.append_bool(k_bool_value);
    let k_int16_value: i16 = -43;
    writer.append_int16(k_int16_value);
    let k_uint16_value: u16 = 44;
    writer.append_uint16(k_uint16_value);
    let k_int32_value: i32 = -45;
    writer.append_int32(k_int32_value);
    let k_uint32_value: u32 = 46;
    writer.append_uint32(k_uint32_value);
    let k_int64_value: i64 = -47;
    writer.append_int64(k_int64_value);
    let k_uint64_value: u64 = 48;
    writer.append_uint64(k_uint64_value);
    let k_double_value = 4.9;
    writer.append_double(k_double_value);
    let k_string_value = "fifty";
    writer.append_string(k_string_value);
    let k_empty_string_value = "";
    writer.append_string(k_empty_string_value);
    let k_object_path_value = ObjectPath::new("/ObjectPath");
    writer.append_object_path(&k_object_path_value);
    let k_signature_value = "a{sv}";
    writer.append_signature(k_signature_value);

    let mut reader = MessageReader::new(Some(&**response));
    // Pop a byte.
    assert_eq!(pop_next(&mut reader), Value::Int(i32::from(k_byte_value)));
    // Pop a bool.
    assert_eq!(pop_next(&mut reader), Value::Bool(k_bool_value));
    // Pop an int16_t.
    assert_eq!(pop_next(&mut reader), Value::Int(i32::from(k_int16_value)));
    // Pop a uint16_t.
    assert_eq!(pop_next(&mut reader), Value::Int(i32::from(k_uint16_value)));
    // Pop an int32_t.
    assert_eq!(pop_next(&mut reader), Value::Int(k_int32_value));
    // Pop a uint32_t.
    assert_eq!(
        pop_next(&mut reader),
        Value::Double(f64::from(k_uint32_value))
    );
    // Pop an int64_t.
    assert_eq!(pop_next(&mut reader), Value::Double(k_int64_value as f64));
    // Pop a uint64_t.
    assert_eq!(pop_next(&mut reader), Value::Double(k_uint64_value as f64));
    // Pop a double.
    assert_eq!(pop_next(&mut reader), Value::Double(k_double_value));
    // Pop a string.
    assert_eq!(pop_next(&mut reader), Value::String(k_string_value.into()));
    // Pop an empty string.
    assert_eq!(
        pop_next(&mut reader),
        Value::String(k_empty_string_value.into())
    );
    // Pop an object path.
    assert_eq!(
        pop_next(&mut reader),
        Value::String(k_object_path_value.value().into())
    );
    // Pop a signature.
    assert_eq!(
        pop_next(&mut reader),
        Value::String(k_signature_value.into())
    );
}

#[test]
fn pop_variant() {
    let mut response = Response::<FakeBus>::create_empty();
    // Append variant values.
    let mut writer = MessageWriter::new(Some(&mut **response));
    let k_bool_value = true;
    writer.append_variant_of_bool(k_bool_value);
    let k_int32_value: i32 = -45;
    writer.append_variant_of_int32(k_int32_value);
    let k_double_value = 4.9;
    writer.append_variant_of_double(k_double_value);
    let k_string_value = "fifty";
    writer.append_variant_of_string(k_string_value);

    let mut reader = MessageReader::new(Some(&**response));
    // Pop a bool.
    assert_eq!(pop_next(&mut reader), Value::Bool(k_bool_value));
    // Pop an int32_t.
    assert_eq!(pop_next(&mut reader), Value::Int(k_int32_value));
    // Pop a double.
    assert_eq!(pop_next(&mut reader), Value::Double(k_double_value));
    // Pop a string.
    assert_eq!(pop_next(&mut reader), Value::String(k_string_value.into()));
}

/// Checks the helper that the C++ code uses for its warning, on the edges of
/// the 64-bit range. It is used only by the tests, see `values_util.rs`.
#[test]
fn is_exactly_representable_by_double_checks_the_round_trip() {
    assert!(is_exactly_representable_by_double(0));
    assert!(is_exactly_representable_by_double(1 << 53));
    assert!(!is_exactly_representable_by_double((1 << 53) + 1));
    assert!(!is_exactly_representable_by_double(i128::from(u64::MAX)));
    assert!(is_exactly_representable_by_double(i128::from(i64::MIN)));
}

// Pop extremely large integers which cannot be precisely represented in
// double.
#[test]
fn pop_extremely_large_integers() {
    let mut response = Response::<FakeBus>::create_empty();
    // Append large integers.
    let mut writer = MessageWriter::new(Some(&mut **response));
    let k_int64_value: i64 = -123_456_789_012_345_689;
    writer.append_int64(k_int64_value);
    let k_uint64_value: u64 = 9_876_543_210_987_654_321;
    writer.append_uint64(k_uint64_value);

    let mut reader = MessageReader::new(Some(&**response));
    // Pop an int64_t.
    let value = pop_next(&mut reader);
    assert_eq!(value, Value::Double(k_int64_value as f64));
    assert!(matches!(value, Value::Double(_)));
    assert_ne!(k_int64_value, value.as_double().unwrap_or_default() as i64);
    // Pop a uint64_t.
    let value = pop_next(&mut reader);
    assert_eq!(value, Value::Double(k_uint64_value as f64));
    assert!(matches!(value, Value::Double(_)));
    assert_ne!(k_uint64_value, value.as_double().unwrap_or_default() as u64);
}

#[test]
fn pop_int_array() {
    let mut response = Response::<FakeBus>::create_empty();
    // Append an int32_t array.
    let mut writer = MessageWriter::new(Some(&mut **response));
    let mut sub_writer = MessageWriter::new(None);
    let data: Vec<i32> = vec![0, 1, 2];
    writer.open_array("i", &mut sub_writer);
    for value in &data {
        sub_writer.append_int32(*value);
    }
    writer.close_container(&mut sub_writer);

    // Create the expected value.
    let expected: List = data.iter().map(|value| Value::Int(*value)).collect();

    // Pop an int32_t array.
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::List(expected));
}

#[test]
fn pop_string_array() {
    let mut response = Response::<FakeBus>::create_empty();
    // Append a string array.
    let mut writer = MessageWriter::new(Some(&mut **response));
    let data: Vec<String> = ["Dreamlifter", "Beluga", "Mriya"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    writer.append_array_of_strings(&data);

    // Create the expected value.
    let expected: List = data.iter().map(|s| Value::String(s.clone())).collect();

    // Pop a string array.
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::List(expected));
}

#[test]
fn pop_struct() {
    let mut response = Response::<FakeBus>::create_empty();
    // Append a struct.
    let mut writer = MessageWriter::new(Some(&mut **response));
    let mut sub_writer = MessageWriter::new(None);
    writer.open_struct(&mut sub_writer);
    let k_bool_value = true;
    sub_writer.append_bool(k_bool_value);
    let k_int32_value: i32 = -123;
    sub_writer.append_int32(k_int32_value);
    let k_double_value = 1.23;
    sub_writer.append_double(k_double_value);
    let k_string_value = "one two three";
    sub_writer.append_string(k_string_value);
    writer.close_container(&mut sub_writer);

    // Create the expected value.
    let expected: List = vec![
        Value::Bool(k_bool_value),
        Value::Int(k_int32_value),
        Value::Double(k_double_value),
        Value::String(k_string_value.into()),
    ];

    // Pop a struct.
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::List(expected));
}

#[test]
fn pop_string_to_variant_dictionary() {
    let mut response = Response::<FakeBus>::create_empty();
    // Append a dictionary.
    let mut writer = MessageWriter::new(Some(&mut **response));
    let mut sub_writer = MessageWriter::new(None);
    let mut entry_writer = MessageWriter::new(None);
    writer.open_array("{sv}", &mut sub_writer);
    sub_writer.open_dict_entry(&mut entry_writer);
    let k_key1 = "one";
    entry_writer.append_string(k_key1);
    let k_bool_value = true;
    entry_writer.append_variant_of_bool(k_bool_value);
    sub_writer.close_container(&mut entry_writer);
    sub_writer.open_dict_entry(&mut entry_writer);
    let k_key2 = "two";
    entry_writer.append_string(k_key2);
    let k_int32_value: i32 = -45;
    entry_writer.append_variant_of_int32(k_int32_value);
    sub_writer.close_container(&mut entry_writer);
    sub_writer.open_dict_entry(&mut entry_writer);
    let k_key3 = "three";
    entry_writer.append_string(k_key3);
    let k_double_value = 4.9;
    entry_writer.append_variant_of_double(k_double_value);
    sub_writer.close_container(&mut entry_writer);
    sub_writer.open_dict_entry(&mut entry_writer);
    let k_key4 = "four";
    entry_writer.append_string(k_key4);
    let k_string_value = "fifty";
    entry_writer.append_variant_of_string(k_string_value);
    sub_writer.close_container(&mut entry_writer);
    writer.close_container(&mut sub_writer);

    // Create the expected value.
    let mut dictionary_value = Dict::new();
    dictionary_value.insert(k_key1.into(), Value::Bool(k_bool_value));
    dictionary_value.insert(k_key2.into(), Value::Int(k_int32_value));
    dictionary_value.insert(k_key3.into(), Value::Double(k_double_value));
    dictionary_value.insert(k_key4.into(), Value::String(k_string_value.into()));

    // Pop a dictionary.
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::Dict(dictionary_value));
}

#[test]
fn pop_dictionary_with_dotted_string_key() {
    let mut response = Response::<FakeBus>::create_empty();
    // Append a dictionary.
    let mut writer = MessageWriter::new(Some(&mut **response));
    let mut sub_writer = MessageWriter::new(None);
    let mut entry_writer = MessageWriter::new(None);
    writer.open_array("{sv}", &mut sub_writer);
    sub_writer.open_dict_entry(&mut entry_writer);
    let k_key1 = "www.example.com"; // String including dots.
    entry_writer.append_string(k_key1);
    let k_bool_value = true;
    entry_writer.append_variant_of_bool(k_bool_value);
    sub_writer.close_container(&mut entry_writer);
    sub_writer.open_dict_entry(&mut entry_writer);
    let k_key2 = ".example"; // String starting with a dot.
    entry_writer.append_string(k_key2);
    let k_int32_value: i32 = -45;
    entry_writer.append_variant_of_int32(k_int32_value);
    sub_writer.close_container(&mut entry_writer);
    sub_writer.open_dict_entry(&mut entry_writer);
    let k_key3 = "example."; // String ending with a dot.
    entry_writer.append_string(k_key3);
    let k_double_value = 4.9;
    entry_writer.append_variant_of_double(k_double_value);
    sub_writer.close_container(&mut entry_writer);
    writer.close_container(&mut sub_writer);

    // Create the expected value.
    let mut dictionary_value = Dict::new();
    dictionary_value.insert(k_key1.into(), Value::Bool(k_bool_value));
    dictionary_value.insert(k_key2.into(), Value::Int(k_int32_value));
    dictionary_value.insert(k_key3.into(), Value::Double(k_double_value));

    // Pop a dictionary.
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::Dict(dictionary_value));
}

#[test]
fn pop_double_to_int_dictionary() {
    // Create test data.
    let values: [i32; 9] = [0, 1, 1, 2, 3, 5, 8, 13, 21];
    let keys: Vec<f64> = values.iter().map(|v| f64::from(*v).sqrt()).collect();

    // Append a dictionary.
    let mut response = Response::<FakeBus>::create_empty();
    let mut writer = MessageWriter::new(Some(&mut **response));
    let mut sub_writer = MessageWriter::new(None);
    writer.open_array("{di}", &mut sub_writer);
    for (key, value) in keys.iter().zip(values.iter()) {
        let mut entry_writer = MessageWriter::new(None);
        sub_writer.open_dict_entry(&mut entry_writer);
        entry_writer.append_double(*key);
        entry_writer.append_int32(*value);
        sub_writer.close_container(&mut entry_writer);
    }
    writer.close_container(&mut sub_writer);

    // Create the expected value. The keys are the `WriteJson` texts of the
    // roots, and the second 1.0 replaces the first entry.
    let expected_keys = [
        "0.0",
        "1.0",
        "1.0",
        "1.4142135623730951",
        "1.7320508075688772",
        "2.23606797749979",
        "2.8284271247461903",
        "3.605551275463989",
        "4.58257569495584",
    ];
    let mut dictionary_value = Dict::new();
    for (key, value) in expected_keys.iter().zip(values.iter()) {
        dictionary_value.insert((*key).into(), Value::Int(*value));
    }

    // Pop a dictionary.
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::Dict(dictionary_value));
}

/// Not a C++ test: `base::Value` stores 0.0 for a number that is not finite.
#[test]
fn pop_non_finite_double_gives_zero() {
    let mut response = Response::<FakeBus>::create_empty();
    let mut writer = MessageWriter::new(Some(&mut **response));
    writer.append_double(f64::NAN);
    writer.append_double(f64::NEG_INFINITY);
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::Double(0.0));
    assert_eq!(pop_next(&mut reader), Value::Double(0.0));
}

/// The key text of a double, which the C++ code gets from `WriteJson`.
#[test]
fn double_key_text_follows_write_json() {
    use crate::values_util::double_key_text;
    assert_eq!(double_key_text(0.0), "0.0");
    assert_eq!(double_key_text(-0.0), "-0.0");
    assert_eq!(double_key_text(1.0), "1.0");
    assert_eq!(double_key_text(-45.0), "-45.0");
    assert_eq!(double_key_text(4.9), "4.9");
    assert_eq!(double_key_text(0.001), "0.001");
    assert_eq!(double_key_text(0.000001), "0.000001");
    assert_eq!(double_key_text(1e-7), "1e-7");
    assert_eq!(double_key_text(1e11), "100000000000.0");
    assert_eq!(double_key_text(1e12), "1e+12");
    assert_eq!(double_key_text(1.5e300), "1.5e+300");
    assert_eq!(double_key_text(-2.5e-10), "-2.5e-10");
    assert_eq!(double_key_text(f64::NAN), "0.0");
    assert_eq!(double_key_text(f64::INFINITY), "0.0");
    assert_eq!(double_key_text(f64::NEG_INFINITY), "0.0");
}

#[test]
fn append_basic_types() {
    let k_bool_value = Value::Bool(false);
    let k_integer_value = Value::Int(42);
    let k_double_value = Value::Double(4.2);
    let k_string_value = Value::String("string".into());

    let mut response = Response::<FakeBus>::create_empty();
    let mut writer = MessageWriter::new(Some(&mut **response));
    append_basic_type_value_data(&mut writer, &k_bool_value);
    append_basic_type_value_data(&mut writer, &k_integer_value);
    append_basic_type_value_data(&mut writer, &k_double_value);
    append_basic_type_value_data(&mut writer, &k_string_value);

    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), k_bool_value);
    assert_eq!(pop_next(&mut reader), k_integer_value);
    assert_eq!(pop_next(&mut reader), k_double_value);
    assert_eq!(pop_next(&mut reader), k_string_value);
}

#[test]
fn append_basic_types_as_variant() {
    let k_bool_value = Value::Bool(false);
    let k_integer_value = Value::Int(42);
    let k_double_value = Value::Double(4.2);
    let k_string_value = Value::String("string".into());

    let mut response = Response::<FakeBus>::create_empty();
    let mut writer = MessageWriter::new(Some(&mut **response));
    append_basic_type_value_data_as_variant(&mut writer, &k_bool_value);
    append_basic_type_value_data_as_variant(&mut writer, &k_integer_value);
    append_basic_type_value_data_as_variant(&mut writer, &k_double_value);
    append_basic_type_value_data_as_variant(&mut writer, &k_string_value);

    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), k_bool_value);
    assert_eq!(pop_next(&mut reader), k_integer_value);
    assert_eq!(pop_next(&mut reader), k_double_value);
    assert_eq!(pop_next(&mut reader), k_string_value);
}

#[test]
fn append_value_data_basic_types() {
    let k_bool_value = Value::Bool(false);
    let k_integer_value = Value::Int(42);
    let k_double_value = Value::Double(4.2);
    let k_string_value = Value::String("string".into());

    let mut response = Response::<FakeBus>::create_empty();
    let mut writer = MessageWriter::new(Some(&mut **response));
    append_value_data(&mut writer, &k_bool_value);
    append_value_data(&mut writer, &k_integer_value);
    append_value_data(&mut writer, &k_double_value);
    append_value_data(&mut writer, &k_string_value);

    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), k_bool_value);
    assert_eq!(pop_next(&mut reader), k_integer_value);
    assert_eq!(pop_next(&mut reader), k_double_value);
    assert_eq!(pop_next(&mut reader), k_string_value);
}

#[test]
fn append_value_data_as_variant_basic_types() {
    let k_bool_value = Value::Bool(false);
    let k_integer_value = Value::Int(42);
    let k_double_value = Value::Double(4.2);
    let k_string_value = Value::String("string".into());

    let mut response = Response::<FakeBus>::create_empty();
    let mut writer = MessageWriter::new(Some(&mut **response));
    append_value_data_as_variant(&mut writer, &k_bool_value);
    append_value_data_as_variant(&mut writer, &k_integer_value);
    append_value_data_as_variant(&mut writer, &k_double_value);
    append_value_data_as_variant(&mut writer, &k_string_value);

    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), k_bool_value);
    assert_eq!(pop_next(&mut reader), k_integer_value);
    assert_eq!(pop_next(&mut reader), k_double_value);
    assert_eq!(pop_next(&mut reader), k_string_value);
}

/// The dictionary of the two `AppendDictionary` tests.
fn test_dictionary() -> Dict {
    let mut dictionary_value = Dict::new();
    dictionary_value.insert("one".into(), Value::Bool(true));
    dictionary_value.insert("two".into(), Value::Double(4.9));

    let mut test_dictionary = Dict::new();
    test_dictionary.insert("one".into(), Value::Bool(true));
    test_dictionary.insert("two".into(), Value::Int(-45));
    test_dictionary.insert("three".into(), Value::Double(4.9));
    test_dictionary.insert("four".into(), Value::String("fifty".into()));
    test_dictionary.insert(
        "five".into(),
        Value::List(vec![Value::Bool(true), Value::Int(-45)]),
    );
    test_dictionary.insert("six".into(), Value::Dict(dictionary_value));
    test_dictionary
}

#[test]
fn append_dictionary() {
    let test_dictionary = test_dictionary();
    let int_value = Value::Int(-45);

    let mut response = Response::<FakeBus>::create_empty();
    let mut writer = MessageWriter::new(Some(&mut **response));
    append_value_data(&mut writer, &Value::Dict(test_dictionary.clone()));
    append_value_data(&mut writer, &int_value);

    // Read the data.
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::Dict(test_dictionary));
    assert_eq!(pop_next(&mut reader), int_value);
}

#[test]
fn append_dictionary_as_variant() {
    let test_dictionary = test_dictionary();
    let int_value = Value::Int(-45);

    let mut response = Response::<FakeBus>::create_empty();
    let mut writer = MessageWriter::new(Some(&mut **response));
    append_value_data_as_variant(&mut writer, &Value::Dict(test_dictionary.clone()));
    append_value_data(&mut writer, &int_value);

    // Read the data.
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::Dict(test_dictionary));
    assert_eq!(pop_next(&mut reader), int_value);
}

/// The list of the two `AppendList` tests.
fn test_list() -> List {
    let list_value = vec![Value::Bool(true), Value::Int(-45)];
    let mut dictionary_value = Dict::new();
    dictionary_value.insert("one".into(), Value::Bool(true));
    dictionary_value.insert("two".into(), Value::Double(4.9));
    vec![
        Value::Bool(true),
        Value::Int(-45),
        Value::Double(4.9),
        Value::String("fifty".into()),
        Value::List(list_value),
        Value::Dict(dictionary_value),
    ]
}

#[test]
fn append_list() {
    let test_list = test_list();
    let int_value = Value::Int(-45);

    let mut response = Response::<FakeBus>::create_empty();
    let mut writer = MessageWriter::new(Some(&mut **response));
    append_value_data(&mut writer, &Value::List(test_list.clone()));
    append_value_data(&mut writer, &int_value);

    // Read the data.
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::List(test_list));
    assert_eq!(pop_next(&mut reader), int_value);
}

#[test]
fn append_list_as_variant() {
    let test_list = test_list();
    let int_value = Value::Int(-45);

    let mut response = Response::<FakeBus>::create_empty();
    let mut writer = MessageWriter::new(Some(&mut **response));
    append_value_data_as_variant(&mut writer, &Value::List(test_list.clone()));
    append_value_data(&mut writer, &int_value);

    // Read the data.
    let mut reader = MessageReader::new(Some(&**response));
    assert_eq!(pop_next(&mut reader), Value::List(test_list));
    assert_eq!(pop_next(&mut reader), int_value);
}
