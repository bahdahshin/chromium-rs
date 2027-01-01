// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/chromeos/fourcc.h` and `.cc`.
//!
//! The V4L2 and VA-API conversions are both here, as the C++ code has them under
//! the build flags `USE_V4L2_CODEC` and `USE_VAAPI`, which are not both on in
//! every build. The V4L2 codes are the `V4L2_PIX_FMT_*` macros of the kernel
//! header `linux/videodev2.h`, and the module [`v4l2_pix_fmt`] gives them here.
//! The VA-API header `va/va.h` is not in the source tree, so its codes are
//! supplied by the caller in a [`VaFourccCodes`].

use media_base_s4::video_types::{fourcc_to_string, VideoPixelFormat};
use std::fmt;

/// `ComposeFourcc`: the code of four characters, the first in the low byte.
pub const fn compose_fourcc(a: u8, b: u8, c: u8, d: u8) -> u32 {
    (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24)
}

/// The V4L2 pixel formats that the values of [`Value`] are equal to, from the
/// `V4L2_PIX_FMT_*` macros of `linux/videodev2.h`.
pub mod v4l2_pix_fmt {
    use super::compose_fourcc;

    pub const YUV420: u32 = compose_fourcc(b'Y', b'U', b'1', b'2');
    pub const YVU420: u32 = compose_fourcc(b'Y', b'V', b'1', b'2');
    pub const YUV420M: u32 = compose_fourcc(b'Y', b'M', b'1', b'2');
    pub const YVU420M: u32 = compose_fourcc(b'Y', b'M', b'2', b'1');
    pub const YUYV: u32 = compose_fourcc(b'Y', b'U', b'Y', b'V');
    pub const NV12: u32 = compose_fourcc(b'N', b'V', b'1', b'2');
    pub const NV21: u32 = compose_fourcc(b'N', b'V', b'2', b'1');
    pub const NV12M: u32 = compose_fourcc(b'N', b'M', b'1', b'2');
    pub const NV21M: u32 = compose_fourcc(b'N', b'M', b'2', b'1');
    pub const YUV422P: u32 = compose_fourcc(b'4', b'2', b'2', b'P');
    pub const YUV422M: u32 = compose_fourcc(b'Y', b'M', b'1', b'6');
    pub const MT21C: u32 = compose_fourcc(b'M', b'T', b'2', b'1');
    pub const MM21: u32 = compose_fourcc(b'M', b'M', b'2', b'1');
    pub const P010: u32 = compose_fourcc(b'P', b'0', b'1', b'0');
    pub const ABGR32: u32 = compose_fourcc(b'A', b'R', b'2', b'4');
    pub const BGR32: u32 = compose_fourcc(b'B', b'G', b'R', b'4');
    pub const QC08C: u32 = compose_fourcc(b'Q', b'0', b'8', b'C');
    pub const QC10C: u32 = compose_fourcc(b'Q', b'1', b'0', b'C');
    pub const Z16: u32 = compose_fourcc(b'Z', b'1', b'6', b' ');
}

/// The VA-API FOURCC codes of `va/va.h`, which the caller supplies. The header
/// is not in the source tree, so the values are not compared with it here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VaFourccCodes {
    /// `VA_FOURCC_I420`.
    pub i420: u32,
    /// `VA_FOURCC_NV12`.
    pub nv12: u32,
    /// `VA_FOURCC_NV21`.
    pub nv21: u32,
    /// `VA_FOURCC_YV12`.
    pub yv12: u32,
    /// `VA_FOURCC_YUY2`.
    pub yuy2: u32,
    /// `VA_FOURCC_P010`.
    pub p010: u32,
    /// `VA_FOURCC_ARGB`.
    pub argb: u32,
}

/// `Fourcc::Value`: the formats, with their FOURCC codes. The codes are the
/// V4L2 codes, as the C++ code relies on the same values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Value {
    /// YUV420 single-planar, 1x1 Y and 2x2 UV samples.
    YU12 = compose_fourcc(b'Y', b'U', b'1', b'2'),
    /// YVU420 single-planar.
    YV12 = compose_fourcc(b'Y', b'V', b'1', b'2'),
    /// YUV420 multi-planar.
    YM12 = compose_fourcc(b'Y', b'M', b'1', b'2'),
    /// YVU420 multi-planar.
    YM21 = compose_fourcc(b'Y', b'M', b'2', b'1'),
    /// YUYV, one plane.
    YUYV = compose_fourcc(b'Y', b'U', b'Y', b'V'),
    /// NV12 single-planar.
    NV12 = compose_fourcc(b'N', b'V', b'1', b'2'),
    /// NV21 single-planar.
    NV21 = compose_fourcc(b'N', b'V', b'2', b'1'),
    /// NV12 multi-planar.
    NM12 = compose_fourcc(b'N', b'M', b'1', b'2'),
    /// NV21 multi-planar.
    NM21 = compose_fourcc(b'N', b'M', b'2', b'1'),
    /// YUV422 single-planar.
    YU16 = compose_fourcc(b'4', b'2', b'2', b'P'),
    /// YUV422 multi-planar.
    YM16 = compose_fourcc(b'Y', b'M', b'1', b'6'),
    /// MediaTek compressed format, for the MT8173 decoder output.
    MT21 = compose_fourcc(b'M', b'T', b'2', b'1'),
    /// MediaTek format of the MT8183 decoder.
    MM21 = compose_fourcc(b'M', b'M', b'2', b'1'),
    /// Two-plane 10-bit YUV 4:2:0.
    P010 = compose_fourcc(b'P', b'0', b'1', b'0'),
    /// Two-plane MediaTek variant of P010.
    MT2T = compose_fourcc(b'M', b'T', b'2', b'T'),
    /// ARGB, with the bytes in reverse order.
    AR24 = compose_fourcc(b'A', b'R', b'2', b'4'),
    /// XRGB, with the bytes in reverse order.
    BGR4 = compose_fourcc(b'B', b'G', b'R', b'4'),
    /// Qualcomm compressed format, the same layout as NV12.
    Q08C = compose_fourcc(b'Q', b'0', b'8', b'C'),
    /// Qualcomm compressed format, the same layout as P010.
    Q10C = compose_fourcc(b'Q', b'1', b'0', b'C'),
    /// The format is not known.
    #[default]
    UNDEFINED = compose_fourcc(0, 0, 0, 0),
}

/// The values that [`Fourcc::from_uint32`] accepts. `UNDEFINED` is not one.
const ACCEPTED_VALUES: [Value; 19] = [
    Value::YU12,
    Value::YV12,
    Value::YM12,
    Value::YM21,
    Value::YUYV,
    Value::NV12,
    Value::NV21,
    Value::NM12,
    Value::NM21,
    Value::YU16,
    Value::YM16,
    Value::MT21,
    Value::MM21,
    Value::P010,
    Value::MT2T,
    Value::BGR4,
    Value::AR24,
    Value::Q08C,
    Value::Q10C,
];

// Each value is the code of the V4L2 format it stands for.
const _: () = assert!(Value::YU12 as u32 == v4l2_pix_fmt::YUV420);
const _: () = assert!(Value::YV12 as u32 == v4l2_pix_fmt::YVU420);
const _: () = assert!(Value::YM12 as u32 == v4l2_pix_fmt::YUV420M);
const _: () = assert!(Value::YM21 as u32 == v4l2_pix_fmt::YVU420M);
const _: () = assert!(Value::YUYV as u32 == v4l2_pix_fmt::YUYV);
const _: () = assert!(Value::NV12 as u32 == v4l2_pix_fmt::NV12);
const _: () = assert!(Value::NV21 as u32 == v4l2_pix_fmt::NV21);
const _: () = assert!(Value::NM12 as u32 == v4l2_pix_fmt::NV12M);
const _: () = assert!(Value::NM21 as u32 == v4l2_pix_fmt::NV21M);
const _: () = assert!(Value::YU16 as u32 == v4l2_pix_fmt::YUV422P);
const _: () = assert!(Value::YM16 as u32 == v4l2_pix_fmt::YUV422M);
const _: () = assert!(Value::MM21 as u32 == v4l2_pix_fmt::MM21);
const _: () = assert!(Value::MT21 as u32 == v4l2_pix_fmt::MT21C);
const _: () = assert!(Value::AR24 as u32 == v4l2_pix_fmt::ABGR32);
const _: () = assert!(Value::BGR4 as u32 == v4l2_pix_fmt::BGR32);
const _: () = assert!(Value::P010 as u32 == v4l2_pix_fmt::P010);
const _: () = assert!(Value::Q08C as u32 == v4l2_pix_fmt::QC08C);
const _: () = assert!(Value::Q10C as u32 == v4l2_pix_fmt::QC10C);

/// `Fourcc`: a format that has a FOURCC code, with its conversions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fourcc {
    value: Value,
}

impl Fourcc {
    /// `explicit Fourcc(Value)`.
    pub const fn new(value: Value) -> Self {
        Self { value }
    }

    /// The value of the format.
    pub const fn value(&self) -> Value {
        self.value
    }

    /// `FromUint32`: the format with the code, or `None` if the code is not one
    /// of the accepted values.
    pub fn from_uint32(fourcc: u32) -> Option<Fourcc> {
        // The C++ code logs the unmapped code, which is not logged here.
        ACCEPTED_VALUES
            .iter()
            .copied()
            .find(|value| *value as u32 == fourcc)
            .map(Fourcc::new)
    }

    /// `FromVideoPixelFormat`: the FOURCC of a pixel format. The format may have
    /// a single-planar and a multi-planar code, and `single_planar` chooses.
    ///
    /// # Panics
    ///
    /// Panics for `PIXEL_FORMAT_UYVY`, which the C++ code does not reach.
    pub fn from_video_pixel_format(
        pixel_format: VideoPixelFormat,
        single_planar: bool,
    ) -> Option<Fourcc> {
        let value = if single_planar {
            match pixel_format {
                VideoPixelFormat::I420 => Value::YU12,
                VideoPixelFormat::Yv12 => Value::YV12,
                VideoPixelFormat::Yuy2 => Value::YUYV,
                VideoPixelFormat::Nv12 => Value::NV12,
                VideoPixelFormat::Nv21 => Value::NV21,
                VideoPixelFormat::I422 => Value::YU16,
                VideoPixelFormat::P010Le => Value::P010,
                VideoPixelFormat::Argb => Value::AR24,
                VideoPixelFormat::Xrgb => Value::BGR4,
                VideoPixelFormat::Uyvy => panic!("PIXEL_FORMAT_UYVY is not reached"),
                VideoPixelFormat::Unknown
                | VideoPixelFormat::I420A
                | VideoPixelFormat::I444
                | VideoPixelFormat::Rgb24
                | VideoPixelFormat::Mjpeg
                | VideoPixelFormat::Nv12A
                | VideoPixelFormat::Nv16
                | VideoPixelFormat::Nv24
                | VideoPixelFormat::P210Le
                | VideoPixelFormat::P410Le
                | VideoPixelFormat::Yuv420P10
                | VideoPixelFormat::Yuv422P10
                | VideoPixelFormat::Yuv444P10
                | VideoPixelFormat::Yuv420P12
                | VideoPixelFormat::Yuv422P12
                | VideoPixelFormat::Yuv444P12
                | VideoPixelFormat::Y16
                | VideoPixelFormat::Abgr
                | VideoPixelFormat::Xbgr
                | VideoPixelFormat::Bgra
                | VideoPixelFormat::Xr30
                | VideoPixelFormat::Xb30
                | VideoPixelFormat::Rgbaf16
                | VideoPixelFormat::I422A
                | VideoPixelFormat::I444A
                | VideoPixelFormat::Yuv420AP10
                | VideoPixelFormat::Yuv422AP10
                | VideoPixelFormat::Yuv444AP10
                | VideoPixelFormat::Y410
                | VideoPixelFormat::Y210 => return None,
            }
        } else {
            match pixel_format {
                VideoPixelFormat::I420 => Value::YM12,
                VideoPixelFormat::Yv12 => Value::YM21,
                VideoPixelFormat::Nv12 => Value::NM12,
                VideoPixelFormat::I422 => Value::YM16,
                VideoPixelFormat::Nv21 => Value::NM21,
                VideoPixelFormat::Uyvy => panic!("PIXEL_FORMAT_UYVY is not reached"),
                VideoPixelFormat::Unknown
                | VideoPixelFormat::I420A
                | VideoPixelFormat::I444
                | VideoPixelFormat::Yuy2
                | VideoPixelFormat::Argb
                | VideoPixelFormat::Xrgb
                | VideoPixelFormat::Rgb24
                | VideoPixelFormat::Mjpeg
                | VideoPixelFormat::Nv12A
                | VideoPixelFormat::Nv16
                | VideoPixelFormat::Nv24
                | VideoPixelFormat::P210Le
                | VideoPixelFormat::P410Le
                | VideoPixelFormat::Yuv420P10
                | VideoPixelFormat::Yuv422P10
                | VideoPixelFormat::Yuv444P10
                | VideoPixelFormat::Yuv420P12
                | VideoPixelFormat::Yuv422P12
                | VideoPixelFormat::Yuv444P12
                | VideoPixelFormat::Y16
                | VideoPixelFormat::Abgr
                | VideoPixelFormat::Xbgr
                | VideoPixelFormat::P010Le
                | VideoPixelFormat::Xr30
                | VideoPixelFormat::Xb30
                | VideoPixelFormat::Bgra
                | VideoPixelFormat::Rgbaf16
                | VideoPixelFormat::I422A
                | VideoPixelFormat::I444A
                | VideoPixelFormat::Yuv420AP10
                | VideoPixelFormat::Yuv422AP10
                | VideoPixelFormat::Yuv444AP10
                | VideoPixelFormat::Y410
                | VideoPixelFormat::Y210 => return None,
            }
        };
        Some(Fourcc::new(value))
    }

    /// `FromV4L2PixFmt`: the V4L2 code is the same as the FOURCC code.
    pub fn from_v4l2_pix_fmt(v4l2_pix_fmt: u32) -> Option<Fourcc> {
        Self::from_uint32(v4l2_pix_fmt)
    }

    /// `ToV4L2PixFmt`: the V4L2 code of the format.
    pub fn to_v4l2_pix_fmt(&self) -> u32 {
        self.value as u32
    }

    /// `FromVAFourCC`: the format of a VA-API code, with the codes of `codes`.
    pub fn from_va_fourcc(codes: &VaFourccCodes, va_fourcc: u32) -> Option<Fourcc> {
        let value = if va_fourcc == codes.i420 {
            Value::YU12
        } else if va_fourcc == codes.nv12 {
            Value::NV12
        } else if va_fourcc == codes.nv21 {
            Value::NV21
        } else if va_fourcc == codes.yv12 {
            Value::YV12
        } else if va_fourcc == codes.yuy2 {
            Value::YUYV
        } else if va_fourcc == codes.p010 {
            Value::P010
        } else if va_fourcc == codes.argb {
            Value::AR24
        } else {
            // The C++ code logs the unmapped code, which is not logged here.
            return None;
        };
        Some(Fourcc::new(value))
    }

    /// `ToVideoPixelFormat`: the pixel format of the value.
    ///
    /// # Panics
    ///
    /// Panics for `UNDEFINED`, which the C++ code does not reach.
    pub fn to_video_pixel_format(&self) -> VideoPixelFormat {
        match self.value {
            Value::YU12 | Value::YM12 => VideoPixelFormat::I420,
            Value::YV12 | Value::YM21 => VideoPixelFormat::Yv12,
            Value::YUYV => VideoPixelFormat::Yuy2,
            Value::NV12 | Value::NM12 => VideoPixelFormat::Nv12,
            Value::NV21 | Value::NM21 => VideoPixelFormat::Nv21,
            Value::YU16 | Value::YM16 => VideoPixelFormat::I422,
            // MT21C is an intermediate format of the decoder, with the same
            // layout as NV12. MM21 is not compressed, and has the layout of NV12.
            Value::MT21 | Value::MM21 => VideoPixelFormat::Nv12,
            Value::P010 => VideoPixelFormat::P010Le,
            Value::MT2T => VideoPixelFormat::P010Le,
            Value::BGR4 => VideoPixelFormat::Xrgb,
            Value::AR24 => VideoPixelFormat::Argb,
            // QC08C has the bit depth and layout of NV12, with room for the
            // compressed data.
            Value::Q08C => VideoPixelFormat::Nv12,
            // QC10C has the bit depth and layout of P010.
            Value::Q10C => VideoPixelFormat::P010Le,
            Value::UNDEFINED => panic!("Unmapped Fourcc: {self}"),
        }
    }

    /// `ToVAFourCC`: the VA-API code of the format, with the codes of `codes`.
    /// `None` for the formats that VA-API does not know.
    pub fn to_va_fourcc(&self, codes: &VaFourccCodes) -> Option<u32> {
        match self.value {
            Value::YU12 => Some(codes.i420),
            Value::NV12 => Some(codes.nv12),
            Value::NV21 => Some(codes.nv21),
            Value::YV12 => Some(codes.yv12),
            Value::YUYV => Some(codes.yuy2),
            Value::P010 => Some(codes.p010),
            Value::AR24 => Some(codes.argb),
            Value::YM12
            | Value::YM21
            | Value::NM12
            | Value::NM21
            | Value::YU16
            | Value::YM16
            | Value::MT21
            | Value::MM21
            | Value::MT2T
            | Value::BGR4
            | Value::Q08C
            | Value::Q10C
            | Value::UNDEFINED => None,
        }
    }

    /// `ToSinglePlanar`: the single-planar format of the value. `None` if the
    /// value has no single-planar format.
    pub fn to_single_planar(&self) -> Option<Fourcc> {
        let value = match self.value {
            Value::YU12
            | Value::YV12
            | Value::YUYV
            | Value::NV12
            | Value::NV21
            | Value::P010
            | Value::MM21
            | Value::MT2T
            | Value::BGR4
            | Value::AR24 => self.value,
            Value::YM12 => Value::YU12,
            Value::YM21 => Value::YV12,
            Value::NM12 => Value::NV12,
            Value::NM21 => Value::NV21,
            Value::YU16 | Value::YM16 => Value::YU16,
            Value::MT21 | Value::Q08C | Value::Q10C | Value::UNDEFINED => return None,
        };
        Some(Fourcc::new(value))
    }

    /// `IsMultiPlanar`: whether the value is a multi-planar format.
    pub fn is_multi_planar(&self) -> bool {
        match self.value {
            Value::YU12
            | Value::YV12
            | Value::YUYV
            | Value::NV12
            | Value::NV21
            | Value::YU16
            | Value::P010
            | Value::MT2T
            | Value::BGR4
            | Value::AR24
            | Value::Q08C
            | Value::Q10C
            | Value::UNDEFINED => false,
            Value::YM12
            | Value::YM21
            | Value::NM12
            | Value::NM21
            | Value::YM16
            | Value::MT21
            | Value::MM21 => true,
        }
    }
}

/// `Fourcc::ToString`: the text of the code, such as `NV12`.
impl fmt::Display for Fourcc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&fourcc_to_string(self.value as u32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s4::video_types::VideoPixelFormat as Pf;

    /// The codes of the VA-API names. The values are the `VA_FOURCC` macro of
    /// the four letters of each name, as `va/va.h` is not in the source tree.
    const fn va_fourcc(a: u8, b: u8, c: u8, d: u8) -> u32 {
        compose_fourcc(a, b, c, d)
    }

    const VA_CODES: VaFourccCodes = VaFourccCodes {
        i420: va_fourcc(b'I', b'4', b'2', b'0'),
        nv12: va_fourcc(b'N', b'V', b'1', b'2'),
        nv21: va_fourcc(b'N', b'V', b'2', b'1'),
        yv12: va_fourcc(b'Y', b'V', b'1', b'2'),
        yuy2: va_fourcc(b'Y', b'U', b'Y', b'2'),
        p010: va_fourcc(b'P', b'0', b'1', b'0'),
        argb: va_fourcc(b'A', b'R', b'G', b'B'),
    };

    /// Checks that converting a V4L2 pixel format to Fourcc and back yields the
    /// same format.
    fn check_from_v4l2_pix_fmt_and_back(fmt: u32) {
        let fourcc = Fourcc::from_v4l2_pix_fmt(fmt);
        assert_ne!(fourcc, None);
        assert_eq!(fourcc.map(|f| f.to_v4l2_pix_fmt()), Some(fmt));
    }

    #[test]
    fn compose_fourcc_puts_the_first_character_in_the_low_byte() {
        assert_eq!(compose_fourcc(b'N', b'V', b'1', b'2'), 0x3231_564e);
        assert_eq!(compose_fourcc(0, 0, 0, 0), 0);
    }

    #[test]
    fn v4l2_pix_fmt_to_v4l2_pix_fmt() {
        // Temporarily defined in v4l2/v4l2_device.h in the C++ tests.
        let v4l2_mm21 = compose_fourcc(b'M', b'M', b'2', b'1');
        let v4l2_p010 = compose_fourcc(b'P', b'0', b'1', b'0');
        let v4l2_qc08c = compose_fourcc(b'Q', b'0', b'8', b'C');
        let v4l2_qc10c = compose_fourcc(b'Q', b'1', b'0', b'C');

        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::YUV420);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::YVU420);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::YUV420M);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::YVU420M);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::YUYV);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::NV12);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::NV21);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::NV12M);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::YUV422P);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::YUV422M);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::MT21C);
        check_from_v4l2_pix_fmt_and_back(v4l2_mm21);
        check_from_v4l2_pix_fmt_and_back(v4l2_p010);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::ABGR32);
        check_from_v4l2_pix_fmt_and_back(v4l2_pix_fmt::BGR32);
        check_from_v4l2_pix_fmt_and_back(v4l2_qc08c);
        check_from_v4l2_pix_fmt_and_back(v4l2_qc10c);
    }

    #[test]
    fn v4l2_pix_fmt_to_video_pixel_format() {
        let to_pf = |fmt: u32| Fourcc::from_v4l2_pix_fmt(fmt).map(|f| f.to_video_pixel_format());
        assert_eq!(to_pf(v4l2_pix_fmt::NV12), Some(Pf::Nv12));
        assert_eq!(to_pf(v4l2_pix_fmt::NV12M), Some(Pf::Nv12));
        assert_eq!(to_pf(v4l2_pix_fmt::MT21C), Some(Pf::Nv12));
        assert_eq!(
            to_pf(compose_fourcc(b'M', b'M', b'2', b'1')),
            Some(Pf::Nv12)
        );
        assert_eq!(
            to_pf(compose_fourcc(b'Q', b'0', b'8', b'C')),
            Some(Pf::Nv12)
        );
        assert_eq!(to_pf(v4l2_pix_fmt::YUV420), Some(Pf::I420));
        assert_eq!(to_pf(v4l2_pix_fmt::YUV420M), Some(Pf::I420));
        assert_eq!(to_pf(v4l2_pix_fmt::YVU420), Some(Pf::Yv12));
        assert_eq!(to_pf(v4l2_pix_fmt::YVU420M), Some(Pf::Yv12));
        assert_eq!(to_pf(v4l2_pix_fmt::YUV422P), Some(Pf::I422));
        assert_eq!(to_pf(v4l2_pix_fmt::YUV422M), Some(Pf::I422));
        assert_eq!(to_pf(v4l2_pix_fmt::ABGR32), Some(Pf::Argb));
        assert_eq!(to_pf(v4l2_pix_fmt::BGR32), Some(Pf::Xrgb));
        assert_eq!(
            to_pf(compose_fourcc(b'P', b'0', b'1', b'0')),
            Some(Pf::P010Le)
        );
        assert_eq!(
            to_pf(compose_fourcc(b'Q', b'1', b'0', b'C')),
            Some(Pf::P010Le)
        );
        // An unmapped V4L2 format.
        assert_eq!(Fourcc::from_v4l2_pix_fmt(v4l2_pix_fmt::Z16), None);
    }

    #[test]
    fn video_pixel_format_to_v4l2_pix_fmt() {
        let to_v4l2 = |format: Pf, single: bool| {
            Fourcc::from_video_pixel_format(format, single).map(|f| f.to_v4l2_pix_fmt())
        };
        assert_eq!(to_v4l2(Pf::Nv12, true), Some(v4l2_pix_fmt::NV12));
        assert_eq!(to_v4l2(Pf::Nv12, false), Some(v4l2_pix_fmt::NV12M));
        assert_eq!(to_v4l2(Pf::I420, true), Some(v4l2_pix_fmt::YUV420));
        assert_eq!(to_v4l2(Pf::I420, false), Some(v4l2_pix_fmt::YUV420M));
        assert_eq!(to_v4l2(Pf::Yv12, true), Some(v4l2_pix_fmt::YVU420));
        assert_eq!(to_v4l2(Pf::Yv12, false), Some(v4l2_pix_fmt::YVU420M));
        assert_eq!(to_v4l2(Pf::I422, true), Some(v4l2_pix_fmt::YUV422P));
        assert_eq!(to_v4l2(Pf::I422, false), Some(v4l2_pix_fmt::YUV422M));
        assert_eq!(to_v4l2(Pf::Argb, true), Some(v4l2_pix_fmt::ABGR32));
        assert_eq!(to_v4l2(Pf::Xrgb, true), Some(v4l2_pix_fmt::BGR32));
        // The multi-planar code of a format that has none.
        assert_eq!(to_v4l2(Pf::Argb, false), None);
    }

    #[test]
    fn va_fourcc_to_fourcc_and_back() {
        let check = |va: u32| {
            let fourcc = Fourcc::from_va_fourcc(&VA_CODES, va);
            assert_ne!(fourcc, None);
            let to_va = fourcc.and_then(|f| f.to_va_fourcc(&VA_CODES));
            assert_eq!(to_va, Some(va));
        };
        check(VA_CODES.i420);
        check(VA_CODES.nv12);
        check(VA_CODES.nv21);
        check(VA_CODES.yv12);
        check(VA_CODES.yuy2);
        check(VA_CODES.p010);
        check(VA_CODES.argb);
    }

    #[test]
    fn va_fourcc_to_video_pixel_format() {
        let to_pf =
            |va: u32| Fourcc::from_va_fourcc(&VA_CODES, va).map(|f| f.to_video_pixel_format());
        assert_eq!(to_pf(VA_CODES.i420), Some(Pf::I420));
        assert_eq!(to_pf(VA_CODES.nv12), Some(Pf::Nv12));
        assert_eq!(to_pf(VA_CODES.nv21), Some(Pf::Nv21));
        assert_eq!(to_pf(VA_CODES.yv12), Some(Pf::Yv12));
        assert_eq!(to_pf(VA_CODES.yuy2), Some(Pf::Yuy2));
        assert_eq!(to_pf(VA_CODES.p010), Some(Pf::P010Le));
        assert_eq!(to_pf(VA_CODES.argb), Some(Pf::Argb));
        assert_eq!(to_pf(0), None);
    }

    #[test]
    fn video_pixel_format_to_va_fourcc() {
        let to_va = |format: Pf| {
            Fourcc::from_video_pixel_format(format, true).and_then(|f| f.to_va_fourcc(&VA_CODES))
        };
        assert_eq!(to_va(Pf::I420), Some(VA_CODES.i420));
        assert_eq!(to_va(Pf::Nv12), Some(VA_CODES.nv12));
        assert_eq!(to_va(Pf::Nv21), Some(VA_CODES.nv21));
        assert_eq!(to_va(Pf::Yv12), Some(VA_CODES.yv12));
        assert_eq!(to_va(Pf::Yuy2), Some(VA_CODES.yuy2));
        assert_eq!(to_va(Pf::P010Le), Some(VA_CODES.p010));
        assert_eq!(to_va(Pf::Argb), Some(VA_CODES.argb));
        // VA-API does not know I422.
        assert_eq!(to_va(Pf::I422), None);
    }

    #[test]
    fn fourcc_to_single_planar() {
        let single = |value: Value| Fourcc::new(value).to_single_planar();
        let same = |value: Value| Some(Fourcc::new(value));
        assert_eq!(single(Value::YU12), same(Value::YU12));
        assert_eq!(single(Value::YV12), same(Value::YV12));
        assert_eq!(single(Value::YUYV), same(Value::YUYV));
        assert_eq!(single(Value::NV12), same(Value::NV12));
        assert_eq!(single(Value::NV21), same(Value::NV21));
        assert_eq!(single(Value::YU16), same(Value::YU16));
        assert_eq!(single(Value::YM16), same(Value::YU16));
        assert_eq!(single(Value::P010), same(Value::P010));
        assert_eq!(single(Value::BGR4), same(Value::BGR4));
        assert_eq!(single(Value::AR24), same(Value::AR24));
        assert_eq!(single(Value::YM12), single(Value::YU12));
        assert_eq!(single(Value::YM21), single(Value::YV12));
        assert_eq!(single(Value::NM12), single(Value::NV12));
        assert_eq!(single(Value::NM21), single(Value::NV21));
        assert_eq!(single(Value::MT21), None);
        assert_eq!(single(Value::Q08C), None);
        assert_eq!(single(Value::Q10C), None);
    }

    #[test]
    fn multi_planar_and_text() {
        assert!(Fourcc::new(Value::YM12).is_multi_planar());
        assert!(Fourcc::new(Value::MM21).is_multi_planar());
        assert!(!Fourcc::new(Value::NV12).is_multi_planar());
        assert!(!Fourcc::new(Value::UNDEFINED).is_multi_planar());
        assert_eq!(Fourcc::new(Value::NV12).to_string(), "NV12");
        assert_eq!(Fourcc::new(Value::YU16).to_string(), "422P");
        assert_eq!(Fourcc::default(), Fourcc::new(Value::UNDEFINED));
    }

    #[test]
    fn from_uint32_accepts_only_the_listed_values() {
        assert_eq!(
            Fourcc::from_uint32(v4l2_pix_fmt::NV12),
            Some(Fourcc::new(Value::NV12))
        );
        assert_eq!(Fourcc::from_uint32(0), None);
        assert_eq!(Fourcc::from_uint32(v4l2_pix_fmt::Z16), None);
    }

    #[test]
    #[should_panic(expected = "Unmapped Fourcc")]
    fn undefined_has_no_pixel_format() {
        let _ = Fourcc::new(Value::UNDEFINED).to_video_pixel_format();
    }
}
