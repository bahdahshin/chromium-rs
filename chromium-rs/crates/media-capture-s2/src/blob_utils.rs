// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/blob_utils.{h,cc}`.
//!
//! libyuv and Skia are not in the source tree as Rust crates that this port
//! can call directly. The conversion to ARGB is the [`Libyuv`] trait, and the
//! JPEG and PNG encoders are the `SkiaCodecs` trait of `ui-gfx-codec-s1`. The
//! caller supplies both through one [`BlobBackend`].
//!
//! `LOG(ERROR)` output is not ported.

use ash_system_s1::video_capture_types::VideoCaptureFormat;
use chromium_mojom::media::capture::mojom::image_capture::Blob;
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s7::video_frame::VideoFrame;
use ui_gfx_codec_s1::jpeg_codec::JpegCodec;
use ui_gfx_codec_s1::png_codec::{ColorFormat, PngCodec};
use ui_gfx_codec_s1::skia::{SkAlphaType, SkColorType, SkImageInfo, SkPixmap, SkiaCodecs};
use ui_gfx_s1::geometry::size::Size;

/// The JPEG quality of the re-encoded frames (`kJpegQualityDefault`).
const JPEG_QUALITY_DEFAULT: i32 = 90;

/// A clockwise rotation, as `libyuv::RotationMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rotation {
    /// `libyuv::kRotate0`.
    Rotate0,
    /// `libyuv::kRotate90`.
    Rotate90,
    /// `libyuv::kRotate180`.
    Rotate180,
    /// `libyuv::kRotate270`.
    Rotate270,
}

/// A source format of [`Libyuv::convert_to_argb`], named after the libyuv
/// fourcc that the C++ passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFormat {
    /// `libyuv::FOURCC_YUY2`, for `PIXEL_FORMAT_YUY2`.
    Yuy2,
    /// `libyuv::FOURCC_I420`, for `PIXEL_FORMAT_I420`.
    I420,
    /// `libyuv::FOURCC_24BG`, for `PIXEL_FORMAT_RGB24`.
    Fourcc24Bg,
    /// `libyuv::FOURCC_ARGB`, for `PIXEL_FORMAT_ARGB`.
    Argb,
    /// `libyuv::FOURCC_NV12`, for `PIXEL_FORMAT_NV12`.
    Nv12,
    /// `libyuv::FOURCC_UYVY`, for `PIXEL_FORMAT_UYVY`.
    Uyvy,
    /// `libyuv::FOURCC_MJPG`: a compressed JPEG frame.
    Mjpg,
}

/// The parameters of `libyuv::ConvertToARGB` that this file passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConvertParams {
    /// The row stride of the destination, in bytes.
    pub dst_stride: i32,
    /// The crop position in the source.
    pub crop_x: i32,
    /// The crop position in the source.
    pub crop_y: i32,
    /// The width of the source.
    pub src_width: i32,
    /// The height of the source.
    pub src_height: i32,
    /// The width of the cropped source.
    pub crop_width: i32,
    /// The height of the cropped source.
    pub crop_height: i32,
    /// The rotation to apply.
    pub rotation: Rotation,
    /// The format of the source.
    pub format: SourceFormat,
}

/// The conversion of libyuv, which is not in the source tree.
pub trait Libyuv {
    /// `libyuv::ConvertToARGB`: converts `src` into `dst` as ARGB, with the
    /// parameters of `params`. Returns 0 on success, as libyuv does.
    fn convert_to_argb(&self, src: &[u8], dst: &mut [u8], params: &ConvertParams) -> i32;
}

/// The libyuv conversion and the Skia codecs that the blob functions use.
pub trait BlobBackend: Libyuv + SkiaCodecs {}

impl<T: Libyuv + SkiaCodecs> BlobBackend for T {}

/// `TranslateIntegerRotationToLibyuvRotation`: maps 0, 90, 180 and 270 to the
/// libyuv rotations. Any other value means no rotation.
fn translate_integer_rotation_to_libyuv_rotation(rotation: i32) -> Rotation {
    match rotation {
        0 => Rotation::Rotate0,
        90 => Rotation::Rotate90,
        180 => Rotation::Rotate180,
        270 => Rotation::Rotate270,
        _ => Rotation::Rotate0,
    }
}

/// `ProduceJpegBlobFromMjpegFrame`: returns the MJPEG frame as a JPEG blob,
/// rotated by `rotation` degrees when it is not zero.
fn produce_jpeg_blob_from_mjpeg_frame<B: BlobBackend>(
    backend: &B,
    buffer: &[u8],
    size: Size,
    rotation: i32,
) -> Blob {
    // A rotation other than zero decodes the JPEG, rotates it, and encodes it
    // again.
    if rotation != 0 {
        let mut output_width = size.width();
        let mut output_height = size.height();
        if rotation == 90 || rotation == 270 {
            std::mem::swap(&mut output_width, &mut output_height);
        }

        let bytes_per_pixel = 4;
        let row_bytes = output_width * bytes_per_pixel;
        let mut bgra_buffer =
            vec![
                0u8;
                usize::try_from(i64::from(output_width) * i64::from(output_height) * 4)
                    .unwrap_or(0)
            ];
        // The result of the conversion is not checked, as in the C++.
        let _ = backend.convert_to_argb(
            buffer,
            &mut bgra_buffer,
            &ConvertParams {
                dst_stride: row_bytes,
                crop_x: 0,
                crop_y: 0,
                src_width: size.width(),
                src_height: size.height(),
                crop_width: size.width(),
                crop_height: size.height(),
                rotation: translate_integer_rotation_to_libyuv_rotation(rotation),
                format: SourceFormat::Mjpg,
            },
        );

        let info = SkImageInfo::make(
            output_width,
            output_height,
            SkColorType::Bgra8888,
            SkAlphaType::Opaque,
        );
        let src = SkPixmap::new(info, usize::try_from(row_bytes).unwrap_or(0), &bgra_buffer);
        if let Some(rotated_jpeg_data) =
            JpegCodec::encode_pixmap(backend, &src, JPEG_QUALITY_DEFAULT)
        {
            return Blob {
                data: rotated_jpeg_data,
                mime_type: "image/jpeg".to_owned(),
            };
        }
        // The encoding failed: fall through to the unrotated frame, as the C++
        // does.
    }

    Blob {
        data: buffer.to_vec(),
        mime_type: "image/jpeg".to_owned(),
    }
}

/// Creates a blob out of `buffer`, whose pixel format and resolution are taken
/// from `capture_format`. `rotation` is the clockwise rotation of the frame, in
/// degrees: 0, 90, 180 or 270. It applies only to MJPEG frames.
///
/// Returns `None` on error. That covers a failed conversion, a failed PNG
/// encoding, and a pixel format that the C++ does not support (which the C++
/// rejects with NOTREACHED).
pub fn rotate_and_blobify<B: BlobBackend>(
    backend: &B,
    buffer: &[u8],
    capture_format: &VideoCaptureFormat,
    rotation: i32,
) -> Option<Blob> {
    debug_assert!(!buffer.is_empty());
    debug_assert!(capture_format.is_valid());
    let pixel_format = capture_format.pixel_format;
    if pixel_format == VideoPixelFormat::Mjpeg {
        return Some(produce_jpeg_blob_from_mjpeg_frame(
            backend,
            buffer,
            capture_format.frame_size,
            rotation,
        ));
    }

    let src_format = match pixel_format {
        VideoPixelFormat::Yuy2 => SourceFormat::Yuy2,
        VideoPixelFormat::I420 => SourceFormat::I420,
        VideoPixelFormat::Rgb24 => SourceFormat::Fourcc24Bg,
        VideoPixelFormat::Argb => SourceFormat::Argb,
        VideoPixelFormat::Nv12 => SourceFormat::Nv12,
        VideoPixelFormat::Uyvy => SourceFormat::Uyvy,
        _ => return None, // Unsupported, which the C++ rejects with NOTREACHED.
    };

    let frame_size = capture_format.frame_size;
    // PNGCodec does not support YUV, so the frame is first converted to ARGB.
    let mut tmp_argb = vec![0u8; VideoFrame::allocation_size(VideoPixelFormat::Argb, &frame_size)];
    let row_bytes = frame_size.width() * 4;
    let conversion = backend.convert_to_argb(
        buffer,
        &mut tmp_argb,
        &ConvertParams {
            dst_stride: row_bytes,
            crop_x: 0,
            crop_y: 0,
            src_width: frame_size.width(),
            src_height: frame_size.height(),
            crop_width: frame_size.width(),
            crop_height: frame_size.height(),
            rotation: Rotation::Rotate0,
            format: src_format,
        },
    );
    if conversion != 0 {
        return None;
    }

    // On the little-endian platforms of this port (Linux and ChromeOS), Skia's
    // `SK_PMCOLOR_BYTE_ORDER(R, G, B, A)` is false, so the format is BGRA.
    let codec_color_format = ColorFormat::Bgra;
    // The C++ CHECKs that the encoding succeeds. Here a failure is `None`.
    let data = PngCodec::encode(
        backend,
        &tmp_argb,
        codec_color_format,
        &frame_size,
        row_bytes,
        true,
        &[],
    )?;
    Some(Blob {
        data,
        mime_type: "image/png".to_owned(),
    })
}
