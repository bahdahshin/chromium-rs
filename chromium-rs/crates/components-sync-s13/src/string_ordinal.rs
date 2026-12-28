// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A string that orders entries of a list.
//!
//! Port of `string_ordinal.h` and `string_ordinal.cc`. The C++ class says that
//! it is not to be used, and that `UniquePosition` should be used instead. It
//! is kept for the data that still stores it.

/// `StringOrdinal::kZeroDigit`.
pub const ZERO_DIGIT: u8 = b'a';
/// `StringOrdinal::kMaxDigit`.
pub const MAX_DIGIT: u8 = b'z';
/// `StringOrdinal::kMinLength`.
pub const MIN_LENGTH: usize = 1;
/// `StringOrdinal::kOneDigit`.
pub const ONE_DIGIT: u8 = ZERO_DIGIT + 1;
/// `StringOrdinal::kMidDigit`.
pub const MID_DIGIT: u8 = ONE_DIGIT + (MAX_DIGIT - ONE_DIGIT) / 2;
/// `StringOrdinal::kMidDigitValue`.
pub const MID_DIGIT_VALUE: u32 = (MID_DIGIT - ZERO_DIGIT) as u32;
/// `StringOrdinal::kMaxDigitValue`.
pub const MAX_DIGIT_VALUE: u32 = (MAX_DIGIT - ZERO_DIGIT) as u32;
/// `StringOrdinal::kRadix`.
pub const RADIX: u32 = MAX_DIGIT_VALUE + 1;

// The C++ `static_assert`s on the constants. They are checked at compile time.
const _: () = {
    assert!(ONE_DIGIT > ZERO_DIGIT);
    assert!(MID_DIGIT > ONE_DIGIT);
    assert!(MAX_DIGIT > MID_DIGIT);
    assert!(MIN_LENGTH > 0);
    assert!(MID_DIGIT_VALUE > 1);
    assert!(MAX_DIGIT_VALUE > MID_DIGIT_VALUE);
    assert!(RADIX == MAX_DIGIT_VALUE + 1);
    assert!(ZERO_DIGIT == b'a');
    assert!(ONE_DIGIT == b'b');
    assert!(MID_DIGIT == b'n');
    assert!(MAX_DIGIT == b'z');
    assert!(MID_DIGIT_VALUE == 13);
    assert!(MAX_DIGIT_VALUE == 25);
    assert!(RADIX == 26);
};

/// `LessThanFn`: orders two ordinals with [`StringOrdinal::less_than`].
#[derive(Clone, Copy, Debug, Default)]
pub struct LessThanFn;

impl LessThanFn {
    /// `operator()`. Panics if either ordinal is invalid, as `LessThan` does.
    pub fn call(&self, lhs: &StringOrdinal, rhs: &StringOrdinal) -> bool {
        lhs.less_than(rhs)
    }
}

/// `EqualsFn`: compares two ordinals with [`StringOrdinal::equals`].
#[derive(Clone, Copy, Debug, Default)]
pub struct EqualsFn;

impl EqualsFn {
    /// `operator()`. Panics if either ordinal is invalid, as `Equals` does.
    pub fn call(&self, lhs: &StringOrdinal, rhs: &StringOrdinal) -> bool {
        lhs.equals(rhs)
    }
}

/// An ordering key of a list, with an unbounded dense strict total order over
/// its valid values. Its bytes are only `a` to `z`, so it is printable.
///
/// A valid ordinal has at least [`MIN_LENGTH`] bytes, all in `a` to `z`, not
/// all `a`, and no trailing `a` unless it has one byte.
#[derive(Clone, Debug)]
pub struct StringOrdinal {
    /// The internal byte string. It is never changed after construction.
    bytes: Vec<u8>,
    /// A cache of `is_valid_ordinal_bytes(bytes)`.
    is_valid: bool,
}

impl PartialEq for StringOrdinal {
    /// `operator==`: the same as [`StringOrdinal::equals_or_both_invalid`].
    fn eq(&self, other: &Self) -> bool {
        self.equals_or_both_invalid(other)
    }
}

impl StringOrdinal {
    /// `StringOrdinal(std::string bytes)`. The ordinal may be valid or invalid.
    pub fn new(bytes: impl AsRef<[u8]>) -> Self {
        let bytes = bytes.as_ref().to_vec();
        let is_valid = is_valid_ordinal_bytes(&bytes);
        Self { bytes, is_valid }
    }

    /// `StringOrdinal()`: an invalid ordinal with no bytes.
    pub fn invalid() -> Self {
        Self {
            bytes: Vec::new(),
            is_valid: false,
        }
    }

    /// `CreateInitialOrdinal`: a valid ordinal near the middle of the range,
    /// which is the first element of a list.
    pub fn create_initial_ordinal() -> Self {
        let mut bytes = vec![ZERO_DIGIT; MIN_LENGTH];
        if let Some(first) = bytes.first_mut() {
            *first = MID_DIGIT;
        }
        Self::new(bytes)
    }

    /// `IsValid`. The result is the cache of the C++ code, which is checked
    /// there with a DCHECK.
    pub fn is_valid(&self) -> bool {
        debug_assert_eq!(is_valid_ordinal_bytes(&self.bytes), self.is_valid);
        self.is_valid
    }

    /// `EqualsOrBothInvalid`: true if the two are equal, or both are invalid.
    pub fn equals_or_both_invalid(&self, other: &Self) -> bool {
        if !self.is_valid() && !other.is_valid() {
            return true;
        }
        if !self.is_valid() || !other.is_valid() {
            return false;
        }
        self.equals(other)
    }

    /// `ToDebugString`: the bytes, escaped as JSON text. An invalid ordinal is
    /// wrapped in `INVALID[...]`.
    pub fn to_debug_string(&self) -> String {
        let debug_string = escape_bytes_as_invalid_json_string(&self.bytes, false);
        if self.is_valid {
            debug_string
        } else {
            format!("INVALID[{debug_string}]")
        }
    }

    /// `LessThan`. Panics if either ordinal is invalid, as the C++ `CHECK` does.
    pub fn less_than(&self, other: &Self) -> bool {
        self.check_valid_pair(other);
        self.bytes < other.bytes
    }

    /// `GreaterThan`. Panics if either ordinal is invalid.
    pub fn greater_than(&self, other: &Self) -> bool {
        self.check_valid_pair(other);
        self.bytes > other.bytes
    }

    /// `Equals`. Panics if either ordinal is invalid.
    pub fn equals(&self, other: &Self) -> bool {
        self.check_valid_pair(other);
        self.bytes == other.bytes
    }

    /// `CreateBetween`: an ordinal strictly between `self` and `other`.
    ///
    /// # Panics
    ///
    /// Panics if either ordinal is invalid, or if they are equal.
    pub fn create_between(&self, other: &Self) -> Self {
        self.check_valid_pair(other);
        assert!(!self.equals(other), "CHECK failed: !Equals(other)");
        if self.less_than(other) {
            create_ordinal_between(self, other)
        } else {
            create_ordinal_between(other, self)
        }
    }

    /// `CreateBefore`: an ordinal smaller than `self`.
    ///
    /// # Panics
    ///
    /// Panics if the ordinal is invalid.
    pub fn create_before(&self) -> Self {
        assert!(self.is_valid(), "CHECK failed: IsValid()");
        // The smallest valid ordinal of the same length, which is the minimum
        // boundary.
        let length = self.bytes.len();
        let mut start = vec![ZERO_DIGIT; length];
        if let Some(last) = start.last_mut() {
            *last = ONE_DIGIT;
        }
        if start == self.bytes {
            if let Some(last) = start.last_mut() {
                *last = ZERO_DIGIT;
            }
            start.push(ONE_DIGIT);
        }
        // `start` is valid and smaller than `self`, but it is not returned:
        // there would be little room in front of it for later values.
        self.create_between(&Self::new(start))
    }

    /// `CreateAfter`: an ordinal greater than `self`.
    ///
    /// # Panics
    ///
    /// Panics if the ordinal is invalid.
    pub fn create_after(&self) -> Self {
        assert!(self.is_valid(), "CHECK failed: IsValid()");
        // The largest valid ordinal of the same length, which is the maximum
        // boundary.
        let mut end = vec![MAX_DIGIT; self.bytes.len()];
        if end == self.bytes {
            end.push(MAX_DIGIT);
        }
        // `end` is valid and greater than `self`, but it is not returned:
        // there would be little room after it for later values.
        self.create_between(&Self::new(end))
    }

    /// `ToInternalValue`: the bytes of the ordinal. Panics if it is invalid.
    pub fn to_internal_value(&self) -> Vec<u8> {
        assert!(self.is_valid(), "CHECK failed: IsValid()");
        self.bytes.clone()
    }

    /// The `CHECK(IsValid())` of both ordinals of a comparison.
    fn check_valid_pair(&self, other: &Self) {
        assert!(self.is_valid(), "CHECK failed: IsValid()");
        assert!(other.is_valid(), "CHECK failed: other.IsValid()");
    }
}

/// `IsValidOrdinalBytes`: the rules of a valid ordinal, which are given in the
/// class comment.
fn is_valid_ordinal_bytes(bytes: &[u8]) -> bool {
    let length = bytes.len();
    if length < MIN_LENGTH {
        return false;
    }
    let mut found_non_zero = false;
    for &byte in bytes {
        if !(ZERO_DIGIT..=MAX_DIGIT).contains(&byte) {
            return false;
        }
        if byte > ZERO_DIGIT {
            found_non_zero = true;
        }
    }
    if !found_non_zero {
        return false;
    }
    if length > MIN_LENGTH && bytes.last() == Some(&ZERO_DIGIT) {
        return false;
    }
    true
}

/// `GetLengthWithoutTrailingZeroDigits`: the length of `bytes[..length]` with
/// its trailing zero digits removed. The search starts at `length - 1`, as
/// `find_last_not_of` does, and it stops at the end of `bytes`.
fn length_without_trailing_zero_digits(bytes: &[u8], length: usize) -> usize {
    if bytes.is_empty() {
        return 0;
    }
    // `length - 1` wraps when `length` is 0, and then the search starts at the
    // last byte, as the C++ `npos` argument does.
    let last_index = length.wrapping_sub(1).min(bytes.len() - 1);
    let Some(head) = bytes.get(..=last_index) else {
        return 0;
    };
    match head.iter().rposition(|&byte| byte != ZERO_DIGIT) {
        Some(end_position) => end_position + 1,
        // All zero digits.
        None => 0,
    }
}

/// `GetDigit`: the byte at `i`, or a zero digit past the end.
fn get_digit(bytes: &[u8], i: usize) -> u8 {
    bytes.get(i).copied().unwrap_or(ZERO_DIGIT)
}

/// `GetDigitValue`: the digit at `i` as a value from 0 to [`MAX_DIGIT_VALUE`].
fn get_digit_value(bytes: &[u8], i: usize) -> i32 {
    i32::from(get_digit(bytes, i)) - i32::from(ZERO_DIGIT)
}

/// `AddDigitValue`: adds `digit_value` to `bytes` at position `i`, carrying to
/// the left. Returns the carry out of the left-most digit.
fn add_digit_value(bytes: &mut [u8], i: usize, digit_value: i32) -> i32 {
    debug_assert!(i < bytes.len());
    let mut digit_value = digit_value;
    let radix = RADIX as i32;
    let mut j = i as isize;
    while j >= 0 && digit_value > 0 {
        let index = j as usize;
        let byte_j_value = get_digit_value(bytes, index) + digit_value;
        digit_value = byte_j_value / radix;
        debug_assert!(digit_value <= 1);
        let byte_j_value = byte_j_value % radix;
        if let Some(slot) = bytes.get_mut(index) {
            // The value is 0 to 25, so the sum fits in a byte.
            *slot = ZERO_DIGIT + byte_j_value as u8;
        }
        j -= 1;
    }
    digit_value
}

/// `GetProperLength`: the smallest length that keeps `bytes` greater than
/// `lower_bound` and valid. Panics if `bytes` is not greater than
/// `lower_bound`, as the C++ `CHECK_GT` does.
fn get_proper_length(lower_bound: &[u8], bytes: &[u8]) -> usize {
    assert!(bytes > lower_bound, "CHECK failed: bytes > lower_bound");
    let mut drop_length = length_without_trailing_zero_digits(bytes, bytes.len());
    // The ordinal can be cut after its last non-zero digit, if the order does
    // not change.
    if drop_length > MIN_LENGTH {
        let truncated_length = length_without_trailing_zero_digits(bytes, drop_length - 1);
        let truncated = bytes.get(..truncated_length).unwrap_or(&[]);
        if truncated_length > 0 && truncated > lower_bound {
            drop_length = truncated_length;
        }
    }
    drop_length.max(MIN_LENGTH)
}

/// `ComputeMidpoint`: the midpoint of `start` and `end`, as the digits of
/// `(start + end) / 2`. Panics if an internal carry is not zero, as the C++
/// `CHECK_EQ` does.
fn compute_midpoint(start: &[u8], end: &[u8]) -> Vec<u8> {
    let max_size = start.len().max(end.len()) + 1;
    let mut midpoint = vec![ZERO_DIGIT; max_size];
    // Computed from left to right, with a forward carry that is 0 or
    // MID_DIGIT_VALUE.
    let mut forward_carry = 0;
    for i in 0..max_size {
        let sum_value = get_digit_value(start, i) + get_digit_value(end, i);
        let digit_value = sum_value / 2 + forward_carry;
        assert_eq!(
            add_digit_value(&mut midpoint, i, digit_value),
            0,
            "CHECK_EQ failed: AddDigitValue"
        );
        forward_carry = if sum_value % 2 == 1 {
            MID_DIGIT_VALUE as i32
        } else {
            0
        };
    }
    debug_assert_eq!(forward_carry, 0);
    midpoint
}

/// `CreateOrdinalBetween`: an ordinal roughly between `start` and `end`, with
/// `start < end`. Panics if either is invalid or `start` is not less than
/// `end`.
fn create_ordinal_between(start: &StringOrdinal, end: &StringOrdinal) -> StringOrdinal {
    assert!(start.is_valid(), "CHECK failed: start.IsValid()");
    assert!(end.is_valid(), "CHECK failed: end.IsValid()");
    assert!(start.less_than(end), "CHECK failed: start.LessThan(end)");
    let start_bytes = &start.bytes;
    let end_bytes = &end.bytes;
    let mut midpoint = compute_midpoint(start_bytes, end_bytes);
    let proper_length = get_proper_length(start_bytes, &midpoint);
    midpoint.resize(proper_length, ZERO_DIGIT);
    debug_assert!(midpoint > *start_bytes);
    debug_assert!(midpoint < *end_bytes);
    let midpoint_ordinal = StringOrdinal::new(midpoint);
    debug_assert!(midpoint_ordinal.is_valid());
    midpoint_ordinal
}

/// `base::EscapeBytesAsInvalidJSONString` of `base/json/string_escape.cc`,
/// which no crate has. Every byte is written, so non-UTF-8 bytes are kept.
/// Bytes that are not printable ASCII are written as `\uXXXX`.
pub fn escape_bytes_as_invalid_json_string(bytes: &[u8], put_in_quotes: bool) -> String {
    let mut dest = String::with_capacity(bytes.len() + if put_in_quotes { 2 } else { 0 });
    if put_in_quotes {
        dest.push('"');
    }
    for &byte in bytes {
        match byte {
            0x08 => dest.push_str("\\b"),
            0x0C => dest.push_str("\\f"),
            b'\n' => dest.push_str("\\n"),
            b'\r' => dest.push_str("\\r"),
            b'\t' => dest.push_str("\\t"),
            b'\\' => dest.push_str("\\\\"),
            b'"' => dest.push_str("\\\""),
            // Escaped to keep scripts from running.
            b'<' => dest.push_str("\\u003C"),
            _ if !(32..=126).contains(&byte) => {
                dest.push_str(&format!("\\u{byte:04X}"));
            }
            _ => dest.push(char::from(byte)),
        }
    }
    if put_in_quotes {
        dest.push('"');
    }
    dest
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    /// The printable ASCII range of `absl::ascii_isprint`.
    fn is_non_empty_printable_string(text: &str) -> bool {
        !text.is_empty() && text.bytes().all(|b| (0x20..=0x7e).contains(&b))
    }

    fn ordinal(text: &str) -> StringOrdinal {
        StringOrdinal::new(text.as_bytes())
    }

    /// `CreateBetween` both ways, which must agree; returns the bytes as text.
    fn get_between(text1: &str, text2: &str) -> String {
        let ordinal1 = ordinal(text1);
        let ordinal2 = ordinal(text2);
        let between1 = ordinal1.create_between(&ordinal2);
        let between2 = ordinal2.create_between(&ordinal1);
        assert!(between1.equals(&between2));
        String::from_utf8(between1.to_internal_value()).unwrap_or_default()
    }

    #[test]
    fn invalid() {
        // Length criterion.
        assert!(!StringOrdinal::new(b"").is_valid());
        // Character criterion. The C++ test writes these as C strings, so each
        // has one byte and no terminating NUL.
        assert!(!StringOrdinal::new([b'a' - 1]).is_valid());
        assert!(!StringOrdinal::new([b'z' + 1]).is_valid());
        // Zero criterion.
        assert!(!ordinal("a").is_valid());
        // Trailing zero criterion.
        assert!(!ordinal("ba").is_valid());
    }

    #[test]
    fn valid() {
        // Length criterion.
        assert!(ordinal("b").is_valid());
    }

    #[test]
    fn create_initial_ordinal() {
        let ordinal = StringOrdinal::create_initial_ordinal();
        assert!(ordinal.is_valid());
        // "n" is the midpoint letter of the alphabet.
        assert!(ordinal.equals(&StringOrdinal::new(b"n")));
    }

    #[test]
    fn equals_or_both_invalid() {
        let valid_ordinal = StringOrdinal::create_initial_ordinal();
        let invalid_ordinal = StringOrdinal::invalid();
        assert!(valid_ordinal.equals_or_both_invalid(&valid_ordinal));
        assert!(invalid_ordinal.equals_or_both_invalid(&invalid_ordinal));
        assert!(!invalid_ordinal.equals_or_both_invalid(&valid_ordinal));
        assert!(!valid_ordinal.equals_or_both_invalid(&invalid_ordinal));
    }

    #[test]
    fn less_than() {
        let small_ordinal = ordinal("b");
        let middle_ordinal = ordinal("c");
        let big_ordinal = ordinal("d");
        assert!(!small_ordinal.less_than(&small_ordinal));
        assert!(small_ordinal.less_than(&middle_ordinal));
        assert!(small_ordinal.less_than(&big_ordinal));
        assert!(!middle_ordinal.less_than(&small_ordinal));
        assert!(!middle_ordinal.less_than(&middle_ordinal));
        assert!(middle_ordinal.less_than(&big_ordinal));
        assert!(!big_ordinal.less_than(&small_ordinal));
        assert!(!big_ordinal.less_than(&middle_ordinal));
        assert!(!big_ordinal.less_than(&big_ordinal));
    }

    #[test]
    fn greater_than() {
        let small_ordinal = ordinal("b");
        let middle_ordinal = ordinal("c");
        let big_ordinal = ordinal("d");
        assert!(!small_ordinal.greater_than(&small_ordinal));
        assert!(!small_ordinal.greater_than(&middle_ordinal));
        assert!(!small_ordinal.greater_than(&big_ordinal));
        assert!(middle_ordinal.greater_than(&small_ordinal));
        assert!(!middle_ordinal.greater_than(&middle_ordinal));
        assert!(!middle_ordinal.greater_than(&big_ordinal));
        assert!(big_ordinal.greater_than(&small_ordinal));
        assert!(big_ordinal.greater_than(&middle_ordinal));
        assert!(!big_ordinal.greater_than(&big_ordinal));
    }

    #[test]
    fn equals() {
        let ordinal1 = ordinal("b");
        let ordinal2 = ordinal("c");
        assert!(ordinal1.equals(&ordinal1));
        assert!(!ordinal1.equals(&ordinal2));
        assert!(!ordinal2.equals(&ordinal1));
        assert!(ordinal2.equals(&ordinal2));
    }

    #[test]
    #[should_panic(expected = "IsValid")]
    fn less_than_panics_on_an_invalid_ordinal() {
        let _ = StringOrdinal::invalid().less_than(&ordinal("b"));
    }

    #[test]
    fn to_internal_value() {
        assert_eq!(ordinal("c").to_internal_value(), b"c".to_vec());
        assert_eq!(ordinal("bcdef").to_internal_value(), b"bcdef".to_vec());
    }

    #[test]
    fn to_debug_string() {
        assert!(is_non_empty_printable_string(
            &StringOrdinal::invalid().to_debug_string()
        ));
        assert!(is_non_empty_printable_string(
            &StringOrdinal::new(b"invalid string").to_debug_string()
        ));
        assert!(is_non_empty_printable_string(
            &ordinal("c").to_debug_string()
        ));
        assert!(is_non_empty_printable_string(
            &ordinal("bcdef").to_debug_string()
        ));
        assert_eq!(StringOrdinal::invalid().to_debug_string(), "INVALID[]");
        assert_eq!(
            StringOrdinal::new(b"\x01\"<\\").to_debug_string(),
            "INVALID[\\u0001\\\"\\u003C\\\\]"
        );
    }

    #[test]
    fn less_than_fn() {
        let small_ordinal = ordinal("b");
        let middle_ordinal = ordinal("c");
        let big_ordinal = ordinal("d");
        let less_than = LessThanFn;
        assert!(!less_than.call(&small_ordinal, &small_ordinal));
        assert!(less_than.call(&small_ordinal, &middle_ordinal));
        assert!(less_than.call(&small_ordinal, &big_ordinal));
        assert!(!less_than.call(&middle_ordinal, &small_ordinal));
        assert!(!less_than.call(&middle_ordinal, &middle_ordinal));
        assert!(less_than.call(&middle_ordinal, &big_ordinal));
        assert!(!less_than.call(&big_ordinal, &small_ordinal));
        assert!(!less_than.call(&big_ordinal, &middle_ordinal));
        assert!(!less_than.call(&big_ordinal, &big_ordinal));
    }

    #[test]
    fn create_between_single_digit() {
        assert_eq!(get_between("b", "d"), "c");
        assert_eq!(get_between("b", "c"), "bn");
        assert_eq!(get_between("c", "d"), "cn");
    }

    #[test]
    fn create_between_different_lengths() {
        assert_eq!(get_between("b", "bb"), "ban");
        assert_eq!(get_between("b", "db"), "c");
        assert_eq!(get_between("bd", "c"), "bo");
        assert_eq!(get_between("baaab", "d"), "c");
        assert_eq!(get_between("baaac", "d"), "c");
        assert_eq!(get_between("b", "daaac"), "c");
    }

    #[test]
    fn create_between_overflow() {
        assert_eq!(get_between("ab", "bb"), "ao");
        assert_eq!(get_between("bb", "cb"), "bo");
        assert_eq!(get_between("bbb", "bcb"), "bbo");
        assert_eq!(get_between("aab", "ddd"), "bo");
        assert_eq!(get_between("ccc", "ddd"), "cpp");
        assert_eq!(get_between("cab", "ddd"), "co");
        assert_eq!(get_between("aad", "ddd"), "bo");
        assert_eq!(get_between("cccd", "bbbd"), "boo");
    }

    #[test]
    fn create_before() {
        assert_eq!(ordinal("b").create_before().to_internal_value(), b"an");
        assert_eq!(ordinal("bb").create_before().to_internal_value(), b"ao");
        assert_eq!(ordinal("bc").create_before().to_internal_value(), b"ao");
        assert_eq!(ordinal("bd").create_before().to_internal_value(), b"ap");
    }

    #[test]
    fn create_after() {
        assert_eq!(ordinal("d").create_after().to_internal_value(), b"o");
        assert_eq!(ordinal("dc").create_after().to_internal_value(), b"on");
        assert_eq!(ordinal("dddc").create_after().to_internal_value(), b"ooon");
        assert_eq!(ordinal("cc").create_after().to_internal_value(), b"o");
        assert_eq!(ordinal("cd").create_after().to_internal_value(), b"o");
    }

    #[test]
    fn equals_fn() {
        let ordinal1 = ordinal("b");
        let ordinal2 = ordinal("c");
        let equals = EqualsFn;
        assert!(equals.call(&ordinal1, &ordinal1));
        assert!(!equals.call(&ordinal1, &ordinal2));
        assert!(!equals.call(&ordinal2, &ordinal1));
        assert!(equals.call(&ordinal2, &ordinal2));
    }

    #[test]
    fn sort() {
        let ordinal1 = ordinal("bcefg");
        let ordinal2 = ordinal("gfecb");
        let ordinal3 = ordinal("ihgfe");
        let ordinal4 = ordinal("jihgf");
        let sorted_ordinals = [ordinal1.clone(), ordinal2.clone(), ordinal3, ordinal4];
        // The C++ test shuffles with base::RandomShuffle, which chromium-base
        // does not have. This port shuffles with a fixed-seed generator, for
        // many seeds, so that many orders are tried. The sorted result does not
        // depend on the order of the input.
        for seed in 1..=200u64 {
            let mut ordinals = sorted_ordinals.clone();
            shuffle_with_seed(&mut ordinals, seed);
            ordinals.sort_by(|a, b| {
                if LessThanFn.call(a, b) {
                    Ordering::Less
                } else if LessThanFn.call(b, a) {
                    Ordering::Greater
                } else {
                    Ordering::Equal
                }
            });
            assert!(ordinals
                .iter()
                .zip(sorted_ordinals.iter())
                .all(|(a, b)| EqualsFn.call(a, b)));
        }
    }

    /// Fisher-Yates shuffle with a xorshift64 generator. Test code only.
    fn shuffle_with_seed(ordinals: &mut [StringOrdinal], seed: u64) {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        for i in (1..ordinals.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let j = (state % (i as u64 + 1)) as usize;
            ordinals.swap(i, j);
        }
    }
}
