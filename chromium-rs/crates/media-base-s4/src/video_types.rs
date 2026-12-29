// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_types.h` and `.cc`.
//!
//! `VideoPixelFormat` is a Rust enum with the valid values only. The C++
//! enum also has gaps for deprecated numbers, and accepts any `int`. Those
//! numbers are handled by [`VideoPixelFormat::from_i32`], which returns `None`
//! for them, and by [`is_valid_video_pixel_format`].

use std::fmt;

/// Pixel formats roughly based on FOURCC labels. The numbers are logged to UMA,
/// so they are never reused. The C++ `VideoPixelFormat` enum.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VideoPixelFormat {
    /// Unknown or unspecified format value.
    Unknown = 0,
    /// 12bpp YUV planar 1x1 Y, 2x2 UV samples, a.k.a. YU12.
    I420 = 1,
    /// 12bpp YVU planar 1x1 Y, 2x2 VU samples.
    Yv12 = 2,
    /// 16bpp YUV planar 1x1 Y, 2x1 UV samples.
    I422 = 3,
    /// 20bpp YUVA planar 1x1 Y, 2x2 UV, 1x1 A samples.
    I420A = 4,
    /// 24bpp YUV planar, no subsampling.
    I444 = 5,
    /// 12bpp with Y plane followed by a 2x2 interleaved UV plane.
    Nv12 = 6,
    /// 12bpp with Y plane followed by a 2x2 interleaved VU plane.
    Nv21 = 7,
    /// 16bpp interleaved 2x1 U, 1x1 Y, 2x1 V, 1x1 Y samples.
    Uyvy = 8,
    /// 16bpp interleaved 1x1 Y, 2x1 U, 1x1 Y, 2x1 V samples.
    Yuy2 = 9,
    /// 32bpp BGRA (byte-order), 1 plane.
    Argb = 10,
    /// 24bpp BGRX (byte-order), 1 plane.
    Xrgb = 11,
    /// 24bpp BGR (byte-order), 1 plane.
    Rgb24 = 12,
    /// MJPEG compressed.
    Mjpeg = 14,
    /// 15bpp YUV planar, also known as I010.
    Yuv420P10 = 17,
    /// 20bpp YUV planar.
    Yuv422P10 = 19,
    /// 30bpp YUV planar.
    Yuv444P10 = 21,
    /// 18bpp YUV planar.
    Yuv420P12 = 22,
    /// 24bpp YUV planar.
    Yuv422P12 = 23,
    /// 36bpp YUV planar.
    Yuv444P12 = 24,
    /// Single 16bpp plane.
    Y16 = 26,
    /// 32bpp RGBA (byte-order), 1 plane.
    Abgr = 27,
    /// 24bpp RGBX (byte-order), 1 plane.
    Xbgr = 28,
    /// 15bpp YUV planar 1x1 Y, 2x2 interleaved UV, 10 bits per channel.
    /// Data in the high bits, zeros in the low bits, little-endian.
    P010Le = 29,
    /// 32bpp BGRX, 10 bits per channel, 2 bits ignored, 1 plane.
    Xr30 = 30,
    /// 32bpp RGBX, 10 bits per channel, 2 bits ignored, 1 plane.
    Xb30 = 31,
    /// 32bpp ARGB (byte-order), 1 plane.
    Bgra = 32,
    /// Half float RGBA, 1 plane.
    Rgbaf16 = 33,
    /// 24bpp YUVA planar 1x1 Y, 2x1 UV, 1x1 A samples.
    I422A = 34,
    /// 32bpp YUVA planar, no subsampling.
    I444A = 35,
    /// YUVA planar, 10 bits per pixel component.
    Yuv420AP10 = 36,
    /// YUVA planar, 10 bits per pixel component.
    Yuv422AP10 = 37,
    /// YUVA planar, 10 bits per pixel component.
    Yuv444AP10 = 38,
    /// 20bpp YUVA planar 1x1 Y, 2x2 interleaved UV, 1x1 A samples.
    Nv12A = 39,
    /// 16bpp YUV planar 1x1 Y, 2x1 interleaved UV, 8 bits per channel.
    Nv16 = 40,
    /// 24bpp YUV planar 1x1 Y, 1x1 interleaved UV, 8 bits per channel.
    Nv24 = 41,
    /// 20bpp YUV planar 1x1 Y, 2x1 interleaved UV, 10 bits per channel.
    /// Data in the high bits, zeros in the low bits, little-endian.
    P210Le = 42,
    /// 30bpp YUV planar 1x1 Y, 1x1 interleaved UV, 10 bits per channel.
    /// Data in the high bits, zeros in the low bits, little-endian.
    P410Le = 43,
    /// 32bpp packed 10-bit 4:4:4 YUV with 2 bits of alpha, 1 plane. The 32-bit
    /// word layout is U:Y:V:A in bits 0-9:10-19:20-29:30-31, little-endian.
    /// Equivalent to DXGI_FORMAT_Y410.
    Y410 = 44,
    /// 32bpp packed 10-bit 4:2:2 YUV, 1 plane. Each pair of pixels is packed as
    /// Y0-U-Y1-V in four MSB-aligned 16-bit words, little-endian. Equivalent to
    /// DXGI_FORMAT_Y210.
    Y210 = 45,
}

/// The C++ `PIXEL_FORMAT_MAX`: the largest logged format.
pub const VIDEO_PIXEL_FORMAT_MAX: VideoPixelFormat = VideoPixelFormat::Y210;

impl VideoPixelFormat {
    /// Returns the format with the number `value`, or `None` if the number is
    /// not a valid (non-deprecated) format. This is the only way to get from
    /// an `int` in the C++ code to a format here.
    pub fn from_i32(value: i32) -> Option<Self> {
        Some(match value {
            0 => Self::Unknown,
            1 => Self::I420,
            2 => Self::Yv12,
            3 => Self::I422,
            4 => Self::I420A,
            5 => Self::I444,
            6 => Self::Nv12,
            7 => Self::Nv21,
            8 => Self::Uyvy,
            9 => Self::Yuy2,
            10 => Self::Argb,
            11 => Self::Xrgb,
            12 => Self::Rgb24,
            14 => Self::Mjpeg,
            17 => Self::Yuv420P10,
            19 => Self::Yuv422P10,
            21 => Self::Yuv444P10,
            22 => Self::Yuv420P12,
            23 => Self::Yuv422P12,
            24 => Self::Yuv444P12,
            26 => Self::Y16,
            27 => Self::Abgr,
            28 => Self::Xbgr,
            29 => Self::P010Le,
            30 => Self::Xr30,
            31 => Self::Xb30,
            32 => Self::Bgra,
            33 => Self::Rgbaf16,
            34 => Self::I422A,
            35 => Self::I444A,
            36 => Self::Yuv420AP10,
            37 => Self::Yuv422AP10,
            38 => Self::Yuv444AP10,
            39 => Self::Nv12A,
            40 => Self::Nv16,
            41 => Self::Nv24,
            42 => Self::P210Le,
            43 => Self::P410Le,
            44 => Self::Y410,
            45 => Self::Y210,
            _ => return None,
        })
    }

    /// The number of the format, as in the C++ enum.
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

/// `VideoChromaSampling`: the chroma sampling of a format. The values are
/// persisted to logs, so they are never reused.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VideoChromaSampling {
    Unknown = 0,
    /// 4:2:0 chroma channel has 1/2 height/width of luma channel.
    K420 = 1,
    /// 4:2:2 chroma channel has same height and 1/2 width of luma channel.
    K422 = 2,
    /// 4:4:4 chroma channel has same height/width of luma channel.
    K444 = 3,
    /// 4:0:0 monochrome without chroma subsampling.
    K400 = 4,
}

impl VideoChromaSampling {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::K400;
}

/// `VideoChromaSamplingToString`: the name of a chroma sampling format.
pub fn video_chroma_sampling_to_string(chroma_sampling: VideoChromaSampling) -> &'static str {
    match chroma_sampling {
        VideoChromaSampling::Unknown => "unknown chroma sampling",
        VideoChromaSampling::K420 => "4:2:0",
        VideoChromaSampling::K422 => "4:2:2",
        VideoChromaSampling::K444 => "4:4:4",
        VideoChromaSampling::K400 => "4:0:0",
    }
}

/// `VideoPixelFormatToString`: the name of a format, such as
/// `PIXEL_FORMAT_I420`.
pub fn video_pixel_format_to_string(format: VideoPixelFormat) -> &'static str {
    match format {
        VideoPixelFormat::Unknown => "PIXEL_FORMAT_UNKNOWN",
        VideoPixelFormat::I420 => "PIXEL_FORMAT_I420",
        VideoPixelFormat::Yv12 => "PIXEL_FORMAT_YV12",
        VideoPixelFormat::I422 => "PIXEL_FORMAT_I422",
        VideoPixelFormat::I420A => "PIXEL_FORMAT_I420A",
        VideoPixelFormat::I444 => "PIXEL_FORMAT_I444",
        VideoPixelFormat::Nv12 => "PIXEL_FORMAT_NV12",
        VideoPixelFormat::Nv21 => "PIXEL_FORMAT_NV21",
        VideoPixelFormat::Uyvy => "PIXEL_FORMAT_UYVY",
        VideoPixelFormat::Yuy2 => "PIXEL_FORMAT_YUY2",
        VideoPixelFormat::Argb => "PIXEL_FORMAT_ARGB",
        VideoPixelFormat::Xrgb => "PIXEL_FORMAT_XRGB",
        VideoPixelFormat::Rgb24 => "PIXEL_FORMAT_RGB24",
        VideoPixelFormat::Mjpeg => "PIXEL_FORMAT_MJPEG",
        VideoPixelFormat::Yuv420P10 => "PIXEL_FORMAT_YUV420P10",
        VideoPixelFormat::Yuv422P10 => "PIXEL_FORMAT_YUV422P10",
        VideoPixelFormat::Yuv444P10 => "PIXEL_FORMAT_YUV444P10",
        VideoPixelFormat::Yuv420P12 => "PIXEL_FORMAT_YUV420P12",
        VideoPixelFormat::Yuv422P12 => "PIXEL_FORMAT_YUV422P12",
        VideoPixelFormat::Yuv444P12 => "PIXEL_FORMAT_YUV444P12",
        VideoPixelFormat::Y16 => "PIXEL_FORMAT_Y16",
        VideoPixelFormat::Abgr => "PIXEL_FORMAT_ABGR",
        VideoPixelFormat::Xbgr => "PIXEL_FORMAT_XBGR",
        VideoPixelFormat::P010Le => "PIXEL_FORMAT_P010LE",
        VideoPixelFormat::Xr30 => "PIXEL_FORMAT_XR30",
        VideoPixelFormat::Xb30 => "PIXEL_FORMAT_XB30",
        VideoPixelFormat::Bgra => "PIXEL_FORMAT_BGRA",
        VideoPixelFormat::Rgbaf16 => "PIXEL_FORMAT_RGBAF16",
        VideoPixelFormat::I422A => "PIXEL_FORMAT_I422A",
        VideoPixelFormat::I444A => "PIXEL_FORMAT_I444A",
        VideoPixelFormat::Yuv420AP10 => "PIXEL_FORMAT_YUV420AP10",
        VideoPixelFormat::Yuv422AP10 => "PIXEL_FORMAT_YUV422AP10",
        VideoPixelFormat::Yuv444AP10 => "PIXEL_FORMAT_YUV444AP10",
        VideoPixelFormat::Nv12A => "PIXEL_FORMAT_NV12A",
        VideoPixelFormat::Nv16 => "PIXEL_FORMAT_NV16",
        VideoPixelFormat::Nv24 => "PIXEL_FORMAT_NV24",
        VideoPixelFormat::P210Le => "PIXEL_FORMAT_P210LE",
        VideoPixelFormat::P410Le => "PIXEL_FORMAT_P410LE",
        VideoPixelFormat::Y410 => "PIXEL_FORMAT_Y410",
        VideoPixelFormat::Y210 => "PIXEL_FORMAT_Y210",
    }
}

impl fmt::Display for VideoPixelFormat {
    /// The C++ `operator<<`: writes `VideoPixelFormatToString`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(video_pixel_format_to_string(*self))
    }
}

/// `IsValidVideoPixelFormat` for a number. Returns true for the valid,
/// non-deprecated numbers. The C++ function takes the enum, which can hold any
/// `int`, so the number form is the one that can return false.
pub fn is_valid_video_pixel_format_value(value: i32) -> bool {
    VideoPixelFormat::from_i32(value).is_some()
}

/// `IsValidVideoPixelFormat` for a format. A `VideoPixelFormat` is always one of
/// the valid values, so this returns true. See
/// [`is_valid_video_pixel_format_value`] for numbers.
pub fn is_valid_video_pixel_format(_format: VideoPixelFormat) -> bool {
    true
}

/// `FourccToString`: the text of a FOURCC code, such as `yuv2`. If any of the
/// four bytes is not printable, the result is `0x` and the hex number, as in
/// `0x66616b00`. In that case the number is the code shifted right past the
/// bytes before the bad one, as in the C++ loop.
pub fn fourcc_to_string(mut fourcc: u32) -> String {
    let mut result = [b'0'; 4];
    for slot in result.iter_mut() {
        let c = (fourcc & 0xFF) as u8;
        // The C++ char is signed, so bytes from 0x80 on are negative and also
        // count as not printable.
        if c <= 0x1f || c >= 0x7f {
            return format!("0x{:x}", fourcc);
        }
        *slot = c;
        fourcc >>= 8;
    }
    // Every byte is ASCII, so this is valid UTF-8.
    String::from_utf8_lossy(&result).into_owned()
}

/// `VideoPixelFormatToChromaSampling`: the chroma sampling of a format.
pub fn video_pixel_format_to_chroma_sampling(format: VideoPixelFormat) -> VideoChromaSampling {
    match format {
        VideoPixelFormat::Unknown => VideoChromaSampling::Unknown,
        VideoPixelFormat::I420
        | VideoPixelFormat::Yv12
        | VideoPixelFormat::I420A
        | VideoPixelFormat::Nv12
        | VideoPixelFormat::Nv21
        | VideoPixelFormat::Yuv420P10
        | VideoPixelFormat::Yuv420P12
        | VideoPixelFormat::P010Le
        | VideoPixelFormat::Yuv420AP10
        | VideoPixelFormat::Nv12A => VideoChromaSampling::K420,
        VideoPixelFormat::I422
        | VideoPixelFormat::Uyvy
        | VideoPixelFormat::Yuy2
        | VideoPixelFormat::Yuv422P10
        | VideoPixelFormat::Yuv422P12
        | VideoPixelFormat::I422A
        | VideoPixelFormat::Yuv422AP10
        | VideoPixelFormat::Nv16
        | VideoPixelFormat::P210Le
        | VideoPixelFormat::Y210 => VideoChromaSampling::K422,
        VideoPixelFormat::I444
        | VideoPixelFormat::Yuv444P10
        | VideoPixelFormat::Yuv444P12
        | VideoPixelFormat::I444A
        | VideoPixelFormat::Yuv444AP10
        | VideoPixelFormat::Nv24
        | VideoPixelFormat::P410Le
        | VideoPixelFormat::Y410 => VideoChromaSampling::K444,
        VideoPixelFormat::Y16 => VideoChromaSampling::K400,
        VideoPixelFormat::Argb
        | VideoPixelFormat::Xrgb
        | VideoPixelFormat::Rgb24
        | VideoPixelFormat::Abgr
        | VideoPixelFormat::Xbgr
        | VideoPixelFormat::Xr30
        | VideoPixelFormat::Xb30
        | VideoPixelFormat::Bgra
        | VideoPixelFormat::Rgbaf16
        | VideoPixelFormat::Mjpeg => VideoChromaSampling::Unknown,
    }
}

/// `IsYuvPlanar`: true if `format` is a YUV format with multiple planes.
pub fn is_yuv_planar(format: VideoPixelFormat) -> bool {
    matches!(
        format,
        VideoPixelFormat::Yv12
            | VideoPixelFormat::I420
            | VideoPixelFormat::I422
            | VideoPixelFormat::I420A
            | VideoPixelFormat::I444
            | VideoPixelFormat::Nv12
            | VideoPixelFormat::Nv12A
            | VideoPixelFormat::Nv16
            | VideoPixelFormat::Nv21
            | VideoPixelFormat::Nv24
            | VideoPixelFormat::Yuv420P10
            | VideoPixelFormat::Yuv422P10
            | VideoPixelFormat::Yuv444P10
            | VideoPixelFormat::Yuv420P12
            | VideoPixelFormat::Yuv422P12
            | VideoPixelFormat::Yuv444P12
            | VideoPixelFormat::P010Le
            | VideoPixelFormat::P210Le
            | VideoPixelFormat::P410Le
            | VideoPixelFormat::I422A
            | VideoPixelFormat::I444A
            | VideoPixelFormat::Yuv420AP10
            | VideoPixelFormat::Yuv422AP10
            | VideoPixelFormat::Yuv444AP10
    )
}

/// `IsRGB`: true if `format` is an RGB format.
pub fn is_rgb(format: VideoPixelFormat) -> bool {
    matches!(
        format,
        VideoPixelFormat::Argb
            | VideoPixelFormat::Xrgb
            | VideoPixelFormat::Rgb24
            | VideoPixelFormat::Abgr
            | VideoPixelFormat::Xbgr
            | VideoPixelFormat::Xr30
            | VideoPixelFormat::Xb30
            | VideoPixelFormat::Bgra
            | VideoPixelFormat::Rgbaf16
    )
}

/// `IsOpaque`: true if `format` has no alpha channel, so it is always opaque.
pub fn is_opaque(format: VideoPixelFormat) -> bool {
    matches!(
        format,
        VideoPixelFormat::Unknown
            | VideoPixelFormat::I420
            | VideoPixelFormat::Yv12
            | VideoPixelFormat::I422
            | VideoPixelFormat::I444
            | VideoPixelFormat::Nv12
            | VideoPixelFormat::Nv16
            | VideoPixelFormat::Nv21
            | VideoPixelFormat::Nv24
            | VideoPixelFormat::Yuy2
            | VideoPixelFormat::Uyvy
            | VideoPixelFormat::Xrgb
            | VideoPixelFormat::Rgb24
            | VideoPixelFormat::Mjpeg
            | VideoPixelFormat::Yuv420P10
            | VideoPixelFormat::Yuv422P10
            | VideoPixelFormat::Yuv444P10
            | VideoPixelFormat::Yuv420P12
            | VideoPixelFormat::Yuv422P12
            | VideoPixelFormat::Yuv444P12
            | VideoPixelFormat::Y16
            | VideoPixelFormat::Xbgr
            | VideoPixelFormat::P010Le
            | VideoPixelFormat::P210Le
            | VideoPixelFormat::P410Le
            | VideoPixelFormat::Xr30
            | VideoPixelFormat::Xb30
            | VideoPixelFormat::Y410
            | VideoPixelFormat::Y210
    )
}

/// `BitDepth`: the number of significant bits per channel.
///
/// The C++ code reaches `NOTREACHED()` for `PIXEL_FORMAT_UNKNOWN` and then
/// runs into the case that returns 8. This port returns 8 too.
pub fn bit_depth(format: VideoPixelFormat) -> usize {
    match format {
        VideoPixelFormat::Unknown
        | VideoPixelFormat::I420
        | VideoPixelFormat::Yv12
        | VideoPixelFormat::I422
        | VideoPixelFormat::I420A
        | VideoPixelFormat::I444
        | VideoPixelFormat::Nv12
        | VideoPixelFormat::Nv12A
        | VideoPixelFormat::Nv21
        | VideoPixelFormat::Nv16
        | VideoPixelFormat::Nv24
        | VideoPixelFormat::Yuy2
        | VideoPixelFormat::Uyvy
        | VideoPixelFormat::Argb
        | VideoPixelFormat::Xrgb
        | VideoPixelFormat::Rgb24
        | VideoPixelFormat::Mjpeg
        | VideoPixelFormat::Abgr
        | VideoPixelFormat::Xbgr
        | VideoPixelFormat::Bgra
        | VideoPixelFormat::I422A
        | VideoPixelFormat::I444A => 8,
        VideoPixelFormat::Yuv420P10
        | VideoPixelFormat::Yuv422P10
        | VideoPixelFormat::Yuv444P10
        | VideoPixelFormat::Xr30
        | VideoPixelFormat::Xb30
        | VideoPixelFormat::Yuv420AP10
        | VideoPixelFormat::Yuv422AP10
        | VideoPixelFormat::Yuv444AP10
        | VideoPixelFormat::P010Le
        | VideoPixelFormat::P210Le
        | VideoPixelFormat::P410Le
        | VideoPixelFormat::Y410
        | VideoPixelFormat::Y210 => 10,
        VideoPixelFormat::Yuv420P12 | VideoPixelFormat::Yuv422P12 | VideoPixelFormat::Yuv444P12 => {
            12
        }
        VideoPixelFormat::Y16 | VideoPixelFormat::Rgbaf16 => 16,
    }
}

// The tests are in `video_types_tests.rs`.
#[cfg(test)]
#[path = "video_types_tests.rs"]
mod tests;
