// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of ui/gfx/linux/drm_util_linux.{h,cc}.
//!
//! The DRM fourcc codes are the `fourcc_code(a, b, c, d)` values of libdrm,
//! computed here. The values were compared with `drm/drm_fourcc.h` of the
//! system kernel headers (`/usr/include/drm/drm_fourcc.h`), since the header is
//! not in the source tree.

use components_viz_s1::shared_image_format::{
    MultiPlaneFormat, SharedImageFormat, SinglePlaneFormat,
};

/// `fourcc_code(a, b, c, d)` of libdrm.
const fn fourcc_code(a: u8, b: u8, c: u8, d: u8) -> u32 {
    (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24)
}

const DRM_FORMAT_INVALID: u32 = 0;
const DRM_FORMAT_R8: u32 = fourcc_code(b'R', b'8', b' ', b' ');
const DRM_FORMAT_R16: u32 = fourcc_code(b'R', b'1', b'6', b' ');
const DRM_FORMAT_GR88: u32 = fourcc_code(b'G', b'R', b'8', b'8');
const DRM_FORMAT_GR1616: u32 = fourcc_code(b'G', b'R', b'3', b'2');
const DRM_FORMAT_RGB565: u32 = fourcc_code(b'R', b'G', b'1', b'6');
const DRM_FORMAT_ABGR8888: u32 = fourcc_code(b'A', b'B', b'2', b'4');
const DRM_FORMAT_XBGR8888: u32 = fourcc_code(b'X', b'B', b'2', b'4');
const DRM_FORMAT_ARGB8888: u32 = fourcc_code(b'A', b'R', b'2', b'4');
const DRM_FORMAT_XRGB8888: u32 = fourcc_code(b'X', b'R', b'2', b'4');
const DRM_FORMAT_ABGR2101010: u32 = fourcc_code(b'A', b'B', b'3', b'0');
const DRM_FORMAT_ARGB2101010: u32 = fourcc_code(b'A', b'R', b'3', b'0');
const DRM_FORMAT_ABGR16161616F: u32 = fourcc_code(b'A', b'B', b'4', b'H');
const DRM_FORMAT_NV12: u32 = fourcc_code(b'N', b'V', b'1', b'2');
const DRM_FORMAT_YVU420: u32 = fourcc_code(b'Y', b'V', b'1', b'2');
const DRM_FORMAT_P010: u32 = fourcc_code(b'P', b'0', b'1', b'0');

/// `kDrmSharedImageFormats`: the formats that DRM can carry.
pub const DRM_SHARED_IMAGE_FORMATS: [SharedImageFormat; 12] = [
    SinglePlaneFormat::BGR_565,
    SinglePlaneFormat::RGBA_4444,
    SinglePlaneFormat::RGBA_8888,
    SinglePlaneFormat::RGBX_8888,
    SinglePlaneFormat::BGRA_8888,
    SinglePlaneFormat::BGRX_8888,
    SinglePlaneFormat::RGBA_1010102,
    SinglePlaneFormat::BGRA_1010102,
    SinglePlaneFormat::RGBA_F16,
    MultiPlaneFormat::YV12,
    MultiPlaneFormat::NV12,
    MultiPlaneFormat::P010,
];

/// `GetFourCCFormatFromSharedImageFormat`. Returns `DRM_FORMAT_INVALID` (0) for a
/// format that has no DRM code.
pub fn get_four_cc_format_from_shared_image_format(format: &SharedImageFormat) -> u32 {
    if *format == SinglePlaneFormat::R_8 {
        return DRM_FORMAT_R8;
    }
    if *format == SinglePlaneFormat::R_16 {
        return DRM_FORMAT_R16;
    }
    if *format == SinglePlaneFormat::RG_88 {
        return DRM_FORMAT_GR88;
    }
    if *format == SinglePlaneFormat::RG_1616 {
        return DRM_FORMAT_GR1616;
    }
    if *format == SinglePlaneFormat::BGR_565 {
        return DRM_FORMAT_RGB565;
    }
    if *format == SinglePlaneFormat::RGBA_4444 {
        return DRM_FORMAT_INVALID;
    }
    if *format == SinglePlaneFormat::RGBA_8888 {
        return DRM_FORMAT_ABGR8888;
    }
    if *format == SinglePlaneFormat::RGBX_8888 {
        return DRM_FORMAT_XBGR8888;
    }
    if *format == SinglePlaneFormat::BGRA_8888 {
        return DRM_FORMAT_ARGB8888;
    }
    if *format == SinglePlaneFormat::BGRX_8888 {
        return DRM_FORMAT_XRGB8888;
    }
    if *format == SinglePlaneFormat::BGRA_1010102 {
        return DRM_FORMAT_ARGB2101010;
    }
    if *format == SinglePlaneFormat::RGBA_1010102 {
        return DRM_FORMAT_ABGR2101010;
    }
    if *format == SinglePlaneFormat::RGBA_F16 {
        return DRM_FORMAT_ABGR16161616F;
    }
    if *format == MultiPlaneFormat::YV12 {
        return DRM_FORMAT_YVU420;
    }
    if *format == MultiPlaneFormat::NV12 {
        return DRM_FORMAT_NV12;
    }
    if *format == MultiPlaneFormat::P010 {
        return DRM_FORMAT_P010;
    }
    // Other formats are not supported.
    DRM_FORMAT_INVALID
}

/// `GetSharedImageFormatFromFourCCFormat`. The C++ hits `NOTREACHED()` for a
/// code that is not listed, which crashes. Here the result is `None`, and the
/// caller decides.
pub fn get_shared_image_format_from_four_cc_format(format: i32) -> Option<SharedImageFormat> {
    // A negative value is never a fourcc code.
    let format = u32::try_from(format).ok()?;
    let shared_format = match format {
        DRM_FORMAT_R8 => SinglePlaneFormat::R_8,
        DRM_FORMAT_GR88 => SinglePlaneFormat::RG_88,
        DRM_FORMAT_ABGR8888 => SinglePlaneFormat::RGBA_8888,
        DRM_FORMAT_XBGR8888 => SinglePlaneFormat::RGBX_8888,
        DRM_FORMAT_ARGB8888 => SinglePlaneFormat::BGRA_8888,
        DRM_FORMAT_XRGB8888 => SinglePlaneFormat::BGRX_8888,
        DRM_FORMAT_ARGB2101010 => SinglePlaneFormat::BGRA_1010102,
        DRM_FORMAT_ABGR2101010 => SinglePlaneFormat::RGBA_1010102,
        DRM_FORMAT_RGB565 => SinglePlaneFormat::BGR_565,
        DRM_FORMAT_NV12 => MultiPlaneFormat::NV12,
        DRM_FORMAT_YVU420 => MultiPlaneFormat::YV12,
        DRM_FORMAT_P010 => MultiPlaneFormat::P010,
        DRM_FORMAT_ABGR16161616F => SinglePlaneFormat::RGBA_F16,
        _ => return None,
    };
    Some(shared_format)
}

/// `IsValidDrmFormat`: whether the format is one that this file converts.
pub fn is_valid_drm_format(current_format: u32) -> bool {
    matches!(
        current_format,
        DRM_FORMAT_ABGR8888
            | DRM_FORMAT_XBGR8888
            | DRM_FORMAT_ARGB8888
            | DRM_FORMAT_XRGB8888
            | DRM_FORMAT_ARGB2101010
            | DRM_FORMAT_ABGR2101010
            | DRM_FORMAT_RGB565
            | DRM_FORMAT_NV12
            | DRM_FORMAT_YVU420
            | DRM_FORMAT_P010
            | DRM_FORMAT_ABGR16161616F
    )
}

/// `DrmFormatToString`: the name of the DRM constant, or `DRM_FORMAT_INVALID` for
/// any other value.
pub fn drm_format_to_string(format: u32) -> &'static str {
    match format {
        DRM_FORMAT_R8 => "DRM_FORMAT_R8",
        DRM_FORMAT_GR88 => "DRM_FORMAT_GR88",
        DRM_FORMAT_ABGR8888 => "DRM_FORMAT_ABGR8888",
        DRM_FORMAT_XBGR8888 => "DRM_FORMAT_XBGR8888",
        DRM_FORMAT_ARGB8888 => "DRM_FORMAT_ARGB8888",
        DRM_FORMAT_XRGB8888 => "DRM_FORMAT_XRGB8888",
        DRM_FORMAT_ARGB2101010 => "DRM_FORMAT_ARGB2101010",
        DRM_FORMAT_ABGR2101010 => "DRM_FORMAT_ABGR2101010",
        DRM_FORMAT_RGB565 => "DRM_FORMAT_RGB565",
        DRM_FORMAT_NV12 => "DRM_FORMAT_NV12",
        DRM_FORMAT_YVU420 => "DRM_FORMAT_YVU420",
        DRM_FORMAT_P010 => "DRM_FORMAT_P010",
        DRM_FORMAT_ABGR16161616F => "DRM_FORMAT_ABGR16161616F",
        // DRM_FORMAT_INVALID and the default.
        _ => "DRM_FORMAT_INVALID",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fourcc_codes_are_the_libdrm_macro_values() {
        assert_eq!(DRM_FORMAT_R8, 0x2020_3852);
        assert_eq!(DRM_FORMAT_ABGR8888, 0x3432_4241);
        assert_eq!(DRM_FORMAT_NV12, 0x3231_564e);
    }

    #[test]
    fn formats_round_trip_through_fourcc() {
        let formats = [
            SinglePlaneFormat::R_8,
            SinglePlaneFormat::RG_88,
            SinglePlaneFormat::BGR_565,
            SinglePlaneFormat::RGBA_8888,
            SinglePlaneFormat::RGBX_8888,
            SinglePlaneFormat::BGRA_8888,
            SinglePlaneFormat::BGRX_8888,
            SinglePlaneFormat::BGRA_1010102,
            SinglePlaneFormat::RGBA_1010102,
            SinglePlaneFormat::RGBA_F16,
            MultiPlaneFormat::YV12,
            MultiPlaneFormat::NV12,
            MultiPlaneFormat::P010,
        ];
        for format in formats {
            let code = get_four_cc_format_from_shared_image_format(&format);
            assert_ne!(code, DRM_FORMAT_INVALID);
            let back = get_shared_image_format_from_four_cc_format(code as i32);
            assert_eq!(back, Some(format));
        }
    }

    #[test]
    fn unsupported_formats_have_no_code() {
        assert_eq!(
            get_four_cc_format_from_shared_image_format(&SinglePlaneFormat::RGBA_4444),
            0
        );
        assert_eq!(
            get_four_cc_format_from_shared_image_format(&SinglePlaneFormat::R_16),
            DRM_FORMAT_R16
        );
    }

    #[test]
    fn unknown_codes_are_not_converted() {
        assert_eq!(get_shared_image_format_from_four_cc_format(0), None);
        assert_eq!(get_shared_image_format_from_four_cc_format(-1), None);
        assert_eq!(
            get_shared_image_format_from_four_cc_format(DRM_FORMAT_R16 as i32),
            None
        );
    }

    #[test]
    fn valid_drm_formats() {
        assert!(is_valid_drm_format(DRM_FORMAT_NV12));
        assert!(is_valid_drm_format(DRM_FORMAT_ABGR16161616F));
        assert!(!is_valid_drm_format(DRM_FORMAT_R8));
        assert!(!is_valid_drm_format(DRM_FORMAT_INVALID));
    }

    #[test]
    fn format_names() {
        assert_eq!(drm_format_to_string(DRM_FORMAT_P010), "DRM_FORMAT_P010");
        assert_eq!(
            drm_format_to_string(DRM_FORMAT_INVALID),
            "DRM_FORMAT_INVALID"
        );
        assert_eq!(drm_format_to_string(0x1234_5678), "DRM_FORMAT_INVALID");
    }

    #[test]
    fn drm_shared_image_format_list_has_twelve_entries() {
        assert_eq!(DRM_SHARED_IMAGE_FORMATS.len(), 12);
    }
}
