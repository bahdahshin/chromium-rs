// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Skia's plain data types, and traits for its codecs.
//!
//! Enum members have Skia's names without the `k` and the suffix. Numbers are
//! left out: do not write them to files.

/// `SkColor`: 0xAARRGGBB, not premultiplied.
pub type Color = u32;

pub const fn color_set_argb(a: u8, r: u8, g: u8, b: u8) -> Color {
    (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}
pub const fn color_set_rgb(r: u8, g: u8, b: u8) -> Color {
    color_set_argb(0xff, r, g, b)
}
pub const fn color_set_a(color: Color, a: u8) -> Color {
    color & 0x00ff_ffff | (a as u32) << 24
}
pub const fn color_get_a(color: Color) -> u8 {
    (color >> 24) as u8
}
pub const fn color_get_r(color: Color) -> u8 {
    (color >> 16) as u8
}
pub const fn color_get_g(color: Color) -> u8 {
    (color >> 8) as u8
}
pub const fn color_get_b(color: Color) -> u8 {
    color as u8
}
pub const COLOR_TRANSPARENT: Color = 0;
pub const COLOR_BLACK: Color = 0xff00_0000;
pub const COLOR_WHITE: Color = 0xffff_ffff;

/// `SkColor4f`: red, green, blue, alpha, not premultiplied.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color4f {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// `SkColorType`.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColorType {
    #[default]
    Unknown,
    Alpha_8,
    RGB_565,
    ARGB_4444,
    RGBA_8888,
    RGB_888x,
    BGRA_8888,
    RGBA_1010102,
    BGRA_1010102,
    RGB_101010x,
    BGR_101010x,
    BGR_101010x_XR,
    RGBA_10x6,
    Gray_8,
    RGBA_F16Norm,
    RGBA_F16,
    RGB_F16F16F16x,
    RGBA_F32,
    R8G8_unorm,
    A16_float,
    R16G16_float,
    A16_unorm,
    R16_unorm,
    R16G16_unorm,
    R16G16B16A16_unorm,
    SRGBA_8888,
    R8_unorm,
}

impl ColorType {
    /// `SkColorTypeBytesPerPixel()`.
    pub const fn bytes_per_pixel(self) -> usize {
        use ColorType::*;
        match self {
            Unknown => 0,
            Alpha_8 | Gray_8 | R8_unorm => 1,
            RGB_565 | ARGB_4444 | R8G8_unorm | A16_float | A16_unorm | R16_unorm => 2,
            RGBA_8888 | RGB_888x | BGRA_8888 | RGBA_1010102 | BGRA_1010102 | RGB_101010x
            | BGR_101010x | BGR_101010x_XR | R16G16_float | R16G16_unorm | SRGBA_8888 => 4,
            RGBA_10x6 | RGBA_F16Norm | RGBA_F16 | RGB_F16F16F16x | R16G16B16A16_unorm => 8,
            RGBA_F32 => 16,
        }
    }
}

/// `kN32_SkColorType` on Linux and ChromeOS.
pub const N32: ColorType = ColorType::BGRA_8888;

/// `SkAlphaType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AlphaType {
    #[default]
    Unknown,
    Opaque,
    Premul,
    Unpremul,
}

/// `skcms_TransferFunction`: y = (a*x + b)^g + e, or c*x + f below d.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TransferFunction {
    pub g: f32,
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

/// `skcms_Matrix3x3`, by rows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Matrix3x3(pub [[f32; 3]; 3]);

/// `SkColorSpace`: a transfer function and a matrix to XYZ D50.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorSpace {
    pub transfer: TransferFunction,
    pub to_xyz_d50: Matrix3x3,
}

/// `SkM44`, by rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M44(pub [[f32; 4]; 4]);

/// `SkRect`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// `SkIRect`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// `SkRRect`: a rectangle and the x and y radius of each corner, clockwise from
/// the upper left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RRect {
    pub rect: Rect,
    pub radii: [[f32; 2]; 4],
}

/// `SkImageInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImageInfo {
    pub width: i32,
    pub height: i32,
    pub color_type: ColorType,
    pub alpha_type: AlphaType,
    pub color_space: Option<ColorSpace>,
}

impl ImageInfo {
    /// `MakeN32Premul()`.
    pub fn n32_premul(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            color_type: N32,
            alpha_type: AlphaType::Premul,
            color_space: None,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }
    /// `minRowBytes()`, or `None` if it does not fit.
    pub fn min_row_bytes(&self) -> Option<usize> {
        usize::try_from(self.width)
            .ok()?
            .checked_mul(self.color_type.bytes_per_pixel())
    }
    /// `computeByteSize()`: the last row has no padding.
    pub fn byte_size(&self, row_bytes: usize) -> Option<usize> {
        if self.height == 0 {
            return Some(0);
        }
        usize::try_from(self.height)
            .ok()?
            .checked_sub(1)?
            .checked_mul(row_bytes)?
            .checked_add(self.min_row_bytes()?)
    }
}

/// `SkBitmap`, `SkPixmap` and raster `SkImage`: pixels in memory. Share one with
/// `Rc`, as C++ shares the pixels between copies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bitmap {
    info: ImageInfo,
    row_bytes: usize,
    pixels: Vec<u8>,
}

impl Bitmap {
    /// All pixels zero, without padding. `None` for a negative or too large size.
    pub fn new(info: ImageInfo) -> Option<Self> {
        let row_bytes = info.min_row_bytes()?;
        let size = info
            .byte_size(row_bytes)
            .filter(|n| *n <= i32::MAX as usize)?;
        Some(Self {
            info,
            row_bytes,
            pixels: vec![0; size],
        })
    }
    /// `None` if the rows are too short or there are too few pixels.
    pub fn from_pixels(info: ImageInfo, row_bytes: usize, pixels: Vec<u8>) -> Option<Self> {
        let valid =
            row_bytes >= info.min_row_bytes()? && pixels.len() >= info.byte_size(row_bytes)?;
        valid.then_some(Self {
            info,
            row_bytes,
            pixels,
        })
    }
    pub fn info(&self) -> &ImageInfo {
        &self.info
    }
    pub fn width(&self) -> i32 {
        self.info.width
    }
    pub fn height(&self) -> i32 {
        self.info.height
    }
    pub fn row_bytes(&self) -> usize {
        self.row_bytes
    }
    /// `isNull()`: has no pixels.
    pub fn is_null(&self) -> bool {
        self.pixels.is_empty()
    }
    /// `drawsNothing()`.
    pub fn draws_nothing(&self) -> bool {
        self.info.is_empty() || self.is_null()
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }
    fn offset(&self, x: i32, y: i32) -> Option<usize> {
        if x >= self.info.width || y >= self.info.height {
            return None;
        }
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        Some(y * self.row_bytes + x * self.info.color_type.bytes_per_pixel())
    }
    /// The bytes of one pixel, or `None` outside the bitmap.
    pub fn pixel(&self, x: i32, y: i32) -> Option<&[u8]> {
        let start = self.offset(x, y)?;
        self.pixels
            .get(start..start + self.info.color_type.bytes_per_pixel())
    }
    pub fn pixel_mut(&mut self, x: i32, y: i32) -> Option<&mut [u8]> {
        let start = self.offset(x, y)?;
        self.pixels
            .get_mut(start..start + self.info.color_type.bytes_per_pixel())
    }
}

/// One image format, such as PNG (`gfx::PNGCodec`).
pub trait ImageCodec {
    /// Decodes to [`N32`], premultiplied. `None` if the data is not valid.
    fn decode(&self, data: &[u8]) -> Option<Bitmap>;
    fn encode(&self, bitmap: &Bitmap, discard_transparency: bool) -> Option<Vec<u8>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        let color = color_set_argb(1, 2, 3, 4);
        assert_eq!(0x0102_0304, color);
        assert_eq!(
            (1, 2, 3, 4),
            (
                color_get_a(color),
                color_get_r(color),
                color_get_g(color),
                color_get_b(color)
            )
        );
        assert_eq!(0xff02_0304, color_set_a(color, 255));
    }

    #[test]
    fn bitmaps_check_their_size() {
        let info = ImageInfo::n32_premul(2, 3);
        let mut bitmap = Bitmap::new(info).unwrap();
        assert_eq!((8, 24), (bitmap.row_bytes(), bitmap.pixels().len()));
        bitmap.pixel_mut(1, 2).unwrap().fill(7);
        assert_eq!(Some(&[7; 4][..]), bitmap.pixel(1, 2));
        assert_eq!(None, bitmap.pixel(2, 0));
        assert_eq!(None, bitmap.pixel(-1, 0));
        assert!(Bitmap::new(ImageInfo::n32_premul(-1, 3)).is_none());
        assert!(Bitmap::new(ImageInfo::n32_premul(i32::MAX, i32::MAX)).is_none());
        assert!(Bitmap::from_pixels(info, 7, vec![0; 99]).is_none());
        // The last row needs no padding.
        assert!(Bitmap::from_pixels(info, 10, vec![0; 27]).is_none());
        assert!(Bitmap::from_pixels(info, 10, vec![0; 28]).is_some());
        assert!(Bitmap::default().draws_nothing());
    }
}
