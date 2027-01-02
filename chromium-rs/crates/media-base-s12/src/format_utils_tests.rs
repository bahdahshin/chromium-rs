// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use components_viz_s1::shared_image_format::{MultiPlaneFormat, SinglePlaneFormat};
use media_base_s4::video_types::VideoPixelFormat;

use super::*;

#[test]
fn shared_image_format_to_video_pixel_format_test() {
    assert_eq!(
        shared_image_format_to_video_pixel_format(MultiPlaneFormat::NV12),
        Some(VideoPixelFormat::Nv12)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(MultiPlaneFormat::NV16),
        Some(VideoPixelFormat::Nv16)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(MultiPlaneFormat::NV24),
        Some(VideoPixelFormat::Nv24)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(MultiPlaneFormat::NV12A),
        Some(VideoPixelFormat::Nv12A)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(MultiPlaneFormat::P010),
        Some(VideoPixelFormat::P010Le)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(MultiPlaneFormat::P210),
        Some(VideoPixelFormat::P210Le)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(MultiPlaneFormat::P410),
        Some(VideoPixelFormat::P410Le)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(MultiPlaneFormat::I420),
        Some(VideoPixelFormat::I420)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(MultiPlaneFormat::I420A),
        Some(VideoPixelFormat::I420A)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(SinglePlaneFormat::BGRA_8888),
        Some(VideoPixelFormat::Argb)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(SinglePlaneFormat::RGBX_8888),
        Some(VideoPixelFormat::Xbgr)
    );
    assert_eq!(
        shared_image_format_to_video_pixel_format(SinglePlaneFormat::BGRX_8888),
        Some(VideoPixelFormat::Xrgb)
    );
}

#[test]
fn video_pixel_format_to_shared_image_format_test() {
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::Nv12),
        Some(MultiPlaneFormat::NV12)
    );
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::Nv16),
        Some(MultiPlaneFormat::NV16)
    );
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::Nv24),
        Some(MultiPlaneFormat::NV24)
    );
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::Nv12A),
        Some(MultiPlaneFormat::NV12A)
    );
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::P010Le),
        Some(MultiPlaneFormat::P010)
    );
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::P210Le),
        Some(MultiPlaneFormat::P210)
    );
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::P410Le),
        Some(MultiPlaneFormat::P410)
    );
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::I420),
        Some(MultiPlaneFormat::I420)
    );
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::I420A),
        Some(MultiPlaneFormat::I420A)
    );
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::Xrgb),
        Some(SinglePlaneFormat::BGRX_8888)
    );
    assert_eq!(
        video_pixel_format_to_shared_image_format(VideoPixelFormat::Xbgr),
        Some(SinglePlaneFormat::RGBX_8888)
    );
}
