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
    BGR_888x,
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
    R16_float,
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
            RGB_565 | ARGB_4444 | R8G8_unorm | A16_float | R16_float | A16_unorm | R16_unorm => 2,
            RGBA_8888 | RGB_888x | BGR_888x | BGRA_8888 | RGBA_1010102 | BGRA_1010102
            | RGB_101010x | BGR_101010x | BGR_101010x_XR | R16G16_float | R16G16_unorm
            | SRGBA_8888 => 4,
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

/// `SkRRect::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RRectType {
    Empty,
    Rect,
    Oval,
    Simple,
    NinePatch,
    Complex,
}

/// Written from what is known of Skia's rules, whose source is not in the
/// Chromium repository. Results were not compared with Skia.
impl RRect {
    /// `MakeRectXY`: the same radii at each corner, made smaller if they do not
    /// fit. If one of them is zero, both are.
    pub fn with_radii_xy(rect: Rect, x: f32, y: f32) -> Self {
        Self::with_radii(rect, [[x, y]; 4])
    }

    /// `setRectRadii`: sorts the edges of `rect`. An empty or infinite one gives
    /// an empty result. Radii that do not fit are all made smaller together.
    pub fn with_radii(rect: Rect, mut radii: [[f32; 2]; 4]) -> Self {
        let rect = Rect {
            left: rect.left.min(rect.right),
            top: rect.top.min(rect.bottom),
            right: rect.left.max(rect.right),
            bottom: rect.top.max(rect.bottom),
        };
        let edges = [rect.left, rect.top, rect.right, rect.bottom];
        if !edges.iter().all(|edge| edge.is_finite()) || is_empty(&rect) {
            return Self::default();
        }
        if !radii.iter().flatten().all(|radius| radius.is_finite()) {
            radii = [[0.0; 2]; 4];
        }
        let mut out = Self { rect, radii };
        out.square_off();
        out.scale_to_fit();
        out
    }

    fn width(&self) -> f32 {
        self.rect.right - self.rect.left
    }
    fn height(&self) -> f32 {
        self.rect.bottom - self.rect.top
    }

    /// A corner with a radius that is not positive is square.
    fn square_off(&mut self) {
        for corner in &mut self.radii {
            if corner.iter().any(|radius| *radius <= 0.0) {
                *corner = [0.0; 2];
            }
        }
    }

    fn scale_to_fit(&mut self) {
        let (width, height) = (self.width(), self.height());
        let [[ax, ay], [bx, by], [cx, cy], [dx, dy]] = &mut self.radii;
        let mut sides = [
            (ax, bx, width),
            (by, cy, height),
            (cx, dx, width),
            (dy, ay, height),
        ];
        let scale = sides.iter().fold(1.0f64, |scale, (a, b, limit)| {
            let sum = f64::from(**a) + f64::from(**b);
            if sum > f64::from(*limit) {
                scale.min(f64::from(*limit) / sum)
            } else {
                scale
            }
        });
        for (a, b, limit) in &mut sides {
            // A radius too small to change the other one counts as zero.
            if **a + **b == **a {
                **b = 0.0;
            } else if **a + **b == **b {
                **a = 0.0;
            }
            if scale < 1.0 {
                **a = (f64::from(**a) * scale) as f32;
                **b = (f64::from(**b) * scale) as f32;
                let (small, large) = if **a > **b { (b, a) } else { (a, b) };
                // Rounding can leave the sum too large by a little.
                if **small + **large > *limit {
                    **large = *limit - **small;
                    while **small + **large > *limit {
                        **large = large.next_down();
                    }
                }
            }
        }
        self.square_off();
    }

    /// `getType`.
    pub fn kind(&self) -> RRectType {
        let [a, b, c, d] = self.radii;
        if is_empty(&self.rect) {
            RRectType::Empty
        } else if a == b && b == c && c == d {
            if a == [0.0; 2] {
                RRectType::Rect
            } else if a[0] >= self.width() / 2.0 && a[1] >= self.height() / 2.0 {
                RRectType::Oval
            } else {
                RRectType::Simple
            }
        } else if a[0] == d[0] && a[1] == b[1] && b[0] == c[0] && c[1] == d[1] {
            RRectType::NinePatch
        } else {
            RRectType::Complex
        }
    }

    /// `offset`.
    pub fn offset(&mut self, x: f32, y: f32) {
        self.rect.left += x;
        self.rect.right += x;
        self.rect.top += y;
        self.rect.bottom += y;
    }

    /// `transform` with `SkMatrix::Scale(x, y)`. `None` if the result is empty or
    /// not finite. A negative scale swaps the corners.
    pub fn scaled(&self, x: f32, y: f32) -> Option<Self> {
        let [mut a, mut b, mut c, mut d] = self.radii.map(|[rx, ry]| [rx * x.abs(), ry * y.abs()]);
        if x < 0.0 {
            (a, b, c, d) = (b, a, d, c);
        }
        if y < 0.0 {
            (a, b, c, d) = (d, c, b, a);
        }
        let rect = Rect {
            left: self.rect.left * x,
            top: self.rect.top * y,
            right: self.rect.right * x,
            bottom: self.rect.bottom * y,
        };
        let radii = [a, b, c, d];
        let finite = radii.iter().flatten().all(|radius| radius.is_finite());
        let out = Self::with_radii(rect, radii);
        (finite && !is_empty(&out.rect)).then_some(out)
    }

    /// `inset`: moves every edge in by `dx` and `dy`, and makes the radii smaller
    /// by as much. Negative numbers do the opposite. Square corners stay square.
    pub fn inset(&self, dx: f32, dy: f32) -> Self {
        let mut rect = Rect {
            left: self.rect.left + dx,
            top: self.rect.top + dy,
            right: self.rect.right - dx,
            bottom: self.rect.bottom - dy,
        };
        let mut degenerate = false;
        if rect.right <= rect.left {
            degenerate = true;
            rect.left = rect.left.midpoint(rect.right);
            rect.right = rect.left;
        }
        if rect.bottom <= rect.top {
            degenerate = true;
            rect.top = rect.top.midpoint(rect.bottom);
            rect.bottom = rect.top;
        }
        if degenerate {
            return Self {
                rect,
                radii: [[0.0; 2]; 4],
            };
        }
        let smaller = |radius: f32, by: f32| if radius == 0.0 { 0.0 } else { radius - by };
        let radii = self.radii.map(|[x, y]| [smaller(x, dx), smaller(y, dy)]);
        Self::with_radii(rect, radii)
    }

    /// `contains`: whether the whole of `rect` is inside. An empty one never is.
    pub fn contains(&self, rect: &Rect) -> bool {
        let outer = &self.rect;
        let inside = !is_empty(rect)
            && !is_empty(outer)
            && outer.left <= rect.left
            && outer.top <= rect.top
            && outer.right >= rect.right
            && outer.bottom >= rect.bottom;
        // The distance of each corner of `rect` from that of the outer one.
        let (left, top) = (rect.left - outer.left, rect.top - outer.top);
        let (right, bottom) = (outer.right - rect.right, outer.bottom - rect.bottom);
        let corners = [(left, top), (right, top), (right, bottom), (left, bottom)];
        inside
            && self.radii.iter().zip(corners).all(|([rx, ry], (x, y))| {
                if x >= *rx || y >= *ry {
                    return true;
                }
                let (x, y) = (rx - x, ry - y);
                x * x * ry * ry + y * y * rx * rx <= rx * ry * (rx * ry)
            })
    }
}

fn is_empty(rect: &Rect) -> bool {
    // Also true for NaN.
    !(rect.left < rect.right && rect.top < rect.bottom)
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

    const RECT: Rect = Rect {
        left: 10.0,
        top: 20.0,
        right: 50.0,
        bottom: 40.0,
    };

    #[test]
    fn rounded_rectangle_types() {
        let kind = |x, y| RRect::with_radii_xy(RECT, x, y).kind();
        assert_eq!(RRectType::Empty, RRect::default().kind());
        assert_eq!(RRectType::Rect, kind(0.0, 5.0));
        assert_eq!(RRectType::Simple, kind(5.0, 5.0));
        assert_eq!(RRectType::Oval, kind(20.0, 10.0));
        let [a, b] = [[1.0, 2.0], [3.0, 2.0]];
        let patch = RRect::with_radii(RECT, [a, b, [3.0, 4.0], [1.0, 4.0]]);
        assert_eq!(RRectType::NinePatch, patch.kind());
        let complex = RRect::with_radii(RECT, [a, b, a, b]);
        assert_eq!(RRectType::Complex, complex.kind());
    }

    #[test]
    fn rounded_rectangle_radii_fit() {
        // Twice as large as the height allows: both radii are halved.
        let rounded = RRect::with_radii_xy(RECT, 20.0, 20.0);
        assert_eq!([[10.0; 2]; 4], rounded.radii);
        let swapped = Rect {
            left: RECT.right,
            right: RECT.left,
            ..RECT
        };
        assert_eq!(rounded, RRect::with_radii_xy(swapped, 20.0, 20.0));
        assert!(!rounded.contains(&RECT));
        assert!(RRect::with_radii_xy(RECT, 0.0, 0.0).contains(&RECT));
        assert!(rounded.contains(&Rect {
            left: 20.0,
            right: 40.0,
            ..RECT
        }));
    }

    #[test]
    fn rounded_rectangle_changes() {
        let radii = [[1.0, 1.0], [2.0, 2.0], [3.0, 3.0], [0.0, 0.0]];
        let start = RRect::with_radii(RECT, radii);
        let flipped = start.scaled(-2.0, 1.0).unwrap_or_default();
        let expected = [[4.0, 2.0], [2.0, 1.0], [0.0, 0.0], [6.0, 3.0]];
        assert_eq!(expected, flipped.radii);
        assert_eq!((-100.0, -20.0), (flipped.rect.left, flipped.rect.right));
        assert_eq!(None, start.scaled(0.0, 1.0));
        let inset = start.inset(1.0, 1.0);
        let expected = [[0.0; 2], [1.0; 2], [2.0; 2], [0.0; 2]];
        assert_eq!(expected, inset.radii);
        assert_eq!(RRectType::Empty, start.inset(30.0, 0.0).kind());
    }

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
