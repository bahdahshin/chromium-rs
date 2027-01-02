// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the round-trip tests of `components/dbus/utils/variant_unittest.cc`.
//!
//! A variant is written into a message and read back from it, with the
//! in-memory libdbus of [`crate::variant_round_trip_libdbus`].

use std::collections::BTreeMap;

use dbus_s1::message::{MessageReader, MessageWriter, Response};

use crate::types::Signature;
use crate::variant::Variant;
use crate::variant_round_trip_libdbus::FakeLib;

/// Writes `value` into an empty response, as `WriteValue` into a
/// `dbus::Response` does.
fn write_to_response(value: &Variant) -> Box<Response<FakeLib>> {
    let mut response = Response::<FakeLib>::create_empty();
    {
        let mut writer = MessageWriter::new(Some(&mut **response));
        value.write(&mut writer);
    }
    response
}

/// Reads a variant from the start of `response`, or panics with `message`.
fn read_variant_or_panic(response: &Response<FakeLib>, message: &str) -> Variant {
    match read_from_response(response) {
        Some(variant) => variant,
        None => panic!("{message}"),
    }
}

/// Reads a variant from the start of `response`.
fn read_from_response(response: &Response<FakeLib>) -> Option<Variant> {
    let mut reader = MessageReader::new(Some(response));
    let mut variant = Variant::new();
    variant.read(&mut reader).then_some(variant)
}

#[test]
fn variant_round_trip_string() {
    const INNER_STRING: &str = "hello variant";
    let original_variant = Variant::wrap(INNER_STRING.to_string());
    assert_eq!(original_variant.signature(), "s");
    let response = write_to_response(&original_variant);

    // Test correct type retrieval and signature on read.
    let mut variant_read_back = read_variant_or_panic(&response, "Failed to read variant");
    assert_eq!(variant_read_back.signature(), "s");
    assert_eq!(
        variant_read_back.take::<String>(),
        Some(INNER_STRING.to_string())
    );
    assert!(
        variant_read_back.signature().is_empty(),
        "Emptied after Take"
    );

    // Test type mismatch clears signature.
    let mut variant_for_mismatch =
        read_variant_or_panic(&response, "Failed to read variant for mismatch test");
    assert_eq!(variant_for_mismatch.signature(), "s");
    assert_eq!(variant_for_mismatch.take::<i32>(), None);
    assert!(variant_for_mismatch.signature().is_empty());
}

#[test]
fn variant_round_trip_int32() {
    const INNER_INT: i32 = 42;
    let original_variant = Variant::wrap(INNER_INT);
    assert_eq!(original_variant.signature(), "i");
    let response = write_to_response(&original_variant);

    let mut variant_read_back = read_variant_or_panic(&response, "Failed to read variant");
    assert_eq!(variant_read_back.signature(), "i");
    assert_eq!(variant_read_back.take::<i32>(), Some(INNER_INT));
    assert!(variant_read_back.signature().is_empty());
}

#[test]
fn variant_round_trip_test_struct2() {
    type TestTuple = (i32, String, Vec<f64>);
    let expected_data: TestTuple = (101, "complex".to_string(), vec![1.5, 2.5, 3.5]);
    let original_variant = Variant::wrap(expected_data.clone());
    assert_eq!(original_variant.signature(), "(isad)");
    let response = write_to_response(&original_variant);

    let mut variant_read_back = read_variant_or_panic(&response, "Failed to read variant");
    assert_eq!(variant_read_back.signature(), "(isad)");
    let data_read = variant_read_back.take::<TestTuple>();
    assert!(variant_read_back.signature().is_empty());
    assert_eq!(data_read, Some(expected_data));
}

#[test]
fn variant_round_trip_map() {
    let inner_map: BTreeMap<String, i32> = [("one", 1), ("two", 2), ("three", 3)]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
    let original_variant = Variant::wrap(inner_map.clone());
    assert_eq!(original_variant.signature(), "a{si}");
    let response = write_to_response(&original_variant);

    let mut variant_read_back = read_variant_or_panic(&response, "Failed to read variant");
    assert_eq!(variant_read_back.signature(), "a{si}");
    let map_read = variant_read_back.take::<BTreeMap<String, i32>>();
    assert!(variant_read_back.signature().is_empty());
    assert_eq!(map_read, Some(inner_map));
}

#[test]
fn variant_round_trip_vector_of_tuples() {
    type TestSimpleTuple = (i32, String);
    let inner_vec: Vec<TestSimpleTuple> = vec![(1, "a".to_string()), (2, "b".to_string())];
    let original_variant = Variant::wrap(inner_vec.clone());
    assert_eq!(original_variant.signature(), "a(is)");
    let response = write_to_response(&original_variant);

    let mut variant_read_back = read_variant_or_panic(&response, "Failed to read variant");
    assert_eq!(variant_read_back.signature(), "a(is)");
    let vec_read = variant_read_back.take::<Vec<TestSimpleTuple>>();
    assert!(variant_read_back.signature().is_empty());
    assert_eq!(vec_read, Some(inner_vec));
}

#[test]
fn variant_round_trip_array_of_ints() {
    let inner_array: Vec<i32> = vec![1, 2, 3, 4];
    let original_variant = Variant::wrap(inner_array.clone());
    assert_eq!(original_variant.signature(), "ai");
    let response = write_to_response(&original_variant);

    let mut variant_read_back = read_variant_or_panic(&response, "Failed to read variant");
    assert_eq!(variant_read_back.signature(), "ai");
    let vec_read = variant_read_back.take::<Vec<i32>>();
    assert!(variant_read_back.signature().is_empty());
    assert_eq!(vec_read, Some(inner_array));
}

#[test]
fn variant_of_variant_holding_int() {
    let original_outer_variant = Variant::wrap(Variant::wrap(12345_i32));
    assert_eq!(original_outer_variant.signature(), "v");
    let response = write_to_response(&original_outer_variant);

    let mut reader = MessageReader::new(Some(&*response));
    let mut outer_variant_read_back = Variant::new();
    assert!(
        outer_variant_read_back.read(&mut reader),
        "Failed to read outer variant"
    );
    assert_eq!(outer_variant_read_back.signature(), "v");
    assert!(!reader.has_more_data());

    let mut inner_variant = match outer_variant_read_back.take::<Variant>() {
        Some(inner) => inner,
        None => panic!("Outer variant did not contain an inner variant."),
    };
    assert!(outer_variant_read_back.signature().is_empty());
    assert_eq!(inner_variant.signature(), "i");

    // Test successful take from the inner variant.
    assert_eq!(
        inner_variant.take::<i32>(),
        Some(12345),
        "Inner variant did not contain an i32."
    );
    assert!(inner_variant.signature().is_empty());
}

#[test]
fn variant_get_type_safety() {
    const INNER_INT: i32 = 99;
    let original_variant = Variant::wrap(INNER_INT);
    let response = write_to_response(&original_variant);

    // Read the variant and try to take the wrong type.
    let mut variant1 = read_variant_or_panic(&response, "Failed to read variant");
    assert_eq!(variant1.take::<String>(), None);

    // Read it again to take the correct type.
    let mut variant = read_variant_or_panic(&response, "Failed to read variant");
    assert_eq!(variant.signature(), "i");
    assert_eq!(variant.take::<i32>(), Some(INNER_INT));
}

#[test]
fn variant_is_empty_after_successful_take() {
    let mut variant = Variant::wrap("some string".to_string());
    let value = variant.take::<String>();
    assert!(value.is_some());
    assert!(variant.signature().is_empty());
}

#[test]
fn variant_is_empty_after_failed_take() {
    let mut variant = Variant::wrap("another string".to_string());
    assert_eq!(variant.signature(), "s");
    assert_eq!(variant.take::<i32>(), None);
    assert!(variant.signature().is_empty());
}

#[test]
fn variant_round_trip_signature() {
    let inner_signature = Signature::new("a{sv}");
    let original_variant = Variant::wrap(inner_signature.clone());
    assert_eq!(original_variant.signature(), "g");
    let response = write_to_response(&original_variant);

    let mut variant_read_back = read_variant_or_panic(&response, "Failed to read variant");
    assert_eq!(variant_read_back.signature(), "g");
    assert_eq!(variant_read_back.take::<Signature>(), Some(inner_signature));
    assert!(variant_read_back.signature().is_empty());
}
