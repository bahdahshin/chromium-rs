// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/unique_position.h` and `.cc`.
//!
//! A [`UniquePosition`] is a sort key for a list of sync entities. Its bytes
//! are kept in the custom order-preserving run-length format of the C++ code.

use chromium_base::strings::{base64_encode, hex_encode};
use chromium_base::token::{Random, SystemRandom};
use chromium_proto::components::sync::protocol::unique_position::UniquePosition as ProtoUniquePosition;
use chromium_proto::wire::Message;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;
use third_party_api::Decompressor;

/// `UniquePosition::kSuffixLength`: the length of a unique suffix in bytes.
pub const SUFFIX_LENGTH: usize = 28;

/// `UniquePosition::kCompressBytesThreshold`.
pub const COMPRESS_BYTES_THRESHOLD: usize = 128;

/// `UniquePosition::Suffix`. A suffix is valid when its last byte is not zero.
pub type Suffix = [u8; SUFFIX_LENGTH];

/// The maximum size of the uncompressed unique position: 10 MB.
const MAX_UNCOMPRESSED_SIZE: usize = 10 * 1024 * 1024;

/// The longest value that libc++ keeps inside a `std::string`, without a heap
/// allocation.
const SSO_CAPACITY: usize = 22;

/// `Sha1AsBase64ForUniquePositionSuffix`: the base64 text of the SHA-1 of
/// `data`.
pub fn sha1_as_base64_for_unique_position_suffix(
    primitives: &dyn ObsoletePrimitives,
    data: &[u8],
) -> String {
    base64_encode(&Sha1::hash(primitives, data))
}

/// `StringToSuffix`: copies a suffix of exactly [`SUFFIX_LENGTH`] bytes.
/// Returns `None` for any other length (the C++ CHECKs the length).
fn string_to_suffix(bytes: &[u8]) -> Option<Suffix> {
    bytes.try_into().ok()
}

/// `SuffixToString`: the bytes of a suffix.
fn suffix_to_string(suffix: &Suffix) -> &[u8] {
    suffix
}

fn tail(text: &[u8], start: usize) -> &[u8] {
    text.get(start..).unwrap_or(&[])
}

/// `text[start..end]`, or empty if the text is shorter.
fn span(text: &[u8], start: usize, end: usize) -> &[u8] {
    text.get(start..end).unwrap_or(&[])
}

/// `text[index]`, or zero if the text is shorter.
fn at(text: &[u8], index: usize) -> u8 {
    text.get(index).copied().unwrap_or(0)
}

/// The position of the first byte of `text` that is not `byte`.
fn first_not_of(text: &[u8], byte: u8) -> Option<usize> {
    text.iter().position(|&b| b != byte)
}

/// `UniquePosition`: a position in a list that stays stable when items move.
///
/// The position is kept in the compressed form that `ToProto` writes. An empty
/// position is invalid, like the C++ default constructor.
#[derive(Clone, Debug, Default)]
pub struct UniquePosition {
    /// The position value after it has been run through the custom compression
    /// algorithm. See [`compress`] and [`uncompress`].
    compressed: Vec<u8>,
}

impl UniquePosition {
    /// `UniquePosition::IsValidSuffix`.
    pub fn is_valid_suffix(suffix: &Suffix) -> bool {
        matches!(suffix.last(), Some(&last) if last != 0)
    }

    /// `UniquePosition::IsValidBytes`: the bytes are long enough to hold a
    /// suffix, and the last byte is not zero.
    pub fn is_valid_bytes(bytes: &[u8]) -> bool {
        bytes.len() >= SUFFIX_LENGTH && matches!(bytes.last(), Some(&last) if last != 0)
    }

    /// `UniquePosition::RandomSuffix`: a valid, but mostly random suffix.
    ///
    /// Avoid using this. It can lead to inconsistent sort orderings if misused.
    /// The random numbers are [`SystemRandom`], which is not for keys.
    pub fn random_suffix() -> Suffix {
        let random = SystemRandom;
        let mut suffix = [0u8; SUFFIX_LENGTH];
        for chunk in suffix.chunks_mut(8) {
            for (byte, value) in chunk.iter_mut().zip(random.next_u64().to_le_bytes()) {
                *byte = value;
            }
        }
        // The last byte must not be zero. Set it arbitrarily to 0x7f.
        if let Some(last) = suffix.last_mut() {
            *last = 0x7f;
        }
        suffix
    }

    /// `UniquePosition::GenerateSuffix`: a valid suffix based on the client tag
    /// hash.
    ///
    /// # Panics
    ///
    /// The base64 text of a SHA-1 digest always has [`SUFFIX_LENGTH`] bytes, as
    /// the C++ `CHECK` requires. Panics if that ever fails.
    pub fn generate_suffix(
        primitives: &dyn ObsoletePrimitives,
        client_tag_hash: &ClientTagHash,
    ) -> Suffix {
        let text = sha1_as_base64_for_unique_position_suffix(primitives, client_tag_hash.value());
        let Some(suffix) = string_to_suffix(text.as_bytes()) else {
            panic!("CHECK_EQ(str.length(), kSuffixLength) failed");
        };
        assert!(Self::is_valid_suffix(&suffix));
        suffix
    }

    /// `UniquePosition::FromProto`: converts from the protobuf. The result is
    /// invalid if the parsing fails.
    ///
    /// `decompressor` is the zlib inflate of the gzip-compressed form. A length
    /// read from the protobuf never decides the memory use: a length above the
    /// 10 MB limit is refused before anything is decompressed.
    pub fn from_proto(
        decompressor: &dyn Decompressor,
        proto: &ProtoUniquePosition,
    ) -> UniquePosition {
        if proto.has_custom_compressed_v1() {
            Self::from_compressed(proto.custom_compressed_v1())
        } else if proto.has_value() && !proto.value().is_empty() {
            // A value above the limit is invalid after the round trip too.
            if proto.value().len() > MAX_UNCOMPRESSED_SIZE {
                return Self::default();
            }
            Self::from_compressed(&compress(proto.value()))
        } else if proto.has_compressed_value() && proto.has_uncompressed_length() {
            let Ok(expected) = usize::try_from(proto.uncompressed_length()) else {
                return Self::default();
            };
            if expected > MAX_UNCOMPRESSED_SIZE {
                return Self::default();
            }
            match decompressor.decompress(proto.compressed_value(), expected) {
                Some(un_gzipped) if un_gzipped.len() == expected => {
                    Self::from_compressed(&compress(&un_gzipped))
                }
                _ => Self::default(),
            }
        } else {
            Self::default()
        }
    }

    /// `UniquePosition::FromInt64`: a position with the given suffix. The
    /// ordering of these positions is the ordering of the integers.
    pub fn from_int64(x: i64, suffix: &Suffix) -> UniquePosition {
        // Flip the sign bit, so that the big-endian bytes sort like the numbers.
        let y = (x as u64) ^ 0x8000_0000_0000_0000;
        let mut bytes = y.to_be_bytes().to_vec();
        bytes.extend_from_slice(suffix);
        Self::from_uncompressed_with_suffix(&bytes, suffix)
    }

    /// `UniquePosition::InitialPosition`: a valid position, whose ordering is
    /// not defined.
    pub fn initial_position(suffix: &Suffix) -> UniquePosition {
        debug_assert!(Self::is_valid_suffix(suffix));
        Self::from_uncompressed_with_suffix(suffix, suffix)
    }

    /// `UniquePosition::Before`: a position that compares smaller than `x`.
    pub fn before(x: &UniquePosition, suffix: &Suffix) -> UniquePosition {
        debug_assert!(Self::is_valid_suffix(suffix));
        debug_assert!(x.is_valid());
        let mut uncompressed = find_smaller_with_suffix(&uncompress(&x.compressed), suffix);
        uncompressed.extend_from_slice(suffix);
        Self::from_uncompressed_with_suffix(&uncompressed, suffix)
    }

    /// `UniquePosition::After`: a position that compares greater than `x`.
    pub fn after(x: &UniquePosition, suffix: &Suffix) -> UniquePosition {
        debug_assert!(Self::is_valid_suffix(suffix));
        debug_assert!(x.is_valid());
        let mut uncompressed = find_greater_with_suffix(&uncompress(&x.compressed), suffix);
        uncompressed.extend_from_slice(suffix);
        Self::from_uncompressed_with_suffix(&uncompressed, suffix)
    }

    /// `UniquePosition::Between`: a position between `before` and `after`.
    pub fn between(
        before: &UniquePosition,
        after: &UniquePosition,
        suffix: &Suffix,
    ) -> UniquePosition {
        debug_assert!(before.is_valid());
        debug_assert!(after.is_valid());
        debug_assert!(before.less_than(after));
        debug_assert!(Self::is_valid_suffix(suffix));
        let mut uncompressed = find_between_with_suffix(
            &uncompress(&before.compressed),
            &uncompress(&after.compressed),
            suffix,
        );
        uncompressed.extend_from_slice(suffix);
        Self::from_uncompressed_with_suffix(&uncompressed, suffix)
    }

    /// `UniquePosition::LessThan`.
    pub fn less_than(&self, other: &UniquePosition) -> bool {
        debug_assert!(self.is_valid());
        debug_assert!(other.is_valid());
        self.compressed < other.compressed
    }

    /// `UniquePosition::Equals`: two invalid positions are equal.
    pub fn equals(&self, other: &UniquePosition) -> bool {
        if !self.is_valid() && !other.is_valid() {
            return true;
        }
        self.compressed == other.compressed
    }

    /// `UniquePosition::ToProto`: writes the current preferred format.
    pub fn to_proto(&self) -> ProtoUniquePosition {
        ProtoUniquePosition {
            custom_compressed_v1: Some(self.compressed.clone()),
            ..Default::default()
        }
    }

    /// `UniquePosition::SerializeToString`: replaces `blob` with the encoded
    /// protobuf.
    pub fn serialize_to_string(&self, blob: &mut Vec<u8>) {
        *blob = self.to_proto().encode();
    }

    /// `UniquePosition::IsValid`.
    pub fn is_valid(&self) -> bool {
        !self.compressed.is_empty()
    }

    /// `UniquePosition::ToDebugString`: the hexadecimal form of the value and of
    /// its compressed bytes.
    pub fn to_debug_string(&self) -> String {
        let bytes = uncompress(&self.compressed);
        if bytes.is_empty() {
            return String::from("INVALID[]");
        }
        let mut debug_string = hex_encode(&bytes);
        debug_string.push_str(", compressed: ");
        debug_string.push_str(&hex_encode(&self.compressed));
        debug_string
    }

    /// `UniquePosition::GetSuffixForTest`. The C++ CHECKs that the value is
    /// long enough. The port returns an all-zero suffix for a shorter value.
    pub fn get_suffix_for_test(&self) -> Suffix {
        let bytes = uncompress(&self.compressed);
        bytes
            .len()
            .checked_sub(SUFFIX_LENGTH)
            .and_then(|start| bytes.get(start..))
            .and_then(string_to_suffix)
            .unwrap_or([0; SUFFIX_LENGTH])
    }

    /// `UniquePosition::EstimateMemoryUsage`. Short values are stored inline,
    /// as in libc++. The estimate of the heap use follows the capacity of the
    /// `Vec`, which may differ from that of the C++ string.
    pub fn estimate_memory_usage(&self) -> usize {
        if self.compressed.len() <= SSO_CAPACITY {
            0
        } else {
            self.compressed.capacity() + 1
        }
    }

    /// The C++ constructor for an uncompressed value and a suffix. It compresses
    /// the value and then runs the constructor from the compressed form, so the
    /// same validity check applies. The C++ DCHECKs that the value ends with
    /// `suffix`.
    fn from_uncompressed_with_suffix(uncompressed: &[u8], suffix: &Suffix) -> UniquePosition {
        debug_assert!(uncompressed.ends_with(suffix));
        debug_assert!(Self::is_valid_suffix(suffix));
        Self::from_compressed(&compress(uncompressed))
    }

    /// The constructor from the compressed form. It keeps the bytes only if the
    /// value they hold is valid.
    fn from_compressed(compressed: &[u8]) -> UniquePosition {
        let compressed = if Self::is_valid_bytes(&uncompress(compressed)) {
            compressed.to_vec()
        } else {
            Vec::new()
        };
        UniquePosition { compressed }
    }
}

/// `UniquePosition::FindSmallerWithSuffix`: a string `X` such that `X ++ suffix`
/// is smaller than `reference`. `reference` is a trailing substring of a valid
/// ordinal.
///
/// The C++ DCHECKs that both inputs have a non-zero byte. The port returns an
/// empty string for an input without one.
fn find_smaller_with_suffix(reference: &[u8], suffix: &Suffix) -> Vec<u8> {
    let Some(ref_zeroes) = first_not_of(reference, 0) else {
        return Vec::new();
    };
    let Some(suffix_zeroes) = first_not_of(suffix, 0) else {
        return Vec::new();
    };
    if suffix_zeroes > ref_zeroes {
        // Implies suffix < ref.
        return Vec::new();
    }
    let suffix_str = suffix_to_string(suffix);
    if tail(suffix_str, suffix_zeroes) < tail(reference, ref_zeroes) {
        // Prepend zeroes so the result has as many zero digits as `reference`.
        vec![0; ref_zeroes - suffix_zeroes]
    } else if suffix_zeroes > 1 {
        // Prepend zeroes so the result has one more zero digit than `reference`.
        // The branch below would also work, but this one gives a smaller result.
        vec![0; ref_zeroes - suffix_zeroes + 1]
    } else {
        // Prepend zeroes to match those in the `reference`, then something
        // smaller than the first non-zero digit in `reference`.
        let lt_digit = reference.get(ref_zeroes).copied().unwrap_or(0) / 2;
        let mut result = vec![0; ref_zeroes];
        result.push(lt_digit);
        result
    }
}

/// `UniquePosition::FindGreaterWithSuffix`: a string `X` such that `X ++ suffix`
/// is greater than `reference`. `reference` is a trailing substring of a valid
/// ordinal.
fn find_greater_with_suffix(reference: &[u8], suffix: &Suffix) -> Vec<u8> {
    let ref_ffs = reference
        .iter()
        .position(|&b| b != 0xff)
        .unwrap_or(reference.len());
    let suffix_str = suffix_to_string(suffix);
    let suffix_ffs = suffix_str
        .iter()
        .position(|&b| b != 0xff)
        .unwrap_or(suffix_str.len());
    if suffix_ffs > ref_ffs {
        // Implies suffix > reference.
        return Vec::new();
    }
    if tail(suffix_str, suffix_ffs) > tail(reference, ref_ffs) {
        // Prepend FF digits to match those in `reference`.
        vec![0xff; ref_ffs - suffix_ffs]
    } else if suffix_ffs > 1 {
        // Prepend enough leading FF digits so the result has one more of them
        // than `reference` does.
        vec![0xff; ref_ffs - suffix_ffs + 1]
    } else {
        // Prepend FF digits to match those in `reference`, then something larger
        // than the first non-FF digit in `reference`. At the end of `reference`
        // the C++ reads the terminating zero of the string.
        let r = i32::from(reference.get(ref_ffs).copied().unwrap_or(0));
        let gt_digit = (r + (256 - r) / 2) as u8;
        let mut result = vec![0xff; ref_ffs];
        result.push(gt_digit);
        result
    }
}

/// `UniquePosition::FindBetweenWithSuffix`: a string `X` such that
/// `before < X ++ suffix < after`.
fn find_between_with_suffix(before: &[u8], after: &[u8], suffix: &Suffix) -> Vec<u8> {
    debug_assert!(UniquePosition::is_valid_suffix(suffix));
    debug_assert!(before != after);
    debug_assert!(before < after);
    let suffix_str = suffix_to_string(suffix);
    let mut mid = Vec::new();

    // Sometimes our suffix puts us where we want to be.
    if before < suffix_str && suffix_str < after {
        return mid;
    }

    let shared = before.len().min(after.len());
    for i in 0..shared {
        let a_digit = before.get(i).copied().unwrap_or(0);
        let b_digit = after.get(i).copied().unwrap_or(0);
        let diff = i32::from(b_digit) - i32::from(a_digit);
        if diff >= 2 {
            mid.push((i32::from(a_digit) + diff / 2) as u8);
            return mid;
        } else if a_digit == b_digit {
            mid.push(a_digit);
            // Both strings are equal so far. Will appending the suffix at this
            // point give us the comparison we're looking for?
            if tail(before, i + 1) < suffix_str && suffix_str < tail(after, i + 1) {
                return mid;
            }
        } else {
            // The two options are off by one digit. The choice of whether to
            // round up or down has consequences for the remaining digits.
            // Option A: round down the current digit. This makes `mid` < `after`
            // whatever follows, so we append digits until `mid` > `before`.
            let mut mid_a = mid.clone();
            mid_a.push(a_digit);
            mid_a.extend(find_greater_with_suffix(tail(before, i + 1), suffix));

            // Option B: round up the current digit. This makes `mid` > `before`,
            // and we append digits until `mid` < `after`. It is not viable if
            // the current digit is the last one in `after`.
            if after.len() > i + 1 {
                let mut mid_b = mid.clone();
                mid_b.push(b_digit);
                mid_b.extend(find_smaller_with_suffix(tail(after, i + 1), suffix));
                // Does this give a shorter position value? If so, use it.
                if mid_b.len() < mid_a.len() {
                    return mid_b;
                }
            }
            return mid_a;
        }
    }

    // If no midpoint was found yet, `before` is a prefix of `mid`, and `after`
    // is longer. Appending any digit makes `before` < `mid`, so the following
    // gives a valid position.
    mid.extend(find_smaller_with_suffix(tail(after, shared), suffix));
    mid
}

/// `UniquePosition::Compress`: the order-preserving run-length compression.
///
/// The C++ DCHECKs `IsValidBytes` on the input. The port leaves that out, since
/// [`UniquePosition::from_proto`] passes unchecked input and the constructor
/// then rejects the result, as in a release build of the C++.
fn compress(input: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(48);
    let len = input.len();
    let mut i = 0;
    while i < len {
        if i + 4 <= len && is_repeated_char_prefix(input, i) {
            // Four identical bytes in a row begin a repeated character block.
            // Output those four bytes first.
            output.extend_from_slice(span(input, i, i + 4));
            let rep_digit = at(input, i);
            // Determine the size of the run.
            let (run_length, encode_high) =
                match tail(input, i + 4).iter().position(|&b| b != rep_digit) {
                    None => (len - i, false),
                    Some(offset) => {
                        let runs_until = i + 4 + offset;
                        (runs_until - i, at(input, runs_until) > rep_digit)
                    }
                };
            write_encoded_run_length(run_length, encode_high, &mut output);
            i += run_length;
        } else {
            // Output up to eight bytes without any encoding.
            let n = (len - i).min(8);
            output.extend_from_slice(span(input, i, i + n));
            i += n;
        }
    }
    // The C++ DCHECKs this on the output of the compression.
    debug_assert!(is_valid_compressed(&output));
    output
}

/// `UniquePosition::Uncompress`: the inverse of [`compress`]. Returns an empty
/// string for a result above the size limit, or for a count that would make it
/// so.
fn uncompress(input: &[u8]) -> Vec<u8> {
    if input.len() > MAX_UNCOMPRESSED_SIZE {
        return Vec::new();
    }
    let mut output = Vec::new();
    let mut i = 0;
    while i + 8 <= input.len() {
        if is_repeated_char_prefix(input, i) {
            // Found a repeated character block. Expand it.
            let rep_digit = at(input, i);
            let length = read_encoded_run_length(input, i + 4);
            if output.len() + length > MAX_UNCOMPRESSED_SIZE {
                // Return early, to avoid allocating too much memory.
                return Vec::new();
            }
            output.extend(std::iter::repeat_n(rep_digit, length));
        } else {
            // Found a regular block. Copy it.
            output.extend_from_slice(span(input, i, i + 8));
        }
        i += 8;
    }
    // Copy the remaining bytes that were too small to form a block.
    output.extend_from_slice(tail(input, i));
    if output.len() > MAX_UNCOMPRESSED_SIZE {
        return Vec::new();
    }
    output
}

/// `UniquePosition::IsValidCompressed`.
fn is_valid_compressed(input: &[u8]) -> bool {
    let mut i = 0;
    while i + 8 <= input.len() {
        if is_repeated_char_prefix(input, i) {
            let count = read_encoded_run_length(input, i + 4);
            if count < 4 {
                // A repeated character block should represent at least the four
                // characters that started it.
                return false;
            }
            if at(input, i) == at(input, i + 4) {
                // Does the next digit after a count match the repeated character?
                // Then this is not the highest possible count.
                return false;
            }
        }
        i += 8;
    }
    // Partial blocks are not checked. They cannot be invalid.
    true
}

/// `IsRepeatedCharPrefix`: whether the four bytes at `start` are equal.
fn is_repeated_char_prefix(chars: &[u8], start: usize) -> bool {
    match chars.get(start..start + 4) {
        Some(&[a, b, c, d]) => a == b && a == c && a == d,
        _ => false,
    }
}

/// `ReadEncodedRunLength`: the length at `i`, which is big-endian and may be
/// inverted.
fn read_encoded_run_length(input: &[u8], i: usize) -> usize {
    let bytes = match input.get(i..i + 4) {
        Some(&[a, b, c, d]) => [a, b, c, d],
        _ => [0; 4],
    };
    let encoded_length = u32::from_be_bytes(bytes);
    let length = if encoded_length & 0x8000_0000 != 0 {
        0xffff_ffff - encoded_length
    } else {
        encoded_length
    };
    length as usize
}

/// `WriteEncodedRunLength`. The C++ CHECKs the length: it is at least 4 and
/// below 2^31.
///
/// # Panics
///
/// Panics if `length` is not in the range of the CHECK.
fn write_encoded_run_length(length: usize, high_encoding: bool, output: &mut Vec<u8>) {
    assert!(length >= 4, "CHECK_GE(length, 4) failed");
    assert!(length < 0x8000_0000, "CHECK_LT(length, 0x80000000) failed");
    let length = length as u32;
    // Invert the count, if necessary, to account for the following digit.
    let encoded_length = if high_encoding {
        0xffff_ffff - length
    } else {
        length
    };
    // Write it big-endian, so that it compares correctly with memcmp.
    output.extend_from_slice(&encoded_length.to_be_bytes());
}

#[cfg(test)]
mod tests;
