// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/content/utility/fingerprint_parser.{h,cc}`.

use components_payments_s2::error_logger::ErrorLog;

/// Length of a fingerprint of 32 bytes written as `XX:XX:...` with colons.
const FINGERPRINT_LENGTH: usize = 32 * 3 - 1;

/// `IsUpperCaseHexDigit`: `0` to `9` and `A` to `F`.
fn is_upper_case_hex_digit(c: u8) -> bool {
    c.is_ascii_digit() || (b'A'..=b'F').contains(&c)
}

/// `HexDigitToByte`. Only called on a digit that passed `is_upper_case_hex_digit`.
fn hex_digit_to_byte(c: u8) -> u8 {
    if c.is_ascii_digit() {
        c - b'0'
    } else {
        c - b'A' + 10
    }
}

/// `payments::FingerprintStringToByteArray`: converts a string such as
/// `"01:02:03:..."` into the 32 bytes it stands for. Returns an empty list on
/// error, and reports the reason to `log`.
///
/// The input is bytes, as in the C++ `std::string_view`. Any byte that is not
/// ASCII is an error.
pub fn fingerprint_string_to_byte_array(input: &[u8], log: &dyn ErrorLog) -> Vec<u8> {
    let mut output = Vec::new();
    if !input.is_ascii() {
        log.error("Fingerprint should be an ASCII string.");
        return output;
    }

    if input.len() != FINGERPRINT_LENGTH {
        // The input is ASCII, so the lossy conversion is exact.
        let shown = if input.len() > FINGERPRINT_LENGTH {
            format!(
                "{}...",
                String::from_utf8_lossy(&input[..FINGERPRINT_LENGTH])
            )
        } else {
            String::from_utf8_lossy(input).into_owned()
        };
        log.error(&format!(
            "Fingerprint \"{shown}\" should contain exactly {FINGERPRINT_LENGTH} characters."
        ));
        return output;
    }

    let text = String::from_utf8_lossy(input);
    let mut i = 0;
    while i < input.len() {
        // `i < size - 2` in the C++ is `i + 2 < size` here.
        if let Some(&separator) = input.get(i + 2) {
            if separator != b':' {
                log.error(&format!(
                    "Bytes in fingerprint \"{text}\" should be separated by \":\" characters."
                ));
                output.clear();
                return output;
            }
        }

        let (Some(&big_end), Some(&little_end)) = (input.get(i), input.get(i + 1)) else {
            output.clear();
            return output;
        };
        if !is_upper_case_hex_digit(big_end) || !is_upper_case_hex_digit(little_end) {
            log.error(&format!(
                "Bytes in fingerprint \"{text}\" should be upper case hex digits 0-9 and A-F."
            ));
            output.clear();
            return output;
        }

        output.push(hex_digit_to_byte(big_end) * 16 + hex_digit_to_byte(little_end));
        i += 3;
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_payments_s2::error_logger::ErrorLogger;

    fn parse(input: &str) -> Vec<u8> {
        let mut log = ErrorLogger::new();
        log.disable_in_test();
        fingerprint_string_to_byte_array(input.as_bytes(), &log)
    }

    #[test]
    fn check_input_size() {
        // To short.
        assert!(parse(concat!(
            "00:01:02:03:04:05:06:07:08:09:",
            "A0:A1:A2:A3:A4:A5:A6:A7:A8:A9:",
            "B0:B1:B2:B3:B4:B5:B6:B7:B8:B9:",
            "C0:C"
        ))
        .is_empty());
        assert!(parse(concat!(
            "00:01:02:03:04:05:06:07:08:09:",
            "A0:A1:A2:A3:A4:A5:A6:A7:A8:A9:",
            "B0:B1:B2:B3:B4:B5:B6:B7:B8:B9:",
            "C0:"
        ))
        .is_empty());
        assert!(parse(concat!(
            "00:01:02:03:04:05:06:07:08:09:",
            "A0:A1:A2:A3:A4:A5:A6:A7:A8:A9:",
            "B0:B1:B2:B3:B4:B5:B6:B7:B8:B9:",
            "C0"
        ))
        .is_empty());
        // To long.
        assert!(parse(concat!(
            "00:01:02:03:04:05:06:07:08:09:",
            "A0:A1:A2:A3:A4:A5:A6:A7:A8:A9:",
            "B0:B1:B2:B3:B4:B5:B6:B7:B8:B9:",
            "C0:C11"
        ))
        .is_empty());
        assert!(parse(concat!(
            "00:01:02:03:04:05:06:07:08:09:",
            "A0:A1:A2:A3:A4:A5:A6:A7:A8:A9:",
            "B0:B1:B2:B3:B4:B5:B6:B7:B8:B9:",
            "C0:C1:"
        ))
        .is_empty());
        assert!(parse(concat!(
            "00:01:02:03:04:05:06:07:08:09:",
            "A0:A1:A2:A3:A4:A5:A6:A7:A8:A9:",
            "B0:B1:B2:B3:B4:B5:B6:B7:B8:B9:",
            "C0:C1:C"
        ))
        .is_empty());
        assert!(parse(concat!(
            "00:01:02:03:04:05:06:07:08:09:",
            "A0:A1:A2:A3:A4:A5:A6:A7:A8:A9:",
            "B0:B1:B2:B3:B4:B5:B6:B7:B8:B9:",
            "C0:C1:C2"
        ))
        .is_empty());
    }

    #[test]
    fn check_colon_separator() {
        assert!(parse(concat!(
            "00-01-02-03-04-05-06-07-08-09-",
            "A0-A1-A2-A3-A4-A5-A6-A7-A8-A9-",
            "B0-B1-B2-B3-B4-B5-B6-B7-B8-B9-",
            "C0-C1"
        ))
        .is_empty());
    }

    #[test]
    fn must_be_hex() {
        assert!(parse(concat!(
            "G0:G1:G2:G3:G4:G5:G6:G7:G8:G9:",
            "A0:A1:A2:A3:A4:A5:A6:A7:A8:A9:",
            "B0:B1:B2:B3:B4:B5:B6:B7:B8:B9:",
            "C0:C1"
        ))
        .is_empty());
    }

    #[test]
    fn must_be_upper_case_hex() {
        assert!(parse(concat!(
            "00:01:02:03:04:05:06:07:08:09:",
            "a0:a1:a2:a3:a4:a5:a6:a7:a8:a9:",
            "b0:b1:b2:b3:b4:b5:b6:b7:b8:b9:",
            "c0:c1"
        ))
        .is_empty());
    }

    #[test]
    fn must_be_ascii() {
        assert!(parse(concat!(
            "β:01:02:03:04:05:06:07:08:09:",
            "A0:A1:A2:A3:A4:A5:A6:A7:A8:A9:",
            "B0:B1:B2:B3:B4:B5:B6:B7:B8:B9:",
            "C0:C1"
        ))
        .is_empty());
    }

    #[test]
    fn correct_parsing() {
        let actual_output = parse(concat!(
            "00:01:02:03:04:05:06:07:08:09:A0:",
            "A1:A2:A3:A4:A5:A6:A7:A8:A9:B0:B1:",
            "B2:B3:B4:B5:B6:B7:B8:B9:FE:FF"
        ));
        let expect_output: Vec<u8> = vec![
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0xA0, 0xA1, 0xA2, 0xA3,
            0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xB0, 0xB1, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7,
            0xB8, 0xB9, 0xFE, 0xFF,
        ];
        assert_eq!(expect_output, actual_output);
    }
}
