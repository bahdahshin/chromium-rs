// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cbor/writer_unittest.cc`.
//!
//! The C++ tests run once for each writer (`TEST_P` with `use_rust`). This
//! port has one writer, so each test runs once.

use crate::uma_histograms;
use crate::values::{MapValue, Value, ValueView};
use crate::writer::{Config, Writer, DEFAULT_MAX_NESTING_DEPTH};

fn do_write(node: &Value, max_nesting_level: usize) -> Option<Vec<u8>> {
    Writer::write(ValueView::from(node), max_nesting_level)
}

fn do_write_with_config(node: &Value, config: &Config) -> Option<Vec<u8>> {
    Writer::write_with_config(ValueView::from(node), config)
}

fn map_of(entries: Vec<(Value, Value)>) -> Value {
    let mut map = MapValue::new();
    for (key, value) in entries {
        assert!(map.insert(key, value), "duplicate key in test data");
    }
    Value::Map(map)
}

fn s(text: &str) -> Value {
    Value::from(text)
}

fn i(number: i64) -> Value {
    Value::Integer(number)
}

fn b(bytes: &[u8]) -> Value {
    Value::from(bytes)
}

#[test]
fn test_write_uint() {
    let cases: Vec<(i64, Vec<u8>)> = vec![
        (0, vec![0x00]),
        (1, vec![0x01]),
        (10, vec![0x0a]),
        (23, vec![0x17]),
        (24, vec![0x18, 0x18]),
        (25, vec![0x18, 0x19]),
        (100, vec![0x18, 0x64]),
        (1000, vec![0x19, 0x03, 0xe8]),
        (1_000_000, vec![0x1a, 0x00, 0x0f, 0x42, 0x40]),
        (0xFFFF_FFFF, vec![0x1a, 0xff, 0xff, 0xff, 0xff]),
        (
            0x1_0000_0000,
            vec![0x1b, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00],
        ),
        (
            i64::MAX,
            vec![0x1b, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        ),
    ];
    for (value, cbor) in cases {
        assert_eq!(do_write(&i(value), DEFAULT_MAX_NESTING_DEPTH), Some(cbor));
    }
}

#[test]
fn test_write_negative_integer() {
    let cases: Vec<(i64, Vec<u8>)> = vec![
        (-1, vec![0x20]),
        (-10, vec![0x29]),
        (-23, vec![0x36]),
        (-24, vec![0x37]),
        (-25, vec![0x38, 0x18]),
        (-100, vec![0x38, 0x63]),
        (-1000, vec![0x39, 0x03, 0xe7]),
        (-4_294_967_296, vec![0x3a, 0xff, 0xff, 0xff, 0xff]),
        (
            -4_294_967_297,
            vec![0x3b, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00],
        ),
        (
            i64::MIN,
            vec![0x3b, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        ),
    ];
    for (value, cbor) in cases {
        assert_eq!(do_write(&i(value), DEFAULT_MAX_NESTING_DEPTH), Some(cbor));
    }
}

#[test]
fn test_write_bytes() {
    let cases: Vec<(Vec<u8>, Vec<u8>)> = vec![
        (vec![], vec![0x40]),
        (
            vec![0x01, 0x02, 0x03, 0x04],
            vec![0x44, 0x01, 0x02, 0x03, 0x04],
        ),
    ];
    for (bytes, cbor) in cases {
        assert_eq!(do_write(&b(&bytes), DEFAULT_MAX_NESTING_DEPTH), Some(cbor));
    }
}

#[test]
fn test_write_string() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("", vec![0x60]),
        ("a", vec![0x61, 0x61]),
        ("IETF", vec![0x64, 0x49, 0x45, 0x54, 0x46]),
        ("\"\\", vec![0x62, 0x22, 0x5c]),
        ("\u{fc}", vec![0x62, 0xc3, 0xbc]),
        ("\u{6c34}", vec![0x63, 0xe6, 0xb0, 0xb4]),
        ("\u{10151}", vec![0x64, 0xf0, 0x90, 0x85, 0x91]),
    ];
    for (text, cbor) in cases {
        assert_eq!(do_write(&s(text), DEFAULT_MAX_NESTING_DEPTH), Some(cbor));
    }
}

#[test]
fn test_write_array() {
    let array_test_case_cbor: Vec<u8> = vec![
        0x98, 0x19, // array of 25 elements
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
        0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x18, 0x18, 0x19,
    ];
    let array = Value::from((1..=25).map(i).collect::<Vec<Value>>());
    assert_eq!(
        do_write(&array, DEFAULT_MAX_NESTING_DEPTH),
        Some(array_test_case_cbor)
    );
}

#[test]
fn test_write_map() {
    let map_test_case_cbor: Vec<u8> = vec![
        0xb8, 0x19, // map of 25 pairs:
        0x00, 0x61, 0x61, // key 0, value "a"
        0x17, 0x61, 0x62, // key 23, value "b"
        0x18, 0x18, 0x61, 0x63, // key 24, value "c"
        0x18, 0xFF, 0x61, 0x64, // key 255, value "d"
        0x19, 0x01, 0x00, 0x61, 0x65, // key 256, value "e"
        0x19, 0xFF, 0xFF, 0x61, 0x66, // key 65535, value "f"
        0x1A, 0x00, 0x01, 0x00, 0x00, 0x61, 0x67, // key 65536, value "g"
        0x1A, 0xFF, 0xFF, 0xFF, 0xFF, 0x61, 0x68, // key 4294967295, value "h"
        0x1B, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x61, 0x69, // key 4294967296
        0x1b, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x61, 0x6a, // key INT64_MAX
        0x20, 0x61, 0x6b, // key -1, value "k"
        0x37, 0x61, 0x6c, // key -24, value "l"
        0x38, 0x18, 0x61, 0x6d, // key -25, value "m"
        0x38, 0xFF, 0x61, 0x6e, // key -256, value "n"
        0x39, 0x01, 0x00, 0x61, 0x6f, // key -257, value "o"
        0x3A, 0x00, 0x01, 0x00, 0x00, 0x61, 0x70, // key -65537, value "p"
        0x3A, 0xFF, 0xFF, 0xFF, 0xFF, 0x61, 0x71, // key -4294967296, value "q"
        0x3B, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x61, 0x72, // key -4294967297
        0x3b, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x61, 0x73, // key INT64_MIN
        0x41, b'a', 0x02, // byte string "a", value 2
        0x43, b'b', b'a', b'r', 0x03, // byte string "bar", value 3
        0x43, b'f', b'o', b'o', 0x04, // byte string "foo", value 4
        0x60, 0x61, 0x2e, // key "", value "."
        0x61, 0x65, 0x61, 0x45, // key "e", value "E"
        0x62, 0x61, 0x61, 0x62, 0x41, 0x41, // key "aa", value "AA"
    ];
    let map = map_of(vec![
        // Shorter strings sort first in CTAP, so "aa" is serialised last.
        (s("aa"), s("AA")),
        (s("e"), s("E")),
        // The empty string is shorter than all others.
        (s(""), s(".")),
        // Keys sort by major type, then byte length, then bytes: integers
        // first, positive before negative.
        (i(-1), s("k")),
        (i(-24), s("l")),
        (i(-25), s("m")),
        (i(-256), s("n")),
        (i(-257), s("o")),
        (i(-65537), s("p")),
        (i(-4_294_967_296), s("q")),
        (i(-4_294_967_297), s("r")),
        (i(i64::MIN), s("s")),
        (b(b"a"), i(2)),
        (b(b"bar"), i(3)),
        (b(b"foo"), i(4)),
        (i(0), s("a")),
        (i(23), s("b")),
        (i(24), s("c")),
        (i(i64::from(u8::MAX)), s("d")),
        (i(256), s("e")),
        (i(i64::from(u16::MAX)), s("f")),
        (i(65536), s("g")),
        (i(i64::from(u32::MAX)), s("h")),
        (i(4_294_967_296), s("i")),
        (i(i64::MAX), s("j")),
    ]);
    assert_eq!(
        do_write(&map, DEFAULT_MAX_NESTING_DEPTH),
        Some(map_test_case_cbor)
    );
}

#[test]
fn test_write_map_with_array() {
    let map_array_test_case_cbor: Vec<u8> = vec![
        0xa2, // map of 2 pairs
        0x61, 0x61, // "a"
        0x01, //
        0x61, 0x62, // "b"
        0x82, // array with 2 elements
        0x02, 0x03,
    ];
    let map = map_of(vec![
        (s("a"), i(1)),
        (s("b"), Value::from(vec![i(2), i(3)])),
    ]);
    assert_eq!(
        do_write(&map, DEFAULT_MAX_NESTING_DEPTH),
        Some(map_array_test_case_cbor)
    );
}

#[test]
fn test_write_nested_map() {
    let nested_map_test_case: Vec<u8> = vec![
        0xa2, // map of 2 pairs
        0x61, 0x61, // "a"
        0x01, //
        0x61, 0x62, // "b"
        0xa2, // map of 2 pairs
        0x61, 0x63, // "c"
        0x02, //
        0x61, 0x64, // "d"
        0x03,
    ];
    let map = map_of(vec![
        (s("a"), i(1)),
        (s("b"), map_of(vec![(s("c"), i(2)), (s("d"), i(3))])),
    ]);
    assert_eq!(
        do_write(&map, DEFAULT_MAX_NESTING_DEPTH),
        Some(nested_map_test_case)
    );
}

#[test]
fn test_signed_exchange_example() {
    // Example adopted from:
    // https://wicg.github.io/webpackage/draft-yasskin-http-origin-signed-responses.html
    let signed_exchange_example: Vec<u8> = vec![
        0xa5, // map of 5 pairs
        0x0a, 0x01, // 10
        0x18, 0x64, 0x02, // 100
        0x20, 0x03, // -1
        0x61, b'z', 0x04, // text string "z"
        0x62, b'a', b'a', 0x05, // text string "aa"
    ];
    let map = map_of(vec![
        (i(10), i(1)),
        (i(100), i(2)),
        (i(-1), i(3)),
        (s("z"), i(4)),
        (s("aa"), i(5)),
    ]);
    assert_eq!(
        do_write(&map, DEFAULT_MAX_NESTING_DEPTH),
        Some(signed_exchange_example)
    );
}

#[test]
fn test_write_simple_value() {
    let cases: Vec<(Value, Vec<u8>)> = vec![
        (Value::from(false), vec![0xf4]),
        (Value::from(true), vec![0xf5]),
        (Value::Null, vec![0xf6]),
        (Value::Undefined, vec![0xf7]),
    ];
    for (value, cbor) in cases {
        assert_eq!(do_write(&value, DEFAULT_MAX_NESTING_DEPTH), Some(cbor));
    }
}

#[test]
fn test_write_invalid_utf8() {
    let config = Config {
        allow_invalid_utf8_for_testing: true,
        ..Config::default()
    };

    let invalid_str = Value::invalid_utf8_string_value_for_testing_bytes(&[0xff, 0xfe]);
    assert_eq!(
        do_write_with_config(&invalid_str, &config),
        Some(vec![0x62, 0xff, 0xfe])
    );

    // Canonical sorting of INVALID_UTF8 map keys relative to integer and valid
    // UTF-8 string keys.
    let map = map_of(vec![
        (s("\u{e9}"), i(6)),
        (
            Value::invalid_utf8_string_value_for_testing_bytes(&[0x80, 0x80]),
            i(5),
        ),
        (s("bb"), i(4)),
        (
            Value::invalid_utf8_string_value_for_testing_bytes(&[0xff]),
            Value::invalid_utf8_string_value_for_testing_bytes(&[0xfe]),
        ),
        (s("a"), i(2)),
        (i(1), s("int_key")),
    ]);
    let expected_map_cbor: Vec<u8> = vec![
        0xa6, // map of 6 pairs
        0x01, // key 1: unsigned int 1
        0x67, b'i', b'n', b't', b'_', b'k', b'e', b'y', // val 1: "int_key"
        0x61, b'a', // key 2: "a" (len 1, 0x61)
        0x02, // val 2: 2
        0x61, 0xff, // key 3: "\xff" (len 1, 0xff)
        0x61, 0xfe, // val 3: "\xfe"
        0x62, b'b', b'b', // key 4: "bb" (len 2, 0x62)
        0x04, // val 4: 4
        0x62, 0x80, 0x80, // key 5: "\x80\x80" (len 2)
        0x05, // val 5: 5
        0x62, 0xc3, 0xa9, // key 6: "\xc3\xa9" (len 2)
        0x06, // val 6: 6
    ];
    assert_eq!(do_write_with_config(&map, &config), Some(expected_map_cbor));
}

// For major types 0, 2 and 3, and empty arrays and maps, the nesting depth is
// 0, since no nested value needs to be written.
#[test]
fn test_write_single_layer() {
    let simple_uint = i(1);
    let simple_string = s("a");
    let simple_bytestring = b(&[0x01, 0x02, 0x03, 0x04]);
    let empty_array_value = Value::from(Vec::<Value>::new());
    let empty_map_value = Value::Map(MapValue::new());
    let single_layer_cbor_array = Value::from(vec![i(2)]);
    let single_layer_cbor_map = map_of(vec![(s("b"), i(3))]);

    assert!(do_write(&simple_uint, 0).is_some());
    assert!(do_write(&simple_string, 0).is_some());
    assert!(do_write(&simple_bytestring, 0).is_some());

    assert!(do_write(&empty_array_value, 0).is_some());
    assert!(do_write(&empty_map_value, 0).is_some());

    assert!(do_write(&single_layer_cbor_array, 0).is_none());
    assert!(do_write(&single_layer_cbor_array, 1).is_some());

    assert!(do_write(&single_layer_cbor_map, 0).is_none());
    assert!(do_write(&single_layer_cbor_map, 1).is_some());
}

// Major type 5 nested map with the structure:
//     {"a": 1, "b": {"c": 2, "d": 3}}
#[test]
fn nested_maps() {
    let cbor_map = map_of(vec![
        (s("a"), i(1)),
        (s("b"), map_of(vec![(s("c"), i(2)), (s("d"), i(3))])),
    ]);
    assert!(do_write(&cbor_map, 2).is_some());
    assert!(do_write(&cbor_map, 1).is_none());
}

// Depth 3: [1, 2, 3, {"a": 1, "b": {"c": 2, "d": 3}}].
#[test]
fn unbalanced_nested_containers() {
    let cbor_map = map_of(vec![
        (s("a"), i(1)),
        (s("b"), map_of(vec![(s("c"), i(2)), (s("d"), i(3))])),
    ]);
    let cbor_array = Value::from(vec![i(1), i(2), i(3), cbor_map]);
    assert!(do_write(&cbor_array, 3).is_some());
    assert!(do_write(&cbor_array, 2).is_none());
}

// Five nesting levels: {"a": 1, "b": {"c": 2, "d": 3, "h": {"e": 4, "f": 5,
// "g": [6, 7, [8]]}}}. A limit of 4 fails.
#[test]
fn overly_nested_cbor() {
    let inner_array = Value::from(vec![i(6)]);
    let array = Value::from(vec![i(6), i(7), inner_array]);
    let inner_nested_map = map_of(vec![(s("e"), i(4)), (s("f"), i(5)), (s("g"), array)]);
    let nested_map = map_of(vec![
        (s("c"), i(2)),
        (s("d"), i(3)),
        (s("h"), inner_nested_map),
    ]);
    let map = map_of(vec![(s("a"), i(1)), (s("b"), nested_map)]);

    assert!(do_write(&map, 5).is_some());
    assert!(do_write(&map, 4).is_none());
}

#[test]
fn metrics_recorded_on_success() {
    crate::reset_uma_histograms();
    let histograms = uma_histograms();
    let cbor = do_write(&i(1), DEFAULT_MAX_NESTING_DEPTH).expect("cbor");

    assert_eq!(histograms.samples("CBOR.Write.Success"), vec![1]);
    assert_eq!(histograms.total("CBOR.Write.Duration"), 1);
    assert_eq!(
        histograms.samples("CBOR.Write.Size"),
        vec![cbor.len() as i64]
    );
}

#[test]
fn metrics_recorded_on_failure() {
    crate::reset_uma_histograms();
    let histograms = uma_histograms();
    // Exceeding the nesting limit is the only way `Write()` can fail without
    // hitting a `NOTREACHED()`.
    let array = Value::from(vec![i(1)]);
    let config = Config {
        max_nesting_level: 0,
        ..Config::default()
    };
    assert!(do_write_with_config(&array, &config).is_none());

    assert_eq!(histograms.samples("CBOR.Write.Success"), vec![0]);
    assert_eq!(histograms.total("CBOR.Write.Duration"), 1);
    assert!(histograms.samples("CBOR.Write.Size").is_empty());
}

#[test]
fn metrics_not_recorded_when_writer_is_selected_explicitly() {
    crate::reset_uma_histograms();
    let histograms = uma_histograms();
    // Selecting the writer explicitly opts out of the metrics.
    for use_rust in [Some(true), Some(false)] {
        let config = Config {
            use_rust,
            ..Config::default()
        };
        assert!(do_write_with_config(&i(1), &config).is_some());
    }
    assert!(histograms.samples("CBOR.Write.Success").is_empty());
    assert!(histograms.samples("CBOR.Write.Duration").is_empty());
    assert!(histograms.samples("CBOR.Write.Size").is_empty());
}

#[test]
#[should_panic(expected = "Unsupported major type")]
fn invalid_utf8_without_the_testing_flag_panics() {
    // `NOTREACHED()` in C++: invalid UTF-8 may only be written with
    // `allow_invalid_utf8_for_testing`.
    let invalid = Value::invalid_utf8_string_value_for_testing_bytes(&[0xff]);
    let _ = do_write(&invalid, DEFAULT_MAX_NESTING_DEPTH);
}
