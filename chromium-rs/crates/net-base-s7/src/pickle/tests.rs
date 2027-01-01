// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/pickle_unittest.cc`.
//!
//! The containers of the C++ test map to the Rust types of the same format:
//! `base::flat_set` and `std::set` to `BTreeSet`, `std::unordered_set` to
//! `HashSet`, `std::deque` to `VecDeque`, `std::list` to `LinkedList`,
//! `absl::InlinedVector` to `Vec`. The multi-containers (`std::multiset`,
//! `std::multimap`, `std::unordered_multiset`, `std::unordered_multimap`) have
//! no Rust type, and their sequences are written as `Vec`s, which have the same
//! pickle format. `char` is `i8`, which is one byte in the pickle.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, LinkedList, VecDeque};
use std::fmt::Debug;

use chromium_base::pickle::{Pickle, PickleIterator};
use sandbox_linux_s3::pickle_traits::round_up;
use third_party_api::icu::Idna;
use url_parse_s1::gurl;
use url_s3::origin::Origin;

use super::*;

/// Writes `value` with `write_to_pickle` and returns the pickle bytes.
fn pickle_bytes_of<T: PickleTraits>(value: &T) -> Vec<u8> {
    let mut pickle = Pickle::new();
    write_to_pickle(&mut pickle, value);
    pickle.as_bytes()
}

/// `PerformRoundTripTest`: writes `value`, reads it back and compares.
fn perform_round_trip_test<T: PickleTraits + PartialEq + Debug>(value: &T) {
    let mut pickle = Pickle::new();
    write_to_pickle(&mut pickle, value);
    assert_eq!(
        read_value_from_complete_pickle::<T>(&pickle).as_ref(),
        Some(value)
    );
}

/// Calls `$m` with each value of `TestData()`, in the order of the C++ test.
macro_rules! for_each_test_value {
    ($m:ident) => {
        $m!(true);
        $m!(false);
        $m!(123i32);
        $m!(0xFFFF_FFFFu32);
        $m!(-42i32);
        $m!(0u8);
        $m!(b"five".to_vec());
        $m!(vec![1i32, 2, 3]);
        $m!(vec![b"foo".to_vec(), b"bar".to_vec()]);
        $m!(Some(42i32));
        $m!(Some(b"hello".to_vec()));
        $m!((1i32, b'a' as i8));
        $m!((1i32, b'a' as i8, 2i32));
        $m!(BTreeMap::from([
            (b"foo".to_vec(), LinkedList::from([1i16, 2, 3])),
            (b"bar".to_vec(), LinkedList::new()),
            (Vec::new(), LinkedList::from([0x7fffi16])),
        ]));
        $m!(BTreeSet::from([1u64, 2, 3, 4, 5, 6, 7, 8, 9, 10]));
        $m!(BTreeMap::from([
            (b"foo".to_vec(), vec![b"bar".to_vec(), b"baz".to_vec()]),
            (Vec::new(), vec![b"qux".to_vec(), b"quux".to_vec()]),
        ]));
        $m!(vec![b'a' as i8, b'c' as i8]);
        $m!(vec![1u8, 2, 3]);
        $m!(VecDeque::from([1i16, -1]));
        $m!(vec![true, false, true]);
        $m!(vec![1i8, 2, 3, 4]);
        $m!(BTreeSet::from([81i64, 12, 17]));
        $m!(HashSet::<i64>::from([9, 3, 6]));
        $m!(HashMap::<i32, Vec<u8>>::from([
            (1, b"foo".to_vec()),
            (2, b"bar".to_vec()),
            (3, b"baz".to_vec()),
        ]));
        $m!(vec![1u32, 1, 1, 2, 2]);
        $m!(vec![
            (b"foo".to_vec(), 1i32),
            (b"foo".to_vec(), 2),
            (b"foot".to_vec(), 3),
        ]);
        $m!(vec![1i32, 2, 3, 4, 5, 6, 1, 2, 3]);
        $m!(vec![(1i32, 2i32), (1, 3)]);
        $m!((1i32, 2i32));
        $m!(Some(3i32));
        $m!(BTreeMap::from([
            (b'f' as i8, b"foo".to_vec()),
            (b'b' as i8, b"bar".to_vec()),
        ]));
        $m!(vec![
            b'n' as u16,
            b'i' as u16,
            b'c' as u16,
            b'o' as u16,
            b'd' as u16,
            b'e' as u16
        ]);
    };
}

/// The values of `TestData()` that are 4 bytes or less in the C++ test, which
/// are skipped by `RejectPickleWithTooLittleData`.
macro_rules! for_each_large_test_value {
    ($m:ident) => {
        $m!(b"five".to_vec());
        $m!(vec![1i32, 2, 3]);
        $m!(vec![b"foo".to_vec(), b"bar".to_vec()]);
        $m!(Some(42i32));
        $m!(Some(b"hello".to_vec()));
        $m!((1i32, b'a' as i8));
        $m!((1i32, b'a' as i8, 2i32));
        $m!(BTreeMap::from([
            (b"foo".to_vec(), LinkedList::from([1i16, 2, 3])),
            (b"bar".to_vec(), LinkedList::new()),
            (Vec::new(), LinkedList::from([0x7fffi16])),
        ]));
        $m!(BTreeSet::from([1u64, 2, 3, 4, 5, 6, 7, 8, 9, 10]));
        $m!(vec![b'a' as i8, b'c' as i8]);
        $m!(vec![1u8, 2, 3]);
        $m!(VecDeque::from([1i16, -1]));
        $m!(vec![true, false, true]);
        $m!(vec![1i8, 2, 3, 4]);
        $m!(BTreeSet::from([81i64, 12, 17]));
        $m!(HashSet::<i64>::from([9, 3, 6]));
        $m!(HashMap::<i32, Vec<u8>>::from([
            (1, b"foo".to_vec()),
            (2, b"bar".to_vec()),
            (3, b"baz".to_vec()),
        ]));
        $m!(vec![1u32, 1, 1, 2, 2]);
        $m!(vec![
            (b"foo".to_vec(), 1i32),
            (b"foo".to_vec(), 2),
            (b"foot".to_vec(), 3),
        ]);
        $m!(vec![1i32, 2, 3, 4, 5, 6, 1, 2, 3]);
        $m!(vec![(1i32, 2i32), (1, 3)]);
        $m!((1i32, 2i32));
        $m!(Some(3i32));
        $m!(BTreeMap::from([
            (b'f' as i8, b"foo".to_vec()),
            (b'b' as i8, b"bar".to_vec()),
        ]));
        $m!(vec![
            b'n' as u16,
            b'i' as u16,
            b'c' as u16,
            b'o' as u16,
            b'd' as u16,
            b'e' as u16
        ]);
    };
}

/// Writes an `i64` with `base::Pickle::WriteInt64`, which is 8 bytes.
fn write_int64(pickle: &mut Pickle, value: i64) {
    pickle.write_bytes(&value.to_le_bytes());
}

#[test]
fn pickle_read_compatible_bool() {
    let mut pickle = Pickle::new();
    pickle.write_bool(true);
    let mut iter = pickle.iter();
    assert_eq!(read_value_from_pickle::<bool>(&mut iter), Some(true));
}

#[test]
fn pickle_write_compatible_bool() {
    let mut pickle1 = Pickle::new();
    pickle1.write_bool(true);
    assert_eq!(pickle_bytes_of(&true), pickle1.as_bytes());
}

#[test]
fn pickle_read_compatible_int() {
    let mut pickle = Pickle::new();
    pickle.write_int(123);
    let mut iter = pickle.iter();
    assert_eq!(read_value_from_pickle::<i32>(&mut iter), Some(123));
}

#[test]
fn pickle_write_compatible_int() {
    let mut pickle1 = Pickle::new();
    pickle1.write_int(123);
    assert_eq!(pickle_bytes_of(&123i32), pickle1.as_bytes());
}

#[test]
fn pickle_read_compatible_u_int16() {
    let mut pickle = Pickle::new();
    pickle.write_u16(123);
    let mut iter = pickle.iter();
    assert_eq!(read_value_from_pickle::<u16>(&mut iter), Some(123));
}

#[test]
fn pickle_write_compatible_u_int16() {
    let mut pickle1 = Pickle::new();
    pickle1.write_u16(123);
    assert_eq!(pickle_bytes_of(&123u16), pickle1.as_bytes());
}

#[test]
fn pickle_read_compatible_u_int32() {
    let mut pickle = Pickle::new();
    pickle.write_u32(0xFFFF_FFFF);
    let mut iter = pickle.iter();
    assert_eq!(read_value_from_pickle::<u32>(&mut iter), Some(0xFFFF_FFFF));
}

#[test]
fn pickle_write_compatible_u_int32() {
    let mut pickle1 = Pickle::new();
    pickle1.write_u32(0xFFFF_FFFF);
    assert_eq!(pickle_bytes_of(&0xFFFF_FFFFu32), pickle1.as_bytes());
}

#[test]
fn pickle_read_compatible_int64() {
    let mut pickle = Pickle::new();
    write_int64(&mut pickle, -42);
    let mut iter = pickle.iter();
    assert_eq!(read_value_from_pickle::<i64>(&mut iter), Some(-42));
}

#[test]
fn pickle_write_compatible_int64() {
    let mut pickle1 = Pickle::new();
    write_int64(&mut pickle1, -42);
    assert_eq!(pickle_bytes_of(&-42i64), pickle1.as_bytes());
}

#[test]
fn pickle_read_compatible_u_int64() {
    let mut pickle = Pickle::new();
    pickle.write_u64(77);
    let mut iter = pickle.iter();
    assert_eq!(read_value_from_pickle::<u64>(&mut iter), Some(77));
}

#[test]
fn pickle_write_compatible_u_int64() {
    let mut pickle1 = Pickle::new();
    pickle1.write_u64(77);
    assert_eq!(pickle_bytes_of(&77u64), pickle1.as_bytes());
}

#[test]
fn pickle_read_compatible_string() {
    let mut pickle = Pickle::new();
    pickle.write_string(b"walla");
    let mut iter = pickle.iter();
    assert_eq!(
        read_value_from_pickle::<Vec<u8>>(&mut iter),
        Some(b"walla".to_vec())
    );
}

#[test]
fn pickle_write_compatible_string() {
    let mut pickle1 = Pickle::new();
    pickle1.write_string(b"walla");
    assert_eq!(pickle_bytes_of(&b"walla".to_vec()), pickle1.as_bytes());
}

#[test]
fn round_trip() {
    macro_rules! check {
        ($value:expr) => {
            perform_round_trip_test(&$value);
        };
    }
    for_each_test_value!(check);
}

#[test]
fn read_values_from_pickle_reads_a_tuple() {
    let mut pickle = Pickle::new();
    write_to_pickle!(&mut pickle, 1i32, b"foo".to_vec(), b'a' as i8);
    let result = read_values_from_complete_pickle::<(i32, Vec<u8>, i8)>(&pickle);
    assert_eq!(result, Some((1, b"foo".to_vec(), b'a' as i8)));
}

#[test]
fn round_trip_tuple() {
    // The C++ test writes one tuple of every test value. The tuples of this
    // port have at most twelve elements, so the values are in three tuples
    // that are nested in one.
    let first = (
        true,
        false,
        123i32,
        0xFFFF_FFFFu32,
        -42i32,
        0u8,
        b"five".to_vec(),
        vec![1i32, 2, 3],
        vec![b"foo".to_vec(), b"bar".to_vec()],
        Some(42i32),
        Some(b"hello".to_vec()),
        (1i32, b'a' as i8),
    );
    let second = (
        (1i32, b'a' as i8, 2i32),
        BTreeMap::from([
            (b"foo".to_vec(), LinkedList::from([1i16, 2, 3])),
            (b"bar".to_vec(), LinkedList::new()),
            (Vec::new(), LinkedList::from([0x7fffi16])),
        ]),
        BTreeSet::from([1u64, 2, 3, 4, 5, 6, 7, 8, 9, 10]),
        BTreeMap::from([
            (b"foo".to_vec(), vec![b"bar".to_vec(), b"baz".to_vec()]),
            (Vec::new(), vec![b"qux".to_vec(), b"quux".to_vec()]),
        ]),
        vec![b'a' as i8, b'c' as i8],
        vec![1u8, 2, 3],
        VecDeque::from([1i16, -1]),
        vec![true, false, true],
        vec![1i8, 2, 3, 4],
        BTreeSet::from([81i64, 12, 17]),
        HashSet::<i64>::from([9, 3, 6]),
    );
    let third = (
        HashMap::<i32, Vec<u8>>::from([
            (1, b"foo".to_vec()),
            (2, b"bar".to_vec()),
            (3, b"baz".to_vec()),
        ]),
        vec![1u32, 1, 1, 2, 2],
        vec![
            (b"foo".to_vec(), 1i32),
            (b"foo".to_vec(), 2),
            (b"foot".to_vec(), 3),
        ],
        vec![1i32, 2, 3, 4, 5, 6, 1, 2, 3],
        vec![(1i32, 2i32), (1, 3)],
        (1i32, 2i32),
        Some(3i32),
        BTreeMap::from([(b'f' as i8, b"foo".to_vec()), (b'b' as i8, b"bar".to_vec())]),
        vec![
            b'n' as u16,
            b'i' as u16,
            b'c' as u16,
            b'o' as u16,
            b'd' as u16,
            b'e' as u16,
        ],
    );
    perform_round_trip_test(&(first, second, third));
}

/// Reads a value of the same type as `value` from `pickle`, as
/// `ReadValueFromPickle<T>(pickle)` does in the C++ test.
fn read_complete_like<T: PickleTraits>(_value: &T, pickle: &Pickle) -> Option<T> {
    read_value_from_complete_pickle::<T>(pickle)
}

#[test]
fn reject_empty_pickle() {
    macro_rules! reject_empty {
        ($value:expr) => {{
            let value = $value;
            let pickle = Pickle::new();
            assert_eq!(read_complete_like(&value, &pickle), None);
        }};
    }
    for_each_test_value!(reject_empty);
}

#[test]
fn reject_pickle_with_too_little_data() {
    macro_rules! reject_short {
        ($value:expr) => {{
            let value = $value;
            let mut pickle = Pickle::new();
            write_to_pickle!(&mut pickle, b'a' as i8);
            assert_eq!(read_complete_like(&value, &pickle), None);
        }};
    }
    // The values of the C++ test that are 4 bytes or less are skipped, and
    // the others are read from a pickle with one `char`.
    for_each_large_test_value!(reject_short);
}

#[test]
fn estimate_pickle_size_of_values() {
    macro_rules! check {
        ($value:expr) => {{
            let value = $value;
            let mut pickle = Pickle::new();
            write_to_pickle(&mut pickle, &value);
            assert_eq!(pickle.payload_size(), estimate_pickle_size(&value));
        }};
    }
    for_each_test_value!(check);
}

#[test]
fn estimate_pickle_size_multiple_values() {
    let i = 3i32;
    let s = b"word".to_vec();
    let b = true;
    assert_eq!(
        sandbox_linux_s3::estimate_pickle_size!(i, s, b),
        estimate_pickle_size(&i) + estimate_pickle_size(&s) + estimate_pickle_size(&b)
    );
}

/// The type of the fuzz test of the C++ file: a set of tuples with a bool, an
/// optional int, a vector of strings and a vector of uint16.
type FuzzType = BTreeSet<(bool, Option<i32>, Vec<Vec<u8>>, Vec<u16>)>;

fn fuzz_round_trip(value: &FuzzType) {
    let mut pickle = Pickle::new();
    write_to_pickle(&mut pickle, value);
    assert_eq!(
        read_value_from_complete_pickle::<FuzzType>(&pickle).as_ref(),
        Some(value)
    );
}

/// `FUZZ_TEST(PickleTest, FuzzRoundTrip)`. This port runs the round trip over
/// a fixed set of values, and does not fuzz.
#[test]
fn fuzz_round_trip_over_fixed_values() {
    fuzz_round_trip(&FuzzType::new());
    fuzz_round_trip(&BTreeSet::from([(true, None, Vec::new(), Vec::new())]));
    fuzz_round_trip(&BTreeSet::from([
        (
            false,
            Some(-1),
            vec![b"a".to_vec(), Vec::new()],
            vec![0xFFFF, 0],
        ),
        (
            true,
            Some(i32::MIN),
            vec![vec![0xFF, 0x00, 0xFE]],
            vec![1, 2, 3],
        ),
        (true, None, Vec::new(), vec![0x8000]),
    ]));
}

// Tests for user-defined serialization.

#[derive(Debug, PartialEq)]
struct MyHostPortPair {
    host: Vec<u8>,
    port: u16,
}

impl MyHostPortPair {
    fn new(host: &[u8], port: u16) -> Self {
        Self {
            host: host.to_vec(),
            port,
        }
    }
}

impl PickleTraits for MyHostPortPair {
    fn serialize(&self, pickle: &mut Pickle) {
        write_to_pickle!(pickle, self.host, self.port);
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let (host, port) = read_values_from_pickle::<(Vec<u8>, u16)>(iter)?;
        Some(MyHostPortPair { host, port })
    }

    fn pickle_size(&self) -> usize {
        estimate_pickle_size(&self.host) + estimate_pickle_size(&self.port)
    }
}

#[derive(Debug, Default, PartialEq)]
struct MyHeaders {
    headers: Vec<(Vec<u8>, Vec<u8>)>,
}

impl MyHeaders {
    fn add(&mut self, name: &[u8], value: &[u8]) {
        self.headers.push((name.to_vec(), value.to_vec()));
    }
}

impl PickleTraits for MyHeaders {
    fn serialize(&self, pickle: &mut Pickle) {
        write_to_pickle(pickle, &self.headers);
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let mut headers = Vec::new();
        if !read_pickle_into(iter, &mut headers) {
            return None;
        }
        Some(MyHeaders { headers })
    }

    fn pickle_size(&self) -> usize {
        estimate_pickle_size(&self.headers)
    }
}

#[derive(Debug, PartialEq)]
struct MyHttpVersion {
    major: u16,
    minor: u16,
}

/// `kPickleAsBytes<MyHttpVersion>`: the two `uint16_t` are written as their
/// bytes, 4 in all.
impl PickleTraits for MyHttpVersion {
    const AS_BYTES_SIZE: Option<usize> = Some(4);

    fn serialize(&self, pickle: &mut Pickle) {
        let mut bytes = [0u8; 4];
        bytes[..2].copy_from_slice(&self.major.to_le_bytes());
        bytes[2..].copy_from_slice(&self.minor.to_le_bytes());
        pickle.write_bytes(&bytes);
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let bytes = iter.read_bytes(4)?;
        Some(MyHttpVersion {
            major: u16::from_le_bytes([bytes[0], bytes[1]]),
            minor: u16::from_le_bytes([bytes[2], bytes[3]]),
        })
    }

    fn pickle_size(&self) -> usize {
        round_up(4)
    }
}

#[test]
fn my_host_port_pair() {
    let pair = MyHostPortPair::new(b"foo", 42);
    perform_round_trip_test(&pair);
}

#[test]
fn my_headers() {
    let mut headers = MyHeaders::default();
    headers.add(b"User-Agent", b"Mozilla/5.0");
    headers.add(b"Content-Type", b"application/octet-stream");
    perform_round_trip_test(&headers);
}

#[test]
fn my_http_version() {
    let version = MyHttpVersion { major: 1, minor: 2 };
    perform_round_trip_test(&version);
}

/// `IDNA` for the origins of this test. The origins are built from ASCII
/// hosts, so no conversion is needed.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// `PickleTraits<url::Origin>` from `net/base/pickle_url_types.h`. The C++
/// header is not in a slice, so its code is in this test module, in a type of
/// its own because of the orphan rule.
#[derive(Debug, PartialEq)]
struct PickledOrigin(Origin);

impl PickleTraits for PickledOrigin {
    fn serialize(&self, pickle: &mut Pickle) {
        let is_opaque = self.0.opaque();
        write_to_pickle(pickle, &is_opaque);
        if !is_opaque {
            write_to_pickle!(
                pickle,
                self.0.scheme().to_vec(),
                self.0.host().to_vec(),
                self.0.port()
            );
        }
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let is_opaque = read_value_from_pickle::<bool>(iter)?;
        if is_opaque {
            return Some(PickledOrigin(Origin::new()));
        }
        let (scheme, host, port) = {
            let mut values = (Vec::<u8>::new(), Vec::<u8>::new(), 0u16);
            if !read_pickle_into(iter, &mut values) {
                return None;
            }
            values
        };
        // Despite the alarming name, this is safe because it checks that
        // `scheme` and `host` are valid.
        Origin::unsafely_create_tuple_origin_without_normalization(&NoIdna, &scheme, &host, port)
            .map(PickledOrigin)
    }

    fn pickle_size(&self) -> usize {
        let is_opaque = self.0.opaque();
        if is_opaque {
            estimate_pickle_size(&is_opaque)
        } else {
            estimate_pickle_size(&is_opaque)
                + estimate_pickle_size(&self.0.scheme().to_vec())
                + estimate_pickle_size(&self.0.host().to_vec())
                + estimate_pickle_size(&self.0.port())
        }
    }
}

/// `url::Origin::Create(GURL(url))`, with the UrlFunctions of the URL parser.
fn origin_of(url: &str) -> Origin {
    let deps = url_parse_s1::Url::default();
    Origin::create(&deps, &gurl(url))
}

#[test]
fn url_origin() {
    let origin1 = origin_of("https://example.com:443");
    perform_round_trip_test(&PickledOrigin(origin1.clone()));

    let mut pickle1 = Pickle::new();
    write_to_pickle(&mut pickle1, &PickledOrigin(origin1.clone()));
    assert_eq!(
        pickle1.payload_size(),
        estimate_pickle_size(&PickledOrigin(origin1))
    );

    let origin2 = origin_of("http://example.org");
    perform_round_trip_test(&PickledOrigin(origin2.clone()));

    let mut pickle2 = Pickle::new();
    write_to_pickle(&mut pickle2, &PickledOrigin(origin2.clone()));
    assert_eq!(
        pickle2.payload_size(),
        estimate_pickle_size(&PickledOrigin(origin2))
    );

    // Test opaque origin.
    let opaque_origin = Origin::new();
    let mut pickle3 = Pickle::new();
    write_to_pickle(&mut pickle3, &PickledOrigin(opaque_origin.clone()));
    assert_eq!(
        pickle3.payload_size(),
        estimate_pickle_size(&PickledOrigin(opaque_origin))
    );

    let mut iter = pickle3.iter();
    let deserialized = read_value_from_pickle::<PickledOrigin>(&mut iter);
    let deserialized = deserialized.expect("the opaque origin reads back");
    assert!(deserialized.0.opaque());
}
