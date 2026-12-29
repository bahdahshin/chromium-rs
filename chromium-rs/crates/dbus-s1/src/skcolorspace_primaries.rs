// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `skia/ext/skcolorspace_primaries.h` and `.cc`.
//!
//! `SkColorSpacePrimaries` is a plain type in Skia, so it is defined here. The
//! skcms matrix functions are third-party code, so they come in through
//! [`Skcms`].

use crate::geometry::{fraction_triangle_covered, Point};
use third_party_api::skia::{ColorSpace, Matrix3x3};

/// `SkColorSpacePrimaries`: the chromaticities of red, green, blue and white.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColorSpacePrimaries {
    /// `fRX`.
    pub r_x: f32,
    /// `fRY`.
    pub r_y: f32,
    /// `fGX`.
    pub g_x: f32,
    /// `fGY`.
    pub g_y: f32,
    /// `fBX`.
    pub b_x: f32,
    /// `fBY`.
    pub b_y: f32,
    /// `fWX`.
    pub w_x: f32,
    /// `fWY`.
    pub w_y: f32,
}

/// The skcms functions that the primaries need. The caller supplies them.
pub trait Skcms {
    /// `skcms_AdaptToXYZD50`: the matrix that adapts white point `(wx, wy)` to
    /// D50.
    fn adapt_to_xyz_d50(&self, wx: f32, wy: f32) -> Matrix3x3;
    /// `skcms_Matrix3x3_invert`. The C++ code ignores whether it succeeded.
    fn matrix3x3_invert(&self, m: &Matrix3x3) -> Matrix3x3;
    /// `skcms_Matrix3x3_concat`: `a` times `b`.
    fn matrix3x3_concat(&self, a: &Matrix3x3, b: &Matrix3x3) -> Matrix3x3;
}

/// `SkNamedPrimariesExt`: named primaries that Chromium uses.
pub mod named {
    use super::ColorSpacePrimaries;

    /// `SkNamedPrimaries::kRec709`, which Chromium calls sRGB.
    pub const SRGB: ColorSpacePrimaries = ColorSpacePrimaries {
        r_x: 0.64,
        r_y: 0.33,
        g_x: 0.30,
        g_y: 0.60,
        b_x: 0.15,
        b_y: 0.06,
        w_x: 0.3127,
        w_y: 0.3290,
    };
    /// `SkNamedPrimaries::kSMPTE_EG_432_1`, which Chromium calls P3.
    pub const P3: ColorSpacePrimaries = ColorSpacePrimaries {
        r_x: 0.680,
        r_y: 0.320,
        g_x: 0.265,
        g_y: 0.690,
        b_x: 0.150,
        b_y: 0.060,
        w_x: 0.3127,
        w_y: 0.3290,
    };
    /// `SkNamedPrimaries::kRec2020`.
    pub const REC2020: ColorSpacePrimaries = ColorSpacePrimaries {
        r_x: 0.708,
        r_y: 0.292,
        g_x: 0.170,
        g_y: 0.797,
        b_x: 0.131,
        b_y: 0.046,
        w_x: 0.3127,
        w_y: 0.3290,
    };
    /// Adobe RGB (1998).
    pub const A98_RGB: ColorSpacePrimaries = ColorSpacePrimaries {
        r_x: 0.64,
        r_y: 0.33,
        g_x: 0.21,
        g_y: 0.71,
        b_x: 0.15,
        b_y: 0.06,
        w_x: 0.3127,
        w_y: 0.3290,
    };
    /// CIE XYZ with a D50 white point.
    pub const XYZ_D50: ColorSpacePrimaries = ColorSpacePrimaries {
        r_x: 1.0,
        r_y: 0.0,
        g_x: 0.0,
        g_y: 1.0,
        b_x: 0.0,
        b_y: 0.0,
        w_x: 0.34567,
        w_y: 0.35850,
    };
    /// CIE XYZ with a D65 white point.
    pub const XYZ_D65: ColorSpacePrimaries = ColorSpacePrimaries {
        r_x: 1.0,
        r_y: 0.0,
        g_x: 0.0,
        g_y: 1.0,
        b_x: 0.0,
        b_y: 0.0,
        w_x: 0.3127,
        w_y: 0.3290,
    };
    /// All zeros: no primaries.
    pub const INVALID: ColorSpacePrimaries = ColorSpacePrimaries {
        r_x: 0.0,
        r_y: 0.0,
        g_x: 0.0,
        g_y: 0.0,
        b_x: 0.0,
        b_y: 0.0,
        w_x: 0.0,
        w_y: 0.0,
    };
    /// Apple's generic RGB profile.
    pub const APPLE_GENERIC_RGB: ColorSpacePrimaries = ColorSpacePrimaries {
        r_x: 0.63002,
        r_y: 0.34000,
        g_x: 0.29505,
        g_y: 0.60498,
        b_x: 0.15501,
        b_y: 0.07701,
        w_x: 0.3127,
        w_y: 0.3290,
    };
    /// A wide gamut with primaries near the spectral locus.
    pub const WIDE_GAMUT_COLOR_SPIN: ColorSpacePrimaries = ColorSpacePrimaries {
        r_x: 0.01,
        r_y: 0.98,
        g_x: 0.01,
        g_y: 0.01,
        b_x: 0.98,
        b_y: 0.01,
        w_x: 0.3127,
        w_y: 0.3290,
    };
}

/// `skia::SkColorSpacePrimariesToString`: names sRGB, P3 and Rec. 2020, and
/// prints the chromaticities to four decimals.
pub fn sk_color_space_primaries_to_string(primaries: &ColorSpacePrimaries) -> String {
    if *primaries == named::INVALID {
        return "invalid".to_string();
    }
    let mut out = String::from("{");
    if *primaries == named::SRGB {
        out += "name:'srgb', ";
    } else if *primaries == named::P3 {
        out += "name:'p3', ";
    } else if *primaries == named::REC2020 {
        out += "name:'rec2020', ";
    }
    out += &format!(
        "r:[{:.4}, {:.4}], g:[{:.4}, {:.4}], b:[{:.4}, {:.4}], w:[{:.4}, {:.4}]}}",
        primaries.r_x,
        primaries.r_y,
        primaries.g_x,
        primaries.g_y,
        primaries.b_x,
        primaries.b_y,
        primaries.w_x,
        primaries.w_y,
    );
    out
}

/// The D65 white point, as in `GetD65PrimariesFromToXYZD50Matrix`.
const D65_X: f32 = 0.3127;
const D65_Y: f32 = 0.3290;

/// `skia::GetD65PrimariesFromToXYZD50Matrix`: the primaries of a profile whose
/// matrix to XYZ D50 is `m_d50`, adapted to a D65 white point.
pub fn get_d65_primaries_from_to_xyz_d50_matrix(
    skcms: &impl Skcms,
    m_d50: &Matrix3x3,
) -> ColorSpacePrimaries {
    let adapt_d65_to_d50 = skcms.adapt_to_xyz_d50(D65_X, D65_Y);
    let adapt_d50_to_d65 = skcms.matrix3x3_invert(&adapt_d65_to_d50);
    let m = skcms.matrix3x3_concat(&adapt_d50_to_d65, m_d50).0;

    let sum_r = m[0][0] + m[1][0] + m[2][0];
    let sum_g = m[0][1] + m[1][1] + m[2][1];
    let sum_b = m[0][2] + m[1][2] + m[2][2];

    ColorSpacePrimaries {
        r_x: m[0][0] / sum_r,
        r_y: m[1][0] / sum_r,
        g_x: m[0][1] / sum_g,
        g_y: m[1][1] / sum_g,
        b_x: m[0][2] / sum_b,
        b_y: m[1][2] / sum_b,
        w_x: D65_X,
        w_y: D65_Y,
    }
}

/// `skia::FractionGamutCovered`: the fraction of gamut `b` that gamut `a`
/// covers, from 0 to 1.
pub fn fraction_gamut_covered(a: &ColorSpacePrimaries, b: &ColorSpacePrimaries) -> f32 {
    let a_pts = [
        Point { x: a.r_x, y: a.r_y },
        Point { x: a.g_x, y: a.g_y },
        Point { x: a.b_x, y: a.b_y },
    ];
    let b_pts = [
        Point { x: b.r_x, y: b.r_y },
        Point { x: b.g_x, y: b.g_y },
        Point { x: b.b_x, y: b.b_y },
    ];
    fraction_triangle_covered(a_pts, b_pts)
}

/// `skia::FractionGamutCovered` for a color space. A missing color space
/// covers nothing.
///
/// The C++ code returns 0 when `toXYZD50` fails. A [`ColorSpace`] always has
/// its matrix here, so that case does not arise.
pub fn fraction_gamut_covered_from_color_space(
    skcms: &impl Skcms,
    a: Option<&ColorSpace>,
    b: &ColorSpacePrimaries,
) -> f32 {
    let Some(a) = a else {
        return 0.0;
    };
    let a_primaries = get_d65_primaries_from_to_xyz_d50_matrix(skcms, &a.to_xyz_d50);
    fraction_gamut_covered(&a_primaries, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_primaries_print_as_invalid() {
        assert_eq!(
            sk_color_space_primaries_to_string(&named::INVALID),
            "invalid"
        );
    }

    #[test]
    fn named_primaries_are_named() {
        assert_eq!(
            sk_color_space_primaries_to_string(&named::SRGB),
            "{name:'srgb', r:[0.6400, 0.3300], g:[0.3000, 0.6000], b:[0.1500, 0.0600], w:[0.3127, 0.3290]}"
        );
        assert!(sk_color_space_primaries_to_string(&named::P3).starts_with("{name:'p3', "));
        assert!(
            sk_color_space_primaries_to_string(&named::REC2020).starts_with("{name:'rec2020', ")
        );
    }

    #[test]
    fn unnamed_primaries_have_no_name() {
        let text = sk_color_space_primaries_to_string(&named::A98_RGB);
        assert!(text.starts_with("{r:[0.6400, 0.3300]"), "{text}");
        assert!(text.ends_with("w:[0.3127, 0.3290]}"), "{text}");
    }
}

#[cfg(test)]
mod coverage_tests {
    use super::*;

    #[test]
    fn a_gamut_covers_itself() {
        let covered = fraction_gamut_covered(&named::SRGB, &named::SRGB);
        assert!((covered - 1.0).abs() < 1e-4, "{covered}");
    }

    #[test]
    fn a_smaller_gamut_covers_less_than_all() {
        let covered = fraction_gamut_covered(&named::SRGB, &named::P3);
        assert!(covered > 0.0 && covered < 1.0, "{covered}");
    }

    /// `SkiaUtils.FractionGamutCovered` of `skcolorspace_primaries_unittest.cc`,
    /// for the named primaries and the degenerate gamuts, with the same inputs
    /// and expected values. The `SkColorSpace` overloads are not ported.
    #[test]
    fn fraction_gamut_covered_matches_cpp_values() {
        const EPSILON: f32 = 0.0001;
        const BIG_EPSILON: f32 = 0.001;
        fn near(got: f32, want: f32, epsilon: f32) {
            assert!((got - want).abs() <= epsilon, "got {got}, want {want}");
        }

        let srgb = named::SRGB;
        let p3 = named::P3;
        let rec2020 = named::REC2020;
        let a98 = named::A98_RGB;

        // Identity / self-coverage.
        near(fraction_gamut_covered(&srgb, &srgb), 1.0, EPSILON);
        near(fraction_gamut_covered(&p3, &p3), 1.0, EPSILON);
        near(fraction_gamut_covered(&rec2020, &rec2020), 1.0, EPSILON);
        near(fraction_gamut_covered(&a98, &a98), 1.0, EPSILON);

        // A larger gamut covering a smaller gamut entirely.
        near(fraction_gamut_covered(&p3, &srgb), 1.0, EPSILON);
        near(fraction_gamut_covered(&rec2020, &srgb), 1.0, EPSILON);
        // Display P3's red primary is slightly outside Rec.2020.
        near(fraction_gamut_covered(&rec2020, &p3), 0.9998, BIG_EPSILON);

        // A smaller gamut covering a fraction of a larger gamut.
        near(fraction_gamut_covered(&srgb, &p3), 0.7372, BIG_EPSILON);
        near(fraction_gamut_covered(&srgb, &rec2020), 0.5289, BIG_EPSILON);

        // Partial overlap.
        near(fraction_gamut_covered(&p3, &a98), 0.8825, BIG_EPSILON);
        near(fraction_gamut_covered(&a98, &p3), 0.8776, BIG_EPSILON);

        // Invalid and degenerate gamuts.
        assert_eq!(fraction_gamut_covered(&named::INVALID, &srgb), 0.0);
        assert_eq!(fraction_gamut_covered(&srgb, &named::INVALID), 0.0);

        let collinear = ColorSpacePrimaries {
            r_x: 0.1,
            r_y: 0.1,
            g_x: 0.2,
            g_y: 0.2,
            b_x: 0.3,
            b_y: 0.3,
            w_x: 0.3127,
            w_y: 0.3290,
        };
        assert_eq!(fraction_gamut_covered(&collinear, &srgb), 0.0);
        assert_eq!(fraction_gamut_covered(&srgb, &collinear), 0.0);

        // Disjoint gamuts.
        let disjoint = ColorSpacePrimaries {
            r_x: 0.8,
            r_y: 0.8,
            g_x: 0.9,
            g_y: 0.8,
            b_x: 0.85,
            b_y: 0.9,
            w_x: 0.3127,
            w_y: 0.3290,
        };
        assert_eq!(fraction_gamut_covered(&disjoint, &srgb), 0.0);
        assert_eq!(fraction_gamut_covered(&srgb, &disjoint), 0.0);
    }
}
