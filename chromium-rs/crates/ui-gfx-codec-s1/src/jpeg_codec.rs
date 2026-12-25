// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/codec/jpeg_codec.{h,cc}`.
//!
//! The Skia encoders and decoders are the trait [`SkiaCodecs`]. The functions
//! take the implementation as their first argument.

use crate::skia::{
    SkAlphaType, SkBitmap, SkCodec, SkCodecResult, SkColorType, SkImageInfo, SkJpegDownsample,
    SkJpegEncoderOptions, SkPixmap, SkPixmapMut, SkiaCodecs, SK_B32_SHIFT, SK_R32_SHIFT,
};
use crate::vector_wstream::VectorWStream;

/// `JPEGCodec`: encoding and decoding of JPEG data. This is a wrapper around
/// the Skia image codecs, for UI elements.
pub struct JpegCodec;

/// The pixel format that `JPEGCodec::Decode(span)` produces: RGBA if red is at
/// shift 0, BGRA if blue is at shift 0, and unknown otherwise.
const K_FORMAT: SkColorType = if SK_R32_SHIFT == 0 {
    SkColorType::Rgba8888
} else if SK_B32_SHIFT == 0 {
    SkColorType::Bgra8888
} else {
    SkColorType::Unknown
};

/// `kBytesPerPixel` of the size checks.
const K_BYTES_PER_PIXEL: i32 = 4;

/// The rusty encoder uses 4:2:0 below quality 90 and 4:4:4 otherwise, so it
/// supports only those options. It can be used only if the options allow it.
fn rusty_encoder_supports_options(options: &SkJpegEncoderOptions<'_>) -> bool {
    if options.quality < 90 {
        options.downsample == SkJpegDownsample::K420
    } else {
        options.downsample == SkJpegDownsample::K444
    }
}

/// A decoder with the information of its image: `PreparationOutput`.
struct PreparationOutput<C> {
    codec: C,
    image_info: SkImageInfo,
}

/// `PrepareForJPEGDecode`: parses `input` and checks its size.
fn prepare_for_jpeg_decode<B: SkiaCodecs>(
    backend: &B,
    input: &[u8],
    color_type: SkColorType,
) -> Option<PreparationOutput<B::Codec>> {
    // The C++ code CHECK-fails on other color types. This port fails the decode
    // instead, which is the same result for callers that do not crash.
    if !matches!(color_type, SkColorType::Rgba8888 | SkColorType::Bgra8888) {
        return None;
    }

    // Parse the input with the JPEG decoder, which gives a codec.
    let (codec, result) = backend.jpeg_decode(input, backend.is_rusty_jpeg_enabled());
    let codec = codec?;
    if result != SkCodecResult::Success {
        return None;
    }

    // Reject images that would exceed INT_MAX bytes.
    let size = codec.dimensions();
    if size.area() >= i64::from(i32::MAX / K_BYTES_PER_PIXEL) {
        return None;
    }

    // The fuzzer can make very large bitmaps from very small inputs, which take
    // too long to decode. A build for fuzzing limits the pixels.
    #[cfg(feature = "fuzzing_build_mode_unsafe_for_production")]
    {
        const K_FUZZER_PIXEL_LIMIT: i64 = 4000 * 4000;
        if size.area() >= K_FUZZER_PIXEL_LIMIT {
            return None;
        }
    }

    // An SkImageInfo matching the JPEG's dimensions and color type.
    let image_info = SkImageInfo::make_size(size, color_type, SkAlphaType::Opaque);
    Some(PreparationOutput { codec, image_info })
}

impl JpegCodec {
    /// `JPEGCodec::Encode(input, quality, downsample, xmp_metadata)`: encodes
    /// `input`. Returns the encoded data, or `None` on failure.
    ///
    /// `quality` is 0 to 100, where 100 is the highest quality. `xmp_metadata`
    /// is the XMP metadata, or `None` for no metadata.
    pub fn encode<B: SkiaCodecs>(
        backend: &B,
        input: &SkPixmap<'_>,
        quality: i32,
        downsample: SkJpegDownsample,
        xmp_metadata: Option<&[u8]>,
    ) -> Option<Vec<u8>> {
        let mut output = Vec::new();
        let mut dst = VectorWStream::new(&mut output);
        let options = SkJpegEncoderOptions {
            quality,
            downsample,
            xmp_metadata,
        };
        if backend.is_rusty_jpeg_enabled() && rusty_encoder_supports_options(&options) {
            if !backend.jpeg_encode(&mut dst, input, &options, true) {
                return None;
            }
        } else if !backend.jpeg_encode(&mut dst, input, &options, false) {
            return None;
        }
        Some(output)
    }

    /// `JPEGCodec::Encode(input, quality)`: encodes with 4:2:0 sampling and no
    /// metadata.
    pub fn encode_pixmap<B: SkiaCodecs>(
        backend: &B,
        input: &SkPixmap<'_>,
        quality: i32,
    ) -> Option<Vec<u8>> {
        JpegCodec::encode(backend, input, quality, SkJpegDownsample::K420, None)
    }

    /// `JPEGCodec::Encode(bitmap, quality)`: encodes the pixels of `src`. A
    /// bitmap without pixels fails.
    pub fn encode_bitmap<B: SkiaCodecs>(
        backend: &B,
        src: &SkBitmap,
        quality: i32,
    ) -> Option<Vec<u8>> {
        let pixmap = src.peek_pixels()?;
        JpegCodec::encode_pixmap(backend, &pixmap, quality)
    }

    /// `JPEGCodec::Decode(input, input_size, color_type, output, w, h)`.
    ///
    /// Decodes the JPEG data in `input` into `output`, in `color_type` (which
    /// must be RGBA or BGRA). On success, `w` and `h` get the dimensions and
    /// the function returns true. On failure the values of `output`, `w` and
    /// `h` are not defined.
    pub fn decode_to_vec<B: SkiaCodecs>(
        backend: &B,
        input: &[u8],
        color_type: SkColorType,
        output: &mut Vec<u8>,
        w: &mut i32,
        h: &mut i32,
    ) -> bool {
        let Some(mut preparation) = prepare_for_jpeg_decode(backend, input, color_type) else {
            return false;
        };
        *w = preparation.image_info.width();
        *h = preparation.image_info.height();

        // Decode the pixels into `output`.
        output.resize(preparation.image_info.compute_min_byte_size(), 0);
        let row_bytes = preparation.image_info.min_row_bytes();
        let mut dst = SkPixmapMut::new(preparation.image_info, row_bytes, output.as_mut_slice());
        preparation.codec.get_pixels(&mut dst) == SkCodecResult::Success
    }

    /// `JPEGCodec::Decode(input)`: decodes `input` into a bitmap of the
    /// native 32-bit format. Returns the null bitmap on failure.
    pub fn decode_bitmap<B: SkiaCodecs>(backend: &B, input: &[u8]) -> SkBitmap {
        let Some(mut preparation) = prepare_for_jpeg_decode(backend, input, K_FORMAT) else {
            return SkBitmap::default();
        };

        // Allocate the pixels for the decoded JPEG.
        let (width, height) = (
            preparation.image_info.width(),
            preparation.image_info.height(),
        );
        let Some(mut bitmap) = SkBitmap::try_alloc_n32_pixels(width, height, false) else {
            return SkBitmap::default();
        };

        // Decode the pixels directly onto the bitmap.
        let result = preparation.codec.get_pixels(&mut bitmap.pixmap_mut());
        if result == SkCodecResult::Success {
            bitmap
        } else {
            SkBitmap::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skia::{SkISize, SkPngEncoderOptions, SkWStream, K_N32_SK_COLOR_TYPE};
    use std::cell::RefCell;

    /// A codec of a given size, whose pixels are all zero.
    struct FakeCodec {
        size: SkISize,
        result: SkCodecResult,
    }

    impl SkCodec for FakeCodec {
        fn get_info(&self) -> SkImageInfo {
            SkImageInfo::make_size(self.size, SkColorType::Rgba8888, SkAlphaType::Opaque)
        }
        fn dimensions(&self) -> SkISize {
            self.size
        }
        fn get_pixels(&mut self, dst: &mut SkPixmapMut<'_>) -> SkCodecResult {
            dst.pixels_mut().fill(0);
            self.result
        }
    }

    /// Backend that records the encoder calls, and decodes to a fixed size.
    struct FakeBackend {
        rusty_enabled: bool,
        decode_size: SkISize,
        decode_result: SkCodecResult,
        encoded_with: RefCell<Vec<(bool, SkJpegEncoderOptions<'static>)>>,
        encode_ok: bool,
    }

    impl FakeBackend {
        fn new() -> Self {
            FakeBackend {
                rusty_enabled: false,
                decode_size: SkISize {
                    width: 2,
                    height: 2,
                },
                decode_result: SkCodecResult::Success,
                encoded_with: RefCell::new(Vec::new()),
                encode_ok: true,
            }
        }
    }

    impl SkiaCodecs for FakeBackend {
        type Codec = FakeCodec;

        fn is_rusty_jpeg_enabled(&self) -> bool {
            self.rusty_enabled
        }

        fn jpeg_decode(&self, _input: &[u8], _rust: bool) -> (Option<FakeCodec>, SkCodecResult) {
            (
                Some(FakeCodec {
                    size: self.decode_size,
                    result: SkCodecResult::Success,
                }),
                self.decode_result,
            )
        }

        fn jpeg_encode(
            &self,
            dst: &mut dyn SkWStream,
            _src: &SkPixmap<'_>,
            options: &SkJpegEncoderOptions<'_>,
            rust: bool,
        ) -> bool {
            self.encoded_with.borrow_mut().push((
                rust,
                SkJpegEncoderOptions {
                    quality: options.quality,
                    downsample: options.downsample,
                    xmp_metadata: None,
                },
            ));
            dst.write(b"jpeg") && self.encode_ok
        }

        fn png_decode(&self, _input: &[u8]) -> (Option<FakeCodec>, SkCodecResult) {
            (None, SkCodecResult::Failure)
        }

        fn png_encode(
            &self,
            _dst: &mut dyn SkWStream,
            _src: &SkPixmap<'_>,
            _options: &SkPngEncoderOptions,
        ) -> bool {
            false
        }

        fn read_pixels(&self, _src: &SkPixmap<'_>, _dst: &mut SkPixmapMut<'_>) -> bool {
            true
        }
    }

    #[test]
    fn rusty_encoder_options() {
        let at = |quality, downsample| SkJpegEncoderOptions {
            quality,
            downsample,
            xmp_metadata: None,
        };
        assert!(rusty_encoder_supports_options(&at(
            89,
            SkJpegDownsample::K420
        )));
        assert!(!rusty_encoder_supports_options(&at(
            89,
            SkJpegDownsample::K444
        )));
        assert!(rusty_encoder_supports_options(&at(
            90,
            SkJpegDownsample::K444
        )));
        assert!(!rusty_encoder_supports_options(&at(
            90,
            SkJpegDownsample::K422
        )));
    }

    #[test]
    fn encode_uses_skia_encoder_when_rusty_is_disabled() {
        let backend = FakeBackend::new();
        let info = SkImageInfo::make(2, 2, SkColorType::Rgba8888, SkAlphaType::Opaque);
        let pixels = [0u8; 16];
        let src = SkPixmap::new(info, 8, &pixels);
        let out = JpegCodec::encode(&backend, &src, 100, SkJpegDownsample::K444, None);
        assert_eq!(Some(b"jpeg".to_vec()), out);
        let calls = backend.encoded_with.borrow();
        assert_eq!(1, calls.len());
        assert!(!calls[0].0);
        assert_eq!(SkJpegDownsample::K444, calls[0].1.downsample);
    }

    #[test]
    fn encode_honors_downsample_with_rusty_feature() {
        let backend = FakeBackend {
            rusty_enabled: true,
            ..FakeBackend::new()
        };
        let info = SkImageInfo::make(20, 20, SkColorType::Rgba8888, SkAlphaType::Opaque);
        let pixels = vec![0u8; 20 * 20 * 4];
        let src = SkPixmap::new(info, 80, &pixels);
        for downsample in [
            SkJpegDownsample::K420,
            SkJpegDownsample::K422,
            SkJpegDownsample::K444,
        ] {
            assert!(JpegCodec::encode(&backend, &src, 100, downsample, None).is_some());
        }
        let calls = backend.encoded_with.borrow();
        // At quality 100 the rusty encoder only takes 4:4:4.
        let rusty: Vec<bool> = calls.iter().map(|c| c.0).collect();
        assert_eq!(vec![false, false, true], rusty);
        let sampling: Vec<SkJpegDownsample> = calls.iter().map(|c| c.1.downsample).collect();
        assert_eq!(
            vec![
                SkJpegDownsample::K420,
                SkJpegDownsample::K422,
                SkJpegDownsample::K444
            ],
            sampling
        );
    }

    #[test]
    fn encode_pixmap_uses_420() {
        let backend = FakeBackend::new();
        let info = SkImageInfo::make(1, 1, SkColorType::Rgba8888, SkAlphaType::Opaque);
        let pixels = [0u8; 4];
        let src = SkPixmap::new(info, 4, &pixels);
        assert!(JpegCodec::encode_pixmap(&backend, &src, 75).is_some());
        assert_eq!(
            SkJpegDownsample::K420,
            backend.encoded_with.borrow()[0].1.downsample
        );
    }

    #[test]
    fn encode_bitmap_without_pixels_fails() {
        let backend = FakeBackend::new();
        assert_eq!(
            None,
            JpegCodec::encode_bitmap(&backend, &SkBitmap::default(), 75)
        );
        assert!(backend.encoded_with.borrow().is_empty());
    }

    #[test]
    fn decode_reports_dimensions_and_fills_output() {
        let backend = FakeBackend::new();
        let mut output = Vec::new();
        let (mut w, mut h) = (0, 0);
        let ok = JpegCodec::decode_to_vec(
            &backend,
            &[0xff],
            SkColorType::Rgba8888,
            &mut output,
            &mut w,
            &mut h,
        );
        assert!(ok);
        assert_eq!((2, 2), (w, h));
        assert_eq!(16, output.len());
    }

    #[test]
    fn decode_rejects_huge_images_before_decoding() {
        // 30000 x 30000 is more pixels than the INT_MAX / 4 limit.
        let backend = FakeBackend {
            decode_size: SkISize {
                width: 30000,
                height: 30000,
            },
            ..FakeBackend::new()
        };
        let mut output = Vec::new();
        let (mut w, mut h) = (0, 0);
        let ok = JpegCodec::decode_to_vec(
            &backend,
            &[0xff],
            SkColorType::Rgba8888,
            &mut output,
            &mut w,
            &mut h,
        );
        assert!(!ok);
        assert!(output.is_empty());
    }

    #[test]
    fn decode_fails_when_codec_fails() {
        let backend = FakeBackend {
            decode_result: SkCodecResult::Failure,
            ..FakeBackend::new()
        };
        let mut output = Vec::new();
        let (mut w, mut h) = (0, 0);
        assert!(!JpegCodec::decode_to_vec(
            &backend,
            &[0xff],
            SkColorType::Bgra8888,
            &mut output,
            &mut w,
            &mut h,
        ));
        assert!(JpegCodec::decode_bitmap(&backend, &[0xff]).is_null());
    }

    #[test]
    fn decode_rejects_other_color_types() {
        let backend = FakeBackend::new();
        let mut output = Vec::new();
        let (mut w, mut h) = (0, 0);
        assert!(!JpegCodec::decode_to_vec(
            &backend,
            &[0xff],
            SkColorType::Unknown,
            &mut output,
            &mut w,
            &mut h,
        ));
    }

    #[test]
    fn decode_bitmap_gives_native_format() {
        let backend = FakeBackend::new();
        let bitmap = JpegCodec::decode_bitmap(&backend, &[0xff]);
        assert!(!bitmap.is_null());
        assert_eq!(K_N32_SK_COLOR_TYPE, bitmap.info().color_type());
        assert_eq!(2, bitmap.info().width());
    }
}
