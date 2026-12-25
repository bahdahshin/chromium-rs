// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/parse_number.{h,cc}`: integer parsing for network
//! protocols.
//!
//! The C++ API returns a bool and writes the output through a pointer. Here
//! each function returns a `Result`: the output is only produced on success,
//! and the error says why parsing failed.
//!
//! The C++ `base::StringToInt*()` family is not ported as a separate
//! function. Its only behaviour used here is: after the format checks, the
//! whole input must be an optional `-` and ASCII digits, and the value must
//! fit in the output type. That is implemented directly, with exact integer
//! arithmetic.

/// Format to use when parsing integers. See the C++ `ParseIntFormat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseIntFormat {
    /// Accepts non-negative base 10 integers of the form `1*DIGIT`. Leading
    /// zeros are allowed, so `"0003"` parses as 3. A `-` fails with
    /// `FailedParse`.
    NonNegative,
    /// Accepts `["-"] 1*DIGIT`. `"-0"` is valid.
    OptionallyNegative,
    /// Like `NonNegative`, but rejects leading zeros, except for `"0"`.
    StrictNonNegative,
    /// Like `OptionallyNegative`, but rejects `"-0"` and leading zeros,
    /// except for `"0"`.
    StrictOptionallyNegative,
}

/// The specific reason why a `parse_int*` or `parse_uint*` function failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseIntError {
    /// The number is valid, but too large for the output type.
    FailedOverflow,
    /// The number is valid, but too small for the output type.
    FailedUnderflow,
    /// The input is not a valid decimal number in the given format.
    FailedParse,
}

/// The parsed sign and magnitude of a valid number. `magnitude` saturates at
/// `u128::MAX`, which is larger than every output type, so an overflow is
/// still detected.
struct Parsed {
    negative: bool,
    magnitude: u128,
}

/// Checks the format rules, then reads the digits. Mirrors the checks in
/// `ParseIntHelper()` in the C++ file.
fn parse_int_helper(input: &[u8], format: ParseIntFormat) -> Result<Parsed, ParseIntError> {
    if input.is_empty() {
        return Err(ParseIntError::FailedParse);
    }
    let is_non_negative = matches!(
        format,
        ParseIntFormat::NonNegative | ParseIntFormat::StrictNonNegative
    );
    let is_strict = matches!(
        format,
        ParseIntFormat::StrictNonNegative | ParseIntFormat::StrictOptionallyNegative
    );
    let first = input[0];
    let starts_with_negative = first == b'-';
    let starts_with_digit = first.is_ascii_digit();
    if !starts_with_digit {
        // The length check catches "-" alone.
        if is_non_negative || !starts_with_negative || input.len() < 2 {
            return Err(ParseIntError::FailedParse);
        }
        // "-0" and "-0..." are not minimal, so they fail in strict mode.
        if is_strict && input[1] == b'0' {
            return Err(ParseIntError::FailedParse);
        }
    } else if is_strict && first == b'0' && input.len() > 1 {
        // A leading zero is only allowed for the single digit "0".
        return Err(ParseIntError::FailedParse);
    }

    let digits = if starts_with_negative {
        &input[1..]
    } else {
        input
    };
    // Every byte must be a digit. This rejects "+", spaces, NUL and anything
    // else, as the C++ conversion does.
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Err(ParseIntError::FailedParse);
    }
    let mut magnitude: u128 = 0;
    for &digit in digits {
        magnitude = magnitude
            .saturating_mul(10)
            .saturating_add(u128::from(digit - b'0'));
    }
    Ok(Parsed {
        negative: starts_with_negative,
        magnitude,
    })
}

/// Converts a parsed number into a signed type with bounds `[MIN, MAX]`.
fn to_signed(parsed: Parsed, min: i128, max: i128) -> Result<i128, ParseIntError> {
    if parsed.negative {
        // The magnitude of `min` is `-min`, which is allowed.
        let limit = min.unsigned_abs();
        if parsed.magnitude > limit {
            return Err(ParseIntError::FailedUnderflow);
        }
        // `magnitude <= limit <= 2^63`, so negating in i128 is exact.
        Ok(-(parsed.magnitude as i128))
    } else {
        let limit = max as u128;
        if parsed.magnitude > limit {
            return Err(ParseIntError::FailedOverflow);
        }
        Ok(parsed.magnitude as i128)
    }
}

/// Converts a parsed number into an unsigned type with maximum `max`.
fn to_unsigned(parsed: Parsed, max: u128) -> Result<u128, ParseIntError> {
    if parsed.negative {
        // Cannot happen for the unsigned functions, which reject a `-` in
        // their formats. Kept as the C++ does: a negative value is never
        // accepted for an unsigned type.
        return Err(ParseIntError::FailedParse);
    }
    if parsed.magnitude > max {
        return Err(ParseIntError::FailedOverflow);
    }
    Ok(parsed.magnitude)
}

/// Parses `input` as a 32-bit signed integer in the given format.
pub fn parse_int32(input: &[u8], format: ParseIntFormat) -> Result<i32, ParseIntError> {
    let parsed = parse_int_helper(input, format)?;
    let value = to_signed(parsed, i128::from(i32::MIN), i128::from(i32::MAX))?;
    // The range check above guarantees the value fits.
    i32::try_from(value).map_err(|_| ParseIntError::FailedOverflow)
}

/// Parses `input` as a 64-bit signed integer in the given format.
pub fn parse_int64(input: &[u8], format: ParseIntFormat) -> Result<i64, ParseIntError> {
    let parsed = parse_int_helper(input, format)?;
    let value = to_signed(parsed, i128::from(i64::MIN), i128::from(i64::MAX))?;
    i64::try_from(value).map_err(|_| ParseIntError::FailedOverflow)
}

/// Parses `input` as a 32-bit unsigned integer. `format` must be
/// `NonNegative` or `StrictNonNegative`.
///
/// The C++ code CHECKs this and crashes on other formats. This port cannot
/// panic, so any other format returns `FailedParse`.
pub fn parse_uint32(input: &[u8], format: ParseIntFormat) -> Result<u32, ParseIntError> {
    if !matches!(
        format,
        ParseIntFormat::NonNegative | ParseIntFormat::StrictNonNegative
    ) {
        return Err(ParseIntError::FailedParse);
    }
    let parsed = parse_int_helper(input, format)?;
    let value = to_unsigned(parsed, u128::from(u32::MAX))?;
    u32::try_from(value).map_err(|_| ParseIntError::FailedOverflow)
}

/// Parses `input` as a 64-bit unsigned integer. `format` must be
/// `NonNegative` or `StrictNonNegative`. See `parse_uint32()` for other
/// formats.
pub fn parse_uint64(input: &[u8], format: ParseIntFormat) -> Result<u64, ParseIntError> {
    if !matches!(
        format,
        ParseIntFormat::NonNegative | ParseIntFormat::StrictNonNegative
    ) {
        return Err(ParseIntError::FailedParse);
    }
    let parsed = parse_int_helper(input, format)?;
    let value = to_unsigned(parsed, u128::from(u64::MAX))?;
    u64::try_from(value).map_err(|_| ParseIntError::FailedOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The decimal string of `i32::MAX + 1`.
    const I32_OVERFLOW: &str = "2147483648";
    /// The decimal string of `i32::MIN - 1`.
    const I32_UNDERFLOW: &str = "-2147483649";

    const ANNOTATED: &[(&str, i64, bool, bool)] = &[
        ("0", 0, true, true),
        ("10", 10, true, true),
        ("1234566", 1234566, true, true),
        ("00", 0, true, false),
        ("010", 10, true, false),
        ("0010", 10, true, false),
        ("-10", -10, false, true),
        ("-1234566", -1234566, false, true),
        ("-0", 0, false, false),
        ("-00", 0, false, false),
        ("-010", -10, false, false),
        (
            "-0000000000000000000000000000000000001234566",
            -1234566,
            false,
            false,
        ),
    ];

    const INVALID: &[&str] = &[
        "", "-", "--", "23-", "134-34", "- ", "    ", "+42", " 123", "123 ", "123\n", "0xFF",
        "-0xFF", "0x11", "-0x11", "x11", "-x11", "F11", "-F11", "AF", "-AF", "0AF", "0.0", "13.",
        "13,000", "13.000", "13/5", "Inf", "NaN", "null", "dog",
    ];

    const FORMATS: [ParseIntFormat; 4] = [
        ParseIntFormat::NonNegative,
        ParseIntFormat::OptionallyNegative,
        ParseIntFormat::StrictNonNegative,
        ParseIntFormat::StrictOptionallyNegative,
    ];

    fn non_negative(format: ParseIntFormat) -> bool {
        matches!(
            format,
            ParseIntFormat::NonNegative | ParseIntFormat::StrictNonNegative
        )
    }

    fn strict(format: ParseIntFormat) -> bool {
        matches!(
            format,
            ParseIntFormat::StrictNonNegative | ParseIntFormat::StrictOptionallyNegative
        )
    }

    #[test]
    fn annotated_inputs_int32() {
        for &format in &FORMATS {
            for &(input, expected, is_non_negative, is_strict_input) in ANNOTATED {
                let valid = (is_non_negative || !non_negative(format))
                    && (is_strict_input || !strict(format));
                let result = parse_int32(input.as_bytes(), format);
                if valid {
                    assert_eq!(
                        result,
                        Ok(expected as i32),
                        "input {input} format {format:?}"
                    );
                } else {
                    assert_eq!(
                        result,
                        Err(ParseIntError::FailedParse),
                        "input {input} format {format:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn annotated_inputs_int64() {
        for &format in &FORMATS {
            for &(input, expected, is_non_negative, is_strict_input) in ANNOTATED {
                let valid = (is_non_negative || !non_negative(format))
                    && (is_strict_input || !strict(format));
                let result = parse_int64(input.as_bytes(), format);
                if valid {
                    assert_eq!(result, Ok(expected), "input {input} format {format:?}");
                } else {
                    assert_eq!(result, Err(ParseIntError::FailedParse));
                }
            }
        }
    }

    #[test]
    fn annotated_inputs_uint() {
        for &format in &[
            ParseIntFormat::NonNegative,
            ParseIntFormat::StrictNonNegative,
        ] {
            for &(input, expected, is_non_negative, is_strict_input) in ANNOTATED {
                // The unsigned functions only accept non-negative formats, so
                // every format here is non-negative.
                let valid = is_non_negative && (is_strict_input || !strict(format));
                let result32 = parse_uint32(input.as_bytes(), format);
                let result64 = parse_uint64(input.as_bytes(), format);
                if valid {
                    assert_eq!(
                        result32,
                        Ok(expected as u32),
                        "input {input} format {format:?}"
                    );
                    assert_eq!(
                        result64,
                        Ok(expected as u64),
                        "input {input} format {format:?}"
                    );
                } else {
                    assert_eq!(result32, Err(ParseIntError::FailedParse));
                    assert_eq!(result64, Err(ParseIntError::FailedParse));
                }
            }
        }
    }

    #[test]
    fn invalid_inputs_fail_in_every_format() {
        for &format in &FORMATS {
            for &input in INVALID {
                assert_eq!(
                    parse_int32(input.as_bytes(), format),
                    Err(ParseIntError::FailedParse),
                    "input {input:?} format {format:?}"
                );
                assert_eq!(
                    parse_int64(input.as_bytes(), format),
                    Err(ParseIntError::FailedParse),
                    "input {input:?} format {format:?}"
                );
            }
        }
        for &format in &[
            ParseIntFormat::NonNegative,
            ParseIntFormat::StrictNonNegative,
        ] {
            for &input in INVALID {
                assert_eq!(
                    parse_uint32(input.as_bytes(), format),
                    Err(ParseIntError::FailedParse)
                );
                assert_eq!(
                    parse_uint64(input.as_bytes(), format),
                    Err(ParseIntError::FailedParse)
                );
            }
        }
    }

    #[test]
    fn int32_max_min_overflow_underflow() {
        for &format in &FORMATS {
            assert_eq!(
                parse_int32(i32::MAX.to_string().as_bytes(), format),
                Ok(i32::MAX)
            );
            assert_eq!(
                parse_int32(I32_OVERFLOW.as_bytes(), format),
                Err(ParseIntError::FailedOverflow)
            );
            // Trailing garbage is a parse error, even when the number would
            // overflow.
            assert_eq!(
                parse_int32(format!("{} ", i32::MAX).as_bytes(), format),
                Err(ParseIntError::FailedParse)
            );
            assert_eq!(
                parse_int32(format!("{I32_OVERFLOW} ").as_bytes(), format),
                Err(ParseIntError::FailedParse)
            );
            // Embedded NUL is a parse error.
            assert_eq!(
                parse_int32(b"123\0", format),
                Err(ParseIntError::FailedParse)
            );
            if non_negative(format) {
                assert_eq!(
                    parse_int32(i32::MIN.to_string().as_bytes(), format),
                    Err(ParseIntError::FailedParse)
                );
            } else {
                assert_eq!(
                    parse_int32(i32::MIN.to_string().as_bytes(), format),
                    Ok(i32::MIN)
                );
                assert_eq!(
                    parse_int32(I32_UNDERFLOW.as_bytes(), format),
                    Err(ParseIntError::FailedUnderflow)
                );
            }
        }
    }

    #[test]
    fn int64_max_min_overflow_underflow() {
        for &format in &FORMATS {
            assert_eq!(
                parse_int64(i64::MAX.to_string().as_bytes(), format),
                Ok(i64::MAX)
            );
            let overflow = format!("{}", i64::MAX as u64 + 1);
            assert_eq!(
                parse_int64(overflow.as_bytes(), format),
                Err(ParseIntError::FailedOverflow)
            );
            assert_eq!(
                parse_int64(format!("{} ", i64::MAX).as_bytes(), format),
                Err(ParseIntError::FailedParse)
            );
            assert_eq!(
                parse_int64(format!("{overflow} ").as_bytes(), format),
                Err(ParseIntError::FailedParse)
            );
            if non_negative(format) {
                assert_eq!(
                    parse_int64(i64::MIN.to_string().as_bytes(), format),
                    Err(ParseIntError::FailedParse)
                );
            } else {
                assert_eq!(
                    parse_int64(i64::MIN.to_string().as_bytes(), format),
                    Ok(i64::MIN)
                );
                assert_eq!(
                    parse_int64(
                        format!("-{}", i64::MIN.unsigned_abs() + 1).as_bytes(),
                        format
                    ),
                    Err(ParseIntError::FailedUnderflow)
                );
            }
        }
    }

    #[test]
    fn uint_max_overflow() {
        for &format in &[
            ParseIntFormat::NonNegative,
            ParseIntFormat::StrictNonNegative,
        ] {
            assert_eq!(
                parse_uint32(u32::MAX.to_string().as_bytes(), format),
                Ok(u32::MAX)
            );
            assert_eq!(
                parse_uint32((u32::MAX as u64 + 1).to_string().as_bytes(), format),
                Err(ParseIntError::FailedOverflow)
            );
            assert_eq!(
                parse_uint32(format!("{} ", u32::MAX).as_bytes(), format),
                Err(ParseIntError::FailedParse)
            );
            assert_eq!(
                parse_uint32(format!("{} ", u32::MAX as u64 + 1).as_bytes(), format),
                Err(ParseIntError::FailedParse)
            );
            assert_eq!(
                parse_uint64(u64::MAX.to_string().as_bytes(), format),
                Ok(u64::MAX)
            );
            assert_eq!(
                parse_uint64(format!("{}", u64::MAX as u128 + 1).as_bytes(), format),
                Err(ParseIntError::FailedOverflow)
            );
            assert_eq!(
                parse_uint64(format!("{} ", u64::MAX).as_bytes(), format),
                Err(ParseIntError::FailedParse)
            );
            assert_eq!(
                parse_uint64(format!("{} ", u64::MAX as u128 + 1).as_bytes(), format),
                Err(ParseIntError::FailedParse)
            );
            assert_eq!(
                parse_uint64(b"123\0", format),
                Err(ParseIntError::FailedParse)
            );
        }
    }

    #[test]
    fn unsigned_rejects_non_unsigned_formats() {
        assert_eq!(
            parse_uint32(b"5", ParseIntFormat::OptionallyNegative),
            Err(ParseIntError::FailedParse)
        );
        assert_eq!(
            parse_uint64(b"5", ParseIntFormat::StrictOptionallyNegative),
            Err(ParseIntError::FailedParse)
        );
    }
}
