// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the formatting helpers in `skia/ext/skia_utils_base.h` and `.cc`.
//!
//! The pickle, `SkData`, `SkPixmap` and bitmap functions are not ported here.
//! See the crate documentation.

use chromium_base::pickle::{Pickle, PickleIterator};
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

/// `SkString`, as the bytes it holds. A Skia string may hold any bytes, so it is
/// not kept as UTF-8 text.
pub type SkString = Vec<u8>;

/// `SkFontConfigInterface::FontIdentity`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontIdentity {
    /// `fID`.
    pub id: u32,
    /// `fTTCIndex`.
    pub ttc_index: u32,
    /// `fString`.
    pub string: SkString,
}

/// `SkFontStyle::Slant` values. The C++ enum is stored as a `u16`, so any value
/// read from a pickle is kept as it is, as the C++ `static_cast` does.
pub const SLANT_UPRIGHT: u16 = 0;
/// `SkFontStyle::kItalic_Slant`.
pub const SLANT_ITALIC: u16 = 1;
/// `SkFontStyle::kOblique_Slant`.
pub const SLANT_OBLIQUE: u16 = 2;

/// `SkFontStyle`, as its weight, width and slant. The constructor of Skia,
/// which may clamp the values, is not in this checkout, so the values are kept
/// as read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FontStyle {
    /// The weight, as `weight()`.
    pub weight: u16,
    /// The width, as `width()`.
    pub width: u16,
    /// The slant, as `slant()`. See [`SLANT_UPRIGHT`].
    pub slant: u16,
}

/// `skia::ReadSkString`: reads a string into `str`, if it is given.
pub fn read_sk_string(iter: &mut PickleIterator<'_>, str_out: Option<&mut SkString>) -> bool {
    let Some(reply) = iter.read_string() else {
        return false;
    };
    if let Some(str_out) = str_out {
        str_out.clear();
        str_out.extend_from_slice(reply);
    }
    true
}

/// `skia::ReadSkFontIdentity`.
pub fn read_sk_font_identity(
    iter: &mut PickleIterator<'_>,
    identity: Option<&mut FontIdentity>,
) -> bool {
    let (Some(reply_id), Some(reply_ttc_index)) = (iter.read_u32(), iter.read_u32()) else {
        return false;
    };
    let Some(reply) = iter.read_string() else {
        return false;
    };
    if let Some(identity) = identity {
        identity.id = reply_id;
        identity.ttc_index = reply_ttc_index;
        identity.string.clear();
        identity.string.extend_from_slice(reply);
    }
    true
}

/// `skia::ReadSkFontStyle`.
pub fn read_sk_font_style(iter: &mut PickleIterator<'_>, style: Option<&mut FontStyle>) -> bool {
    let (Some(weight), Some(width), Some(slant)) =
        (iter.read_u16(), iter.read_u16(), iter.read_u16())
    else {
        return false;
    };
    if let Some(style) = style {
        *style = FontStyle {
            weight,
            width,
            slant,
        };
    }
    true
}

/// `skia::WriteSkString`.
pub fn write_sk_string(pickle: &mut Pickle, str: &[u8]) {
    pickle.write_string(str);
}

/// `skia::WriteSkFontIdentity`.
pub fn write_sk_font_identity(pickle: &mut Pickle, identity: &FontIdentity) {
    pickle.write_u32(identity.id);
    pickle.write_u32(identity.ttc_index);
    write_sk_string(pickle, &identity.string);
}

/// `skia::WriteSkFontStyle`.
pub fn write_sk_font_style(pickle: &mut Pickle, style: FontStyle) {
    pickle.write_u16(style.weight);
    pickle.write_u16(style.width);
    pickle.write_u16(style.slant);
}

/// `skia::as_byte_span(const SkData&)`. `SkData` is a plain byte slice here.
pub fn as_byte_span_of_data(data: &[u8]) -> &[u8] {
    data
}

/// `skia::as_writable_byte_span(SkData&)`. An `SkData` is always unique in
/// safe Rust, so the C++ `CHECK` on uniqueness has nothing to check.
pub fn as_writable_byte_span_of_data(data: &mut [u8]) -> &mut [u8] {
    data
}

/// The bytes of a pixmap, `computeByteSize()` long, or empty if there are no
/// pixels or the size overflows. Shared by the two pixmap span functions.
fn pixmap_byte_len(pixmap: &Bitmap) -> Option<usize> {
    let size = pixmap.info().byte_size(pixmap.row_bytes())?;
    (size <= i32::MAX as usize).then_some(size)
}

/// `skia::as_byte_span(const SkPixmap&)`.
pub fn as_byte_span_of_pixmap(pixmap: &Bitmap) -> &[u8] {
    match pixmap_byte_len(pixmap) {
        Some(size) => pixmap.pixels().get(..size).unwrap_or_default(),
        None => &[],
    }
}

/// `skia::as_writable_byte_span(const SkPixmap&)`. Takes `&mut` because the
/// pixels are owned here; see the crate documentation.
pub fn as_writable_byte_span_of_pixmap(pixmap: &mut Bitmap) -> &mut [u8] {
    match pixmap_byte_len(pixmap) {
        Some(size) => pixmap.pixels_mut().get_mut(..size).unwrap_or_default(),
        None => &mut [],
    }
}

/// `ImageInfo::validRowBytes`: the row is at least one row of pixels, and a whole
/// number of pixels. Unknown color types have no valid row.
fn valid_row_bytes(info: &ImageInfo, row_bytes: usize) -> bool {
    let bytes_per_pixel = info.color_type.bytes_per_pixel();
    bytes_per_pixel > 0
        && info.min_row_bytes().is_some_and(|min| row_bytes >= min)
        && row_bytes.is_multiple_of(bytes_per_pixel)
}

/// `skia::MakeSkPixmap`. Returns `None` if the row bytes are too short or the
/// pixels are too few. The pixels are copied, as the owned [`Bitmap`] needs.
pub fn make_sk_pixmap(info: &ImageInfo, pixels: &[u8], row_bytes: Option<usize>) -> Option<Bitmap> {
    let actual_row_bytes = match row_bytes {
        Some(row_bytes) => row_bytes,
        None => info.min_row_bytes()?,
    };
    if !valid_row_bytes(info, actual_row_bytes) {
        return None;
    }
    let size = info.byte_size(actual_row_bytes)?;
    if size > i32::MAX as usize || size > pixels.len() {
        return None;
    }
    Bitmap::from_pixels(*info, actual_row_bytes, pixels.to_vec())
}

/// Returns the byte range of row `y` of a 4-byte pixmap, or `None` where the C++
/// code's `CHECK`s would stop it, which then gives an empty row.
fn row32_range(pixmap: &Bitmap, y: i32) -> Option<std::ops::Range<usize>> {
    let info = pixmap.info();
    if info.color_type.bytes_per_pixel() != 4 {
        return None;
    }
    if y < 0 || y >= info.height {
        return None;
    }
    let width = usize::try_from(info.width).ok()?;
    if width == 0 {
        return None;
    }
    if !valid_row_bytes(info, pixmap.row_bytes()) {
        return None;
    }
    let bytes = pixmap_byte_len(pixmap)?;
    let offset = usize::try_from(y).ok()?.checked_mul(pixmap.row_bytes())?;
    let end = offset.checked_add(width.checked_mul(4)?)?;
    (end <= bytes).then_some(offset..end)
}

/// Decodes 4-byte pixels in native byte order.
fn decode_row32(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .filter_map(|chunk| <[u8; 4]>::try_from(chunk).ok())
        .map(u32::from_ne_bytes)
        .collect()
}

/// `skia::SkPixmapRow32`: the pixels of row `y`, as `u32`s in native byte order.
/// Empty where the C++ code's checks would stop it.
pub fn sk_pixmap_row32(pixmap: &Bitmap, y: i32) -> Vec<u32> {
    match row32_range(pixmap, y) {
        Some(range) => pixmap
            .pixels()
            .get(range)
            .map(decode_row32)
            .unwrap_or_default(),
        None => Vec::new(),
    }
}

/// `skia::SkPixmapWritableRow32`. The C++ code returns a span into the pixels.
/// Here `f` gets the row as a copy, and the copy is written back after `f`
/// returns. `f` gets an empty slice where the C++ code would return an empty span.
pub fn sk_pixmap_writable_row32(pixmap: &mut Bitmap, y: i32, f: impl FnOnce(&mut [u32])) {
    let Some(range) = row32_range(pixmap, y) else {
        f(&mut []);
        return;
    };
    let Some(bytes) = pixmap.pixels_mut().get_mut(range) else {
        f(&mut []);
        return;
    };
    let mut row = decode_row32(bytes);
    f(&mut row);
    for (chunk, pixel) in bytes.chunks_exact_mut(4).zip(row) {
        chunk.copy_from_slice(&pixel.to_ne_bytes());
    }
}

/// `skia::SkColorTypeWithAlpha`: the color type with an alpha channel that
/// matches `color_type`, or `None` if there is none. `is_always_opaque` is
/// `SkColorTypeIsAlwaysOpaque`, from Skia.
pub fn sk_color_type_with_alpha(
    color_type: ColorType,
    is_always_opaque: impl Fn(ColorType) -> bool,
) -> Option<ColorType> {
    match color_type {
        ColorType::RGB_888x => Some(ColorType::RGBA_8888),
        ColorType::BGR_888x => Some(ColorType::BGRA_8888),
        ColorType::RGB_101010x => Some(ColorType::RGBA_1010102),
        ColorType::BGR_101010x => Some(ColorType::BGRA_1010102),
        ColorType::RGB_F16F16F16x => Some(ColorType::RGBA_F16),
        _ => {
            if is_always_opaque(color_type) {
                None
            } else {
                Some(color_type)
            }
        }
    }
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

#[cfg(test)]
#[allow(clippy::expect_used)]
mod pixmap_and_pickle_tests {
    use super::*;

    fn rgba_info(width: i32, height: i32) -> ImageInfo {
        ImageInfo {
            width,
            height,
            color_type: ColorType::RGBA_8888,
            alpha_type: AlphaType::Premul,
            color_space: None,
        }
    }

    #[test]
    fn sk_string_round_trips_through_pickle() {
        let mut pickle = Pickle::new();
        write_sk_string(&mut pickle, b"foo\0bar");
        let mut iter = pickle.iter();
        let mut out = b"old".to_vec();
        assert!(read_sk_string(&mut iter, Some(&mut out)));
        assert_eq!(out, b"foo\0bar");
        assert!(iter.reached_end());
    }

    #[test]
    fn read_sk_string_fails_on_empty_pickle() {
        let pickle = Pickle::new();
        let mut iter = pickle.iter();
        let mut out = Vec::new();
        assert!(!read_sk_string(&mut iter, Some(&mut out)));
        assert!(out.is_empty());
    }

    #[test]
    fn font_identity_round_trips_through_pickle() {
        let identity = FontIdentity {
            id: 7,
            ttc_index: 3,
            string: b"/usr/share/fonts/a.ttf".to_vec(),
        };
        let mut pickle = Pickle::new();
        write_sk_font_identity(&mut pickle, &identity);
        let mut iter = pickle.iter();
        let mut out = FontIdentity::default();
        assert!(read_sk_font_identity(&mut iter, Some(&mut out)));
        assert_eq!(out, identity);
        // Without an output, the values are read and dropped.
        let mut iter = pickle.iter();
        assert!(read_sk_font_identity(&mut iter, None));
        assert!(iter.reached_end());
    }

    #[test]
    fn font_style_round_trips_through_pickle() {
        let style = FontStyle {
            weight: 700,
            width: 5,
            slant: SLANT_ITALIC,
        };
        let mut pickle = Pickle::new();
        write_sk_font_style(&mut pickle, style);
        let mut iter = pickle.iter();
        let mut out = FontStyle::default();
        assert!(read_sk_font_style(&mut iter, Some(&mut out)));
        assert_eq!(out, style);
    }

    #[test]
    fn data_byte_span_is_the_data() {
        let mut data = b"foobar\0".to_vec();
        assert_eq!(as_byte_span_of_data(&data).len(), 7);
        assert_eq!(as_byte_span_of_data(&data).get(6), Some(&0));
        let span = as_writable_byte_span_of_data(&mut data);
        if let Some(byte) = span.get_mut(3) {
            *byte = b't';
        }
        assert_eq!(as_byte_span_of_data(&data).get(..6), Some(&b"footar"[..]));
    }

    #[test]
    fn pixmap_byte_span_ends_after_the_last_pixel() {
        // A 3x2 kRGBA_8888 image with 16 bytes per row. The span ends after the
        // last pixel of the last row, excluding that row's padding.
        let mut pixmap = Bitmap::from_pixels(rgba_info(3, 2), 16, vec![0; 32]).expect("valid");
        assert_eq!(as_byte_span_of_pixmap(&pixmap).len(), 16 + 3 * 4);
        let span = as_writable_byte_span_of_pixmap(&mut pixmap);
        assert_eq!(span.len(), 16 + 3 * 4);
        if let Some(byte) = span.get_mut(16) {
            *byte = 42;
        }
        assert_eq!(pixmap.pixels().get(16), Some(&42));
    }

    #[test]
    fn empty_pixmap_has_empty_byte_span() {
        let mut empty = Bitmap::default();
        assert!(as_byte_span_of_pixmap(&empty).is_empty());
        assert!(as_writable_byte_span_of_pixmap(&mut empty).is_empty());
        // A pixmap with dimensions but no pixels: `from_pixels` rejects it.
        assert!(Bitmap::from_pixels(rgba_info(3, 2), 12, Vec::new()).is_none());
    }

    #[test]
    fn make_sk_pixmap_checks_row_bytes_and_size() {
        let info = rgba_info(3, 2);
        let pixels = [0u8; 32];
        // Default row bytes.
        let pixmap = make_sk_pixmap(&info, &pixels, None).expect("valid");
        assert_eq!(*pixmap.info(), info);
        assert_eq!(pixmap.row_bytes(), 12);
        // Explicit row bytes. The last row's padding need not be present.
        let pixmap = make_sk_pixmap(&info, &pixels[..16 + 3 * 4], Some(16)).expect("valid");
        assert_eq!(pixmap.row_bytes(), 16);
        // The span is too small.
        assert!(make_sk_pixmap(&info, &pixels[..16 + 3 * 4 - 1], Some(16)).is_none());
        // Row bytes smaller than the width.
        assert!(make_sk_pixmap(&info, &pixels, Some(3 * 4 - 4)).is_none());
        // Row bytes that are not a multiple of the pixel size.
        assert!(make_sk_pixmap(&info, &pixels, Some(13)).is_none());
        // Row bytes so large that the size overflows.
        assert!(make_sk_pixmap(&info, &pixels, Some(usize::MAX / 4 * 4)).is_none());
    }

    const ROW32_WIDTH: i32 = 5;
    const ROW32_HEIGHT: i32 = 3;

    fn row32_value(x: i32, y: i32) -> u32 {
        (y * 1000 + x) as u32
    }

    /// Makes an N32 bitmap whose pixel (x, y) holds `row32_value(x, y)`. Rows are
    /// padded by `extra_row_bytes` bytes.
    fn make_row32_bitmap(extra_row_bytes: usize) -> Bitmap {
        let info = ImageInfo::n32_premul(ROW32_WIDTH, ROW32_HEIGHT);
        let row_bytes = info.min_row_bytes().unwrap_or_default() + extra_row_bytes;
        let mut pixels = vec![0u8; row_bytes * ROW32_HEIGHT as usize];
        for y in 0..ROW32_HEIGHT {
            for x in 0..ROW32_WIDTH {
                let offset = y as usize * row_bytes + x as usize * 4;
                if let Some(dst) = pixels.get_mut(offset..offset + 4) {
                    dst.copy_from_slice(&row32_value(x, y).to_ne_bytes());
                }
            }
        }
        Bitmap::from_pixels(info, row_bytes, pixels).unwrap_or_default()
    }

    fn expected_row(y: i32) -> Vec<u32> {
        (0..ROW32_WIDTH).map(|x| row32_value(x, y)).collect()
    }

    #[test]
    fn pixmap_row32_has_width_pixels_per_row() {
        // Padded rows check that each row holds `width()` pixels, not `rowBytes()`.
        for extra_row_bytes in [0, 12] {
            let bitmap = make_row32_bitmap(extra_row_bytes);
            for y in 0..ROW32_HEIGHT {
                assert_eq!(sk_pixmap_row32(&bitmap, y), expected_row(y));
            }
        }
    }

    #[test]
    fn pixmap_row32_last_row_and_column_offset() {
        let bitmap = make_row32_bitmap(0);
        let row = sk_pixmap_row32(&bitmap, ROW32_HEIGHT - 1);
        assert_eq!(row.get(2..), expected_row(ROW32_HEIGHT - 1).get(2..));
        assert_eq!(row.get(2..).map(<[u32]>::len), Some(3));
        assert_eq!(
            row.last(),
            Some(&row32_value(ROW32_WIDTH - 1, ROW32_HEIGHT - 1))
        );
        assert!(row
            .get(ROW32_WIDTH as usize..)
            .unwrap_or_default()
            .is_empty());
    }

    #[test]
    fn pixmap_writable_row32_writes_through() {
        let mut bitmap = make_row32_bitmap(8);
        sk_pixmap_writable_row32(&mut bitmap, 1, |row| {
            if let Some(pixel) = row.get_mut(3) {
                *pixel = 0x1234_5678;
            }
        });
        assert_eq!(sk_pixmap_row32(&bitmap, 1).get(3), Some(&0x1234_5678));
        sk_pixmap_writable_row32(&mut bitmap, ROW32_HEIGHT - 1, |row| {
            if let Some(pixel) = row.last_mut() {
                *pixel = 0xCAFE;
            }
        });
        assert_eq!(
            sk_pixmap_row32(&bitmap, ROW32_HEIGHT - 1).last(),
            Some(&0xCAFE)
        );
    }

    #[test]
    fn pixmap_row32_zero_width_is_empty() {
        let mut bitmap = Bitmap::new(ImageInfo::n32_premul(0, ROW32_HEIGHT)).unwrap_or_default();
        assert!(sk_pixmap_row32(&bitmap, 0).is_empty());
        let mut called = false;
        sk_pixmap_writable_row32(&mut bitmap, ROW32_HEIGHT - 1, |row| {
            called = true;
            assert!(row.is_empty());
        });
        assert!(called);
    }

    #[test]
    fn color_type_with_alpha_maps_opaque_types() {
        let opaque = |color_type: ColorType| color_type == ColorType::Gray_8;
        assert_eq!(
            sk_color_type_with_alpha(ColorType::RGB_888x, opaque),
            Some(ColorType::RGBA_8888)
        );
        assert_eq!(
            sk_color_type_with_alpha(ColorType::RGB_101010x, opaque),
            Some(ColorType::RGBA_1010102)
        );
        assert_eq!(sk_color_type_with_alpha(ColorType::Gray_8, opaque), None);
        assert_eq!(
            sk_color_type_with_alpha(ColorType::RGBA_F16, opaque),
            Some(ColorType::RGBA_F16)
        );
    }
}
