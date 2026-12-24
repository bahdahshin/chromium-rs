// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Integer parsing helpers that follow `base::StringToInt64` and
//! `net::ParseUint32` from the C++ tree.

/// Failure reason for [`parse_uint32_non_negative`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParseIntError {
    /// The input is not a sequence of ASCII digits.
    Malformed,
    /// The input is a sequence of digits whose value does not fit.
    Overflow,
}

/// True for the characters `base::IsAsciiWhitespace` accepts: TAB, LF, VT,
/// FF, CR and SPACE.
pub(crate) fn is_ascii_whitespace(c: u8) -> bool {
    matches!(c, b'\t' | b'\n' | 0x0B | 0x0C | b'\r' | b' ')
}

/// Parses `input` as `1*DIGIT` (the `ParseIntFormat::NON_NEGATIVE` format)
/// into a `u32`. Leading zeros are allowed.
pub(crate) fn parse_uint32_non_negative(input: &[u8]) -> Result<u32, ParseIntError> {
    if !is_digit_string(input) {
        return Err(ParseIntError::Malformed);
    }
    let mut value: u32 = 0;
    for &digit in input {
        let d = u32::from(digit.saturating_sub(b'0'));
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(d))
            .ok_or(ParseIntError::Overflow)?;
    }
    Ok(value)
}

/// Parses `input` as `1*DIGIT` into an `i64`, saturating to `i64::MAX` when the
/// value is too large. Returns `None` if `input` is not all digits (including
/// when it is empty).
///
/// This matches how `ParseFetchSingleRange` treats overflowing numbers.
pub(crate) fn parse_digits_saturating_i64(input: &[u8]) -> Option<i64> {
    if !is_digit_string(input) {
        return None;
    }
    let mut value: i64 = 0;
    for &digit in input {
        let d = i64::from(digit.saturating_sub(b'0'));
        value = value.saturating_mul(10).saturating_add(d);
    }
    Some(value)
}

/// Port of `base::StringToInt64`.
///
/// Accepts an optional single `+` or `-`, followed by one or more ASCII digits
/// covering the whole input. Leading whitespace is rejected, and so is any
/// value outside the `i64` range.
pub(crate) fn string_to_int64(input: &[u8]) -> Option<i64> {
    let (&first, rest) = input.split_first()?;
    if is_ascii_whitespace(first) {
        return None;
    }
    let (negative, digits) = match first {
        b'-' => (true, rest),
        b'+' => (false, rest),
        _ => (false, input),
    };
    if !is_digit_string(digits) {
        return None;
    }
    let mut magnitude: u64 = 0;
    for &digit in digits {
        let d = u64::from(digit.saturating_sub(b'0'));
        magnitude = magnitude.checked_mul(10)?.checked_add(d)?;
    }
    if negative {
        if magnitude == 1u64 << 63 {
            return Some(i64::MIN);
        }
        let m = i64::try_from(magnitude).ok()?;
        Some(-m)
    } else {
        i64::try_from(magnitude).ok()
    }
}

/// True when `input` is non-empty and every byte is an ASCII digit.
fn is_digit_string(input: &[u8]) -> bool {
    !input.is_empty() && input.iter().all(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uint32_non_negative() {
        assert_eq!(parse_uint32_non_negative(b"0"), Ok(0));
        assert_eq!(parse_uint32_non_negative(b"0003"), Ok(3));
        assert_eq!(parse_uint32_non_negative(b"4294967295"), Ok(u32::MAX));
        assert_eq!(
            parse_uint32_non_negative(b"4294967296"),
            Err(ParseIntError::Overflow)
        );
        assert_eq!(
            parse_uint32_non_negative(b""),
            Err(ParseIntError::Malformed)
        );
        assert_eq!(
            parse_uint32_non_negative(b"-1"),
            Err(ParseIntError::Malformed)
        );
        assert_eq!(
            parse_uint32_non_negative(b"+1"),
            Err(ParseIntError::Malformed)
        );
        assert_eq!(
            parse_uint32_non_negative(b"1a"),
            Err(ParseIntError::Malformed)
        );
    }

    #[test]
    fn string_to_int64_signs_and_bounds() {
        assert_eq!(string_to_int64(b"123"), Some(123));
        assert_eq!(string_to_int64(b"+123"), Some(123));
        assert_eq!(string_to_int64(b"-123"), Some(-123));
        assert_eq!(string_to_int64(b"-"), None);
        assert_eq!(string_to_int64(b"+"), None);
        assert_eq!(string_to_int64(b"--1"), None);
        assert_eq!(string_to_int64(b" 1"), None);
        assert_eq!(string_to_int64(b"1 "), None);
        assert_eq!(string_to_int64(b""), None);
        assert_eq!(string_to_int64(b"9223372036854775807"), Some(i64::MAX));
        assert_eq!(string_to_int64(b"9223372036854775808"), None);
        assert_eq!(string_to_int64(b"-9223372036854775808"), Some(i64::MIN));
        assert_eq!(string_to_int64(b"-9223372036854775809"), None);
        assert_eq!(string_to_int64(b"99999999999999999999999999"), None);
    }

    #[test]
    fn digits_saturate() {
        assert_eq!(parse_digits_saturating_i64(b"5"), Some(5));
        assert_eq!(
            parse_digits_saturating_i64(b"999999999999999999999"),
            Some(i64::MAX)
        );
        assert_eq!(parse_digits_saturating_i64(b"-5"), None);
        assert_eq!(parse_digits_saturating_i64(b""), None);
    }
}
