// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cbor/reader_unittest.cc`.
//!
//! The C++ tests run once for each parser (`TEST_P` with `use_rust`). This
//! port has one parser, so each test runs once.

use crate::reader::{Config, DecoderError, Reader, CBOR_MAX_DEPTH};
use crate::uma_histograms;
use crate::values::{MapValue, Type, Value};

/// Appends a valid one byte long CBOR data item, the unsigned integer 1.
fn with_extraneous_data(original: &[u8]) -> Vec<u8> {
    let mut ret = original.to_vec();
    ret.push(0x01);
    ret
}

fn read(input: &[u8]) -> Option<Value> {
    Reader::read_with_config(input, &mut Config::default())
}

/// `DoRead(input, &error_code, max_nesting_level)`.
fn read_with_error(input: &[u8], max_nesting_level: i32) -> (Option<Value>, DecoderError) {
    let mut error_code = DecoderError::CborNoError;
    let value = Reader::read(input, Some(&mut error_code), max_nesting_level);
    (value, error_code)
}

/// `DoRead(input, &num_bytes_consumed, &error_code)`.
fn read_consumed(input: &[u8]) -> (Option<Value>, usize, DecoderError) {
    let mut consumed = 9999usize;
    let mut error_code = DecoderError::CborNoError;
    let value = Reader::read_consumed(input, &mut consumed, Some(&mut error_code), CBOR_MAX_DEPTH);
    (value, consumed, error_code)
}

fn verify_decoder_error(cbor_data: &[u8], expected_error: DecoderError, max_nesting_level: i32) {
    let (value, error_code) = read_with_error(cbor_data, max_nesting_level);
    assert!(value.is_none());
    assert_eq!(error_code, expected_error);

    // The consumed count is zeroed when decoding fails.
    let mut num_bytes_consumed = 9999usize;
    let mut error_code = DecoderError::CborNoError;
    let value = Reader::read_consumed(
        cbor_data,
        &mut num_bytes_consumed,
        Some(&mut error_code),
        max_nesting_level,
    );
    assert!(value.is_none());
    assert_eq!(error_code, expected_error);
    assert_eq!(num_bytes_consumed, 0);
}

/// The checks that each test case of the C++ tests repeats: the value is read
/// from its bytes, trailing data is an error, and with a consumed count the
/// value is read and the count is the length of the item.
fn check_round_trip(cbor_data: &[u8], expected: &Value) {
    assert_eq!(read(cbor_data).as_ref(), Some(expected));

    let with_extra = with_extraneous_data(cbor_data);
    let (value, error_code) = read_with_error(&with_extra, CBOR_MAX_DEPTH);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::ExtraneousData);

    let (value, consumed, error_code) = read_consumed(&with_extra);
    assert_eq!(value.as_ref(), Some(expected));
    assert_eq!(error_code, DecoderError::CborNoError);
    assert_eq!(consumed, cbor_data.len());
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

#[test]
fn test_read_uint() {
    let cases: Vec<(i64, Vec<u8>)> = vec![
        (0, vec![0x00]),
        (1, vec![0x01]),
        (23, vec![0x17]),
        (24, vec![0x18, 0x18]),
        (i64::from(u8::MAX), vec![0x18, 0xff]),
        (1 << 8, vec![0x19, 0x01, 0x00]),
        (i64::from(u16::MAX), vec![0x19, 0xff, 0xff]),
        (1 << 16, vec![0x1a, 0x00, 0x01, 0x00, 0x00]),
        (i64::from(u32::MAX), vec![0x1a, 0xff, 0xff, 0xff, 0xff]),
        (
            1 << 32,
            vec![0x1b, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00],
        ),
        (
            i64::MAX,
            vec![0x1b, 0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        ),
    ];
    for (value, cbor_data) in cases {
        check_round_trip(&cbor_data, &i(value));
    }
}

#[test]
fn test_uint_encoded_with_non_minimum_byte_length() {
    let non_minimal_uint_encodings: Vec<Vec<u8>> = vec![
        // Uint 23 encoded with 1 byte.
        vec![0x18, 0x17],
        // Uint 255 encoded with 2 bytes.
        vec![0x19, 0x00, 0xff],
        // Uint 65535 encoded with 4 byte.
        vec![0x1a, 0x00, 0x00, 0xff, 0xff],
        // Uint 4294967295 encoded with 8 byte.
        vec![0x1b, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff],
        // When decoding byte has more than one syntax error, the first syntax
        // error encountered during deserialization is returned as the error code.
        vec![
            0xa2, // map with non-minimally encoded key
            0x17, // key 24
            0x61, 0x42, // value :"B"
            0x18, 0x17, // key 23 encoded with extra byte
            0x61, 0x45, // value "E"
        ],
        vec![
            0xa2, // map with out of order and non-minimally encoded key
            0x18, 0x17, // key 23 encoded with extra byte
            0x61, 0x45, // value "E"
            0x17, // key 23
            0x61, 0x42, // value :"B"
        ],
        vec![
            0xa2, // map with duplicate non-minimally encoded key
            0x18, 0x17, // key 23 encoded with extra byte
            0x61, 0x45, // value "E"
            0x18, 0x17, // key 23 encoded with extra byte
            0x61, 0x42, // value :"B"
        ],
    ];
    for non_minimal_uint in &non_minimal_uint_encodings {
        let (value, error_code) = read_with_error(non_minimal_uint, CBOR_MAX_DEPTH);
        assert!(value.is_none());
        assert_eq!(error_code, DecoderError::NonMinimalCborEncoding);
    }
}

// Regression test for crbug.com/512821715.
#[test]
fn map_error_handling_first_error() {
    // Map with 1 pair. The key is an invalid UTF-8 string, and the value is an
    // incomplete unsigned integer. The first error (INVALID_UTF8 from the key)
    // must be kept.
    let map_with_errors: &[u8] = &[
        0xa1, // map with 1 pair
        0x61, 0x80, // key: invalid UTF-8 string
        0x18, // value: incomplete unsigned integer
    ];

    let (value, error_code) = read_with_error(map_with_errors, CBOR_MAX_DEPTH);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::InvalidUtf8);

    // Even when `allow_invalid_utf8` is enabled, an invalid UTF-8 map key must
    // be rejected before attempting to decode the value.
    let mut error_code = DecoderError::CborNoError;
    let mut config = Config {
        allow_invalid_utf8: true,
        error_code_out: Some(&mut error_code),
        ..Config::default()
    };
    assert!(Reader::read_with_config(map_with_errors, &mut config).is_none());
    assert_eq!(error_code, DecoderError::InvalidUtf8);

    // An unsupported map key type must be rejected before decoding the value or
    // the elements of a container key.
    verify_decoder_error(
        &[
            0xa1, // map with 1 pair
            0xf4, // key: false (unsupported key type), value missing
        ],
        DecoderError::IncorrectMapKeyType,
        CBOR_MAX_DEPTH,
    );
    verify_decoder_error(
        &[
            0xa1, // map with 1 pair
            0x81, // key: array of 1 element (unsupported key type, missing element)
        ],
        DecoderError::IncorrectMapKeyType,
        CBOR_MAX_DEPTH,
    );
    verify_decoder_error(
        &[
            0xa1, // map with 1 pair
            0xa1, // key: map of 1 pair (unsupported key type, missing entry)
        ],
        DecoderError::IncorrectMapKeyType,
        CBOR_MAX_DEPTH,
    );

    // An out-of-order map key must be rejected before decoding the value.
    verify_decoder_error(
        &[
            0xa2, // map with 2 pairs
            0x02, // key: 2
            0x00, // value: 0
            0x01, // key: 1 (out of order), value missing
        ],
        DecoderError::OutOfOrderOrDuplicateKey,
        CBOR_MAX_DEPTH,
    );

    // A duplicate map key must be rejected before decoding the value.
    verify_decoder_error(
        &[
            0xa2, // map with 2 pairs
            0x01, // key: 1
            0x00, // value: 0
            0x01, // key: 1 (duplicate), value missing
        ],
        DecoderError::OutOfOrderOrDuplicateKey,
        CBOR_MAX_DEPTH,
    );
}

#[test]
fn test_read_negative_int() {
    let cases: Vec<(i64, Vec<u8>)> = vec![
        (-1, vec![0x20]),
        (-24, vec![0x37]),
        (-25, vec![0x38, 0x18]),
        (-256, vec![0x38, 0xff]),
        (-1000, vec![0x39, 0x03, 0xe7]),
        (-1_000_000, vec![0x3a, 0x00, 0x0f, 0x42, 0x3f]),
        (-4_294_967_296, vec![0x3a, 0xff, 0xff, 0xff, 0xff]),
        (
            i64::MIN,
            vec![0x3b, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        ),
    ];
    for (value, cbor_data) in cases {
        check_round_trip(&cbor_data, &i(value));
        assert_eq!(read(&cbor_data).map(|v| v.r#type()), Some(Type::Negative));
    }
}

#[test]
fn test_read_bytes() {
    let cases: Vec<(Vec<u8>, Vec<u8>)> = vec![
        (vec![], vec![0x40]),
        (
            vec![0x01, 0x02, 0x03, 0x04],
            vec![0x44, 0x01, 0x02, 0x03, 0x04],
        ),
    ];
    for (value, cbor_data) in cases {
        check_round_trip(&cbor_data, &Value::from(value));
    }
}

#[test]
fn test_read_string() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("", vec![0x60]),
        ("a", vec![0x61, 0x61]),
        ("IETF", vec![0x64, 0x49, 0x45, 0x54, 0x46]),
        ("\"\\", vec![0x62, 0x22, 0x5c]),
        ("\u{fc}", vec![0x62, 0xc3, 0xbc]),
        ("\u{6c34}", vec![0x63, 0xe6, 0xb0, 0xb4]),
        ("\u{10151}", vec![0x64, 0xf0, 0x90, 0x85, 0x91]),
        ("\u{fffe}", vec![0x63, 0xef, 0xbf, 0xbe]),
        ("\u{ffff}", vec![0x63, 0xef, 0xbf, 0xbf]),
    ];
    for (value, cbor_data) in cases {
        check_round_trip(&cbor_data, &s(value));
    }
}

#[test]
fn test_read_string_with_nul() {
    let cases: Vec<(Vec<u8>, Vec<u8>)> = vec![
        (
            b"string_without_nul".to_vec(),
            vec![
                0x72, 0x73, 0x74, 0x72, 0x69, 0x6E, 0x67, 0x5F, 0x77, 0x69, 0x74, 0x68, 0x6F, 0x75,
                0x74, 0x5F, 0x6E, 0x75, 0x6C,
            ],
        ),
        (
            b"nul_terminated_string\0".to_vec(),
            vec![
                0x76, 0x6E, 0x75, 0x6C, 0x5F, 0x74, 0x65, 0x72, 0x6D, 0x69, 0x6E, 0x61, 0x74, 0x65,
                0x64, 0x5F, 0x73, 0x74, 0x72, 0x69, 0x6E, 0x67, 0x00,
            ],
        ),
        (
            b"embedded\0nul".to_vec(),
            vec![
                0x6C, 0x65, 0x6D, 0x62, 0x65, 0x64, 0x64, 0x65, 0x64, 0x00, 0x6E, 0x75, 0x6C,
            ],
        ),
        (
            b"trailing_nuls\0\0".to_vec(),
            vec![
                0x6F, 0x74, 0x72, 0x61, 0x69, 0x6C, 0x69, 0x6E, 0x67, 0x5F, 0x6E, 0x75, 0x6C, 0x73,
                0x00, 0x00,
            ],
        ),
    ];
    for (value, cbor_data) in cases {
        let text = String::from_utf8(value).expect("test data is UTF-8");
        check_round_trip(&cbor_data, &Value::from(text));
    }
}

#[test]
fn test_read_string_with_invalid_byte_sequence_after_nul() {
    // UTF-8 validation does not stop at the first NUL. 0xA6 is an unexpected
    // continuation byte.
    let string_with_invalid_continuation_byte = [0x63, 0x00, 0x00, 0xA6];
    let (value, error_code) =
        read_with_error(&string_with_invalid_continuation_byte, CBOR_MAX_DEPTH);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::InvalidUtf8);
}

#[test]
fn test_read_array() {
    let cbor_data: Vec<u8> = vec![
        0x98, 0x19, // array of 25 elements
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
        0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x18, 0x18, 0x19,
    ];
    let expected = Value::from((1..=25).map(i).collect::<Vec<Value>>());
    check_round_trip(&cbor_data, &expected);
}

#[test]
fn test_read_map_with_map_value() {
    let cbor_data: Vec<u8> = vec![
        0xa4, // map with 4 key value pairs:
        0x18, 0x18, // 24
        0x63, 0x61, 0x62, 0x63, // "abc"
        0x60, // ""
        0x61, 0x2e, // "."
        0x61, 0x62, // "b"
        0x61, 0x42, // "B"
        0x62, 0x61, 0x61, // "aa"
        0x62, 0x41, 0x41, // "AA"
    ];
    let expected = map_of(vec![
        (i(24), s("abc")),
        (s(""), s(".")),
        (s("b"), s("B")),
        (s("aa"), s("AA")),
    ]);
    check_round_trip(&cbor_data, &expected);
}

#[test]
fn test_read_map_with_integer_keys() {
    let cbor_data: Vec<u8> = vec![
        0xA4, // map with 4 key value pairs
        0x01, 0x61, 0x61, // key : 1, value : "a"
        0x09, 0x61, 0x62, // key : 9, value : "b"
        0x19, 0x03, 0xE7, 0x61, 0x63, // key : 999, value "c"
        0x19, 0x04, 0x57, 0x61, 0x64, // key : 1111, value : "d"
    ];
    let expected = map_of(vec![
        (i(1), s("a")),
        (i(9), s("b")),
        (i(999), s("c")),
        (i(1111), s("d")),
    ]);
    check_round_trip(&cbor_data, &expected);
}

#[test]
fn test_read_map_with_negative_integers_keys() {
    let cbor_data: Vec<u8> = vec![
        0xA3, // map with 3 key value pairs
        0x20, 0x01, // key : -1
        0x21, 0x02, // key : -2
        0x38, 0x63, 0x03, // key : -100
    ];
    let expected = map_of(vec![(i(-1), i(1)), (i(-2), i(2)), (i(-100), i(3))]);
    check_round_trip(&cbor_data, &expected);
}

#[test]
fn test_read_map_with_array() {
    let cbor_data: Vec<u8> = vec![
        0xa2, // map of 2 pairs
        0x61, 0x61, // "a"
        0x01, //
        0x61, 0x62, // "b"
        0x82, // array with 2 elements
        0x02, 0x03,
    ];
    let expected = map_of(vec![
        (s("a"), i(1)),
        (s("b"), Value::from(vec![i(2), i(3)])),
    ]);
    check_round_trip(&cbor_data, &expected);
}

#[test]
fn test_read_map_with_text_string_keys() {
    let cbor_data: Vec<u8> = vec![
        0xa2, // map of 2 pairs
        0x61, b'k', // text string "k"
        0x61, b'v', //
        0x63, b'f', b'o', b'o', // text string "foo"
        0x63, b'b', b'a', b'r',
    ];
    let expected = map_of(vec![(s("k"), s("v")), (s("foo"), s("bar"))]);
    check_round_trip(&cbor_data, &expected);
}

#[test]
fn test_read_map_with_byte_string_keys() {
    let cbor_data: Vec<u8> = vec![
        0xa2, // map of 2 pairs
        0x41, b'k', // byte string "k"
        0x41, b'v', //
        0x43, b'f', b'o', b'o', // byte string "foo"
        0x43, b'b', b'a', b'r',
    ];
    let expected = map_of(vec![
        (Value::from(&b"k"[..]), Value::from(&b"v"[..])),
        (Value::from(&b"foo"[..]), Value::from(&b"bar"[..])),
    ]);
    check_round_trip(&cbor_data, &expected);
}

#[test]
fn test_read_map_with_mixed_keys() {
    // Example adopted from:
    // https://wicg.github.io/webpackage/draft-yasskin-http-origin-signed-responses.html
    let cbor_data: Vec<u8> = vec![
        0xa6, // map of 6 pairs
        0x0a, 0x00, // 10
        0x18, 0x64, 0x01, // 100
        0x20, 0x02, // -1
        // This entry is not in the example, but added to test byte string key.
        0x42, b'x', b'y', 0x03, // byte string "xy"
        0x61, b'z', 0x04, // text string "z"
        0x62, b'a', b'a', 0x05, // text string "aa"
    ];
    let expected = map_of(vec![
        (i(10), i(0)),
        (i(100), i(1)),
        (i(-1), i(2)),
        (Value::from(&b"xy"[..]), i(3)),
        (s("z"), i(4)),
        (s("aa"), i(5)),
    ]);
    check_round_trip(&cbor_data, &expected);
}

#[test]
fn test_read_nested_map() {
    let cbor_data: Vec<u8> = vec![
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
    let expected = map_of(vec![
        (s("a"), i(1)),
        (s("b"), map_of(vec![(s("c"), i(2)), (s("d"), i(3))])),
    ]);
    check_round_trip(&cbor_data, &expected);
}

#[test]
fn test_integer_range() {
    let max_positive_int = [0x1b, 0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
    let min_negative_int = [0x3b, 0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
    assert_eq!(read(&max_positive_int), Some(i(i64::MAX)));
    assert_eq!(read(&min_negative_int), Some(i(i64::MIN)));
}

#[test]
fn test_integer_out_of_range_error() {
    let out_of_range_positive_int = [0x1b, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
    let out_of_range_negative_int = [0x3b, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
    let (value, error_code) = read_with_error(&out_of_range_positive_int, CBOR_MAX_DEPTH);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::OutOfRangeIntegerValue);
    let (value, error_code) = read_with_error(&out_of_range_negative_int, CBOR_MAX_DEPTH);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::OutOfRangeIntegerValue);
}

#[test]
fn test_read_simple_value() {
    let cases: Vec<(Value, Vec<u8>)> = vec![
        (Value::from(false), vec![0xf4]),
        (Value::from(true), vec![0xf5]),
        (Value::Null, vec![0xf6]),
        (Value::Undefined, vec![0xf7]),
    ];
    for (value, cbor_data) in cases {
        check_round_trip(&cbor_data, &value);
    }
}

#[test]
fn test_read_unsupported_floating_point_numbers() {
    let floating_point_cbors: Vec<Vec<u8>> = vec![
        // 16 bit floating point value.
        vec![0xf9, 0x10, 0x00],
        // 32 bit floating point value.
        vec![0xfa, 0x10, 0x00, 0x00, 0x00],
        // 64 bit floating point value.
        vec![0xfb, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    ];
    for unsupported_floating_point in &floating_point_cbors {
        let (value, error_code) = read_with_error(unsupported_floating_point, CBOR_MAX_DEPTH);
        assert!(value.is_none());
        assert_eq!(error_code, DecoderError::UnsupportedFloatingPointValue);
    }
}

#[test]
fn test_incomplete_cbor_data_error() {
    let incomplete_cbor_list: Vec<Vec<u8>> = vec![
        // Additional info corresponds to an unsigned int of 2 additional bytes,
        // but the data encodes one byte.
        vec![0x19, 0x03],
        // Byte string of length 3 encoded with additional info of length 4.
        vec![0x44, 0x01, 0x02, 0x03],
        // Text string "IETF" of length 4 encoded with additional info of length 5.
        vec![0x65, 0x49, 0x45, 0x54, 0x46],
        // Array of length 1 encoded with additional info of length 2.
        vec![0x82, 0x02],
        // Map with single key value pair encoded with additional info of length 2.
        vec![0xa2, 0x61, 0x61, 0x01],
        vec![0x18],                   // unsigned with pending 1 byte of numeric value.
        vec![0x99],                   // array with pending 2 byte of numeric value (length).
        vec![0xba],                   // map with pending 4 byte of numeric value (length).
        vec![0x5b],                   // byte string with pending 4 byte of numeric value (length).
        vec![0x3b],                   // negative integer with pending 8 byte of numeric value.
        vec![0x99, 0x01],             // array with pending 2 bytes, with only 1 byte of data.
        vec![0xba, 0x01, 0x02, 0x03], // map with pending 4 bytes, with only 3.
        vec![0x3b, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07], // 8 bytes, with only 7.
    ];
    for incomplete_data in &incomplete_cbor_list {
        let (value, error_code) = read_with_error(incomplete_data, CBOR_MAX_DEPTH);
        assert!(value.is_none());
        assert_eq!(error_code, DecoderError::IncompleteCborData);
    }
}

// While RFC 7049 allows CBOR map keys with all types, the decoder only supports
// unsigned integer and string keys.
#[test]
fn test_unsupported_map_key_format_error() {
    let map_with_uint_key: &[u8] = &[
        0xa2, // map of 2 pairs
        0x82, 0x01, 0x02, // invalid key : [1, 2]
        0x02, // value : 2
        0x61, 0x64, // key : "d"
        0x03, // value : 3
    ];
    let (value, error_code) = read_with_error(map_with_uint_key, CBOR_MAX_DEPTH);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::IncorrectMapKeyType);
}

#[test]
fn test_unknown_additional_info_error() {
    let unknown_additional_info_list: Vec<Vec<u8>> = vec![
        // "IETF" encoded with major type 3 and additional info of 28.
        vec![0x7C, 0x49, 0x45, 0x54, 0x46],
        // "\"\\" encoded with major type 3 and additional info of 29.
        vec![0x7D, 0x22, 0x5c],
        // "\xc3\xbc" encoded with major type 3 and additional info of 30.
        vec![0x7E, 0xc3, 0xbc],
        // "\xe6\xb0\xb4" encoded with major type 3 and additional info of 31.
        vec![0x7F, 0xe6, 0xb0, 0xb4],
        // Major type 7, additional information 28: unassigned.
        vec![0xFC],
        // Major type 7, additional information 29: unassigned.
        vec![0xFD],
        // Major type 7, additional information 30: unassigned.
        vec![0xFE],
        // Major type 7, additional information 31: "break" stop code.
        vec![0xFF],
    ];
    for incorrect_cbor in &unknown_additional_info_list {
        let (value, error_code) = read_with_error(incorrect_cbor, CBOR_MAX_DEPTH);
        assert!(value.is_none());
        assert_eq!(error_code, DecoderError::UnknownAdditionalInfo);
    }
}

#[test]
fn test_too_much_nesting_error() {
    let zero_depth_cbor_list: Vec<Vec<u8>> = vec![
        // Unsigned int with value 100.
        vec![0x18, 0x64],
        // CBOR bytestring of length 4.
        vec![0x44, 0x01, 0x02, 0x03, 0x04],
        // CBOR string of "IETF".
        vec![0x64, 0x49, 0x45, 0x54, 0x46],
        // Empty CBOR array.
        vec![0x80],
        // Empty CBOR map.
        vec![0xa0],
    ];
    for zero_depth_data in &zero_depth_cbor_list {
        let (value, error_code) = read_with_error(zero_depth_data, 0);
        assert!(value.is_some());
        assert_eq!(error_code, DecoderError::CborNoError);
    }

    // A structure with a nesting depth of 2: {"a": 1, "b": [2, 3]}.
    let nested_cbor_data: &[u8] = &[
        0xa2, // map of 2 pairs
        0x61, 0x61, // "a"
        0x01, //
        0x61, 0x62, // "b"
        0x82, // array with 2 elements
        0x02, 0x03,
    ];

    let (value, error_code) = read_with_error(nested_cbor_data, 1);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::TooMuchNesting);

    let (value, error_code) = read_with_error(nested_cbor_data, 2);
    assert!(value.is_some());
    assert_eq!(error_code, DecoderError::CborNoError);
}

#[test]
fn test_out_of_order_key_error() {
    let maps_with_unsorted_keys: Vec<Vec<u8>> = vec![
        // Two keys with the same major type and length, out of order.
        vec![0xa2, 0x61, 0x62, 0x61, 0x42, 0x61, 0x61, 0x61, 0x45],
        // Two keys with different major types: the integer 1000 sorts first.
        vec![0xa2, 0x61, 0x62, 0x02, 0x19, 0x03, 0xe8, 0x61, 0x61],
        // Two keys of the same major type; 1000 is longer than 10.
        vec![0xa2, 0x19, 0x03, 0xe8, 0x61, 0x61, 0x0a, 0x61, 0x62],
        // Two text string keys; "aa" is longer than "b".
        vec![0xa2, 0x62, b'a', b'a', 0x02, 0x61, b'b', 0x01],
        // Two byte string keys; "xx" is longer than "y".
        vec![0xa2, 0x42, b'x', b'x', 0x02, 0x41, b'y', 0x01],
    ];
    for unsorted_map in &maps_with_unsorted_keys {
        let (value, error_code) = read_with_error(unsorted_map, CBOR_MAX_DEPTH);
        assert!(value.is_none());
        assert_eq!(error_code, DecoderError::OutOfOrderOrDuplicateKey);
    }
}

#[test]
fn test_out_of_order_key_error_with_duplicate_keys() {
    let maps_with_unsorted_keys: Vec<Vec<u8>> = vec![
        // Three keys of the same major type and length, with a duplicate.
        vec![
            0xa3, 0x61, 0x62, 0x61, 0x42, 0x61, 0x61, 0x61, 0x45, 0x61, 0x62, 0x61, 0x42,
        ],
        // Three byte string keys, with a duplicate "y".
        vec![
            0xa3, 0x42, b'x', b'x', 0x02, 0x41, b'y', 0x01, 0x41, b'y', 0x02,
        ],
        // Three pairs, with "a" duplicated and out of order.
        vec![0xa3, 0x61, 0x61, 0x01, 0x61, 0x62, 0x02, 0x61, 0x61, 0x03],
    ];
    for unsorted_map in &maps_with_unsorted_keys {
        let (value, error_code) = read_with_error(unsorted_map, CBOR_MAX_DEPTH);
        assert!(value.is_none());
        assert_eq!(error_code, DecoderError::OutOfOrderOrDuplicateKey);
    }
}

#[test]
fn test_duplicate_key_error() {
    let map_with_duplicate_key: Vec<u8> = vec![
        0xa6, // map of 6 pairs
        0x60, 0x61, 0x2e, // "" : "."
        0x61, 0x62, 0x61, 0x42, // "b" : "B"
        0x61, 0x62, 0x61, 0x43, // "b" (duplicate key) : "C"
        0x61, 0x64, 0x61, 0x44, // "d" : "D"
        0x61, 0x65, 0x61, 0x44, // "e" : "D"
        0x62, 0x61, 0x61, 0x62, 0x41, 0x41, // "aa" : "AA"
    ];
    let (value, error_code) = read_with_error(&map_with_duplicate_key, CBOR_MAX_DEPTH);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::OutOfOrderOrDuplicateKey);
}

// Leveraging Markus Kuhn's UTF-8 decoder stress test. See
// http://www.cl.cam.ac.uk/~mgk25/ucs/examples/UTF-8-test.txt for details.
#[test]
fn test_incorrect_string_encoding_error() {
    let utf8_character_encodings: Vec<Vec<u8>> = vec![
        // The UTF-8 encoding of U+D7FF (section 2.3.1 of the stress test).
        vec![0x63, 0xED, 0x9F, 0xBF],
        // The UTF-8 encoding of U+E000 (section 2.3.2 of the stress test).
        vec![0x63, 0xEE, 0x80, 0x80],
        // The UTF-8 encoding of U+FFFD (section 2.3.3 of the stress test).
        vec![0x63, 0xEF, 0xBF, 0xBD],
    ];
    for cbor_byte in &utf8_character_encodings {
        let (value, error_code) = read_with_error(cbor_byte, CBOR_MAX_DEPTH);
        assert!(value.is_some());
        assert_eq!(error_code, DecoderError::CborNoError);
    }

    // Incorrect UTF-8 encoding referenced by section 3.5.3 of the stress test.
    let impossible_utf_byte: &[u8] = &[0x64, 0xfe, 0xfe, 0xff, 0xff];
    let (value, error_code) = read_with_error(impossible_utf_byte, CBOR_MAX_DEPTH);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::InvalidUtf8);
}

#[test]
fn test_extraneous_cbor_data_error() {
    let zero_padded_cbor_list: Vec<Vec<u8>> = vec![
        // 1 extra byte after a 2-byte unsigned int.
        vec![0x19, 0x03, 0x05, 0x00],
        // 1 extra byte after a 4-byte cbor byte array.
        vec![0x44, 0x01, 0x02, 0x03, 0x04, 0x00],
        // 1 extra byte after a 4-byte string.
        vec![0x64, 0x49, 0x45, 0x54, 0x46, 0x00],
        // 1 extra byte after CBOR array of length 2.
        vec![0x82, 0x01, 0x02, 0x00],
        // 1 extra key value pair after CBOR map of size 2.
        vec![0xa1, 0x61, 0x63, 0x02, 0x61, 0x64, 0x03],
    ];
    for extraneous_cbor_data in &zero_padded_cbor_list {
        let (value, error_code) = read_with_error(extraneous_cbor_data, CBOR_MAX_DEPTH);
        assert!(value.is_none());
        assert_eq!(error_code, DecoderError::ExtraneousData);
    }
}

#[test]
fn test_unsupported_simple_value() {
    let unsupported_simple_values: Vec<Vec<u8>> = vec![
        // Simple value (0, unassigned).
        vec![0xE0],
        // Simple value (19, unassigned).
        vec![0xF3],
        // Simple value (24, reserved).
        vec![0xF8, 0x18],
        // Simple value (28, reserved).
        vec![0xF8, 0x1C],
        // Simple value (29, reserved).
        vec![0xF8, 0x1D],
        // Simple value (30, reserved).
        vec![0xF8, 0x1E],
        // Simple value (31, reserved).
        vec![0xF8, 0x1F],
        // Simple value (32, unassigned).
        vec![0xF8, 0x20],
        // Simple value (255, unassigned).
        vec![0xF8, 0xFF],
    ];
    for unsupported_simple_val in &unsupported_simple_values {
        let (value, error_code) = read_with_error(unsupported_simple_val, CBOR_MAX_DEPTH);
        assert!(value.is_none());
        assert_eq!(error_code, DecoderError::UnsupportedSimpleValue);
    }
}

#[test]
fn test_map_key_is_unsupported_simple_value() {
    let map_with_unsupported_simple_value_key: &[u8] = &[
        0xa1, // map of 1 pair
        0xf0, // key : simple value 16 (unassigned/unsupported)
        0x02, // value : 2
    ];
    let (value, error_code) =
        read_with_error(map_with_unsupported_simple_value_key, CBOR_MAX_DEPTH);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::IncorrectMapKeyType);
}

#[test]
fn test_map_value_is_unsupported_simple_value() {
    let map_with_unsupported_simple_value_value: &[u8] = &[
        0xa1, // map of 1 pair
        0x02, // key : 2
        0xf0, // value : simple value 16 (unassigned/unsupported)
    ];
    let (value, error_code) =
        read_with_error(map_with_unsupported_simple_value_value, CBOR_MAX_DEPTH);
    assert!(value.is_none());
    assert_eq!(error_code, DecoderError::UnsupportedSimpleValue);
}

#[test]
fn test_super_long_content_dont_crash() {
    let test_cases: Vec<Vec<u8>> = vec![
        // CBOR array of 0xffffffffffffffff elements.
        vec![0x9b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        // CBOR map of 0xffffffffffffffff pairs.
        vec![0xbb, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    ];
    for test_case in &test_cases {
        let (value, error_code) = read_with_error(test_case, CBOR_MAX_DEPTH);
        assert!(value.is_none());
        assert_eq!(error_code, DecoderError::IncompleteCborData);
    }
}

#[test]
fn allow_invalid_utf8() {
    let invalid_utf8: &[u8] = &[
        0xa1, // map of length 1
        0x61, b'x', // "x"
        0x81, // array of length 1
        0xa2, // map of length 2
        0x61, b'y', // "y"
        0x62, 0xe2, 0x80, // invalid UTF-8 value
        0x61, b'z', // "z"
        0x61, b'.', // "."
    ];

    let mut error = DecoderError::CborNoError;
    let mut config = Config {
        error_code_out: Some(&mut error),
        ..Config::default()
    };
    assert!(Reader::read_with_config(invalid_utf8, &mut config).is_none());
    assert_eq!(
        *config.error_code_out.as_deref().expect("set"),
        DecoderError::InvalidUtf8
    );

    config.allow_invalid_utf8 = true;
    let value = Reader::read_with_config(invalid_utf8, &mut config).expect("value");
    assert_eq!(
        *config.error_code_out.as_deref().expect("set"),
        DecoderError::CborNoError
    );
    let x = value.get_map().get(&s("x")).expect("x");
    let invalid_value = x.get_array()[0].get_map().get(&s("y")).expect("y");
    assert!(invalid_value.is_invalid_utf8());
    assert_eq!(invalid_value.get_invalid_utf8(), &[0xe2, 0x80]);

    // An invalid UTF-8 map key is rejected even with `allow_invalid_utf8`.
    let invalid_utf8_in_map_key: &[u8] = &[
        0xa1, // map of length 1
        0x62, 0xe2, 0x80, // invalid UTF-8 map key
        0x61, b'.', // "."
    ];
    assert!(config.allow_invalid_utf8);
    assert!(Reader::read_with_config(invalid_utf8_in_map_key, &mut config).is_none());
    assert_eq!(
        *config.error_code_out.as_deref().expect("set"),
        DecoderError::InvalidUtf8
    );
}

#[test]
fn test_empty_span_input_error() {
    verify_decoder_error(&[], DecoderError::IncompleteCborData, CBOR_MAX_DEPTH);
}

#[test]
fn test_default_max_nesting_level_boundary() {
    // A nested array with exactly 16 layers: [[...[[1]]...]].
    let mut depth_16 = vec![0x81; 16];
    depth_16.push(0x01);
    assert!(read(&depth_16).is_some());

    // Depth 17 fails with TOO_MUCH_NESTING under the default limit.
    let mut depth_17 = vec![0x81; 17];
    depth_17.push(0x01);
    verify_decoder_error(&depth_17, DecoderError::TooMuchNesting, CBOR_MAX_DEPTH);

    // A max_nesting_level outside [0, kCBORMaxDepth] fails even on a scalar.
    let simple_int = [0x01];
    verify_decoder_error(
        &simple_int,
        DecoderError::TooMuchNesting,
        CBOR_MAX_DEPTH + 1,
    );
    verify_decoder_error(&simple_int, DecoderError::TooMuchNesting, -1);
}

// The C++ UMA samples are checked with HistogramTester. Here the samples are
// read from the thread's histograms, which each test thread starts empty.

#[test]
fn metrics_recorded_on_success() {
    crate::reset_uma_histograms();
    let histograms = uma_histograms();
    let valid_cbor = [0x01]; // Integer 1
    assert!(read(&valid_cbor).is_some());

    assert_eq!(histograms.samples("CBOR.Read.Result"), vec![0]);
    assert_eq!(histograms.samples("CBOR.Read.Size"), vec![1]);
    assert_eq!(histograms.total("CBOR.Read.Duration"), 1);
}

#[test]
fn metrics_recorded_on_error() {
    crate::reset_uma_histograms();
    let histograms = uma_histograms();
    let invalid_cbor = [0x18]; // Incomplete 1-byte int
    let mut error = DecoderError::CborNoError;
    let mut config = Config {
        error_code_out: Some(&mut error),
        ..Config::default()
    };
    assert!(Reader::read_with_config(&invalid_cbor, &mut config).is_none());
    assert_eq!(error, DecoderError::IncompleteCborData);

    assert_eq!(
        histograms.samples("CBOR.Read.Result"),
        vec![DecoderError::IncompleteCborData as i64]
    );
    assert_eq!(histograms.samples("CBOR.Read.Size"), vec![1]);
    assert_eq!(histograms.total("CBOR.Read.Duration"), 1);
}

#[test]
fn metrics_not_recorded_when_parser_is_selected_explicitly() {
    crate::reset_uma_histograms();
    let histograms = uma_histograms();
    let valid_cbor = [0x01]; // Integer 1

    // Selecting a parser opts out of the experiment, so nothing is recorded.
    for use_rust in [Some(true), Some(false)] {
        let mut config = Config {
            use_rust,
            ..Config::default()
        };
        assert!(Reader::read_with_config(&valid_cbor, &mut config).is_some());
    }

    assert!(histograms.samples("CBOR.Read.Result").is_empty());
    assert!(histograms.samples("CBOR.Read.Size").is_empty());
    assert!(histograms.samples("CBOR.Read.Duration").is_empty());
}
