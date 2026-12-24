// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Conversions for MP4 box fields, after `media/muxers/mp4_type_conversion.h`
//! and `mp4_type_conversion.cc`.

use chromium_base::time::{Time, TimeDelta};

/// Jan. 1, 1904, in UTC time, the epoch used in MP4.
///
/// The C++ value is 9561628800 seconds after the Windows epoch. The Rust
/// `Time` counts from 1601-01-01 as well, so the value is the same here.
pub const MP4_EPOCH: Time = Time::from_origin(TimeDelta::from_secs(9_561_628_800));

/// "und" on ISO 639-2/T, the undefined language.
pub const UNDEFINED_LANGUAGE_CODE: u16 = 0x55C4;

/// Converts an ISO 639-2/T language code (three ASCII letters) to the 16-bit
/// packed form used in MP4. Each letter takes 5 bits, as the letter minus
/// 0x60. Any other input gives [`UNDEFINED_LANGUAGE_CODE`]. That covers a
/// length other than three bytes, and any letter outside `a` to `z`.
pub fn convert_iso639_language_code_to_u16(language: &str) -> u16 {
    let bytes = language.as_bytes();
    // Handle undefined or unsupported format.
    if bytes.len() != 3 {
        return UNDEFINED_LANGUAGE_CODE;
    }
    // 5 bits ASCII.
    let mut code: u16 = 0;
    for &byte in bytes {
        // Unsigned 8-bit subtraction wraps, as in C++, so a byte below 0x60
        // becomes a large value and fails the check below.
        let c = byte.wrapping_sub(0x60);
        if c > 0x1f {
            // Invalid character, it will write as an undefined.
            return UNDEFINED_LANGUAGE_CODE;
        }
        code <<= 5;
        code |= u16::from(c);
    }
    code
}

/// Converts a time to a count of units, where `timescale` units make a second.
///
/// The C++ code multiplies the seconds as a `double` and converts the result to
/// `uint64_t`. Here the cast saturates, so a negative result gives 0 and a result above
/// `u64::MAX` gives `u64::MAX`.
pub fn convert_to_timescale(time_diff: TimeDelta, timescale: u32) -> u64 {
    (time_diff.in_secs_f64() * f64::from(timescale)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_code() {
        let test_data: [(&str, u16); 9] = [
            ("ara", 0x0641),
            ("zho", 0x690f),
            ("eng", 0x15c7),
            ("fra", 0x1a41),
            ("kor", 0x2df2),
            ("und", UNDEFINED_LANGUAGE_CODE),
            ("", UNDEFINED_LANGUAGE_CODE),
            ("ENG", UNDEFINED_LANGUAGE_CODE),
            ("english", UNDEFINED_LANGUAGE_CODE),
        ];
        for (language, expected_code) in test_data {
            assert_eq!(
                convert_iso639_language_code_to_u16(language),
                expected_code,
                "language {language:?}"
            );
        }
    }

    #[test]
    fn timescale_conversion() {
        let time_diff = TimeDelta::from_millis(321);
        assert_eq!(convert_to_timescale(time_diff, 30000), 9630);
        assert_eq!(convert_to_timescale(time_diff, 44100), 14156);

        let time_diff2 = TimeDelta::from_micros(321_000);
        assert_eq!(convert_to_timescale(time_diff2, 30000), 9630);
        assert_eq!(convert_to_timescale(time_diff2, 44100), 14156);
    }

    #[test]
    fn mp4_epoch_is_1904() {
        // 1904-01-01 is 1601-01-01 plus 9561628800 seconds.
        assert_eq!(
            MP4_EPOCH.since_origin(),
            TimeDelta::from_secs(9_561_628_800)
        );
    }
}
