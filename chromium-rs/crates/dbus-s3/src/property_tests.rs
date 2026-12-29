// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the `PropertyTestStatic` tests of `dbus/property_unittest.cc`.
//! These need no D-Bus connection: each test writes a message and reads it
//! back through a [`Property`]. The `PropertyTest` fixture needs a daemon and
//! is not ported.

use std::collections::BTreeMap;

use dbus_s1::message::{MessageReader, MessageWriter, Response};

use crate::property::{Property, PropertyBase};
use crate::test_support::FakeBus;

/// A property of type `V`, on the in-memory bus.
type Prop<V> = std::rc::Rc<Property<V, FakeBus>>;

type Writer = MessageWriter<FakeBus>;
type Reader = MessageReader<FakeBus>;

/// Returns a response with nothing in it, as `Response::CreateEmpty()`.
fn empty_response() -> Box<Response<FakeBus>> {
    Response::<FakeBus>::create_empty()
}

/// Returns a writer for the arguments of `message`.
fn writer_for(message: &mut Box<Response<FakeBus>>) -> Writer {
    MessageWriter::new(Some(&mut **message))
}

/// Returns a reader for the arguments of `message`.
fn reader_for(message: &Response<FakeBus>) -> Reader {
    MessageReader::new(Some(message))
}

/// Returns a writer that is not attached to a message, for a sub-container.
fn detached() -> Writer {
    MessageWriter::new(None)
}

#[test]
#[allow(clippy::expect_used)]
fn read_write_string_map() {
    let mut message = empty_response();
    let mut writer = writer_for(&mut message);
    let mut variant_writer = detached();
    let mut variant_array_writer = detached();
    let mut struct_entry_writer = detached();
    writer.open_variant("a{ss}", &mut variant_writer);
    variant_writer.open_array("{ss}", &mut variant_array_writer);
    for (i, item) in ["One", "Two", "Three", "Four"].iter().enumerate() {
        variant_array_writer.open_dict_entry(&mut struct_entry_writer);
        struct_entry_writer.append_string(item);
        struct_entry_writer.append_string(&(i + 1).to_string());
        variant_array_writer.close_container(&mut struct_entry_writer);
    }
    variant_writer.close_container(&mut variant_array_writer);
    writer.close_container(&mut variant_writer);

    let mut reader = reader_for(&message);
    let string_map: Prop<BTreeMap<String, String>> = Property::new();
    assert!(string_map.pop_value_from_reader(&mut reader));
    let value = string_map.value();
    assert_eq!(4, value.len());
    assert_eq!(Some(&"1".to_string()), value.get("One"));
    assert_eq!(Some(&"2".to_string()), value.get("Two"));
    assert_eq!(Some(&"3".to_string()), value.get("Three"));
    assert_eq!(Some(&"4".to_string()), value.get("Four"));
}

#[test]
fn serialize_string_map() {
    let test_map: BTreeMap<String, String> = [("Hi", "There"), ("Map", "Test"), ("Random", "Text")]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    let mut message = empty_response();
    let mut writer = writer_for(&mut message);
    let string_map: Prop<BTreeMap<String, String>> = Property::new();
    string_map.replace_set_value_for_testing(test_map.clone());
    string_map.append_set_value_to_writer(&mut writer);

    let mut reader = reader_for(&message);
    assert!(string_map.pop_value_from_reader(&mut reader));
    assert_eq!(test_map, *string_map.value());
}

/// The `ip_bytes` of the C++ tests: five bytes, the last one a counter.
fn ip_bytes_with(last: u8) -> Vec<u8> {
    vec![0x54, 0x65, 0x73, 0x74, 0x30 + last]
}

#[test]
fn read_write_net_address_array() {
    let mut message = empty_response();
    let mut writer = writer_for(&mut message);
    let mut variant_writer = detached();
    let mut variant_array_writer = detached();
    let mut struct_entry_writer = detached();
    writer.open_variant("a(ayq)", &mut variant_writer);
    variant_writer.open_array("(ayq)", &mut variant_array_writer);
    for i in 0..5u16 {
        variant_array_writer.open_struct(&mut struct_entry_writer);
        struct_entry_writer.append_array_of_bytes(&ip_bytes_with(i as u8));
        struct_entry_writer.append_uint16(i);
        variant_array_writer.close_container(&mut struct_entry_writer);
    }
    variant_writer.close_container(&mut variant_array_writer);
    writer.close_container(&mut variant_writer);

    let mut reader = reader_for(&message);
    let ip_list: Prop<Vec<(Vec<u8>, u16)>> = Property::new();
    assert!(ip_list.pop_value_from_reader(&mut reader));
    let value = ip_list.value();
    assert_eq!(5, value.len());
    for (item_index, (bytes, index)) in value.iter().enumerate() {
        assert_eq!(5, bytes.len());
        assert_eq!(&ip_bytes_with(item_index as u8), bytes);
        assert_eq!(item_index as u16, *index);
    }
}

#[test]
fn serialize_net_address_array() {
    let test_list: Vec<(Vec<u8>, u16)> = (0..5u8).map(|i| (ip_bytes_with(i), 16)).collect();
    let mut message = empty_response();
    let mut writer = writer_for(&mut message);
    let ip_list: Prop<Vec<(Vec<u8>, u16)>> = Property::new();
    ip_list.replace_set_value_for_testing(test_list.clone());
    ip_list.append_set_value_to_writer(&mut writer);

    let mut reader = reader_for(&message);
    assert!(ip_list.pop_value_from_reader(&mut reader));
    assert_eq!(test_list, *ip_list.value());
}

/// The values of the byte-vector map tests, one per key.
fn byte_values() -> [Vec<u8>; 4] {
    [vec![1], vec![1, 2], vec![1, 2, 3], vec![1, 2, 3, 4]]
}

#[test]
fn read_write_string_to_byte_vector_map_variant_wrapped() {
    let keys = ["One", "Two", "Three", "Four"];
    let values = byte_values();
    let mut message = empty_response();
    let mut writer = writer_for(&mut message);
    let mut variant_writer = detached();
    let mut dict_writer = detached();
    writer.open_variant("a{sv}", &mut variant_writer);
    variant_writer.open_array("{sv}", &mut dict_writer);
    for (key, value) in keys.iter().zip(values.iter()) {
        let mut entry_writer = detached();
        dict_writer.open_dict_entry(&mut entry_writer);
        entry_writer.append_string(key);
        let mut value_variant_writer = detached();
        entry_writer.open_variant("ay", &mut value_variant_writer);
        value_variant_writer.append_array_of_bytes(value);
        entry_writer.close_container(&mut value_variant_writer);
        dict_writer.close_container(&mut entry_writer);
    }
    variant_writer.close_container(&mut dict_writer);
    writer.close_container(&mut variant_writer);

    let mut reader = reader_for(&message);
    let test_property: Prop<BTreeMap<String, Vec<u8>>> = Property::new();
    assert!(test_property.pop_value_from_reader(&mut reader));
    let map = test_property.value();
    assert_eq!(keys.len(), map.len());
    for (key, value) in keys.iter().zip(values.iter()) {
        assert_eq!(Some(value), map.get(*key));
    }
}

#[test]
fn read_write_string_to_byte_vector_map() {
    let keys = ["One", "Two", "Three", "Four"];
    let values = byte_values();
    let mut message = empty_response();
    let mut writer = writer_for(&mut message);
    let mut variant_writer = detached();
    let mut dict_writer = detached();
    writer.open_variant("a{say}", &mut variant_writer);
    variant_writer.open_array("{say}", &mut dict_writer);
    for (key, value) in keys.iter().zip(values.iter()) {
        let mut entry_writer = detached();
        dict_writer.open_dict_entry(&mut entry_writer);
        entry_writer.append_string(key);
        entry_writer.append_array_of_bytes(value);
        dict_writer.close_container(&mut entry_writer);
    }
    variant_writer.close_container(&mut dict_writer);
    writer.close_container(&mut variant_writer);

    let mut reader = reader_for(&message);
    let test_property: Prop<BTreeMap<String, Vec<u8>>> = Property::new();
    assert!(test_property.pop_value_from_reader(&mut reader));
    let map = test_property.value();
    assert_eq!(keys.len(), map.len());
    for (key, value) in keys.iter().zip(values.iter()) {
        assert_eq!(Some(value), map.get(*key));
    }
}

#[test]
fn serialize_string_to_byte_vector_map() {
    let test_map: BTreeMap<String, Vec<u8>> = [
        ("Hi", vec![1, 2, 3]),
        ("Map", vec![0xab, 0xcd]),
        ("Random", vec![0x0]),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), value))
    .collect();
    let mut message = empty_response();
    let mut writer = writer_for(&mut message);
    let test_property: Prop<BTreeMap<String, Vec<u8>>> = Property::new();
    test_property.replace_set_value_for_testing(test_map.clone());
    test_property.append_set_value_to_writer(&mut writer);

    let mut reader = reader_for(&message);
    assert!(test_property.pop_value_from_reader(&mut reader));
    assert_eq!(test_map, *test_property.value());
}

/// The keys of the `uint16` map tests.
const UINT16_KEYS: [u16; 4] = [11, 12, 13, 14];

#[test]
fn read_write_uint16_to_byte_vector_map_variant_wrapped() {
    let values = byte_values();
    let mut message = empty_response();
    let mut writer = writer_for(&mut message);
    let mut variant_writer = detached();
    let mut dict_writer = detached();
    writer.open_variant("a{qv}", &mut variant_writer);
    variant_writer.open_array("{qv}", &mut dict_writer);
    for (key, value) in UINT16_KEYS.iter().zip(values.iter()) {
        let mut entry_writer = detached();
        dict_writer.open_dict_entry(&mut entry_writer);
        entry_writer.append_uint16(*key);
        let mut value_variant_writer = detached();
        entry_writer.open_variant("ay", &mut value_variant_writer);
        value_variant_writer.append_array_of_bytes(value);
        entry_writer.close_container(&mut value_variant_writer);
        dict_writer.close_container(&mut entry_writer);
    }
    variant_writer.close_container(&mut dict_writer);
    writer.close_container(&mut variant_writer);

    let mut reader = reader_for(&message);
    let test_property: Prop<BTreeMap<u16, Vec<u8>>> = Property::new();
    assert!(test_property.pop_value_from_reader(&mut reader));
    let map = test_property.value();
    assert_eq!(UINT16_KEYS.len(), map.len());
    for (key, value) in UINT16_KEYS.iter().zip(values.iter()) {
        assert_eq!(Some(value), map.get(key));
    }
}

#[test]
fn read_write_uint16_to_byte_vector_map() {
    let values = byte_values();
    let mut message = empty_response();
    let mut writer = writer_for(&mut message);
    let mut variant_writer = detached();
    let mut dict_writer = detached();
    writer.open_variant("a{qay}", &mut variant_writer);
    variant_writer.open_array("{qay}", &mut dict_writer);
    for (key, value) in UINT16_KEYS.iter().zip(values.iter()) {
        let mut entry_writer = detached();
        dict_writer.open_dict_entry(&mut entry_writer);
        entry_writer.append_uint16(*key);
        entry_writer.append_array_of_bytes(value);
        dict_writer.close_container(&mut entry_writer);
    }
    variant_writer.close_container(&mut dict_writer);
    writer.close_container(&mut variant_writer);

    let mut reader = reader_for(&message);
    let test_property: Prop<BTreeMap<u16, Vec<u8>>> = Property::new();
    assert!(test_property.pop_value_from_reader(&mut reader));
    let map = test_property.value();
    assert_eq!(UINT16_KEYS.len(), map.len());
    for (key, value) in UINT16_KEYS.iter().zip(values.iter()) {
        assert_eq!(Some(value), map.get(key));
    }
}

#[test]
fn serialize_uint16_to_byte_vector_map() {
    let test_map: BTreeMap<u16, Vec<u8>> =
        [(11, vec![1, 2, 3]), (12, vec![0xab, 0xcd]), (13, vec![0x0])]
            .into_iter()
            .collect();
    let mut message = empty_response();
    let mut writer = writer_for(&mut message);
    let test_property: Prop<BTreeMap<u16, Vec<u8>>> = Property::new();
    test_property.replace_set_value_for_testing(test_map.clone());
    test_property.append_set_value_to_writer(&mut writer);

    let mut reader = reader_for(&message);
    assert!(test_property.pop_value_from_reader(&mut reader));
    assert_eq!(test_map, *test_property.value());
}
