// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/pixel_format_utils.cc`.
//!
//! Maps the HAL pixel formats of the camera to the Chromium pixel formats, to
//! DRM formats and to shared image formats.

use chromium_mojom::media::capture::video::chromeos::mojom::camera3::HalPixelFormat;
use components_viz_s1::shared_image_format::{
    MultiPlaneFormat, SharedImageFormat, SinglePlaneFormat,
};
use media_base_s4::video_types::VideoPixelFormat;

/// A Chromium pixel format with its shared image format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChromiumPixelFormat {
    pub video_format: VideoPixelFormat,
    pub si_format: SharedImageFormat,
}

/// `DRM_FORMAT_NV12`: `fourcc_code('N', 'V', '1', '2')` of the kernel's
/// `drm_fourcc.h`.
pub const DRM_FORMAT_NV12: u32 = fourcc_code(b'N', b'V', b'1', b'2');
/// `DRM_FORMAT_R8`: `fourcc_code('R', '8', ' ', ' ')` of the kernel's
/// `drm_fourcc.h`.
pub const DRM_FORMAT_R8: u32 = fourcc_code(b'R', b'8', b' ', b' ');

/// The `fourcc_code` macro of `drm_fourcc.h`.
const fn fourcc_code(a: u8, b: u8, c: u8, d: u8) -> u32 {
    (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24)
}

/// The HAL formats that are supported, with the Chromium format of each, in
/// the order of the C++ table.
const SUPPORTED_FORMATS: [(HalPixelFormat, ChromiumPixelFormat); 2] = [
    (
        HalPixelFormat::HAL_PIXEL_FORMAT_YCbCr_420_888,
        ChromiumPixelFormat {
            video_format: VideoPixelFormat::Nv12,
            si_format: MultiPlaneFormat::NV12,
        },
    ),
    (
        HalPixelFormat::HAL_PIXEL_FORMAT_BLOB,
        ChromiumPixelFormat {
            video_format: VideoPixelFormat::Mjpeg,
            si_format: SinglePlaneFormat::R_8,
        },
    ),
];

/// Returns the Chromium formats of the HAL format `from`, in table order.
pub fn hal_pixel_format_to_chromium_pixel_format(from: HalPixelFormat) -> Vec<ChromiumPixelFormat> {
    SUPPORTED_FORMATS
        .iter()
        .filter(|(hal_format, _)| *hal_format == from)
        .map(|(_, cr_format)| *cr_format)
        .collect()
}

/// Returns the DRM format of `from`, or 0 if it has none.
pub fn pix_format_video_to_drm(from: VideoPixelFormat) -> u32 {
    match from {
        VideoPixelFormat::Nv12 => DRM_FORMAT_NV12,
        VideoPixelFormat::Mjpeg => DRM_FORMAT_R8,
        _ => 0,
    }
}

/// Returns the shared image format of `pixel_format`, if it has one.
pub fn video_pixel_format_to_viz_si_format(
    pixel_format: VideoPixelFormat,
) -> Option<SharedImageFormat> {
    if pixel_format == VideoPixelFormat::Mjpeg {
        Some(SinglePlaneFormat::R_8)
    } else if pixel_format == VideoPixelFormat::Nv12 {
        Some(MultiPlaneFormat::NV12)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drm_formats_match_the_kernel_header() {
        assert_eq!(0x3231_564e, DRM_FORMAT_NV12);
        assert_eq!(0x2020_3852, DRM_FORMAT_R8);
    }

    #[test]
    fn hal_format_maps_to_chromium_formats() {
        let nv12 = hal_pixel_format_to_chromium_pixel_format(
            HalPixelFormat::HAL_PIXEL_FORMAT_YCbCr_420_888,
        );
        assert_eq!(1, nv12.len());
        assert_eq!(VideoPixelFormat::Nv12, nv12[0].video_format);
        assert_eq!(MultiPlaneFormat::NV12, nv12[0].si_format);
        let blob = hal_pixel_format_to_chromium_pixel_format(HalPixelFormat::HAL_PIXEL_FORMAT_BLOB);
        assert_eq!(1, blob.len());
        assert_eq!(VideoPixelFormat::Mjpeg, blob[0].video_format);
        assert_eq!(SinglePlaneFormat::R_8, blob[0].si_format);
    }

    #[test]
    fn unknown_hal_format_maps_to_nothing() {
        assert!(hal_pixel_format_to_chromium_pixel_format(
            HalPixelFormat::HAL_PIXEL_FORMAT_RGBA_8888
        )
        .is_empty());
    }

    #[test]
    fn pixel_format_to_drm_and_shared_image() {
        assert_eq!(
            DRM_FORMAT_NV12,
            pix_format_video_to_drm(VideoPixelFormat::Nv12)
        );
        assert_eq!(
            DRM_FORMAT_R8,
            pix_format_video_to_drm(VideoPixelFormat::Mjpeg)
        );
        assert_eq!(0, pix_format_video_to_drm(VideoPixelFormat::I420));
        assert_eq!(
            Some(SinglePlaneFormat::R_8),
            video_pixel_format_to_viz_si_format(VideoPixelFormat::Mjpeg)
        );
        assert_eq!(
            Some(MultiPlaneFormat::NV12),
            video_pixel_format_to_viz_si_format(VideoPixelFormat::Nv12)
        );
        assert_eq!(
            None,
            video_pixel_format_to_viz_si_format(VideoPixelFormat::I420)
        );
    }
}
