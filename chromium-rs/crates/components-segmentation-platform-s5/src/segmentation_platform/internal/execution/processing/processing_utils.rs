// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/processing/processing_utils.{h,cc}`.

/// `base::StringToInt` as the C++ code uses it here. C++ writes the value that
/// it read before it failed, and the caller ignores the result, so this returns
/// that value together with whether the text was a valid number.
///
/// Leading whitespace is skipped but makes the result invalid. One leading `+`
/// or `-` is accepted. Digits are read until the first character that is not a
/// digit. On overflow the value is clamped to the bounds of `i32`.
fn string_to_int_partial(text: &[u8]) -> (i32, bool) {
    let mut index = 0;
    let mut has_leading_whitespace = false;
    while let Some(&byte) = text.get(index) {
        if !matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
            break;
        }
        has_leading_whitespace = true;
        index += 1;
    }
    let mut negative = false;
    match text.get(index) {
        Some(b'-') => {
            negative = true;
            index += 1;
        }
        Some(b'+') => index += 1,
        _ => {}
    }
    let digits = text.get(index..).unwrap_or_default();
    if digits.is_empty() {
        return (0, false);
    }
    let mut value: i64 = 0;
    let mut valid = true;
    let mut overflow = false;
    for &byte in digits {
        if !byte.is_ascii_digit() {
            valid = false;
            break;
        }
        let digit = i64::from(byte - b'0');
        let next = if negative {
            value * 10 - digit
        } else {
            value * 10 + digit
        };
        if next > i64::from(i32::MAX) {
            overflow = true;
            value = i64::from(i32::MAX);
            break;
        }
        if next < i64::from(i32::MIN) {
            overflow = true;
            value = i64::from(i32::MIN);
            break;
        }
        value = next;
    }
    if overflow {
        return (value as i32, false);
    }
    (value as i32, valid && !has_leading_whitespace)
}

/// `ProcessOsVersionString`: returns the OS version of an Android device as an
/// integer.
pub fn process_os_version_string(os_version: &[u8]) -> i32 {
    // Special case handling for `os_version` string.
    match os_version {
        b"5.0.99" => return 6,
        b"6.0.99" => return 7,
        b"7.0.99" => return 8,
        b"8.0.99" => return 9,
        b"9.0.99" => return 10,
        b"10.0.99" => return 11,
        _ => {}
    }

    // Note: some special cases (such as "10.0") have a non-trivial number of
    // clients, but when they are a trivial minority of their major version, the
    // special version is not mainstream and the OS version is left as unknown.
    // For a version starting from 10 or above with dots.
    if let Some(found) = os_version.iter().position(|&byte| byte == b'.') {
        let (value, valid) = string_to_int_partial(&os_version[..found]);
        if valid {
            return value;
        }
    }

    // Returns the best effort parsing of the version number.
    string_to_int_partial(os_version).0
}
