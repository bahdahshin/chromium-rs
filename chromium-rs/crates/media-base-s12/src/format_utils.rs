// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/format_utils.h` and `format_utils.cc`: the conversion
//! between video pixel formats and shared image formats.

use components_viz_s1::shared_image_format::{
    MultiPlaneFormat, SharedImageFormat, SinglePlaneFormat,
};
use media_base_s4::video_types::VideoPixelFormat;

/// `SharedImageFormatToVideoPixelFormat`. Returns `None` for a format that has
/// no video pixel format.
pub fn shared_image_format_to_video_pixel_format(
    format: SharedImageFormat,
) -> Option<VideoPixelFormat> {
    if format == SinglePlaneFormat::BGRX_8888 {
        Some(VideoPixelFormat::Xrgb)
    } else if format == SinglePlaneFormat::BGRA_8888 {
        Some(VideoPixelFormat::Argb)
    } else if format == SinglePlaneFormat::RGBX_8888 {
        Some(VideoPixelFormat::Xbgr)
    } else if format == SinglePlaneFormat::RGBA_8888 {
        Some(VideoPixelFormat::Abgr)
    } else if format == SinglePlaneFormat::RGBA_1010102 {
        Some(VideoPixelFormat::Xb30)
    } else if format == SinglePlaneFormat::BGRA_1010102 {
        Some(VideoPixelFormat::Xr30)
    } else if format == SinglePlaneFormat::RGBA_F16 {
        Some(VideoPixelFormat::Rgbaf16)
    } else if format == SinglePlaneFormat::Y410 {
        Some(VideoPixelFormat::Y410)
    } else if format == SinglePlaneFormat::Y210 {
        Some(VideoPixelFormat::Y210)
    } else if format == MultiPlaneFormat::I420 {
        Some(VideoPixelFormat::I420)
    } else if format == MultiPlaneFormat::I420A {
        Some(VideoPixelFormat::I420A)
    } else if format == MultiPlaneFormat::YV12 {
        Some(VideoPixelFormat::Yv12)
    } else if format == MultiPlaneFormat::NV12 {
        Some(VideoPixelFormat::Nv12)
    } else if format == MultiPlaneFormat::NV16 {
        Some(VideoPixelFormat::Nv16)
    } else if format == MultiPlaneFormat::NV24 {
        Some(VideoPixelFormat::Nv24)
    } else if format == MultiPlaneFormat::NV12A {
        Some(VideoPixelFormat::Nv12A)
    } else if format == MultiPlaneFormat::P010 {
        Some(VideoPixelFormat::P010Le)
    } else if format == MultiPlaneFormat::P210 {
        Some(VideoPixelFormat::P210Le)
    } else if format == MultiPlaneFormat::P410 {
        Some(VideoPixelFormat::P410Le)
    } else {
        // The C++ code logs a warning here: that is left out.
        None
    }
}

/// `VideoPixelFormatToSharedImageFormat`. Returns `None` for a pixel format
/// that has no shared image format.
pub fn video_pixel_format_to_shared_image_format(
    pixel_format: VideoPixelFormat,
) -> Option<SharedImageFormat> {
    match pixel_format {
        VideoPixelFormat::Argb => Some(SinglePlaneFormat::BGRA_8888),
        VideoPixelFormat::Xrgb => Some(SinglePlaneFormat::BGRX_8888),
        VideoPixelFormat::Abgr => Some(SinglePlaneFormat::RGBA_8888),
        VideoPixelFormat::Xbgr => Some(SinglePlaneFormat::RGBX_8888),
        VideoPixelFormat::Xb30 => Some(SinglePlaneFormat::RGBA_1010102),
        VideoPixelFormat::Xr30 => Some(SinglePlaneFormat::BGRA_1010102),
        VideoPixelFormat::Rgbaf16 => Some(SinglePlaneFormat::RGBA_F16),
        VideoPixelFormat::Y410 => Some(SinglePlaneFormat::Y410),
        VideoPixelFormat::Y210 => Some(SinglePlaneFormat::Y210),
        VideoPixelFormat::Yv12 => Some(MultiPlaneFormat::YV12),
        VideoPixelFormat::Nv12 => Some(MultiPlaneFormat::NV12),
        VideoPixelFormat::Nv16 => Some(MultiPlaneFormat::NV16),
        VideoPixelFormat::Nv24 => Some(MultiPlaneFormat::NV24),
        VideoPixelFormat::Nv12A => Some(MultiPlaneFormat::NV12A),
        VideoPixelFormat::P010Le => Some(MultiPlaneFormat::P010),
        VideoPixelFormat::P210Le => Some(MultiPlaneFormat::P210),
        VideoPixelFormat::P410Le => Some(MultiPlaneFormat::P410),
        VideoPixelFormat::I420 => Some(MultiPlaneFormat::I420),
        VideoPixelFormat::I420A => Some(MultiPlaneFormat::I420A),
        // The C++ code logs a warning here: that is left out.
        _ => None,
    }
}

#[cfg(test)]
#[path = "format_utils_tests.rs"]
mod tests;
