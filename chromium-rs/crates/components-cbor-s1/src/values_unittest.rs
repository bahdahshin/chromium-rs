// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cbor/values_unittest.cc`.

use crate::values::{MapValue, Type, Value};

const BYTES: [u8; 6] = [0xF, 0x0, 0x0, 0xB, 0xA, 0x2];

fn map_with(key: &str, value: Value) -> MapValue {
    let mut map = MapValue::new();
    map.insert(Value::from(key), value);
    map
}

#[test]
fn construct_unsigned() {
    let value = Value::from(37);
    assert_eq!(value.r#type(), Type::Unsigned);
    assert_eq!(value.get_integer(), 37);
}

#[test]
fn construct_negative() {
    let value = Value::from(-1);
    assert_eq!(value.r#type(), Type::Negative);
    assert_eq!(value.get_integer(), -1);
}

// `const char*` in C++. A string literal in Rust.
#[test]
fn construct_string_from_const_char_ptr() {
    let value = Value::from("foobar");
    assert_eq!(value.r#type(), Type::String);
    assert_eq!(value.get_string(), "foobar");
}

// `const std::string&` in C++ copies the string, and the source is kept. Rust
// has no `From<&String>`, so the copy is made by `clone`.
#[test]
fn construct_string_from_std_string_const_ref() {
    let str = String::from("foobar");
    let value = Value::from(str.clone());
    assert_eq!(value.r#type(), Type::String);
    assert_eq!(value.get_string(), "foobar");
    assert_eq!(str, "foobar");
}

// `std::string&&` in C++ moves the string. Rust's `String` is moved.
#[test]
fn construct_string_from_std_string_ref_ref() {
    let value = Value::from(String::from("foobar"));
    assert_eq!(value.r#type(), Type::String);
    assert_eq!(value.get_string(), "foobar");
}

#[test]
fn construct_bytestring() {
    let value = Value::from(BYTES.to_vec());
    assert_eq!(value.r#type(), Type::ByteString);
    assert_eq!(value.get_bytestring(), &BYTES);
}

#[test]
fn construct_bytestring_from_string() {
    let value = Value::from(&b"hello"[..]);
    assert_eq!(value.r#type(), Type::ByteString);
    assert_eq!(value.get_bytestring(), b"hello");
    assert_eq!(value.get_bytestring_as_string(), b"hello");
}

#[test]
fn construct_array() {
    let array = vec![Value::from("foo")];
    {
        let value = Value::from(array.clone());
        assert_eq!(value.r#type(), Type::Array);
        assert_eq!(value.get_array().len(), 1);
        assert_eq!(value.get_array()[0].r#type(), Type::String);
        assert_eq!(value.get_array()[0].get_string(), "foo");
    }

    let array = vec![Value::from("bar")];
    let value = Value::from(array);
    assert_eq!(value.r#type(), Type::Array);
    assert_eq!(value.get_array().len(), 1);
    assert_eq!(value.get_array()[0].r#type(), Type::String);
    assert_eq!(value.get_array()[0].get_string(), "bar");
}

#[test]
fn construct_map() {
    let key_foo = Value::from("foo");
    let map = map_with("foo", Value::from("bar"));
    {
        let value = Value::from(map.clone());
        assert_eq!(value.r#type(), Type::Map);
        assert!(value.get_map().contains_key(&key_foo));
        let entry = value.get_map().get(&key_foo).expect("entry");
        assert_eq!(entry.r#type(), Type::String);
        assert_eq!(entry.get_string(), "bar");
    }

    let mut map = MapValue::new();
    map.insert(Value::from("foo"), Value::from("baz"));
    let value = Value::from(map);
    assert_eq!(value.r#type(), Type::Map);
    assert_eq!(value.get_map().len(), 1);
    let entry = value.get_map().get(&key_foo).expect("entry");
    assert_eq!(entry.get_string(), "baz");
}

#[test]
fn construct_simple_value() {
    let null_value = Value::Null;
    assert_eq!(null_value.r#type(), Type::SimpleValue);
    assert!(null_value.is_null());

    let undefined_value = Value::Undefined;
    assert_eq!(undefined_value.r#type(), Type::SimpleValue);
    assert!(undefined_value.is_undefined());
}

#[test]
fn construct_simple_boolean_value() {
    let true_value = Value::from(true);
    assert_eq!(true_value.r#type(), Type::SimpleValue);
    assert!(true_value.get_bool());

    let false_value = Value::from(false);
    assert_eq!(false_value.r#type(), Type::SimpleValue);
    assert!(!false_value.get_bool());
}

// C++ copies with `Clone()`, and assigns over an undefined value. Rust's
// `Clone` is the same deep copy.
#[test]
fn copy_unsigned() {
    let value = Value::from(74);
    let copied_value = value.clone();
    assert_eq!(value.r#type(), copied_value.r#type());
    assert_eq!(value.get_integer(), copied_value.get_integer());

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = value.clone();
    assert_eq!(value.r#type(), blank.r#type());
    assert_eq!(value.get_integer(), blank.get_integer());
}

#[test]
fn copy_negative_int() {
    let value = Value::from(-74);
    let copied_value = value.clone();
    assert_eq!(value.r#type(), copied_value.r#type());
    assert_eq!(value.get_integer(), copied_value.get_integer());

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = value.clone();
    assert_eq!(value.r#type(), blank.r#type());
    assert_eq!(value.get_integer(), blank.get_integer());
}

#[test]
fn copy_string() {
    let value = Value::from("foobar");
    let copied_value = value.clone();
    assert_eq!(value.r#type(), copied_value.r#type());
    assert_eq!(value.get_string(), copied_value.get_string());

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = value.clone();
    assert_eq!(value.r#type(), blank.r#type());
    assert_eq!(value.get_string(), blank.get_string());
}

#[test]
fn copy_bytestring() {
    let value = Value::from(BYTES.to_vec());
    let copied_value = value.clone();
    assert_eq!(value.r#type(), copied_value.r#type());
    assert_eq!(value.get_bytestring(), copied_value.get_bytestring());

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = value.clone();
    assert_eq!(value.r#type(), blank.r#type());
    assert_eq!(value.get_bytestring(), blank.get_bytestring());
}

#[test]
fn copy_array() {
    let value = Value::from(vec![Value::from(123)]);
    let copied_value = value.clone();
    assert_eq!(copied_value.get_array().len(), 1);
    assert!(copied_value.get_array()[0].is_unsigned());
    assert_eq!(
        value.get_array()[0].get_integer(),
        copied_value.get_array()[0].get_integer()
    );

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = value.clone();
    assert_eq!(blank.get_array().len(), 1);
}

#[test]
fn copy_map() {
    let key_a = Value::from("a");
    let value = Value::from(map_with("a", Value::from(123)));

    let copied_value = value.clone();
    assert_eq!(copied_value.get_map().len(), 1);
    assert!(value.get_map().contains_key(&key_a));
    assert!(copied_value.get_map().contains_key(&key_a));
    let copied_entry = copied_value.get_map().get(&key_a).expect("entry");
    assert!(copied_entry.is_unsigned());
    assert_eq!(
        value.get_map().get(&key_a).expect("entry").get_integer(),
        copied_entry.get_integer()
    );

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = value.clone();
    assert_eq!(blank.get_map().len(), 1);
    let blank_entry = blank.get_map().get(&key_a).expect("entry");
    assert!(blank_entry.is_unsigned());
    assert_eq!(
        value.get_map().get(&key_a).expect("entry").get_integer(),
        blank_entry.get_integer()
    );
}

#[test]
fn copy_simple_value() {
    let value = Value::from(true);
    let copied_value = value.clone();
    assert_eq!(value.r#type(), copied_value.r#type());
    assert_eq!(value, copied_value);

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = value.clone();
    assert_eq!(value.r#type(), blank.r#type());
    assert_eq!(value, blank);
}

// C++ moves a value and assigns over a blank one. Rust moves are the same,
// and the moved-from value is not usable, so these tests use the moved value.
#[test]
fn move_unsigned() {
    let value = Value::from(74);
    let moved_value = value;
    assert_eq!(moved_value.r#type(), Type::Unsigned);
    assert_eq!(moved_value.get_integer(), 74);

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = Value::from(654);
    assert_eq!(blank.r#type(), Type::Unsigned);
    assert_eq!(blank.get_integer(), 654);
}

#[test]
fn move_negative_integer() {
    let value = Value::from(-74);
    let moved_value = value;
    assert_eq!(moved_value.r#type(), Type::Negative);
    assert_eq!(moved_value.get_integer(), -74);

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = Value::from(-654);
    assert_eq!(blank.r#type(), Type::Negative);
    assert_eq!(blank.get_integer(), -654);
}

#[test]
fn move_string() {
    let value = Value::from("foobar");
    let moved_value = value;
    assert_eq!(moved_value.r#type(), Type::String);
    assert_eq!(moved_value.get_string(), "foobar");

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = Value::from("foobar");
    assert_eq!(blank.r#type(), Type::String);
    assert_eq!(blank.get_string(), "foobar");
}

#[test]
fn move_bytestring() {
    let bytes = BYTES.to_vec();
    let value = Value::from(bytes.clone());
    let moved_value = value;
    assert_eq!(moved_value.r#type(), Type::ByteString);
    assert_eq!(moved_value.get_bytestring(), bytes.as_slice());

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = Value::from(bytes.as_slice());
    assert_eq!(blank.r#type(), Type::ByteString);
    assert_eq!(blank.get_bytestring(), bytes.as_slice());
}

#[test]
fn move_construct_map() {
    let map = map_with("a", Value::from(123));
    let value = Value::from(map);
    let moved_value = value;
    assert_eq!(moved_value.r#type(), Type::Map);
    let key_a = Value::from("a");
    assert!(moved_value.get_map().contains_key(&key_a));
    let entry = moved_value.get_map().get(&key_a).expect("entry");
    assert!(entry.is_unsigned());
    assert_eq!(entry.get_integer(), 123);
}

#[test]
fn move_assign_map() {
    let map = map_with("a", Value::from(123));
    let key_a = Value::from("a");

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = Value::from(map);
    assert!(blank.is_map());
    assert!(blank.get_map().contains_key(&key_a));
    let entry = blank.get_map().get(&key_a).expect("entry");
    assert!(entry.is_unsigned());
    assert_eq!(entry.get_integer(), 123);
}

#[test]
fn move_array() {
    let array = vec![Value::from(123)];
    let value = Value::from(array.clone());
    let moved_value = value;
    assert_eq!(moved_value.r#type(), Type::Array);
    assert_eq!(
        moved_value.get_array().last().expect("item").get_integer(),
        123
    );

    let mut blank = Value::Undefined;
    let _ = blank.r#type();
    blank = Value::from(array);
    assert_eq!(blank.r#type(), Type::Array);
    assert_eq!(blank.get_array().last().expect("item").get_integer(), 123);
}

#[test]
fn move_simple_value() {
    let value = Value::Undefined;
    let moved_value = value;
    assert_eq!(moved_value.r#type(), Type::SimpleValue);
    assert!(moved_value.is_undefined());

    let mut blank = Value::from(0);
    let _ = blank.r#type();
    blank = Value::Undefined;
    assert_eq!(blank.r#type(), Type::SimpleValue);
    assert!(blank.is_undefined());
}

#[test]
fn map_key_ordering_with_invalid_utf8() {
    let mut map = MapValue::new();
    assert!(map.insert(Value::from("\u{e9}"), Value::from(7)));
    assert!(map.insert(
        Value::invalid_utf8_string_value_for_testing_bytes(&[0x80, 0x80]),
        Value::from(6)
    ));
    assert!(map.insert(Value::from("bb"), Value::from(5)));
    assert!(map.insert(
        Value::invalid_utf8_string_value_for_testing_bytes(&[0xff]),
        Value::from(4)
    ));
    assert!(map.insert(Value::from("a"), Value::from(3)));
    assert!(map.insert(Value::ByteString(vec![0xff, 0xff]), Value::from(2)));
    assert!(map.insert(Value::from(1), Value::from(1)));

    let values_in_order: Vec<i64> = map.iter().map(|(_, v)| v.get_integer()).collect();
    // Expected order:
    // 1. Unsigned int 1 (major type 0) -> value 1
    // 2. Byte string "\xff\xff" (major type 2) -> value 2
    // 3. String "a" (major type 3, len 1, byte 0x61) -> value 3
    // 4. Invalid UTF-8 "\xff" (major type 3, len 1, byte 0xff) -> value 4
    // 5. String "bb" (major type 3, len 2, 0x62 0x62) -> value 5
    // 6. Invalid UTF-8 "\x80\x80" (major type 3, len 2, 0x80 0x80) -> value 6
    // 7. String "é" (major type 3, len 2, 0xc3 0xa9) -> value 7
    assert_eq!(values_in_order, vec![1, 2, 3, 4, 5, 6, 7]);
}
