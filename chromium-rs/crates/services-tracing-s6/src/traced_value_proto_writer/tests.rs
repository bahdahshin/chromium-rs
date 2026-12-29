// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/perfetto/traced_value_proto_writer_unittest.cc`.
//!
//! The C++ tests parse the bytes with the generated protobuf classes. These
//! tests decode the same bytes with the field numbers in [`FIELDS`]. The
//! field numbers are fake, since the generated header is not in the tree.

use super::{
    create_nested_value_proto_writer, register_traced_value_proto_writer, NestedValueFields,
    ProtoAppender, TracedValueWriter, WriterFactory,
};

const FIELDS: NestedValueFields = NestedValueFields {
    nested_value: 30,
    nested_type: 1,
    dict_keys: 2,
    dict_values: 3,
    array_values: 4,
    int_value: 5,
    double_value: 6,
    bool_value: 7,
    string_value: 8,
    dict_type: 1,
    array_type: 2,
};

/// A `NestedValue` read back from the bytes of the writer.
#[derive(Debug, Default)]
struct Decoded {
    nested_type: Option<u64>,
    dict_keys: Vec<String>,
    dict_values: Vec<Decoded>,
    array_values: Vec<Decoded>,
    int_value: Option<i64>,
    double_value: Option<f64>,
    bool_value: Option<bool>,
    string_value: Option<String>,
}

#[derive(Default)]
struct TestAppender {
    buffer: Vec<u8>,
    field_id: Option<u32>,
}

impl ProtoAppender for TestAppender {
    fn add_buffer(&mut self, buffer: &[u8]) {
        self.buffer.extend_from_slice(buffer);
    }

    fn finalize(&mut self, field_id: u32) -> usize {
        self.field_id = Some(field_id);
        self.buffer.len()
    }
}

fn read_varint(data: &[u8], pos: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    let mut shift = 0u32;
    loop {
        let byte = *data.get(*pos)?;
        *pos += 1;
        value |= u64::from(byte & 0x7f).checked_shl(shift)?;
        if byte & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
        if shift >= 64 {
            return None;
        }
    }
}

fn read_bytes<'a>(data: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
    let len = usize::try_from(read_varint(data, pos)?).ok()?;
    let end = pos.checked_add(len)?;
    let bytes = data.get(*pos..end)?;
    *pos = end;
    Some(bytes)
}

fn decode(data: &[u8]) -> Option<Decoded> {
    let mut decoded = Decoded::default();
    let mut pos = 0;
    while pos < data.len() {
        let tag = read_varint(data, &mut pos)?;
        let field = u32::try_from(tag >> 3).ok()?;
        match tag & 7 {
            0 => {
                let value = read_varint(data, &mut pos)?;
                if field == FIELDS.nested_type {
                    decoded.nested_type = Some(value);
                } else if field == FIELDS.int_value {
                    decoded.int_value = Some(value as i64);
                } else if field == FIELDS.bool_value {
                    decoded.bool_value = Some(value != 0);
                }
            }
            1 => {
                let end = pos.checked_add(8)?;
                let mut bits = [0u8; 8];
                bits.copy_from_slice(data.get(pos..end)?);
                pos = end;
                if field == FIELDS.double_value {
                    decoded.double_value = Some(f64::from_bits(u64::from_le_bytes(bits)));
                }
            }
            2 => {
                let bytes = read_bytes(data, &mut pos)?;
                if field == FIELDS.dict_keys {
                    decoded
                        .dict_keys
                        .push(String::from_utf8_lossy(bytes).into_owned());
                } else if field == FIELDS.dict_values {
                    decoded.dict_values.push(decode(bytes)?);
                } else if field == FIELDS.array_values {
                    decoded.array_values.push(decode(bytes)?);
                } else if field == FIELDS.string_value {
                    decoded.string_value = Some(String::from_utf8_lossy(bytes).into_owned());
                }
            }
            _ => return None,
        }
    }
    Some(decoded)
}

/// C++ `GetProtoFromTracedValue`.
fn get_proto(value: &mut dyn TracedValueWriter) -> Decoded {
    let mut appender = TestAppender::default();
    assert!(value.append_to_proto(&mut appender));
    assert_eq!(appender.field_id, Some(FIELDS.nested_value));
    decode(&appender.buffer).expect("the writer produced a message that does not decode")
}

/// C++ `FindDictEntry`.
fn find_dict_entry<'a>(dict: &'a Decoded, name: &str) -> &'a Decoded {
    assert_eq!(dict.dict_values.len(), dict.dict_keys.len());
    let index = dict
        .dict_keys
        .iter()
        .position(|key| key == name)
        .expect("the key is in the dictionary");
    dict.dict_values.get(index).expect("every key has a value")
}

fn is_bool(value: &Decoded, expected: bool) -> bool {
    value.bool_value == Some(expected)
}

fn is_double(value: &Decoded, expected: f64) -> bool {
    value.double_value == Some(expected)
}

fn is_int(value: &Decoded, expected: i64) -> bool {
    value.int_value == Some(expected)
}

fn is_str(value: &Decoded, expected: &str) -> bool {
    value.string_value.as_deref() == Some(expected)
}

#[test]
fn flat_dictionary() {
    let mut value = create_nested_value_proto_writer(FIELDS, 0);
    value.set_boolean("bool", true);
    value.set_double("double", 0.0);
    value.set_integer("int", 2014);
    value.set_string("string", "string");

    let full_proto = get_proto(value.as_mut());
    assert!(is_bool(find_dict_entry(&full_proto, "bool"), true));
    assert!(is_double(find_dict_entry(&full_proto, "double"), 0.0));
    assert!(is_int(find_dict_entry(&full_proto, "int"), 2014));
    assert!(is_str(find_dict_entry(&full_proto, "string"), "string"));
}

#[test]
fn no_dot_path_expansion() {
    let mut value = create_nested_value_proto_writer(FIELDS, 0);
    value.set_boolean("bool", true);
    value.set_double("double", 0.0);
    value.set_integer("int", 2014);
    value.set_string("string", "string");

    let full_proto = get_proto(value.as_mut());
    assert!(is_bool(find_dict_entry(&full_proto, "bool"), true));
    assert!(is_double(find_dict_entry(&full_proto, "double"), 0.0));
    assert!(is_int(find_dict_entry(&full_proto, "int"), 2014));
    assert!(is_str(find_dict_entry(&full_proto, "string"), "string"));
}

#[test]
fn hierarchy() {
    let mut value = create_nested_value_proto_writer(FIELDS, 0);
    value.begin_array_named("a1");
    value.append_integer(1);
    value.append_boolean(true);
    value.begin_dictionary();
    value.set_integer("i2", 3);
    value.end_dictionary();
    value.end_array();
    value.set_boolean("b0", true);
    value.set_double("d0", 0.0);
    value.begin_dictionary_named("dict1");
    value.begin_dictionary_named("dict2");
    value.set_boolean("b2", false);
    value.end_dictionary();
    value.set_integer("i1", 2014);
    value.set_string("s1", "foo");
    value.end_dictionary();
    value.set_integer("i0", 2014);
    value.set_string("s0", "foo");

    let full_proto = get_proto(value.as_mut());

    let a1_array = find_dict_entry(&full_proto, "a1");
    assert_eq!(a1_array.nested_type, Some(FIELDS.array_type));
    assert_eq!(a1_array.array_values.len(), 3);
    assert!(is_int(&a1_array.array_values[0], 1));
    assert!(is_bool(&a1_array.array_values[1], true));
    let a1_subdict = &a1_array.array_values[2];
    assert_eq!(a1_subdict.nested_type, Some(FIELDS.dict_type));
    assert_eq!(a1_subdict.dict_values.len(), 1);
    assert!(is_int(find_dict_entry(a1_subdict, "i2"), 3));
    assert!(is_bool(find_dict_entry(&full_proto, "b0"), true));
    assert!(is_double(find_dict_entry(&full_proto, "d0"), 0.0));
    let dict1 = find_dict_entry(&full_proto, "dict1");
    assert_eq!(dict1.dict_values.len(), 3);
    assert_eq!(dict1.nested_type, Some(FIELDS.dict_type));
    let dict2 = find_dict_entry(dict1, "dict2");
    assert_eq!(dict2.dict_values.len(), 1);
    assert_eq!(dict2.nested_type, Some(FIELDS.dict_type));
    assert!(is_bool(find_dict_entry(dict2, "b2"), false));
    assert!(is_int(find_dict_entry(dict1, "i1"), 2014));
    assert!(is_str(find_dict_entry(dict1, "s1"), "foo"));
    assert!(is_int(find_dict_entry(&full_proto, "i0"), 2014));
    assert!(is_str(find_dict_entry(&full_proto, "s0"), "foo"));
}

#[test]
fn long_strings() {
    let long_string = "supercalifragilisticexpialidocious";
    let long_string2 = "0123456789012345678901234567890123456789";
    // The C++ test passes a C string of 4095 characters, which ends at the
    // NUL byte that follows the 4096th one.
    let long_string3: String = (0..4095usize)
        .map(|i| char::from(b'a' + (i % 25) as u8))
        .collect();

    let mut value = create_nested_value_proto_writer(FIELDS, 0);
    value.set_string("a", "short");
    value.set_string("b", long_string);
    value.begin_array_named("c");
    value.append_string(long_string2);
    value.append_string("");
    value.begin_dictionary();
    value.set_string("a", &long_string3);
    value.end_dictionary();
    value.end_array();

    let full_proto = get_proto(value.as_mut());

    assert!(is_str(find_dict_entry(&full_proto, "a"), "short"));
    assert!(is_str(find_dict_entry(&full_proto, "b"), long_string));
    let c_array = find_dict_entry(&full_proto, "c");
    assert_eq!(c_array.array_values.len(), 3);
    assert_eq!(c_array.nested_type, Some(FIELDS.array_type));
    assert!(is_str(&c_array.array_values[0], long_string2));
    assert!(is_str(&c_array.array_values[1], ""));
    let c_subdict = &c_array.array_values[2];
    assert_eq!(c_subdict.dict_values.len(), 1);
    assert_eq!(c_subdict.nested_type, Some(FIELDS.dict_type));
    assert!(is_str(find_dict_entry(c_subdict, "a"), &long_string3));
}

/// The proto stays valid for every initial buffer size from 10 to 139 bytes,
/// including sizes that are smaller and larger than the proto itself.
#[test]
fn proto_message_boundaries() {
    for i in 10..140 {
        let mut value = create_nested_value_proto_writer(FIELDS, i);

        value.set_string("source", "RendererCompositor");
        value.set_string("thread", "RendererCompositor");
        value.set_string("compile_target", "Chromium");

        let full_proto = get_proto(value.as_mut());

        assert!(is_str(
            find_dict_entry(&full_proto, "source"),
            "RendererCompositor"
        ));
        assert!(is_str(
            find_dict_entry(&full_proto, "thread"),
            "RendererCompositor"
        ));
        assert!(is_str(
            find_dict_entry(&full_proto, "compile_target"),
            "Chromium"
        ));
    }
}

#[test]
fn pass_traced_value() {
    let mut dict_value = create_nested_value_proto_writer(FIELDS, 0);
    dict_value.set_integer("a", 1);

    let mut nested_dict_value = create_nested_value_proto_writer(FIELDS, 0);
    nested_dict_value.set_integer("b", 2);
    nested_dict_value.begin_array_named("c");
    nested_dict_value.append_string("foo");
    nested_dict_value.end_array();

    dict_value.set_value("e", nested_dict_value.as_mut());

    {
        // Check the merged result.
        let parent_proto = get_proto(dict_value.as_mut());

        assert!(is_int(find_dict_entry(&parent_proto, "a"), 1));

        let nested_dict = find_dict_entry(&parent_proto, "e");
        assert_eq!(nested_dict.dict_values.len(), 2);
        assert!(is_int(find_dict_entry(nested_dict, "b"), 2));
        let c_array = find_dict_entry(nested_dict, "c");
        assert_eq!(c_array.array_values.len(), 1);
        assert!(is_str(&c_array.array_values[0], "foo"));
    }

    {
        // The passed nested dict is left as it was.
        let child_proto = get_proto(nested_dict_value.as_mut());
        assert!(is_int(find_dict_entry(&child_proto, "b"), 2));
        let c_array = find_dict_entry(&child_proto, "c");
        assert_eq!(c_array.array_values.len(), 1);
        assert!(is_str(&c_array.array_values[0], "foo"));
    }
}

/// The bytes follow the order of the calls, as protozero writes them: a key is
/// followed by its value, and a nested child is written where it was opened.
/// The expected bytes are worked out by hand from the field numbers in
/// [`FIELDS`]: `nested_type` 1, `dict_keys` 2, `dict_values` 3, `array_values` 4
/// and `int_value` 5.
#[test]
fn bytes_follow_the_call_order() {
    let mut value = create_nested_value_proto_writer(FIELDS, 0);
    value.begin_array_named("x");
    value.append_integer(5);
    value.end_array();
    value.set_integer("a", 1);

    let mut appender = TestAppender::default();
    assert!(value.append_to_proto(&mut appender));
    assert_eq!(
        appender.buffer,
        vec![
            // Root: nested_type = DICT.
            0x08, 0x01, //
            // Key "x", then its value: a child of 6 bytes.
            0x12, 0x01, 0x78, //
            0x1a, 0x06, //
            // Child: nested_type = ARRAY, array_values = [int 5].
            0x08, 0x02, 0x22, 0x02, 0x28, 0x05, //
            // Key "a", then its value: int 1.
            0x12, 0x01, 0x61, //
            0x1a, 0x02, 0x28, 0x01,
        ]
    );
}

/// C++ `RegisterTracedValueProtoWriter()`, added here: the factory it
/// installs creates a proto writer that is finished with the same fields.
#[test]
fn register_installs_factory() {
    let mut installed: Option<WriterFactory> = None;
    register_traced_value_proto_writer(FIELDS, |factory| installed = Some(factory));
    let factory = installed.expect("the factory is installed");

    let mut value = factory(0);
    assert!(value.is_proto_writer());
    assert!(!value.is_pickle_writer());
    value.set_integer("int", 7);
    let full_proto = get_proto(value.as_mut());
    assert!(is_int(find_dict_entry(&full_proto, "int"), 7));
}
