// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the formatting helpers in `skia/ext/skia_utils_base.h` and `.cc`.
//!
//! The pickle, `SkData`, `SkPixmap` and bitmap functions are not ported here.
//! See the crate documentation.

use third_party_api::skia::{
    color_get_a, AlphaType, Bitmap, Color, ColorSpace, ColorType, ImageInfo, Matrix3x3,
    TransferFunction, N32,
};

/// `skia::SkColorToHexString`: `#RRGGBB` when opaque, else `#RRGGBBAA`.
pub fn sk_color_to_hex_string(color: Color) -> String {
    let (r, g, b) = ((color >> 16) as u8, (color >> 8) as u8, color as u8);
    if color_get_a(color) == 0xff {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{:02X}", color_get_a(color))
    }
}

/// `skia::SkColorSpaceToString`: the transfer function and the matrix to XYZ
/// D50, or `null` for no color space.
pub fn sk_color_space_to_string(cs: Option<&ColorSpace>) -> String {
    match cs {
        None => "null".to_string(),
        Some(cs) => format!(
            "{{trfn:{}, toXYZD50:{}}}",
            skcms_transfer_function_to_string(&cs.transfer),
            skcms_matrix3x3_to_string(&cs.to_xyz_d50)
        ),
    }
}

/// `skia::SkcmsTransferFunctionToString`.
pub fn skcms_transfer_function_to_string(f: &TransferFunction) -> String {
    format!(
        "{{{:.4}*x + {:.4} if abs(x) < {:.4} else sign(x)*(({:.4}*abs(x) + {:.4})**{:.4} + {:.4})}}",
        f.c, f.f, f.d, f.a, f.b, f.g, f.e
    )
}

/// `skia::SkcmsMatrix3x3ToString`.
pub fn skcms_matrix3x3_to_string(m: &Matrix3x3) -> String {
    let v = m.0;
    format!(
        "{{rows:[[{:.4},{:.4},{:.4}],[{:.4},{:.4},{:.4}],[{:.4},{:.4},{:.4}]]}}",
        v[0][0], v[0][1], v[0][2], v[1][0], v[1][1], v[1][2], v[2][0], v[2][1], v[2][2]
    )
}

/// `SkBitmap::readPixels`: copies the pixels of `src` into `dst`, converting
/// them to the color and alpha type of `dst`. The conversions are Skia code,
/// which is not in `third-party-api`, so the caller supplies them.
pub trait ReadPixels {
    fn read_pixels(&self, src: &Bitmap, dst: &mut Bitmap) -> bool;
}

/// `skia::SkBitmapToN32OpaqueOrPremul`: converts `input` to 8-bit N32 with
/// premultiplied alpha, or opaque if it is opaque. Returns false if the new
/// pixels cannot be allocated or if the conversion fails.
pub fn sk_bitmap_to_n32_opaque_or_premul(
    converter: &dyn ReadPixels,
    input: &Bitmap,
    out: &mut Bitmap,
) -> bool {
    let info = *input.info();
    if info.color_type == ColorType::Unknown
        && info.alpha_type == AlphaType::Unknown
        && info.is_empty()
        && input.is_null()
    {
        // Default-initialized bitmaps convert to the same.
        *out = Bitmap::default();
        return true;
    }

    let stride_matches_width = info.min_row_bytes() == Some(input.row_bytes());
    if stride_matches_width
        && info.color_type == N32
        && (info.alpha_type == AlphaType::Premul || info.alpha_type == AlphaType::Opaque)
    {
        // Shallow copy if the data is already in the right format.
        *out = input.clone();
        return true;
    }

    let new_info = ImageInfo {
        color_type: N32,
        alpha_type: if info.alpha_type == AlphaType::Opaque {
            AlphaType::Opaque
        } else {
            AlphaType::Premul
        },
        ..info
    };
    // The new pixels are allocated before the conversion, as in the C++ code.
    match Bitmap::new(new_info) {
        Some(allocated) => *out = allocated,
        None => return false,
    }
    converter.read_pixels(input, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use third_party_api::skia::color_set_argb;

    #[test]
    fn hex_string_has_alpha_only_when_not_opaque() {
        assert_eq!(
            sk_color_to_hex_string(color_set_argb(0xff, 0x11, 0x22, 0x33)),
            "#112233"
        );
        assert_eq!(
            sk_color_to_hex_string(color_set_argb(0x80, 0x11, 0x22, 0x33)),
            "#11223380"
        );
    }

    /// Records each call and copies the pixels of `src` unchanged into `dst`.
    struct CopyingConverter {
        calls: std::cell::Cell<usize>,
        succeed: bool,
    }

    impl ReadPixels for CopyingConverter {
        fn read_pixels(&self, src: &Bitmap, dst: &mut Bitmap) -> bool {
            self.calls.set(self.calls.get() + 1);
            if !self.succeed {
                return false;
            }
            for (out, byte) in dst.pixels_mut().iter_mut().zip(src.pixels()) {
                *out = *byte;
            }
            true
        }
    }

    fn bitmap(color_type: ColorType, alpha_type: AlphaType) -> Bitmap {
        let info = ImageInfo {
            width: 2,
            height: 1,
            color_type,
            alpha_type,
            color_space: None,
        };
        Bitmap::new(info).unwrap_or_default()
    }

    #[test]
    fn n32_premul_input_is_copied_without_conversion() {
        let converter = CopyingConverter {
            calls: std::cell::Cell::new(0),
            succeed: true,
        };
        let input = bitmap(N32, AlphaType::Premul);
        let mut out = Bitmap::default();
        assert!(sk_bitmap_to_n32_opaque_or_premul(
            &converter, &input, &mut out
        ));
        assert_eq!(converter.calls.get(), 0);
        assert_eq!(out, input);
    }

    #[test]
    fn other_formats_are_converted_to_premul_or_opaque() {
        let converter = CopyingConverter {
            calls: std::cell::Cell::new(0),
            succeed: true,
        };
        let mut out = Bitmap::default();
        let input = bitmap(ColorType::RGBA_8888, AlphaType::Unpremul);
        assert!(sk_bitmap_to_n32_opaque_or_premul(
            &converter, &input, &mut out
        ));
        assert_eq!(converter.calls.get(), 1);
        assert_eq!(out.info().color_type, N32);
        assert_eq!(out.info().alpha_type, AlphaType::Premul);
        assert_eq!((out.info().width, out.info().height), (2, 1));

        let input = bitmap(ColorType::RGB_888x, AlphaType::Opaque);
        assert!(sk_bitmap_to_n32_opaque_or_premul(
            &converter, &input, &mut out
        ));
        assert_eq!(out.info().alpha_type, AlphaType::Opaque);
        assert_eq!(converter.calls.get(), 2);
    }

    #[test]
    fn failed_conversion_is_reported() {
        let converter = CopyingConverter {
            calls: std::cell::Cell::new(0),
            succeed: false,
        };
        let input = bitmap(ColorType::RGB_565, AlphaType::Opaque);
        let mut out = Bitmap::default();
        assert!(!sk_bitmap_to_n32_opaque_or_premul(
            &converter, &input, &mut out
        ));
        assert_eq!(converter.calls.get(), 1);
    }

    #[test]
    fn default_bitmap_converts_to_default() {
        let converter = CopyingConverter {
            calls: std::cell::Cell::new(0),
            succeed: false,
        };
        let mut out = bitmap(N32, AlphaType::Premul);
        assert!(sk_bitmap_to_n32_opaque_or_premul(
            &converter,
            &Bitmap::default(),
            &mut out
        ));
        assert_eq!(converter.calls.get(), 0);
        assert_eq!(out, Bitmap::default());
    }

    #[test]
    fn missing_color_space_is_null() {
        assert_eq!(sk_color_space_to_string(None), "null");
    }

    #[test]
    fn identity_matrix_prints_four_decimals() {
        let identity = Matrix3x3([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        assert_eq!(
            skcms_matrix3x3_to_string(&identity),
            "{rows:[[1.0000,0.0000,0.0000],[0.0000,1.0000,0.0000],[0.0000,0.0000,1.0000]]}"
        );
    }

    #[test]
    fn transfer_function_prints_each_coefficient() {
        let f = TransferFunction {
            g: 2.0,
            a: 1.0,
            b: 0.0,
            c: 1.0,
            d: 0.0,
            e: 0.0,
            f: 0.0,
        };
        assert_eq!(
            skcms_transfer_function_to_string(&f),
            "{1.0000*x + 0.0000 if abs(x) < 0.0000 else sign(x)*((1.0000*abs(x) + 0.0000)**2.0000 + 0.0000)}"
        );
    }
}
