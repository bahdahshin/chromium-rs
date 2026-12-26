// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/units.h` and `printing/units.cc`.
//!
//! `kDefaultMacDpi` is only compiled on macOS, so it is not ported.

pub const K_MICRONS_PER_INCH: i32 = 25400;
pub const K_MICRONS_PER_MM: i32 = 1000;
pub const K_MICRONS_PER_PWG_UNIT: i32 = K_MICRONS_PER_MM / 100;
pub const K_MICRONS_PER_MIL: f32 = 25.4;
pub const K_MILS_PER_INCH: i32 = 1000;
pub const K_MM_PER_INCH: f32 = 25.4;
pub const K_POINTS_PER_INCH: i32 = 72;
pub const K_PIXELS_PER_INCH: i32 = 96;
pub const K_UNIT_CONVERSION_FACTOR_PIXELS_TO_POINTS: f32 =
    K_POINTS_PER_INCH as f32 / K_PIXELS_PER_INCH as f32;
pub const K_DEFAULT_PDF_DPI: i32 = 300;
pub const K_LETTER_WIDTH_INCH: f32 = 8.5;
pub const K_LETTER_HEIGHT_INCH: f32 = 11.0;
pub const K_LEGAL_WIDTH_INCH: f32 = 8.5;
pub const K_LEGAL_HEIGHT_INCH: f32 = 14.0;
pub const K_A4_WIDTH_INCH: f32 = 8.27;
pub const K_A4_HEIGHT_INCH: f32 = 11.69;
pub const K_A3_WIDTH_INCH: f32 = 11.69;
pub const K_A3_HEIGHT_INCH: f32 = 16.54;

/// `ConvertUnit`: converts `value` from `old_unit` to `new_unit`, rounding half
/// away from zero. The arithmetic is in float, as in C++, and the result is
/// truncated to an integer. Float to integer conversion saturates in Rust
/// where C++ is undefined.
pub fn convert_unit(value: f32, old_unit: i32, new_unit: i32) -> i32 {
    debug_assert!(new_unit > 0);
    debug_assert!(old_unit > 0);
    // With integer arithmetic, to divide a value with correct rounding, you
    // need to add half of the divisor value to the dividend value. You need to
    // do the reverse with negative number.
    let scaled = value * new_unit as f32;
    let half = (old_unit / 2) as f32;
    let old = old_unit as f32;
    if value >= 0.0 {
        ((scaled + half) / old) as i32
    } else {
        ((scaled - half) / old) as i32
    }
}

/// `ConvertUnitFloat`.
pub fn convert_unit_float(value: f32, old_unit: f32, new_unit: f32) -> f32 {
    debug_assert!(new_unit > 0.0);
    debug_assert!(old_unit > 0.0);
    value * new_unit / old_unit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convertions() {
        assert_eq!(100, convert_unit(100.0, 100, 100));
        assert_eq!(-100, convert_unit(-100.0, 100, 100));
        assert_eq!(0, convert_unit(0.0, 100, 100));
        assert_eq!(99, convert_unit(99.0, 100, 100));
        assert_eq!(101, convert_unit(101.0, 100, 100));
        assert_eq!(99900, convert_unit(999.0, 10, 1000));
        assert_eq!(100100, convert_unit(1001.0, 10, 1000));

        // Rounding.
        assert_eq!(10, convert_unit(999.0, 1000, 10));
        assert_eq!(10, convert_unit(950.0, 1000, 10));
        assert_eq!(9, convert_unit(949.0, 1000, 10));
        assert_eq!(10, convert_unit(1001.0, 1000, 10));
        assert_eq!(10, convert_unit(1049.0, 1000, 10));
        assert_eq!(11, convert_unit(1050.0, 1000, 10));
        assert_eq!(-10, convert_unit(-999.0, 1000, 10));
        assert_eq!(-10, convert_unit(-950.0, 1000, 10));
        assert_eq!(-9, convert_unit(-949.0, 1000, 10));
        assert_eq!(-10, convert_unit(-1001.0, 1000, 10));
        assert_eq!(-10, convert_unit(-1049.0, 1000, 10));
        assert_eq!(-11, convert_unit(-1050.0, 1000, 10));

        assert_eq!(99920, convert_unit(999.2, 10, 1000));
        assert_eq!(-94920, convert_unit(-949.2, 10, 1000));
        assert_eq!(99970, convert_unit(999.7, 10, 1000));
        assert_eq!(-94970, convert_unit(-949.7, 10, 1000));

        assert_eq!(3996, convert_unit(999.1, 75, 300));
        assert_eq!(3997, convert_unit(999.3, 75, 300));
        assert_eq!(3998, convert_unit(999.5, 75, 300));
        assert_eq!(3999, convert_unit(999.7, 75, 300));
        assert_eq!(4000, convert_unit(999.9, 75, 300));

        assert_eq!(0, convert_unit(2.0, 1_000_000_000, 1));
        assert_eq!(2_000_000_000, convert_unit(2.0, 1, 1_000_000_000));

        assert_eq!(100.0, convert_unit_float(100.0, 100.0, 100.0));
        assert_eq!(-100.0, convert_unit_float(-100.0, 100.0, 100.0));
        assert_eq!(0.0, convert_unit_float(0.0, 100.0, 100.0));
        assert!((0.000002 - convert_unit_float(2.0, 1000.0, 0.001)).abs() <= 0.000002 * 1e-6);
        assert!((2_000_000.0 - convert_unit_float(2.0, 0.001, 1000.0)).abs() <= 2_000_000.0 * 1e-6);
        assert_eq!(
            8.25,
            convert_unit_float(11.0, K_PIXELS_PER_INCH as f32, K_POINTS_PER_INCH as f32)
        );

        // Round down.
        assert_eq!(8, convert_unit(11.0, K_PIXELS_PER_INCH, K_POINTS_PER_INCH));
        assert_eq!(
            7.5,
            convert_unit_float(10.0, K_PIXELS_PER_INCH as f32, K_POINTS_PER_INCH as f32)
        );

        // Round up.
        assert_eq!(8, convert_unit(10.0, K_PIXELS_PER_INCH, K_POINTS_PER_INCH));
        assert_eq!(0, convert_unit(0.0, K_PIXELS_PER_INCH, K_POINTS_PER_INCH));
    }
}
