// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of Skia that the codecs use.
//!
//! Skia's image types (`SkImageInfo`, `SkPixmap`, `SkBitmap`) are small data
//! types, and they are modeled here for the 4-byte color types that the
//! codecs use. Skia's encoders and decoders, and the pixel conversion of
//! `SkPixmap::readPixels`, are third-party code: they are the trait
//! [`SkiaCodecs`], which the caller supplies.

use third_party_api::skia::{ColorSpace, Matrix3x3, TransferFunction};

/// `SkColorSpace::MakeSRGB()`: `SkNamedTransferFn::kSRGB` and
/// `SkNamedGamut::kSRGB`.
pub const SRGB_COLOR_SPACE: ColorSpace = ColorSpace {
    transfer: TransferFunction {
        g: 2.4,
        a: 1.0 / 1.055,
        b: 0.055 / 1.055,
        c: 1.0 / 12.92,
        d: 0.04045,
        e: 0.0,
        f: 0.0,
    },
    to_xyz_d50: Matrix3x3([
        [0.436_065_67, 0.385_147_1, 0.143_066_4],
        [0.222_488_4, 0.716_873_17, 0.060_607_91],
        [0.013_916_016, 0.097_076_416, 0.714_096_07],
    ]),
};

/// `SkColorType`, for the color types that the codecs use. Unlisted color
/// types are [`SkColorType::Unknown`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkColorType {
    /// `kUnknown_SkColorType`.
    #[default]
    Unknown,
    /// `kRGBA_8888_SkColorType`.
    Rgba8888,
    /// `kBGRA_8888_SkColorType`.
    Bgra8888,
}

/// `SK_R32_SHIFT`, for little-endian targets (Linux and ChromeOS): red is at
/// bit 16 of a 32-bit pixel.
pub const SK_R32_SHIFT: u32 = 16;

/// `SK_B32_SHIFT`, for little-endian targets: blue is at bit 0.
pub const SK_B32_SHIFT: u32 = 0;

/// `kN32_SkColorType`: the native 32-bit format. It is RGBA when red is at
/// shift 0, and BGRA otherwise.
pub const K_N32_SK_COLOR_TYPE: SkColorType = if SK_R32_SHIFT == 0 {
    SkColorType::Rgba8888
} else {
    SkColorType::Bgra8888
};

impl SkColorType {
    /// The bytes of one pixel. Zero for [`SkColorType::Unknown`].
    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            SkColorType::Unknown => 0,
            SkColorType::Rgba8888 | SkColorType::Bgra8888 => 4,
        }
    }
}

/// `SkAlphaType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkAlphaType {
    /// `kUnknown_SkAlphaType`.
    #[default]
    Unknown,
    /// `kOpaque_SkAlphaType`.
    Opaque,
    /// `kPremul_SkAlphaType`.
    Premul,
    /// `kUnpremul_SkAlphaType`.
    Unpremul,
}

/// `SkISize`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkISize {
    /// The width.
    pub width: i32,
    /// The height.
    pub height: i32,
}

impl SkISize {
    /// `SkISize::area()`: width times height, in 64 bits.
    pub fn area(self) -> i64 {
        i64::from(self.width) * i64::from(self.height)
    }
}

/// `SkImageInfo`: the size, color type and alpha type of an image.
///
/// Pixels are converted to the color space of the destination by the codec.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkImageInfo {
    size: SkISize,
    color_type: SkColorType,
    alpha_type: SkAlphaType,
    color_space: Option<ColorSpace>,
}

impl SkImageInfo {
    /// `SkImageInfo::Make(w, h, ct, at)`: no color space.
    pub const fn make(
        width: i32,
        height: i32,
        color_type: SkColorType,
        alpha_type: SkAlphaType,
    ) -> SkImageInfo {
        SkImageInfo {
            size: SkISize { width, height },
            color_type,
            alpha_type,
            color_space: None,
        }
    }

    /// `SkImageInfo::Make(size, ct, at)`.
    pub const fn make_size(
        size: SkISize,
        color_type: SkColorType,
        alpha_type: SkAlphaType,
    ) -> SkImageInfo {
        SkImageInfo::make(size.width, size.height, color_type, alpha_type)
    }

    /// `width()`.
    pub const fn width(&self) -> i32 {
        self.size.width
    }

    /// `height()`.
    pub const fn height(&self) -> i32 {
        self.size.height
    }

    /// `dimensions()`.
    pub const fn dimensions(&self) -> SkISize {
        self.size
    }

    /// `colorType()`.
    pub const fn color_type(&self) -> SkColorType {
        self.color_type
    }

    /// `alphaType()`.
    pub const fn alpha_type(&self) -> SkAlphaType {
        self.alpha_type
    }

    /// `colorSpace()`: `None` for a null one.
    pub const fn color_space(&self) -> Option<ColorSpace> {
        self.color_space
    }

    /// `makeAlphaType(at)`.
    pub const fn make_alpha_type(self, alpha_type: SkAlphaType) -> SkImageInfo {
        SkImageInfo { alpha_type, ..self }
    }

    /// `makeColorSpace(cs)`.
    pub const fn make_color_space(self, color_space: Option<ColorSpace>) -> SkImageInfo {
        SkImageInfo {
            color_space,
            ..self
        }
    }

    /// `minRowBytes()`: the bytes of a row without padding.
    pub const fn min_row_bytes(&self) -> usize {
        let width = if self.size.width > 0 {
            self.size.width as usize
        } else {
            0
        };
        width * self.color_type.bytes_per_pixel()
    }

    /// `computeMinByteSize()`: the bytes of an image without row padding, or
    /// `usize::MAX` if that overflows, as in Skia.
    pub fn compute_min_byte_size(&self) -> usize {
        if self.size.height == 0 {
            return 0;
        }
        if self.size.height < 0 {
            return usize::MAX;
        }
        let rows = (self.size.height - 1) as usize;
        let min_row = self.min_row_bytes();
        rows.checked_mul(min_row)
            .and_then(|bytes| bytes.checked_add(min_row))
            .unwrap_or(usize::MAX)
    }
}

/// `SkPixmap`: read-only pixels, with their info and row bytes.
#[derive(Clone, Copy, Debug)]
pub struct SkPixmap<'a> {
    info: SkImageInfo,
    row_bytes: usize,
    pixels: &'a [u8],
}

impl<'a> SkPixmap<'a> {
    /// `SkPixmap(info, addr, rowBytes)`.
    pub const fn new(info: SkImageInfo, row_bytes: usize, pixels: &'a [u8]) -> Self {
        SkPixmap {
            info,
            row_bytes,
            pixels,
        }
    }

    /// `info()`.
    pub const fn info(&self) -> SkImageInfo {
        self.info
    }

    /// `rowBytes()`.
    pub const fn row_bytes(&self) -> usize {
        self.row_bytes
    }

    /// `addr()`.
    pub const fn pixels(&self) -> &'a [u8] {
        self.pixels
    }

    /// `computeIsOpaque()`: for the 4-byte color types, whether every pixel
    /// has alpha 255. Unknown color types are not opaque.
    pub fn compute_is_opaque(&self) -> bool {
        match self.info.color_type() {
            SkColorType::Unknown => false,
            SkColorType::Rgba8888 | SkColorType::Bgra8888 => {
                let width = self.info.width().max(0) as usize;
                let height = self.info.height().max(0) as usize;
                for row in 0..height {
                    let start = row * self.row_bytes;
                    let Some(bytes) = self.pixels.get(start..start + width * 4) else {
                        return false;
                    };
                    // Alpha is the fourth byte of each pixel, in both orders.
                    if bytes.chunks_exact(4).any(|pixel| pixel[3] != 0xFF) {
                        return false;
                    }
                }
                true
            }
        }
    }
}

/// `SkPixmap` with writable pixels.
#[derive(Debug)]
pub struct SkPixmapMut<'a> {
    info: SkImageInfo,
    row_bytes: usize,
    pixels: &'a mut [u8],
}

impl<'a> SkPixmapMut<'a> {
    /// `SkPixmap(info, addr, rowBytes)` for writing.
    pub fn new(info: SkImageInfo, row_bytes: usize, pixels: &'a mut [u8]) -> Self {
        SkPixmapMut {
            info,
            row_bytes,
            pixels,
        }
    }

    /// `info()`.
    pub const fn info(&self) -> SkImageInfo {
        self.info
    }

    /// `rowBytes()`.
    pub const fn row_bytes(&self) -> usize {
        self.row_bytes
    }

    /// `writable_addr()`: the pixels, to write into.
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        self.pixels
    }
}

/// `SkBitmap`: a bitmap that owns its pixels. The default bitmap is the null
/// bitmap (`SkBitmap()`), which has no pixels.
#[derive(Debug, Default)]
pub struct SkBitmap {
    info: SkImageInfo,
    pixels: Option<Vec<u8>>,
}

impl SkBitmap {
    /// `tryAllocPixels(info)`: allocates tightly packed pixels, or returns
    /// `None` if the memory cannot be had.
    pub fn try_alloc_pixels(info: SkImageInfo) -> Option<SkBitmap> {
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(info.compute_min_byte_size())
            .ok()?;
        pixels.resize(info.compute_min_byte_size(), 0);
        Some(SkBitmap {
            info,
            pixels: Some(pixels),
        })
    }

    /// `tryAllocN32Pixels(width, height, isOpaque)`.
    pub fn try_alloc_n32_pixels(width: i32, height: i32, is_opaque: bool) -> Option<SkBitmap> {
        let alpha_type = if is_opaque {
            SkAlphaType::Opaque
        } else {
            SkAlphaType::Premul
        };
        SkBitmap::try_alloc_pixels(SkImageInfo::make(
            width,
            height,
            K_N32_SK_COLOR_TYPE,
            alpha_type,
        ))
    }

    /// `isNull()`: true for the null bitmap, which has no pixels.
    pub fn is_null(&self) -> bool {
        self.pixels.is_none()
    }

    /// `info()`.
    pub const fn info(&self) -> SkImageInfo {
        self.info
    }

    /// `peekPixels(&pixmap)`: a view of the pixels, or `None` if there are
    /// none.
    pub fn peek_pixels(&self) -> Option<SkPixmap<'_>> {
        let pixels = self.pixels.as_deref()?;
        Some(SkPixmap::new(self.info, self.info.min_row_bytes(), pixels))
    }

    /// `pixmap()`: the writable pixels. The null bitmap gives an empty pixmap.
    pub fn pixmap_mut(&mut self) -> SkPixmapMut<'_> {
        self.pixmap_mut_as(self.info)
    }

    /// The pixels of this bitmap, seen with `info` instead (the same storage,
    /// as `writable_addr` with another info). The null bitmap gives an empty
    /// pixmap.
    pub fn pixmap_mut_as(&mut self, info: SkImageInfo) -> SkPixmapMut<'_> {
        let row_bytes = self.info.min_row_bytes();
        let pixels: &mut [u8] = match self.pixels.as_mut() {
            Some(pixels) => pixels.as_mut_slice(),
            None => &mut [],
        };
        SkPixmapMut::new(info, row_bytes, pixels)
    }
}

/// `SkWStream`: the stream that the encoders write to.
pub trait SkWStream {
    /// `write(buffer, size)`: returns whether all the bytes were written.
    fn write(&mut self, buffer: &[u8]) -> bool;

    /// `bytesWritten()`.
    fn bytes_written(&self) -> usize;
}

/// The result of a codec call. Only `kSuccess` is a success, and the other
/// results of `SkCodec::Result` are `Failure`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkCodecResult {
    /// `kSuccess`.
    Success,
    /// Any other `SkCodec::Result`.
    Failure,
}

/// `SkCodec`: a decoder for one image, as Skia's codecs are.
pub trait SkCodec {
    /// `getInfo()`: the info of the image, in its own color space and alpha
    /// type.
    fn get_info(&self) -> SkImageInfo;

    /// `dimensions()`.
    fn dimensions(&self) -> SkISize;

    /// `getPixels(info, pixels, rowBytes)`: decodes into `dst`, in its info,
    /// and converts the pixels as needed.
    fn get_pixels(&mut self, dst: &mut SkPixmapMut<'_>) -> SkCodecResult;
}

/// `SkJpegEncoder::Downsample`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkJpegDownsample {
    /// `k420`.
    K420,
    /// `k422`.
    K422,
    /// `k444`.
    K444,
}

/// `SkJpegEncoder::Options`, the fields that the codecs set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkJpegEncoderOptions<'a> {
    /// `fQuality`: 0 to 100, where 100 is the highest quality.
    pub quality: i32,
    /// `fDownsample`.
    pub downsample: SkJpegDownsample,
    /// `xmpMetadata`: `None` for a null `SkData`.
    pub xmp_metadata: Option<&'a [u8]>,
}

/// `SkPngRustEncoder::CompressionLevel`, for the levels that the codecs use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkPngCompressionLevel {
    /// `kLow`.
    Low,
    /// `kMedium`.
    Medium,
}

/// `SkPngRustEncoder::Options`, the fields that the codecs set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkPngEncoderOptions {
    /// `fComments`: a table of entries, which holds each key and each text in
    /// turn. Each entry ends with a NUL byte, as `SkDataTable` copies do.
    pub comments: Vec<Vec<u8>>,
    /// `fCompressionLevel`.
    pub compression_level: SkPngCompressionLevel,
}

/// The third-party part of Skia that the codecs call: the JPEG and PNG
/// encoders and decoders, the JPEG feature flag and `SkPixmap::readPixels`.
pub trait SkiaCodecs {
    /// The decoder that the decode calls return.
    type Codec: SkCodec;

    /// `skia::IsRustyJpegEnabled()`.
    fn is_rusty_jpeg_enabled(&self) -> bool;

    /// `SkJpegRustDecoder::Decode` if `rust`, else `SkJpegDecoder::Decode`.
    /// The codec does not borrow `input`: it copies the data it needs.
    fn jpeg_decode(&self, input: &[u8], rust: bool) -> (Option<Self::Codec>, SkCodecResult);

    /// `SkJpegRustEncoder::Encode` if `rust`, else `SkJpegEncoder::Encode`.
    fn jpeg_encode(
        &self,
        dst: &mut dyn SkWStream,
        src: &SkPixmap<'_>,
        options: &SkJpegEncoderOptions<'_>,
        rust: bool,
    ) -> bool;

    /// `SkPngRustDecoder::Decode`. The codec does not borrow `input`.
    fn png_decode(&self, input: &[u8]) -> (Option<Self::Codec>, SkCodecResult);

    /// `SkPngRustEncoder::Encode`.
    fn png_encode(
        &self,
        dst: &mut dyn SkWStream,
        src: &SkPixmap<'_>,
        options: &SkPngEncoderOptions,
    ) -> bool;

    /// `SkPixmap::readPixels(dst.info, dst.pixels, dst.rowBytes)`: copies
    /// `src` into `dst`, converting the alpha type and color space.
    fn read_pixels(&self, src: &SkPixmap<'_>, dst: &mut SkPixmapMut<'_>) -> bool;
}
