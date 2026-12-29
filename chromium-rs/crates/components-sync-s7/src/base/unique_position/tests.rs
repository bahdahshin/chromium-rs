// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `components/sync/base/unique_position_unittest.cc`.

use std::cmp::Ordering;

use chromium_base::token::{Random, SystemRandom};
use chromium_proto::components::sync::protocol::unique_position::UniquePosition as ProtoUniquePosition;
use chromium_proto::wire::Message;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};
use third_party_api::Decompressor;

use super::{Suffix, UniquePosition, COMPRESS_BYTES_THRESHOLD, SUFFIX_LENGTH};

/// The primitives of the tests. Only SHA-1 is used, and it is the real one.
struct ReferencePrimitives;

/// A SHA-1 in progress, which collects its input.
#[derive(Clone)]
struct ReferenceSha1 {
    data: Vec<u8>,
}

impl HashState for ReferenceSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }
    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::Sha1, &self.data)
    }
    fn digest_size(&self) -> usize {
        20
    }
    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(self.clone())
    }
}

impl ObsoletePrimitives for ReferencePrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 { data: Vec::new() })
    }
    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }
    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by these tests")
    }
}

/// A decompressor that is never called: the positions of these tests are not
/// gzip-compressed.
struct NoDecompressor;

impl Decompressor for NoDecompressor {
    fn decompress(&self, _data: &[u8], _max_size: usize) -> Option<Vec<u8>> {
        None
    }
}

/// Stands in for zlib in the gzip test. It checks the compressed input, and
/// the output length limit, then returns the expected uncompressed bytes.
struct FakeInflate {
    expected_input: Vec<u8>,
    expected_output: Vec<u8>,
}

impl Decompressor for FakeInflate {
    fn decompress(&self, data: &[u8], max_size: usize) -> Option<Vec<u8>> {
        if data != self.expected_input.as_slice() || self.expected_output.len() > max_size {
            return None;
        }
        Some(self.expected_output.clone())
    }
}

/// The equivalent of `FromBytes` in the C++ test: a position from `value`.
fn from_bytes(bytes: &[u8]) -> UniquePosition {
    let proto = ProtoUniquePosition {
        value: Some(bytes.to_vec()),
        ..Default::default()
    };
    UniquePosition::from_proto(&NoDecompressor, &proto)
}

/// The length of the position's protobuf. The C++ tests use it only in
/// their log output.
fn get_length(pos: &UniquePosition) -> usize {
    pos.to_proto().encode().len()
}

fn assert_less(m_expr: &str, n_expr: &str, m: &UniquePosition, n: &UniquePosition) {
    assert!(
        m.less_than(n),
        "{m_expr} is not less than {n_expr} ({} and {})",
        m.to_debug_string(),
        n.to_debug_string()
    );
}

fn assert_equal(m_expr: &str, n_expr: &str, m: &UniquePosition, n: &UniquePosition) {
    assert!(
        m.equals(n),
        "{m_expr} is not equal to {n_expr} ({} != {})",
        m.to_debug_string(),
        n.to_debug_string()
    );
}

macro_rules! assert_less {
    ($m:expr, $n:expr) => {
        assert_less(stringify!($m), stringify!($n), &$m, &$n)
    };
}

macro_rules! assert_equal {
    ($m:expr, $n:expr) => {
        assert_equal(stringify!($m), stringify!($n), &$m, &$n)
    };
}

/// The equivalent of the fixture's members of `UniquePositionTest`.
struct Positions {
    generic_predecessor: UniquePosition,
    generic_successor: UniquePosition,
    big_position: UniquePosition,
    big_position_less_two: UniquePosition,
    bigger_position: UniquePosition,
    small_position: UniquePosition,
    small_position_plus_one: UniquePosition,
    huge_position: UniquePosition,
}

const GENERIC_PREDECESSOR_LENGTH: usize = SUFFIX_LENGTH + 2;
const GENERIC_SUCCESSOR_LENGTH: usize = SUFFIX_LENGTH + 1;
const BIG_POSITION_LENGTH: usize = SUFFIX_LENGTH;
const SMALL_POSITION_LENGTH: usize = SUFFIX_LENGTH;

impl Positions {
    fn new() -> Self {
        let repeat = |byte: u8, n: usize| vec![byte; n];
        let with_last = |mut v: Vec<u8>, last: u8| {
            v.push(last);
            v
        };
        Positions {
            // Be careful when adding more prefixes: each needs a unique suffix.
            generic_predecessor: from_bytes(&with_last(
                repeat(0x23, GENERIC_PREDECESSOR_LENGTH),
                0xFF,
            )),
            generic_successor: from_bytes(&with_last(repeat(0xAB, GENERIC_SUCCESSOR_LENGTH), 0xFF)),
            big_position: from_bytes(&with_last(
                {
                    let mut v = repeat(0xFF, BIG_POSITION_LENGTH - 1);
                    v.push(0xFE);
                    v
                },
                0xFF,
            )),
            big_position_less_two: from_bytes(&with_last(
                {
                    let mut v = repeat(0xFF, BIG_POSITION_LENGTH - 1);
                    v.push(0xFC);
                    v
                },
                0xFF,
            )),
            bigger_position: from_bytes(&with_last(repeat(0xFF, BIG_POSITION_LENGTH), 0xFF)),
            small_position: from_bytes(&with_last(
                {
                    let mut v = repeat(0x00, SMALL_POSITION_LENGTH - 1);
                    v.push(0x01);
                    v
                },
                0xFF,
            )),
            small_position_plus_one: from_bytes(&with_last(
                {
                    let mut v = repeat(0x00, SMALL_POSITION_LENGTH - 1);
                    v.push(0x02);
                    v
                },
                0xFF,
            )),
            huge_position: from_bytes(&with_last(repeat(0xFF, COMPRESS_BYTES_THRESHOLD), 0xAB)),
        }
    }

    /// `kPositionArray`.
    fn position_array(&self) -> Vec<UniquePosition> {
        vec![
            self.generic_predecessor.clone(),
            self.generic_successor.clone(),
            self.big_position.clone(),
            self.big_position_less_two.clone(),
            self.bigger_position.clone(),
            self.small_position.clone(),
            self.small_position_plus_one.clone(),
        ]
    }

    /// `kSortedPositionArray`.
    fn sorted_position_array(&self) -> Vec<UniquePosition> {
        vec![
            self.small_position.clone(),
            self.small_position_plus_one.clone(),
            self.generic_predecessor.clone(),
            self.generic_successor.clone(),
            self.big_position_less_two.clone(),
            self.big_position.clone(),
            self.bigger_position.clone(),
        ]
    }
}

/// `kMinSuffix`: 27 zero bytes and a one.
const MIN_SUFFIX: Suffix = {
    let mut s = [0u8; SUFFIX_LENGTH];
    s[SUFFIX_LENGTH - 1] = 0x01;
    s
};

/// `kMaxSuffix`: all bytes are 0xFF.
const MAX_SUFFIX: Suffix = [0xFF; SUFFIX_LENGTH];

/// `kNormalSuffix`.
const NORMAL_SUFFIX: Suffix = [
    0x68, 0x44, 0x6C, 0x6B, 0x32, 0x58, 0x78, 0x34, 0x69, 0x70, 0x46, 0x34, 0x79, 0x49, 0x44, 0x4F,
    0x66, 0x4C, 0x58, 0x41, 0x31, 0x34, 0x68, 0x59, 0x56, 0x43, 0x6F, 0x3D,
];

/// Returns true iff the given position's suffix matches `suffix`.
fn is_suffix_in_use(pos: &UniquePosition, suffix: &Suffix) -> bool {
    pos.get_suffix_for_test() == *suffix
}

/// `SuffixGenerator`: suffixes like those of the legacy directory.
struct SuffixGenerator {
    cache_guid: String,
    next_id: i64,
    primitives: ReferencePrimitives,
}

impl SuffixGenerator {
    fn new(cache_guid: &str) -> Self {
        SuffixGenerator {
            cache_guid: cache_guid.to_string(),
            next_id: -65535,
            primitives: ReferencePrimitives,
        }
    }

    fn next_suffix(&mut self) -> Suffix {
        let input = format!("{}{}", self.cache_guid, self.next_id);
        self.next_id -= 1;
        let hash = ClientTagHash::from_hashed(input.into_bytes());
        UniquePosition::generate_suffix(&self.primitives, &hash)
    }
}

/// The cache guids, generated in the same style as those of real clients.
const CACHE_GUID_STR1: &str = "tuiWdG8hV+8y4RT9N5Aikg==";
const CACHE_GUID_STR2: &str = "yaKb7zHtY06aue9a0vlZgw==";

// Test that the code can read the uncompressed serialization format.
#[test]
fn deserialize_obsolete_uncompressed_position() {
    // The serialization of kGenericPredecessor, by an older version of the code.
    let mut serialized = vec![0x0a, 0x1f];
    serialized.extend(std::iter::repeat_n(0x23, 30));
    serialized.push(0xff);

    let proto =
        ProtoUniquePosition::decode(&serialized).unwrap_or_else(|_| panic!("valid protobuf"));
    assert!(proto.has_value());
    assert!(!proto.has_compressed_value());
    assert!(!proto.has_uncompressed_length());

    let pos = UniquePosition::from_proto(&NoDecompressor, &proto);
    let expected = Positions::new().generic_predecessor;
    assert_equal!(expected, pos);
}

// Test that the code can read the gzip serialization format.
//
// The zlib part is a stand-in ([`FakeInflate`]): it checks the compressed
// bytes of the serialization of kHugePosition, and returns the bytes that
// inflating them gives. The length check and the position are the port's own.
#[test]
fn deserialize_obsolete_gzipped_position() {
    let serialized: Vec<u8> = vec![
        0x12, 0x0d, 0x78, 0x9c, 0xfb, 0xff, 0x7f, 0x60, 0xc1, 0x6a, 0x00, 0xa2, 0x4c, 0x80, 0x2c,
        0x18, 0x81, 0x01,
    ];
    let proto =
        ProtoUniquePosition::decode(&serialized).unwrap_or_else(|_| panic!("valid protobuf"));
    assert!(!proto.has_value());
    assert!(proto.has_compressed_value());
    assert!(proto.has_uncompressed_length());

    let mut inflated = vec![0xFF; COMPRESS_BYTES_THRESHOLD];
    inflated.push(0xAB);
    let inflate = FakeInflate {
        expected_input: proto.compressed_value().to_vec(),
        expected_output: inflated,
    };
    let pos = UniquePosition::from_proto(&inflate, &proto);
    let expected = Positions::new().huge_position;
    assert_equal!(expected, pos);
}

#[test]
fn gzipped_length_that_does_not_match_is_invalid() {
    let serialized: Vec<u8> = vec![
        0x12, 0x0d, 0x78, 0x9c, 0xfb, 0xff, 0x7f, 0x60, 0xc1, 0x6a, 0x00, 0xa2, 0x4c, 0x80, 0x2c,
        0x18, 0x81, 0x01,
    ];
    let mut proto =
        ProtoUniquePosition::decode(&serialized).unwrap_or_else(|_| panic!("valid protobuf"));
    // One byte less than the stream holds: zlib fails on the output limit.
    proto.uncompressed_length = Some(COMPRESS_BYTES_THRESHOLD as u64);
    let inflate = FakeInflate {
        expected_input: proto.compressed_value().to_vec(),
        expected_output: vec![0xFF; COMPRESS_BYTES_THRESHOLD + 1],
    };
    assert!(!UniquePosition::from_proto(&inflate, &proto).is_valid());
}

#[test]
fn uncompress_too_long_repeating_digit() {
    // The first 4 bytes are the digit to expand, and the next 4 are its count.
    let mut serialized = vec![0x12, 0x12, 0x12, 0x12, 0x88, 0x88, 0x88, 0x88];
    // Random bytes for the suffix.
    let random = SystemRandom;
    let mut suffix_bytes: Vec<u8> = Vec::new();
    while suffix_bytes.len() < SUFFIX_LENGTH {
        suffix_bytes.extend_from_slice(&random.next_u64().to_le_bytes());
    }
    suffix_bytes.truncate(SUFFIX_LENGTH);
    serialized.extend_from_slice(&suffix_bytes);

    let proto = ProtoUniquePosition {
        custom_compressed_v1: Some(serialized),
        ..Default::default()
    };
    let unique_position = UniquePosition::from_proto(&NoDecompressor, &proto);
    assert!(!unique_position.is_valid());
}

// Test some basic properties of comparison and equality.
#[test]
fn comparison_sanity_test1() {
    let positions = Positions::new().position_array();
    let Some(a) = positions.first() else {
        panic!("no positions");
    };
    assert!(a.is_valid());
    // Necessarily true for any non-invalid positions.
    assert!(a.equals(a));
    assert!(!a.less_than(a));
}

// Test some more properties of comparison and equality.
#[test]
fn comparison_sanity_test2() {
    let positions = Positions::new().position_array();
    let (Some(a), Some(b)) = (positions.first(), positions.get(1)) else {
        panic!("too few positions");
    };
    // These hold for the specific a and b chosen (a < b).
    assert!(!a.equals(b));
    assert!(a.less_than(b));
    assert!(!b.less_than(a));
}

fn compare_by_less_than(a: &UniquePosition, b: &UniquePosition) -> Ordering {
    if a.less_than(b) {
        Ordering::Less
    } else if b.less_than(a) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

fn assert_sorted_like(positions: &[UniquePosition], expected: &[UniquePosition]) {
    assert_eq!(positions.len(), expected.len());
    for (i, (pos, want)) in positions.iter().zip(expected).enumerate() {
        assert!(
            pos.equals(want),
            "i: {i}, {} != {}",
            pos.to_debug_string(),
            want.to_debug_string()
        );
    }
}

// Exercise the comparison by sorting and re-sorting the list.
#[test]
fn sort_positions() {
    let fixture = Positions::new();
    let mut positions = fixture.position_array();
    positions.sort_by(compare_by_less_than);
    assert_sorted_like(&positions, &fixture.sorted_position_array());
}

// Some more exercise for the comparison function.
#[test]
fn reverse_sort_positions() {
    let fixture = Positions::new();
    let mut positions = fixture.position_array();
    positions.reverse();
    positions.sort_by(compare_by_less_than);
    assert_sorted_like(&positions, &fixture.sorted_position_array());
}

fn check_insert_between(suffix: &Suffix) {
    let sorted = Positions::new().sorted_position_array();
    assert!(UniquePosition::is_valid_suffix(suffix));
    for i in 0..sorted.len() {
        let Some(predecessor) = sorted.get(i) else {
            continue;
        };
        // Verify our suffixes are unique before we continue.
        if is_suffix_in_use(predecessor, suffix) {
            continue;
        }
        for successor in sorted.iter().skip(i + 1) {
            // Another guard against non-unique suffixes.
            if is_suffix_in_use(successor, suffix) {
                continue;
            }
            let midpoint = UniquePosition::between(predecessor, successor, suffix);
            assert_less!(predecessor, midpoint);
            assert_less!(midpoint, successor);
        }
    }
}

fn check_insert_before(suffix: &Suffix) {
    for successor in Positions::new().sorted_position_array() {
        // Verify our suffixes are unique before we continue.
        if is_suffix_in_use(&successor, suffix) {
            continue;
        }
        let before = UniquePosition::before(&successor, suffix);
        assert_less!(before, successor);
    }
}

fn check_insert_after(suffix: &Suffix) {
    for predecessor in Positions::new().sorted_position_array() {
        // Verify our suffixes are unique before we continue.
        if is_suffix_in_use(&predecessor, suffix) {
            continue;
        }
        let after = UniquePosition::after(&predecessor, suffix);
        assert_less!(predecessor, after);
    }
}

/// Two suffixes that differ, so that the uniqueness guarantee holds.
fn suffix_pair(suffix_a: &Suffix) -> Suffix {
    let mut suffix_b = *suffix_a;
    suffix_b[10] ^= 0xff;
    suffix_b
}

fn check_stress_insert_after(suffix_a: &Suffix) {
    let suffix_b = suffix_pair(suffix_a);
    let mut pos = UniquePosition::initial_position(suffix_a);
    for i in 0..1024 {
        let suffix = if i % 2 == 0 { &suffix_b } else { suffix_a };
        let next_pos = UniquePosition::after(&pos, suffix);
        assert_less!(pos, next_pos);
        pos = next_pos;
    }
}

fn check_stress_insert_before(suffix_a: &Suffix) {
    let suffix_b = suffix_pair(suffix_a);
    let mut pos = UniquePosition::initial_position(suffix_a);
    for i in 0..1024 {
        let suffix = if i % 2 == 0 { &suffix_b } else { suffix_a };
        let prev_pos = UniquePosition::before(&pos, suffix);
        assert_less!(prev_pos, pos);
        pos = prev_pos;
    }
}

fn check_stress_left_insert_between(suffix_a: &Suffix) {
    let suffix_b = suffix_pair(suffix_a);
    let mut suffix_c = *suffix_a;
    suffix_c[10] ^= 0xf0;
    let right_pos = UniquePosition::initial_position(&suffix_c);
    let mut left_pos = UniquePosition::before(&right_pos, suffix_a);
    for i in 0..1024 {
        let suffix = if i % 2 == 0 { &suffix_b } else { suffix_a };
        let new_pos = UniquePosition::between(&left_pos, &right_pos, suffix);
        assert_less!(left_pos, new_pos);
        assert_less!(new_pos, right_pos);
        left_pos = new_pos;
    }
}

fn check_stress_right_insert_between(suffix_a: &Suffix) {
    let suffix_b = suffix_pair(suffix_a);
    let mut suffix_c = *suffix_a;
    suffix_c[10] ^= 0xf0;
    let mut right_pos = UniquePosition::initial_position(suffix_a);
    let left_pos = UniquePosition::before(&right_pos, &suffix_c);
    for i in 0..1024 {
        let suffix = if i % 2 == 0 { &suffix_b } else { suffix_a };
        let new_pos = UniquePosition::between(&left_pos, &right_pos, suffix);
        assert_less!(left_pos, new_pos);
        assert_less!(new_pos, right_pos);
        right_pos = new_pos;
    }
}

/// The tests of `PositionInsertTest`, once for each of its three suffixes.
macro_rules! position_insert_tests {
    ($($module:ident: $suffix:expr),* $(,)?) => {
        $(
            mod $module {
                use super::*;

                #[test]
                fn insert_between() {
                    check_insert_between(&$suffix);
                }

                #[test]
                fn insert_before() {
                    check_insert_before(&$suffix);
                }

                #[test]
                fn insert_after() {
                    check_insert_after(&$suffix);
                }

                #[test]
                fn stress_insert_after() {
                    check_stress_insert_after(&$suffix);
                }

                #[test]
                fn stress_insert_before() {
                    check_stress_insert_before(&$suffix);
                }

                #[test]
                fn stress_left_insert_between() {
                    check_stress_left_insert_between(&$suffix);
                }

                #[test]
                fn stress_right_insert_between() {
                    check_stress_right_insert_between(&$suffix);
                }
            }
        )*
    };
}

position_insert_tests! {
    min_suffix: MIN_SUFFIX,
    max_suffix: MAX_SUFFIX,
    normal_suffix: NORMAL_SUFFIX,
}

const TEST_VALUES: [i64; 41] = [
    0,
    1,
    -1,
    2,
    -2,
    3,
    -3,
    0x79,
    -0x79,
    0x80,
    -0x80,
    0x81,
    -0x81,
    0xFE,
    -0xFE,
    0xFF,
    -0xFF,
    0x100,
    -0x100,
    0x101,
    -0x101,
    0xFA1AFE,
    -0xFA1AFE,
    0xFFFF_FFFE,
    -0xFFFF_FFFE,
    0xFFFF_FFFF,
    -0xFFFF_FFFF,
    0x1_0000_0000,
    -0x1_0000_0000,
    0x1_0000_0001,
    -0x1_0000_0001,
    0xFF_FFFF_FFFF,
    -0xFF_FFFF_FFFF,
    0x1123_5813_2134,
    -0x1123_5813_2134,
    0x0FEF_FBEE_FABC_1234,
    -0x0FEF_FBEE_FABC_1234,
    i64::MAX,
    i64::MIN,
    i64::MIN + 1,
    i64::MAX - 1,
];

#[test]
fn position_from_int_is_valid() {
    let mut generator = SuffixGenerator::new(CACHE_GUID_STR1);
    for (i, value) in TEST_VALUES.iter().enumerate() {
        let pos = UniquePosition::from_int64(*value, &generator.next_suffix());
        assert!(pos.is_valid(), "i = {i}; {}", pos.to_debug_string());
    }
}

#[test]
fn position_from_int_consistent_ordering() {
    let mut generator = SuffixGenerator::new(CACHE_GUID_STR1);
    let positions: Vec<UniquePosition> = TEST_VALUES
        .iter()
        .map(|value| UniquePosition::from_int64(*value, &generator.next_suffix()))
        .collect();
    let original_ordering: Vec<usize> = (0..TEST_VALUES.len()).collect();

    let mut int64_ordering = original_ordering.clone();
    int64_ordering.sort_by_key(|&i| TEST_VALUES.get(i).copied());

    let mut position_ordering = original_ordering.clone();
    position_ordering.sort_by(|&a, &b| match (positions.get(a), positions.get(b)) {
        (Some(pa), Some(pb)) => compare_by_less_than(pa, pb),
        _ => Ordering::Equal,
    });

    assert_ne!(original_ordering, int64_ordering);
    assert_eq!(int64_ordering, position_ordering);
}

/// The positions of `CompressedPositionTest`, in ascending order.
fn compressed_positions() -> Vec<UniquePosition> {
    let make_suffix = |unique_value: u8| -> Vec<u8> {
        // Suffixes without repeated digits are the same compressed and
        // uncompressed, so the test can use the compressed form.
        let mut suffix: Vec<u8> = (0..SUFFIX_LENGTH).map(|i| i as u8).collect();
        if let Some(last) = suffix.last_mut() {
            *last = unique_value;
        }
        suffix
    };
    let make_position = |prefix: &[u8], suffix: Vec<u8>| -> UniquePosition {
        let mut bytes = prefix.to_vec();
        bytes.extend_from_slice(&suffix);
        let proto = ProtoUniquePosition {
            custom_compressed_v1: Some(bytes),
            ..Default::default()
        };
        UniquePosition::from_proto(&NoDecompressor, &proto)
    };
    vec![
        // Prefix starts with 256 0x00s.
        make_position(
            &[0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFE, 0xFF, 0x01],
            make_suffix(0x04),
        ),
        // Prefix starts with four 0x00s.
        make_position(
            &[0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFB, 0x01],
            make_suffix(0x03),
        ),
        // Prefix starts with four 0xFFs.
        make_position(
            &[0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x04, 0x01],
            make_suffix(0x01),
        ),
        // Prefix starts with 256 0xFFs.
        make_position(
            &[0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x01, 0x00, 0x01],
            make_suffix(0x02),
        ),
    ]
}

// Make sure that serialization and deserialization routines are correct.
#[test]
fn compressed_serialize_and_deserialize() {
    for pos in compressed_positions() {
        let deserialized = UniquePosition::from_proto(&NoDecompressor, &pos.to_proto());
        assert_equal!(pos, deserialized);
    }
}

// A protobuf with none of the known fields is not an error.
#[test]
fn deserialize_protobuf_from_the_future() {
    let proto = ProtoUniquePosition::default();
    let deserialized = UniquePosition::from_proto(&NoDecompressor, &proto);
    assert!(!deserialized.is_valid());
}

// Make sure the comparison functions are working correctly.
#[test]
fn compressed_ordering_test() {
    let positions = compressed_positions();
    for pair in positions.windows(2) {
        if let [curr, next] = pair {
            assert_less!(curr, next);
        }
    }
}

// One client creating new bookmarks, always inserting at the end.
#[test]
fn one_client_insert_at_end() {
    let mut generator1 = SuffixGenerator::new(CACHE_GUID_STR1);
    let mut pos = UniquePosition::initial_position(&generator1.next_suffix());
    for _ in 0..1024 {
        let suffix = generator1.next_suffix();
        let new_pos = UniquePosition::after(&pos, &suffix);
        assert_less!(pos, new_pos);
        pos = new_pos;
    }
    // If this scenario causes lengths to explode, there is a big problem.
    assert!(get_length(&pos) < 500);
}

// Two clients inserting at the end, with a strong bias towards the first.
#[test]
fn two_clients_insert_at_end_a() {
    let mut generator1 = SuffixGenerator::new(CACHE_GUID_STR1);
    let mut generator2 = SuffixGenerator::new(CACHE_GUID_STR2);
    let mut pos = UniquePosition::initial_position(&generator1.next_suffix());
    for i in 0..1024 {
        let suffix = if i % 5 == 0 {
            generator2.next_suffix()
        } else {
            generator1.next_suffix()
        };
        let new_pos = UniquePosition::after(&pos, &suffix);
        assert_less!(pos, new_pos);
        pos = new_pos;
    }
    assert!(get_length(&pos) < 500);
}

// Two clients alternately inserting entries at the end.
#[test]
fn two_clients_insert_at_end_b() {
    let mut generator1 = SuffixGenerator::new(CACHE_GUID_STR1);
    let mut generator2 = SuffixGenerator::new(CACHE_GUID_STR2);
    let mut pos = UniquePosition::initial_position(&generator1.next_suffix());
    for i in 0..1024 {
        let suffix = if i % 2 == 0 {
            generator1.next_suffix()
        } else {
            generator2.next_suffix()
        };
        let new_pos = UniquePosition::after(&pos, &suffix);
        assert_less!(pos, new_pos);
        pos = new_pos;
    }
    assert!(get_length(&pos) < 500);
}

#[test]
fn suffix_is_valid_only_with_nonzero_last_byte() {
    assert!(UniquePosition::is_valid_suffix(&MIN_SUFFIX));
    let mut zero_last = MIN_SUFFIX;
    zero_last[SUFFIX_LENGTH - 1] = 0;
    assert!(!UniquePosition::is_valid_suffix(&zero_last));
    assert!(!UniquePosition::is_valid_bytes(&[0x01; SUFFIX_LENGTH - 1]));
    assert!(UniquePosition::is_valid_bytes(&[0x01; SUFFIX_LENGTH]));
}

#[test]
fn random_suffix_is_valid() {
    for _ in 0..16 {
        assert!(UniquePosition::is_valid_suffix(
            &UniquePosition::random_suffix()
        ));
    }
}

#[test]
fn serialize_to_string_matches_proto_encoding() {
    let pos = compressed_positions().remove(0);
    let mut blob = vec![1, 2, 3];
    pos.serialize_to_string(&mut blob);
    assert_eq!(blob, pos.to_proto().encode());
}

#[test]
fn uncompressed_value_above_the_size_limit_is_invalid() {
    // The C++ constructor from an uncompressed value compresses it and then
    // checks the compressed form. A value above 10 MB does not uncompress, so
    // the position is invalid.
    let suffix: Suffix = [0x01; SUFFIX_LENGTH];
    let value = vec![0x01u8; 10 * 1024 * 1024 + 1];
    let pos = UniquePosition::from_uncompressed_with_suffix(&value, &suffix);
    assert!(!pos.is_valid());
}
