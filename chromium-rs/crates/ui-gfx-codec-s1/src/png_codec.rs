// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/codec/png_codec.{h,cc}`.
//!
//! The Skia PNG encoder and decoder are the trait [`SkiaCodecs`]. The
//! functions take the implementation as their first argument.

use crate::skia::{
    SkAlphaType, SkBitmap, SkCodec, SkCodecResult, SkColorType, SkImageInfo, SkPixmap, SkPixmapMut,
    SkPngCompressionLevel, SkPngEncoderOptions, SkiaCodecs, K_N32_SK_COLOR_TYPE, SRGB_COLOR_SPACE,
};
use crate::vector_wstream::VectorWStream;
use ui_gfx_s1::geometry::size::Size;

/// `PNGCodec::ColorFormat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorFormat {
    /// `FORMAT_RGBA`: 4 bytes per pixel, in RGBA order in memory, with
    /// unpremultiplied alpha.
    Rgba,
    /// `FORMAT_BGRA`: 4 bytes per pixel, in BGRA order in memory, with
    /// unpremultiplied alpha. The default Windows DIB order.
    Bgra,
    /// `FORMAT_SkBitmap`: the SkBitmap format. Encoding takes kN32 (4 bytes per
    /// pixel), and decoding gives kN32 with premultiplied alpha when the image
    /// is not opaque.
    SkBitmap,
}

/// `PNGCodec::Comment`: a comment in the tEXt chunk of the PNG.
///
/// The key and the text are bytes: a C++ `std::string` may hold any bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comment {
    /// `key`.
    pub key: Vec<u8>,
    /// `text`.
    pub text: Vec<u8>,
}

impl Comment {
    /// `Comment(k, t)`.
    pub fn new(key: impl Into<Vec<u8>>, text: impl Into<Vec<u8>>) -> Self {
        Comment {
            key: key.into(),
            text: text.into(),
        }
    }
}

/// `PNGCodec::DecodeOutput`: pixels in the requested format.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DecodeOutput {
    /// `output`: the pixels.
    pub output: Vec<u8>,
    /// `width`.
    pub width: i32,
    /// `height`.
    pub height: i32,
}

/// Images with a larger width or height are rejected, as in
/// `blink::PNGImageDecoder`.
const K_MAX_PNG_SIZE: i32 = 1_000_000;

/// `PNGCodec`: encoding and decoding of PNG data. This is a wrapper around
/// `SkPngRustCodec`.
pub struct PngCodec;

/// A decoder with the information of its image: `PreparationOutput`.
struct PreparationOutput<C> {
    codec: C,
    image_info: SkImageInfo,
}

/// `PrepareForPNGDecode`: parses `input` and checks its size, and gives the
/// info of the output in `format`.
fn prepare_for_png_decode<B: SkiaCodecs>(
    backend: &B,
    input: &[u8],
    format: ColorFormat,
) -> Option<PreparationOutput<B::Codec>> {
    // Parse the input with the PNG decoder, which gives a codec.
    let (codec, result) = backend.png_decode(input);
    let codec = codec?;
    if result != SkCodecResult::Success {
        return None;
    }

    // Protect against large PNGs. See http://bugzil.la/251381.
    let size = codec.dimensions();
    if size.width > K_MAX_PNG_SIZE || size.height > K_MAX_PNG_SIZE {
        return None;
    }
    // The same limit as for JPEG: INT_MAX bytes at 4 bytes per pixel.
    const K_BYTES_PER_PIXEL: i32 = 4;
    if size.area() >= i64::from(i32::MAX / K_BYTES_PER_PIXEL) {
        return None;
    }

    // An info matching the PNG's, but with the desired format.
    let codec_info = codec.get_info();
    let mut alpha_type = codec_info.alpha_type();
    let color_type = match format {
        ColorFormat::Rgba => SkColorType::Rgba8888,
        ColorFormat::Bgra => SkColorType::Bgra8888,
        ColorFormat::SkBitmap => {
            if alpha_type == SkAlphaType::Unpremul {
                alpha_type = SkAlphaType::Premul;
            }
            K_N32_SK_COLOR_TYPE
        }
    };
    let image_info = SkImageInfo::make(
        codec_info.width(),
        codec_info.height(),
        color_type,
        alpha_type,
    )
    .make_color_space(codec_info.color_space());
    Some(PreparationOutput { codec, image_info })
}

/// `AddComments`: the comment table of the encoder. Each key and each text is
/// an entry that ends with a NUL byte, as the C++ copies of `c_str()` do.
fn comment_table(comments: &[Comment]) -> Vec<Vec<u8>> {
    let mut table = Vec::with_capacity(comments.len() * 2);
    for comment in comments {
        for bytes in [&comment.key, &comment.text] {
            let mut entry = bytes.clone();
            entry.push(0);
            table.push(entry);
        }
    }
    table
}

/// `EncodeSkPixmap(src, comments, compression_level)`.
fn encode_sk_pixmap<B: SkiaCodecs>(
    backend: &B,
    src: &SkPixmap<'_>,
    comments: &[Comment],
    compression_level: SkPngCompressionLevel,
) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    let mut dst = VectorWStream::new(&mut output);
    let options = SkPngEncoderOptions {
        comments: comment_table(comments),
        compression_level,
    };
    if !backend.png_encode(&mut dst, src, &options) {
        return None;
    }
    Some(output)
}

/// `EncodeSkPixmap(src, discard_transparency, comments, compression_level)`.
fn encode_sk_pixmap_discarding<B: SkiaCodecs>(
    backend: &B,
    src: &SkPixmap<'_>,
    discard_transparency: bool,
    comments: &[Comment],
    compression_level: SkPngCompressionLevel,
) -> Option<Vec<u8>> {
    if discard_transparency {
        let opaque_info = src.info().make_alpha_type(SkAlphaType::Opaque);
        let mut copy = SkBitmap::try_alloc_pixels(opaque_info)?;
        // The unpremultiplication happens here, as the destination alpha type
        // is unpremultiplied. Later the opaque info discards the transparency.
        // The result of the read is not checked: the C++ DCHECK is not ported.
        let unpremul_info = opaque_info.make_alpha_type(SkAlphaType::Unpremul);
        {
            let mut dst = copy.pixmap_mut_as(unpremul_info);
            let _read_succeeded = backend.read_pixels(src, &mut dst);
        }
        let opaque_pixmap = copy.peek_pixels()?;
        return encode_sk_pixmap(backend, &opaque_pixmap, comments, compression_level);
    }

    // If the pixels are all opaque, encode the PNG as opaque, whatever the
    // alpha type of the pixmap.
    if src.info().alpha_type() != SkAlphaType::Opaque && src.compute_is_opaque() {
        let opaque_pixmap = SkPixmap::new(
            src.info().make_alpha_type(SkAlphaType::Opaque),
            src.row_bytes(),
            src.pixels(),
        );
        return encode_sk_pixmap(backend, &opaque_pixmap, comments, compression_level);
    }

    // Encode the PNG without any conversions.
    encode_sk_pixmap(backend, src, comments, compression_level)
}

/// `EncodeSkBitmap`: encodes the pixels of `input`. A bitmap without pixels
/// fails.
fn encode_sk_bitmap<B: SkiaCodecs>(
    backend: &B,
    input: &SkBitmap,
    discard_transparency: bool,
    compression_level: SkPngCompressionLevel,
) -> Option<Vec<u8>> {
    let src = input.peek_pixels()?;
    encode_sk_pixmap_discarding(backend, &src, discard_transparency, &[], compression_level)
}

impl PngCodec {
    /// `PNGCodec::Decode(input, format)`: decodes `input` into pixels of
    /// `format`. Returns `None` on failure.
    ///
    /// This may not support all PNG types. It is meant to read what
    /// [`PngCodec::encode`] writes.
    pub fn decode_to_output<B: SkiaCodecs>(
        backend: &B,
        input: &[u8],
        format: ColorFormat,
    ) -> Option<DecodeOutput> {
        let mut preparation = prepare_for_png_decode(backend, input, format)?;
        let width = preparation.image_info.width();
        let height = preparation.image_info.height();

        // Always decode into sRGB, because the output is a bag of RGBA pixels
        // without a color space.
        let info_srgb = preparation
            .image_info
            .make_color_space(Some(SRGB_COLOR_SPACE));
        let mut output = vec![0u8; info_srgb.compute_min_byte_size()];
        let row_bytes = preparation.image_info.min_row_bytes();
        let mut dst = SkPixmapMut::new(info_srgb, row_bytes, output.as_mut_slice());
        if preparation.codec.get_pixels(&mut dst) != SkCodecResult::Success {
            return None;
        }
        Some(DecodeOutput {
            output,
            width,
            height,
        })
    }

    /// `PNGCodec::Decode(input)`: decodes `input` into a bitmap, directly. It
    /// is faster than [`PngCodec::decode_to_output`] for large files. Returns
    /// the null bitmap on failure.
    pub fn decode_bitmap<B: SkiaCodecs>(backend: &B, input: &[u8]) -> SkBitmap {
        let Some(mut preparation) = prepare_for_png_decode(backend, input, ColorFormat::SkBitmap)
        else {
            return SkBitmap::default();
        };

        // The PNG alpha is usually unpremultiplied, but Skia prefers
        // premultiplied bitmaps. The codec does the conversion while decoding.
        let mut info = preparation.image_info;
        if info.alpha_type() == SkAlphaType::Unpremul {
            info = info.make_alpha_type(SkAlphaType::Premul);
        }

        // Decode the pixels into the bitmap. No color space conversion happens,
        // because the bitmap uses the color space of the PNG.
        let Some(mut bitmap) = SkBitmap::try_alloc_pixels(info) else {
            return SkBitmap::default();
        };
        let result = preparation.codec.get_pixels(&mut bitmap.pixmap_mut());
        if result == SkCodecResult::Success {
            bitmap
        } else {
            SkBitmap::default()
        }
    }

    /// `PNGCodec::Encode(input, format, size, row_byte_width,
    /// discard_transparency, comments)`: encodes raw pixels.
    ///
    /// `input` holds `size.height()` rows of `row_byte_width` bytes. The last row
    /// may lack its padding. The C++ function takes a raw pointer and reads
    /// that much: this port returns `None` when `input` is shorter, when the
    /// rows are narrower than the pixels, or when `row_byte_width` is negative.
    ///
    /// When `discard_transparency` is true and the format has alpha, the alpha
    /// is dropped and only RGB is written.
    pub fn encode<B: SkiaCodecs>(
        backend: &B,
        input: &[u8],
        format: ColorFormat,
        size: &Size,
        row_byte_width: i32,
        discard_transparency: bool,
        comments: &[Comment],
    ) -> Option<Vec<u8>> {
        let color_type = match format {
            ColorFormat::Rgba => SkColorType::Rgba8888,
            ColorFormat::Bgra => SkColorType::Bgra8888,
            ColorFormat::SkBitmap => K_N32_SK_COLOR_TYPE,
        };
        let alpha_type = if format == ColorFormat::SkBitmap {
            SkAlphaType::Premul
        } else {
            SkAlphaType::Unpremul
        };
        let info = SkImageInfo::make(size.width(), size.height(), color_type, alpha_type);

        let row_bytes = usize::try_from(row_byte_width).ok()?;
        if row_bytes < info.min_row_bytes() {
            return None;
        }
        let height = usize::try_from(info.height().max(0)).ok()?;
        let needed = if height == 0 {
            0
        } else {
            (height - 1)
                .checked_mul(row_bytes)?
                .checked_add(info.min_row_bytes())?
        };
        let pixels = input.get(..needed)?;
        let src = SkPixmap::new(info, row_bytes, pixels);
        encode_sk_pixmap_discarding(
            backend,
            &src,
            discard_transparency,
            comments,
            SkPngCompressionLevel::Medium,
        )
    }

    /// `PNGCodec::EncodeBGRASkBitmap(input, discard_transparency)`.
    pub fn encode_bgra_sk_bitmap<B: SkiaCodecs>(
        backend: &B,
        input: &SkBitmap,
        discard_transparency: bool,
    ) -> Option<Vec<u8>> {
        encode_sk_bitmap(
            backend,
            input,
            discard_transparency,
            SkPngCompressionLevel::Medium,
        )
    }

    /// `PNGCodec::FastEncodeBGRASkBitmap(input, discard_transparency)`: the
    /// same, with a low compression level, which encodes faster.
    pub fn fast_encode_bgra_sk_bitmap<B: SkiaCodecs>(
        backend: &B,
        input: &SkBitmap,
        discard_transparency: bool,
    ) -> Option<Vec<u8>> {
        encode_sk_bitmap(
            backend,
            input,
            discard_transparency,
            SkPngCompressionLevel::Low,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skia::{SkCodec, SkISize, SkJpegEncoderOptions, SkPixmapMut, SkWStream};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// A codec of a given size and info. Its pixels are all zero.
    struct FakeCodec {
        info: SkImageInfo,
        result: SkCodecResult,
        decoded_into: Rc<Cell<Option<SkImageInfo>>>,
    }

    impl SkCodec for FakeCodec {
        fn get_info(&self) -> SkImageInfo {
            self.info
        }
        fn dimensions(&self) -> SkISize {
            self.info.dimensions()
        }
        fn get_pixels(&mut self, dst: &mut SkPixmapMut<'_>) -> SkCodecResult {
            dst.pixels_mut().fill(0);
            self.decoded_into.set(Some(dst.info()));
            self.result
        }
    }

    /// Backend with a fixed PNG decode, which records the encodes.
    struct FakeBackend {
        decode_info: SkImageInfo,
        decode_result: SkCodecResult,
        encode_ok: bool,
        encoded: RefCell<Vec<(Vec<u8>, SkPngEncoderOptions, SkAlphaType)>>,
        read_calls: Cell<usize>,
        decoded_into: Rc<Cell<Option<SkImageInfo>>>,
    }

    impl FakeBackend {
        fn new() -> Self {
            FakeBackend {
                decode_info: SkImageInfo::make(2, 2, SkColorType::Rgba8888, SkAlphaType::Opaque),
                decode_result: SkCodecResult::Success,
                encode_ok: true,
                encoded: RefCell::new(Vec::new()),
                read_calls: Cell::new(0),
                decoded_into: Rc::default(),
            }
        }
    }

    impl SkiaCodecs for FakeBackend {
        type Codec = FakeCodec;

        fn is_rusty_jpeg_enabled(&self) -> bool {
            false
        }

        fn jpeg_decode(&self, _input: &[u8], _rust: bool) -> (Option<FakeCodec>, SkCodecResult) {
            (None, SkCodecResult::Failure)
        }

        fn jpeg_encode(
            &self,
            _dst: &mut dyn SkWStream,
            _src: &SkPixmap<'_>,
            _options: &SkJpegEncoderOptions<'_>,
            _rust: bool,
        ) -> bool {
            false
        }

        fn png_decode(&self, _input: &[u8]) -> (Option<FakeCodec>, SkCodecResult) {
            (
                Some(FakeCodec {
                    info: self.decode_info,
                    result: self.decode_result,
                    decoded_into: Rc::clone(&self.decoded_into),
                }),
                self.decode_result,
            )
        }

        fn png_encode(
            &self,
            dst: &mut dyn SkWStream,
            src: &SkPixmap<'_>,
            options: &SkPngEncoderOptions,
        ) -> bool {
            self.encoded.borrow_mut().push((
                src.pixels().to_vec(),
                options.clone(),
                src.info().alpha_type(),
            ));
            dst.write(b"png") && self.encode_ok
        }

        fn read_pixels(&self, _src: &SkPixmap<'_>, dst: &mut SkPixmapMut<'_>) -> bool {
            self.read_calls.set(self.read_calls.get() + 1);
            dst.pixels_mut().fill(0x80);
            true
        }
    }

    #[test]
    fn comment_table_appends_nul_to_each_entry() {
        let table = comment_table(&[
            Comment::new("k", "text"),
            Comment::new(b"a\0b".to_vec(), ""),
        ]);
        assert_eq!(
            vec![
                b"k\0".to_vec(),
                b"text\0".to_vec(),
                b"a\0b\0".to_vec(),
                b"\0".to_vec(),
            ],
            table
        );
    }

    #[test]
    fn encode_passes_comments_and_level_through() {
        let backend = FakeBackend::new();
        let pixels = [1u8, 2, 3, 4];
        let out = PngCodec::encode(
            &backend,
            &pixels,
            ColorFormat::Rgba,
            &Size::new(1, 1),
            4,
            false,
            &[Comment::new("Software", "test")],
        );
        assert_eq!(Some(b"png".to_vec()), out);
        let encoded = backend.encoded.borrow();
        assert_eq!(1, encoded.len());
        assert_eq!(
            vec![b"Software\0".to_vec(), b"test\0".to_vec()],
            encoded[0].1.comments
        );
        assert_eq!(
            SkPngCompressionLevel::Medium,
            encoded[0].1.compression_level
        );
        assert_eq!(SkAlphaType::Unpremul, encoded[0].2);
    }

    #[test]
    fn encode_rejects_short_input_and_narrow_rows() {
        let backend = FakeBackend::new();
        let pixels = [0u8; 7];
        // Two rows of 4 bytes need 8 bytes in total.
        assert_eq!(
            None,
            PngCodec::encode(
                &backend,
                &pixels,
                ColorFormat::Rgba,
                &Size::new(1, 2),
                4,
                false,
                &[]
            )
        );
        // A row narrower than one pixel.
        assert_eq!(
            None,
            PngCodec::encode(
                &backend,
                &[0u8; 8],
                ColorFormat::Rgba,
                &Size::new(1, 2),
                3,
                false,
                &[]
            )
        );
        // A negative row width.
        assert_eq!(
            None,
            PngCodec::encode(
                &backend,
                &[0u8; 8],
                ColorFormat::Rgba,
                &Size::new(1, 2),
                -4,
                false,
                &[]
            )
        );
        assert!(backend.encoded.borrow().is_empty());
    }

    #[test]
    fn encode_drops_alpha_when_asked() {
        let backend = FakeBackend::new();
        let pixels = [0u8; 4];
        let out = PngCodec::encode(
            &backend,
            &pixels,
            ColorFormat::Rgba,
            &Size::new(1, 1),
            4,
            true,
            &[],
        );
        assert!(out.is_some());
        assert_eq!(1, backend.read_calls.get());
        let encoded = backend.encoded.borrow();
        assert_eq!(SkAlphaType::Opaque, encoded[0].2);
        assert_eq!(vec![0x80u8; 4], encoded[0].0);
    }

    #[test]
    fn encode_writes_opaque_when_all_pixels_are_opaque() {
        let backend = FakeBackend::new();
        // Premultiplied pixels with alpha 255 everywhere.
        let pixels = [9u8, 9, 9, 255];
        let info = SkImageInfo::make(1, 1, SkColorType::Rgba8888, SkAlphaType::Premul);
        let src = SkPixmap::new(info, 4, &pixels);
        assert!(encode_sk_pixmap_discarding(
            &backend,
            &src,
            false,
            &[],
            SkPngCompressionLevel::Low
        )
        .is_some());
        assert_eq!(SkAlphaType::Opaque, backend.encoded.borrow()[0].2);
    }

    #[test]
    fn encode_bitmap_without_pixels_fails() {
        let backend = FakeBackend::new();
        assert_eq!(
            None,
            PngCodec::encode_bgra_sk_bitmap(&backend, &SkBitmap::default(), false)
        );
        assert_eq!(
            None,
            PngCodec::fast_encode_bgra_sk_bitmap(&backend, &SkBitmap::default(), true)
        );
    }

    #[test]
    fn fast_encode_uses_low_compression() {
        let backend = FakeBackend::new();
        let bitmap = SkBitmap::try_alloc_n32_pixels(1, 1, false).expect("alloc");
        assert!(PngCodec::fast_encode_bgra_sk_bitmap(&backend, &bitmap, false).is_some());
        assert_eq!(
            SkPngCompressionLevel::Low,
            backend.encoded.borrow()[0].1.compression_level
        );
    }

    #[test]
    fn decode_to_output_reports_size_and_pixels() {
        let backend = FakeBackend::new();
        let out =
            PngCodec::decode_to_output(&backend, &[0x89], ColorFormat::Rgba).expect("decodes");
        assert_eq!((2, 2), (out.width, out.height));
        assert_eq!(16, out.output.len());
    }

    #[test]
    fn decode_rejects_images_wider_than_the_limit() {
        let backend = FakeBackend {
            decode_info: SkImageInfo::make(
                K_MAX_PNG_SIZE + 1,
                1,
                SkColorType::Rgba8888,
                SkAlphaType::Opaque,
            ),
            ..FakeBackend::new()
        };
        assert_eq!(
            None,
            PngCodec::decode_to_output(&backend, &[0x89], ColorFormat::Rgba)
        );
        assert!(PngCodec::decode_bitmap(&backend, &[0x89]).is_null());
    }

    #[test]
    fn decode_rejects_images_over_the_pixel_limit() {
        // 23172 x 23172 is just over INT_MAX / 4 pixels, and each side is under
        // the 1000000 limit.
        let backend = FakeBackend {
            decode_info: SkImageInfo::make(
                23172,
                23172,
                SkColorType::Rgba8888,
                SkAlphaType::Opaque,
            ),
            ..FakeBackend::new()
        };
        assert_eq!(
            None,
            PngCodec::decode_to_output(&backend, &[0x89], ColorFormat::Rgba)
        );
    }

    #[test]
    fn decode_failure_gives_null_bitmap() {
        let backend = FakeBackend {
            decode_result: SkCodecResult::Failure,
            ..FakeBackend::new()
        };
        assert!(PngCodec::decode_bitmap(&backend, &[0x89]).is_null());
        assert_eq!(
            None,
            PngCodec::decode_to_output(&backend, &[0x89], ColorFormat::Bgra)
        );
    }

    #[test]
    fn decode_bitmap_turns_unpremultiplied_into_premultiplied() {
        let backend = FakeBackend {
            decode_info: SkImageInfo::make(3, 1, SkColorType::Rgba8888, SkAlphaType::Unpremul),
            ..FakeBackend::new()
        };
        let bitmap = PngCodec::decode_bitmap(&backend, &[0x89]);
        assert!(!bitmap.is_null());
        assert_eq!(SkAlphaType::Premul, bitmap.info().alpha_type());
        assert_eq!(K_N32_SK_COLOR_TYPE, bitmap.info().color_type());
    }

    #[test]
    fn color_space_is_kept_in_bitmaps_and_is_srgb_in_buffers() {
        // A made-up profile that is not sRGB.
        let mut other = SRGB_COLOR_SPACE;
        other.transfer.g = 1.8;
        for color_space in [None, Some(other)] {
            let info = SkImageInfo::make(1, 1, SkColorType::Rgba8888, SkAlphaType::Opaque);
            let backend = FakeBackend {
                decode_info: info.make_color_space(color_space),
                ..FakeBackend::new()
            };
            let bitmap = PngCodec::decode_bitmap(&backend, &[0x89]);
            assert_eq!(color_space, bitmap.info().color_space());
            assert_eq!(Some(bitmap.info()), backend.decoded_into.get());

            assert!(PngCodec::decode_to_output(&backend, &[0x89], ColorFormat::Rgba).is_some());
            let decoded = backend
                .decoded_into
                .get()
                .and_then(|info| info.color_space());
            assert_eq!(Some(SRGB_COLOR_SPACE), decoded);
        }
    }
}
