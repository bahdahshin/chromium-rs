// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/utils/read_write_value_unittest.cc`.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;

use components_dbus_s1::types::{ScopedFd, Signature};
use dbus_s1::message::{MessageReader, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;

use crate::fake_libdbus::FakeLib;
use crate::read_value::{read_value, ReadFromMessage};
use crate::write_value::{write_value, WriteToMessage};

type TestTuple1 = (i32, String, Vec<u8>);
type TestTuple2 = (i32, String, Vec<f64>);
type TestTupleInner = (i32, String);
type TestTupleOuter = (String, TestTupleInner, u64);
type TestTupleWithVector = (String, Vec<i32>);
type TestTupleWithMap = (i32, BTreeMap<String, bool>);
type TestMapWithTupleKey = BTreeMap<(i32, String), bool>;

/// Writes `original` to an empty response, reads it back and compares it.
fn test_round_trip<T>(original: T)
where
    T: WriteToMessage + ReadFromMessage + PartialEq + Debug,
{
    let mut response = Response::<FakeLib>::create_empty();
    {
        let mut writer = MessageWriter::new(Some(&mut **response));
        write_value(&mut writer, &original);
    }
    let mut reader = MessageReader::new(Some(&**response));
    let value_read_back = read_value::<FakeLib, T>(&mut reader);
    let Some(value_read_back) = value_read_back else {
        panic!("failed to read back the value: {original:?}");
    };
    assert!(
        !reader.has_more_data(),
        "reader has more data after reading {original:?}"
    );
    assert_eq!(original, value_read_back);
}

fn map<K: Ord, V>(pairs: Vec<(K, V)>) -> BTreeMap<K, V> {
    pairs.into_iter().collect()
}

#[test]
fn round_trip_uint8() {
    test_round_trip::<u8>(123);
}

#[test]
fn round_trip_bool() {
    test_round_trip::<bool>(true);
    test_round_trip::<bool>(false);
}

#[test]
fn round_trip_int16() {
    test_round_trip::<i16>(-12345);
}

#[test]
fn round_trip_uint16() {
    test_round_trip::<u16>(54321);
}

#[test]
fn round_trip_int32() {
    test_round_trip::<i32>(-123456789);
}

#[test]
fn round_trip_uint32() {
    test_round_trip::<u32>(3234567890);
}

#[test]
fn round_trip_int64() {
    test_round_trip::<i64>(-123456789012345);
}

#[test]
fn round_trip_uint64() {
    test_round_trip::<u64>(9876543210987654321);
}

// The value is the C++ test's value, not an approximation of PI.
#[allow(clippy::approx_constant)]
#[test]
fn round_trip_double() {
    test_round_trip::<f64>(3.1415926535);
}

#[test]
fn round_trip_string() {
    test_round_trip::<String>("Hello, D-Bus types!".to_string());
    test_round_trip::<String>(String::new());
}

#[test]
fn round_trip_object_path() {
    test_round_trip::<ObjectPath>(ObjectPath::new("/org/chromium/TestObject"));
    test_round_trip::<ObjectPath>(ObjectPath::new("/"));
}

#[test]
fn round_trip_signature() {
    test_round_trip::<Signature>(Signature::new("a{s(bgav)}"));
    test_round_trip::<Signature>(Signature::new(""));
}

#[test]
fn round_trip_vector_of_ints() {
    test_round_trip::<Vec<i32>>(vec![10, 20, -30, 0, 42]);
}

#[test]
fn round_trip_vector_of_strings() {
    test_round_trip::<Vec<String>>(["alpha", "beta", "", "gamma"].map(String::from).to_vec());
}

#[test]
fn round_trip_vector_of_bools() {
    test_round_trip::<Vec<bool>>(vec![true, false, true, true, false]);
}

#[test]
fn round_trip_empty_vector() {
    test_round_trip::<Vec<String>>(Vec::new());
    test_round_trip::<Vec<i32>>(Vec::new());
}

#[test]
fn round_trip_vector_of_empty_string() {
    test_round_trip::<Vec<String>>(vec![String::new(), String::new(), String::new()]);
}

#[test]
fn round_trip_vector_vector_ints() {
    test_round_trip::<Vec<Vec<i32>>>(vec![vec![1, 2], vec![], vec![3, 4, 5], vec![-1]]);
}

#[test]
fn round_trip_vector_of_vectors_of_strings() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    test_round_trip::<Vec<Vec<String>>>(vec![
        s(&["a", "b"]),
        s(&[]),
        s(&["c"]),
        s(&["d", "e", "f"]),
    ]);
}

#[test]
fn round_trip_map_string_int() {
    test_round_trip::<BTreeMap<String, i32>>(map(vec![
        ("one".to_string(), 1),
        ("two".to_string(), 2),
        ("three".to_string(), 3),
    ]));
}

#[test]
fn round_trip_empty_map() {
    test_round_trip::<BTreeMap<String, i32>>(BTreeMap::new());
    test_round_trip::<BTreeMap<i32, f64>>(BTreeMap::new());
}

#[test]
fn round_trip_map_string_vector_int() {
    test_round_trip::<BTreeMap<String, Vec<i32>>>(map(vec![
        ("a".to_string(), vec![1, 2]),
        ("b".to_string(), vec![]),
        ("c".to_string(), vec![3, 4, 5]),
    ]));
}

#[test]
fn round_trip_map_string_map_string_int() {
    type Inner = BTreeMap<String, i32>;
    type Outer = BTreeMap<String, Inner>;
    let inner = |pairs: Vec<(&str, i32)>| -> Inner {
        pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
    };
    test_round_trip::<Outer>(map(vec![
        (
            "user1".to_string(),
            inner(vec![("score", 100), ("level", 5)]),
        ),
        (
            "user2".to_string(),
            inner(vec![("score", 150), ("level", 7), ("rank", 1)]),
        ),
        ("user3".to_string(), inner(vec![])),
        ("user4".to_string(), inner(vec![("items", 42)])),
    ]));
    test_round_trip::<Outer>(BTreeMap::new());
    test_round_trip::<Outer>(map(vec![("empty_inner_test".to_string(), inner(vec![]))]));
}

#[test]
fn round_trip_test_struct1() {
    test_round_trip::<TestTuple1>((123, "TestStruct".to_string(), vec![0xDE, 0xAD, 0xBE, 0xEF]));
    test_round_trip::<TestTuple1>((-1, String::new(), vec![]));
}

#[test]
fn round_trip_test_struct2() {
    test_round_trip::<TestTuple2>((101, "complex data".to_string(), vec![1.5, 2.5, -3.5]));
    test_round_trip::<TestTuple2>((0, String::new(), vec![]));
}

#[test]
fn round_trip_vector_of_structs() {
    test_round_trip::<Vec<TestTuple1>>(vec![
        (1, "one".to_string(), vec![1]),
        (2, "two".to_string(), vec![2, 2]),
        (3, "three".to_string(), vec![]),
    ]);
}

#[test]
fn round_trip_map_string_to_struct() {
    test_round_trip::<BTreeMap<String, TestTuple1>>(map(vec![
        ("first".to_string(), (1, "one".to_string(), vec![1])),
        ("second".to_string(), (2, "two".to_string(), vec![])),
    ]));
}

#[test]
fn round_trip_struct_of_struct() {
    test_round_trip::<TestTupleOuter>((
        "OuterLayer1".to_string(),
        (101, "InnerPayload1".to_string()),
        1234567890,
    ));
    test_round_trip::<TestTupleOuter>(("OuterEmptyInner".to_string(), (0, String::new()), 0));
}

#[test]
fn round_trip_vector_of_struct_of_struct() {
    test_round_trip::<Vec<TestTupleOuter>>(vec![
        ("Outer1".to_string(), (1, "InnerA".to_string()), 1000),
        ("Outer2".to_string(), (2, "InnerB".to_string()), 2000),
        ("Outer3".to_string(), (3, String::new()), 3000),
    ]);
    test_round_trip::<Vec<TestTupleOuter>>(Vec::new());
}

#[test]
fn round_trip_tuple_with_vector() {
    test_round_trip::<TestTupleWithVector>(("hello".to_string(), vec![1, 2, 3]));
    test_round_trip::<TestTupleWithVector>(("world".to_string(), vec![]));
}

#[test]
fn round_trip_tuple_with_map() {
    test_round_trip::<TestTupleWithMap>((
        42,
        map(vec![("a".to_string(), true), ("b".to_string(), false)]),
    ));
    test_round_trip::<TestTupleWithMap>((-1, BTreeMap::new()));
}

#[test]
fn round_trip_map_with_tuple_key() {
    test_round_trip::<TestMapWithTupleKey>(map(vec![
        ((1, "a".to_string()), true),
        ((2, "b".to_string()), false),
    ]));
    test_round_trip::<TestMapWithTupleKey>(BTreeMap::new());
}

#[test]
fn read_struct_not_enough_data_in_dbus_message() {
    let mut response = Response::<FakeLib>::create_empty();
    {
        let mut writer = MessageWriter::new(Some(&mut **response));
        let mut struct_writer = MessageWriter::new(None);
        writer.open_struct(&mut struct_writer);
        struct_writer.append_int32(123);
        writer.close_container(&mut struct_writer);
    }
    let mut reader = MessageReader::new(Some(&**response));
    assert!(read_value::<FakeLib, TestTuple1>(&mut reader).is_none());
}

// The value is the C++ test's value, not an approximation of PI.
#[allow(clippy::approx_constant)]
#[test]
fn read_struct_too_much_data_in_dbus_message() {
    let mut response = Response::<FakeLib>::create_empty();
    {
        let mut writer = MessageWriter::new(Some(&mut **response));
        let mut struct_writer = MessageWriter::new(None);
        writer.open_struct(&mut struct_writer);
        struct_writer.append_int32(123);
        struct_writer.append_string("Test");
        let mut array_writer = MessageWriter::new(None);
        struct_writer.open_array("y", &mut array_writer);
        array_writer.append_byte(0x01);
        array_writer.append_byte(0x02);
        struct_writer.close_container(&mut array_writer);
        struct_writer.append_double(3.14);
        writer.close_container(&mut struct_writer);
    }
    let mut reader = MessageReader::new(Some(&**response));
    assert!(read_value::<FakeLib, TestTuple1>(&mut reader).is_none());
}

#[test]
fn write_read_multiple_types_sequentially() {
    let mut call = MethodCall::<FakeLib>::new("dummy.interface", "DummyMethod");
    let arg_string = "ArgumentValue".to_string();
    let arg_uint: u32 = 99;
    let arg_bool = true;
    let arg_struct: TestTuple1 = (1, "s".to_string(), vec![1, 2]);
    {
        let mut writer = MessageWriter::new(Some(&mut *call));
        write_value(&mut writer, &arg_string);
        write_value(&mut writer, &arg_uint);
        write_value(&mut writer, &arg_bool);
        write_value(&mut writer, &arg_struct);
    }
    let mut reader = MessageReader::new(Some(&*call));
    assert_eq!(read_value::<FakeLib, String>(&mut reader), Some(arg_string));
    assert_eq!(read_value::<FakeLib, u32>(&mut reader), Some(arg_uint));
    assert_eq!(read_value::<FakeLib, bool>(&mut reader), Some(arg_bool));
    assert_eq!(
        read_value::<FakeLib, TestTuple1>(&mut reader),
        Some(arg_struct)
    );
}

#[test]
fn read_empty_message_fails() {
    let response = Response::<FakeLib>::create_empty();
    let mut reader = MessageReader::new(Some(&**response));
    assert!(!reader.has_more_data());
    assert!(read_value::<FakeLib, i32>(&mut reader).is_none());
    assert!(read_value::<FakeLib, String>(&mut reader).is_none());
    assert!(read_value::<FakeLib, TestTuple1>(&mut reader).is_none());
}

/// The C++ test writes a pipe's read end, reads it back and checks that the
/// descriptor still works. The port uses `std::io::pipe`, which keeps the
/// pipe open in safe Rust. The descriptor number that comes back must be the
/// read end, so reading the pipe reads the data that was written.
#[test]
fn round_trip_scoped_fd_readable_pipe() {
    let Ok((mut pipe_reader, mut pipe_writer)) = std::io::pipe() else {
        panic!("create a pipe");
    };
    let original = ScopedFd::new(pipe_reader.as_raw_fd());
    let mut response = Response::<FakeLib>::create_empty();
    {
        let mut writer = MessageWriter::new(Some(&mut **response));
        write_value(&mut writer, &original);
    }
    let mut reader = MessageReader::new(Some(&**response));
    let Some(read_back) = read_value::<FakeLib, ScopedFd>(&mut reader) else {
        panic!("the descriptor did not read back");
    };
    assert_eq!(read_back.get(), pipe_reader.as_raw_fd());

    let payload = b"X";
    let Ok(()) = pipe_writer.write_all(payload) else {
        panic!("write to the pipe");
    };
    let mut buf = [0u8; 1];
    let Ok(()) = pipe_reader.read_exact(&mut buf) else {
        panic!("read from the pipe");
    };
    assert_eq!(&buf, payload);
}

#[test]
fn round_trip_vector_of_scoped_fds() {
    const FD_COUNT: usize = 3;
    let files: Vec<File> = (0..FD_COUNT)
        .map(|_| match File::open("/dev/null") {
            Ok(file) => file,
            Err(error) => panic!("open /dev/null: {error}"),
        })
        .collect();
    let original: Vec<ScopedFd> = files.iter().map(|f| ScopedFd::new(f.as_raw_fd())).collect();
    let mut response = Response::<FakeLib>::create_empty();
    {
        let mut writer = MessageWriter::new(Some(&mut **response));
        write_value(&mut writer, &original);
    }
    let mut reader = MessageReader::new(Some(&**response));
    let Some(read_back) = read_value::<FakeLib, Vec<ScopedFd>>(&mut reader) else {
        panic!("the descriptors did not read back");
    };
    assert_eq!(read_back.len(), original.len());
    for (read, file) in read_back.iter().zip(&files) {
        assert_eq!(read.get(), file.as_raw_fd());
    }
}
