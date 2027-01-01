// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/graphics/dark_mode_lab_color_space.h`
//! and its unit test.
//!
//! The colour conversions between sRGB, XYZ and CIE L*a*b*. The C++ uses
//! `SkM44` and `SkV3` from Skia. Skia is not in the tree, so the matrices are
//! `third_party_api::skia::M44`, whose rows are the `[f32; 4]` arrays, and the
//! three-component vector is [`V3`]. The helpers in this module multiply, invert
//! and scale the matrices. Every matrix here has a zero fourth column and the
//! bottom row `0 0 0 1`, so a vector is multiplied by the top-left 3x3 part only.
//! The inverse is computed by Gauss-Jordan elimination with partial pivoting,
//! so the last bits can differ from Skia's `SkM44::invert`.

use third_party_api::skia::M44;

/// `SkV3`: three floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl V3 {
    /// `SkV3{x, y, z}`.
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
}

/// `lab::kIlluminantD50`.
pub const ILLUMINANT_D50: V3 = V3::new(0.964_212, 1.0, 0.825_188);
/// `lab::kIlluminantD65`.
pub const ILLUMINANT_D65: V3 = V3::new(0.950_428_55, 1.0, 1.088_900_4);

/// `SkM44()`: the identity matrix.
const IDENTITY: M44 = M44([
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
]);

/// `SkM44(m0, ..., m15)`: the sixteen values are in row-major order.
const fn m44(rows: [f32; 16]) -> M44 {
    M44([
        [rows[0], rows[1], rows[2], rows[3]],
        [rows[4], rows[5], rows[6], rows[7]],
        [rows[8], rows[9], rows[10], rows[11]],
        [rows[12], rows[13], rows[14], rows[15]],
    ])
}

/// `SkM44::Scale(x, y, z)`: a diagonal matrix.
fn scale(x: f32, y: f32, z: f32) -> M44 {
    m44([
        x, 0.0, 0.0, 0.0, //
        0.0, y, 0.0, 0.0, //
        0.0, 0.0, z, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ])
}

/// `a * b` for `SkM44`.
fn multiply(a: &M44, b: &M44) -> M44 {
    let mut out = [[0.0f32; 4]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..4).map(|k| a.0[i][k] * b.0[k][j]).sum();
        }
    }
    M44(out)
}

/// `m * v` for `SkM44` and `SkV3`, with the fourth column of `m` ignored.
fn transform_vector(m: &M44, v: V3) -> V3 {
    let rows = &m.0;
    V3::new(
        rows[0][0] * v.x + rows[0][1] * v.y + rows[0][2] * v.z,
        rows[1][0] * v.x + rows[1][1] * v.y + rows[1][2] * v.z,
        rows[2][0] * v.x + rows[2][1] * v.y + rows[2][2] * v.z,
    )
}

/// `row -= factor * pivot_row`, element by element.
fn eliminate(row: &mut [f32; 4], pivot_row: &[f32; 4], factor: f32) {
    for (value, pivot) in row.iter_mut().zip(pivot_row) {
        *value -= factor * pivot;
    }
}

/// `SkM44::invert(&out)`: the inverse, or `None` when the matrix is singular.
fn invert(m: &M44) -> Option<M44> {
    // Augmented matrix [m | I], reduced to [I | m^-1].
    let mut a = m.0;
    let mut inv = IDENTITY.0;
    for col in 0..4 {
        // Partial pivoting: the row with the largest value in this column.
        let pivot = (col..4).fold(col, |best, row| {
            if a[row][col].abs() > a[best][col].abs() {
                row
            } else {
                best
            }
        });
        if a[pivot][col] == 0.0 || !a[pivot][col].is_finite() {
            return None;
        }
        a.swap(col, pivot);
        inv.swap(col, pivot);

        let p = a[col][col];
        for value in a[col].iter_mut().chain(inv[col].iter_mut()) {
            *value /= p;
        }
        let pivot_row = a[col];
        let pivot_inv = inv[col];
        for row in (0..4).filter(|&row| row != col) {
            let factor = a[row][col];
            if factor != 0.0 {
                eliminate(&mut a[row], &pivot_row, factor);
                eliminate(&mut inv[row], &pivot_inv, factor);
            }
        }
    }
    Some(M44(inv))
}

/// `Clamp(x, min, max)` of `lab`: `x < min ? min : x > max ? max : x`.
pub fn clamp<T: PartialOrd>(x: T, min: T, max: T) -> T {
    if x < min {
        min
    } else if x > max {
        max
    } else {
        x
    }
}

/// `lab::ChromaticAdaptation`: the von Kries transform from one white point to
/// another. See <https://en.wikipedia.org/wiki/Chromatic_adaptation#Von_Kries_transform>.
///
/// When `matrix` has no inverse, the C++ leaves `inverse` as the default
/// identity matrix, and so does this function.
pub fn chromatic_adaptation(matrix: &M44, src_white_point: V3, dst_white_point: V3) -> M44 {
    let src_lms = transform_vector(matrix, src_white_point);
    let dst_lms = transform_vector(matrix, dst_white_point);
    // `lms` is a diagonal matrix stored as three floats.
    let lms = V3::new(
        dst_lms.x / src_lms.x,
        dst_lms.y / src_lms.y,
        dst_lms.z / src_lms.z,
    );
    let inverse = invert(matrix);
    debug_assert!(inverse.is_some());
    let inverse = inverse.unwrap_or(IDENTITY);
    multiply(&inverse, &multiply(&scale(lms.x, lms.y, lms.z), matrix))
}

/// `DarkModeSRGBColorSpace`: the conversions between sRGB, linear light and
/// XYZ.
#[derive(Clone, Debug)]
pub struct DarkModeSrgbColorSpace {
    transform: M44,
    inverse_transform: M44,
}

impl Default for DarkModeSrgbColorSpace {
    fn default() -> Self {
        Self::new()
    }
}

impl DarkModeSrgbColorSpace {
    /// `DarkModeSRGBColorSpace()`.
    pub fn new() -> Self {
        // Bradford chromatic adaptation matrix, then the sRGB to XYZ matrix.
        let bradford = m44([
            0.8951, 0.2664, -0.1614, 0.0, //
            -0.7502, 1.7135, 0.0367, 0.0, //
            0.0389, 0.0685, 1.0296, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ]);
        let xyz_transform = m44([
            0.412_386_42,
            0.357_591_5,
            0.180_450_56,
            0.0, //
            0.212_636_77,
            0.715_183,
            0.072_180_22,
            0.0, //
            0.019_330_615,
            0.119_197_12,
            0.950_372_93,
            0.0, //
            0.0,
            0.0,
            0.0,
            1.0,
        ]);
        let transform = multiply(
            &chromatic_adaptation(&bradford, ILLUMINANT_D65, ILLUMINANT_D50),
            &xyz_transform,
        );
        let inverse = invert(&transform);
        debug_assert!(inverse.is_some());
        Self {
            transform,
            inverse_transform: inverse.unwrap_or(IDENTITY),
        }
    }

    /// `ToLinear`: removes the sRGB transfer curve.
    pub fn to_linear(&self, v: V3) -> V3 {
        let eotf = |u: f32| {
            if u < 0.040_45 {
                clamp(u / 12.92, 0.0, 1.0)
            } else {
                clamp(((u + 0.055) / 1.055).powf(2.4), 0.0, 1.0)
            }
        };
        V3::new(eotf(v.x), eotf(v.y), eotf(v.z))
    }

    /// `FromLinear`: applies the sRGB transfer curve.
    pub fn from_linear(&self, v: V3) -> V3 {
        let oetf = |u: f32| {
            if u < 0.003_130_8 {
                clamp(12.92 * u, 0.0, 1.0)
            } else {
                clamp(1.055 * u.powf(1.0 / 2.4) - 0.055, 0.0, 1.0)
            }
        };
        V3::new(oetf(v.x), oetf(v.y), oetf(v.z))
    }

    /// `ToXYZ`. See <https://en.wikipedia.org/wiki/SRGB#The_reverse_transformation>.
    pub fn to_xyz(&self, rgb: V3) -> V3 {
        transform_vector(&self.transform, self.to_linear(rgb))
    }

    /// `FromXYZ`. See
    /// <https://en.wikipedia.org/wiki/SRGB#The_forward_transformation_(CIE_XYZ_to_sRGB)>.
    pub fn from_xyz(&self, xyz: V3) -> V3 {
        self.from_linear(transform_vector(&self.inverse_transform, xyz))
    }
}

/// `DarkModeLABColorSpace`: the conversions between XYZ and CIE L*a*b*.
#[derive(Clone, Copy, Debug, Default)]
pub struct DarkModeLabColorSpace;

const SIGMA: f32 = 6.0 / 29.0;
const SIGMA2: f32 = 36.0 / 841.0;
const SIGMA3: f32 = 216.0 / 24389.0;

impl DarkModeLabColorSpace {
    /// `FromXYZ`. See
    /// <https://en.wikipedia.org/wiki/CIELAB_color_space#Reverse_transformation>.
    pub fn from_xyz(&self, v: V3) -> V3 {
        let f = |x: f32| {
            if x > SIGMA3 {
                x.cbrt()
            } else {
                x / (3.0 * SIGMA2) + 4.0 / 29.0
            }
        };

        let fx = f(v.x / ILLUMINANT_D50.x);
        let fy = f(v.y / ILLUMINANT_D50.y);
        let fz = f(v.z / ILLUMINANT_D50.z);

        let l = 116.0 * fy - 16.0;
        let a = 500.0 * (fx - fy);
        let b = 200.0 * (fy - fz);

        V3::new(
            clamp(l, 0.0, 100.0),
            clamp(a, -128.0, 128.0),
            clamp(b, -128.0, 128.0),
        )
    }

    /// `ToXYZ`. See
    /// <https://en.wikipedia.org/wiki/CIELAB_color_space#Forward_transformation>.
    pub fn to_xyz(&self, lab: V3) -> V3 {
        let invf = |x: f32| {
            if x > SIGMA {
                x * x * x
            } else {
                3.0 * SIGMA2 * (x - 4.0 / 29.0)
            }
        };

        let v = V3::new(
            clamp(lab.x, 0.0, 100.0),
            clamp(lab.y, -128.0, 128.0),
            clamp(lab.z, -128.0, 128.0),
        );

        V3::new(
            invf((v.x + 16.0) / 116.0 + (v.y * 0.002)) * ILLUMINANT_D50.x,
            invf((v.x + 16.0) / 116.0) * ILLUMINANT_D50.y,
            invf((v.x + 16.0) / 116.0 - (v.z * 0.005)) * ILLUMINANT_D50.z,
        )
    }
}

/// `DarkModeSRGBLABTransformer`: converts between sRGB and CIE L*a*b*.
#[derive(Clone, Debug, Default)]
pub struct DarkModeSrgbLabTransformer {
    srgb_space: DarkModeSrgbColorSpace,
    lab_space: DarkModeLabColorSpace,
}

impl DarkModeSrgbLabTransformer {
    /// `DarkModeSRGBLABTransformer()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SRGBToLAB`.
    pub fn srgb_to_lab(&self, rgb: V3) -> V3 {
        let xyz = self.srgb_space.to_xyz(rgb);
        self.lab_space.from_xyz(xyz)
    }

    /// `LABToSRGB`.
    pub fn lab_to_srgb(&self, lab: V3) -> V3 {
        let xyz = self.lab_space.to_xyz(lab);
        self.srgb_space.from_xyz(xyz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRGB_REFERENCE_WHITE: V3 = V3::new(1.0, 1.0, 1.0);
    const LAB_REFERENCE_WHITE: V3 = V3::new(100.0, 0.0, 0.0);
    const EPSILON: f32 = 0.0001;

    fn assert_colors_equal(color1: V3, color2: V3) {
        assert!(
            (color1.x - color2.x).abs() <= EPSILON,
            "{color1:?} {color2:?}"
        );
        assert!(
            (color1.y - color2.y).abs() <= EPSILON,
            "{color1:?} {color2:?}"
        );
        assert!(
            (color1.z - color2.z).abs() <= EPSILON,
            "{color1:?} {color2:?}"
        );
    }

    /// The colours of the C++ test. Its inner loops advance `r` instead of `g`
    /// and `b`, so `g` and `b` stay 0 and `r` takes the values 0, 60, 120, 180
    /// and 240. This mirrors the C++ loops exactly.
    fn test_colors() -> Vec<V3> {
        let mut colors = Vec::new();
        let mut r: u32 = 0;
        while r <= 255 {
            let g: u32 = 0;
            while r <= 255 {
                let b: u32 = 0;
                while r <= 255 {
                    colors.push(V3::new(
                        r as f32 / 255.0,
                        g as f32 / 255.0,
                        b as f32 / 255.0,
                    ));
                    r += 60;
                }
                r += 50;
            }
            r += 40;
        }
        colors
    }

    #[test]
    fn xyz_translation() {
        let color_space = DarkModeSrgbColorSpace::new();

        // The white transformation is correct.
        let xyz_white = color_space.to_xyz(SRGB_REFERENCE_WHITE);
        assert_colors_equal(xyz_white, ILLUMINANT_D50);

        let rgb_white = color_space.from_xyz(ILLUMINANT_D50);
        assert_colors_equal(rgb_white, SRGB_REFERENCE_WHITE);

        // sRGB to XYZ and back gives the same RGB values.
        for rgb in test_colors() {
            let xyz = color_space.to_xyz(rgb);
            assert_colors_equal(rgb, color_space.from_xyz(xyz));
        }
    }

    #[test]
    fn lab_translation() {
        let transformer = DarkModeSrgbLabTransformer::new();

        // The white transformation is correct.
        let lab_white = transformer.srgb_to_lab(SRGB_REFERENCE_WHITE);
        assert_colors_equal(lab_white, LAB_REFERENCE_WHITE);

        let rgb_white = transformer.lab_to_srgb(LAB_REFERENCE_WHITE);
        assert_colors_equal(rgb_white, SRGB_REFERENCE_WHITE);

        // sRGB to Lab and back gives the same RGB values.
        for rgb in test_colors() {
            let lab = transformer.srgb_to_lab(rgb);
            assert_colors_equal(rgb, transformer.lab_to_srgb(lab));
        }
    }

    #[test]
    fn test_colors_follow_the_c_loops() {
        let colors = test_colors();
        let reds: Vec<f32> = colors.iter().map(|c| c.x * 255.0).collect();
        assert_eq!(reds, vec![0.0, 60.0, 120.0, 180.0, 240.0]);
        assert!(colors.iter().all(|c| c.y == 0.0 && c.z == 0.0));
    }

    #[test]
    fn singular_matrix_has_no_inverse() {
        let singular = m44([0.0; 16]);
        assert!(invert(&singular).is_none());
    }
}
