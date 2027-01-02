// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/paint/target_color_params.{h,cc}`.

use chromium_base::hash::hash_ints64;
use ui_gfx_s3::color_space::{ColorSpace, ColorSpaceSkia};

/// Color parameters for a target of rasterization.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetColorParams {
    /// The target buffer's color space.
    pub color_space: ColorSpace,
    /// The HDR headroom. `None` means that it is deferred.
    pub hdr_headroom: Option<f32>,
    /// If false, an image decode cache stores images at the precision of the
    /// cache's color type, even if that loses precision. If true, an image is
    /// never stored at a lower precision than its natural color type.
    pub preserve_image_precision: bool,
}

impl Default for TargetColorParams {
    /// An sRGB target with no headroom and no precision preservation.
    fn default() -> Self {
        Self {
            color_space: ColorSpace::create_srgb(),
            hdr_headroom: None,
            preserve_image_precision: false,
        }
    }
}

impl TargetColorParams {
    /// Sets only the color space, as the C++ constructor used in tests does.
    pub fn with_color_space(color_space: ColorSpace) -> Self {
        Self {
            color_space,
            ..Self::default()
        }
    }

    /// The HDR headroom, or zero when it is deferred.
    pub fn get_hdr_headroom(&self) -> f32 {
        self.hdr_headroom.unwrap_or(0.0)
    }

    /// `GetHash`. The value is not stored anywhere, so only equal parameters
    /// give equal hashes in one process.
    pub fn get_hash(&self) -> usize {
        let mut hash = self.color_space.get_hash() as u64;
        if let Some(headroom) = self.hdr_headroom {
            hash = hash_ints64(hash, u64::from(headroom.to_bits()));
        }
        hash = hash_ints64(hash, u64::from(self.preserve_image_precision));
        hash as usize
    }

    /// `ToString`. The color space is named through Skia, so the caller
    /// supplies the Skia calls.
    pub fn to_string_with(&self, skia: &impl ColorSpaceSkia) -> String {
        let mut out = String::new();
        out.push_str("color_space: ");
        out.push_str(&self.color_space.to_string_with(skia));
        out.push_str("hdr_headroom: ");
        match self.hdr_headroom {
            Some(headroom) => out.push_str(&format_general_6(headroom)),
            None => out.push_str("(deferred)"),
        }
        out.push_str("preserve_image_precision: ");
        out.push(if self.preserve_image_precision {
            '1'
        } else {
            '0'
        });
        out
    }
}

/// Formats a float the way the default C++ `ostream` does: `%g` with six
/// significant digits.
fn format_general_6(value: f32) -> String {
    let value = f64::from(value);
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    if !value.is_finite() {
        return if value.is_nan() {
            "nan".to_string()
        } else if value > 0.0 {
            "inf".to_string()
        } else {
            "-inf".to_string()
        };
    }
    // The exponent after rounding to six significant digits decides the form.
    let scientific = format!("{:.5e}", value);
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..6).contains(&exponent) {
        let mantissa = trim_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exponent.abs())
    } else {
        let decimals = usize::try_from(5 - exponent).unwrap_or(0);
        trim_zeros(&format!("{:.*}", decimals, value)).to_string()
    }
}

/// Removes trailing zeros after a decimal point, and the point if nothing
/// follows it.
fn trim_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_srgb_without_headroom() {
        let params = TargetColorParams::default();
        assert_eq!(ColorSpace::create_srgb(), params.color_space);
        assert_eq!(None, params.hdr_headroom);
        assert_eq!(0.0, params.get_hdr_headroom());
        assert!(!params.preserve_image_precision);
    }

    #[test]
    fn equal_parameters_have_equal_hashes() {
        let a = TargetColorParams {
            hdr_headroom: Some(2.5),
            preserve_image_precision: true,
            ..TargetColorParams::default()
        };
        let b = a;
        assert_eq!(a.get_hash(), b.get_hash());
    }

    #[test]
    fn headroom_and_precision_change_the_hash() {
        let plain = TargetColorParams::default();
        let with_headroom = TargetColorParams {
            hdr_headroom: Some(1.0),
            ..TargetColorParams::default()
        };
        let precise = TargetColorParams {
            preserve_image_precision: true,
            ..TargetColorParams::default()
        };
        assert_ne!(plain.get_hash(), with_headroom.get_hash());
        assert_ne!(plain.get_hash(), precise.get_hash());
    }

    #[test]
    fn general_six_digit_format() {
        assert_eq!("1.5", format_general_6(1.5));
        assert_eq!("2", format_general_6(2.0));
        assert_eq!("1.23457", format_general_6(1.234567));
        assert_eq!("0.0001", format_general_6(0.0001));
        assert_eq!("1e-05", format_general_6(0.00001));
        assert_eq!("1e+06", format_general_6(1_000_000.0));
        assert_eq!("123456", format_general_6(123_456.0));
        assert_eq!("-0.5", format_general_6(-0.5));
    }
}
