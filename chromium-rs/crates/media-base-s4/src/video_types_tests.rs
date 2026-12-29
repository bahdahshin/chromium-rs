// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `video_types.rs`, from `media/base/video_types_unittest.cc`.
//!
//! The C++ `IsValidVideoPixelFormat` takes the enum, which can hold any `int`.
//! The deprecated and out-of-range numbers are tested with
//! `is_valid_video_pixel_format_value`, which takes the number.

use super::*;

#[test]
fn fourcc_to_string_test() {
    // Test fourccc code used in V4L2Device::V4L2PixFmtToVideoPixelFormat().
    // V4L2_PIX_FMT_NV12
    assert_eq!(fourcc_to_string(0x3231_564e), "NV12");
    // V4L2_PIX_FMT_NV12M
    assert_eq!(fourcc_to_string(0x3231_4d4e), "NM12");
    // V4L2_PIX_FMT_MT21
    assert_eq!(fourcc_to_string(0x3132_544d), "MT21");
    // V4L2_PIX_FMT_YUV420
    assert_eq!(fourcc_to_string(0x3231_5559), "YU12");
    // V4L2_PIX_FMT_YUV420M
    assert_eq!(fourcc_to_string(0x3231_4d59), "YM12");
    // V4L2_PIX_FMT_YVU420
    assert_eq!(fourcc_to_string(0x3231_5659), "YV12");
    // V4L2_PIX_FMT_YUV422M
    assert_eq!(fourcc_to_string(0x3631_4d59), "YM16");
    // V4L2_PIX_FMT_RGB32
    assert_eq!(fourcc_to_string(0x3442_4752), "RGB4");
}

#[test]
fn fourcc_to_string_has_unprintable_char() {
    assert_eq!(fourcc_to_string(0x66616b00), "0x66616b00");
}

#[test]
fn fourcc_to_string_shifts_before_bad_byte() {
    // The first byte is 'a' and the second is 0x01. The C++ loop has shifted
    // the code once when it finds the bad byte, so the number printed is the
    // code shifted right by 8.
    assert_eq!(fourcc_to_string(0x0000_0161), "0x1");
    // A byte from 0x80 on is not printable too.
    assert_eq!(fourcc_to_string(0x0000_0080), "0x80");
}

#[test]
fn is_valid_video_pixel_format_numbers() {
    // Valid formats
    assert!(is_valid_video_pixel_format_value(0));
    assert!(is_valid_video_pixel_format_value(1));
    assert!(is_valid_video_pixel_format_value(2));
    assert!(is_valid_video_pixel_format_value(43));

    // Deprecated formats: 13 is RGB32, 15 is MT21, 16 is YUV420P9 and 25 is Y8.
    assert!(!is_valid_video_pixel_format_value(13));
    assert!(!is_valid_video_pixel_format_value(15));
    assert!(!is_valid_video_pixel_format_value(16));
    assert!(!is_valid_video_pixel_format_value(25));

    // Out of bounds formats
    assert!(!is_valid_video_pixel_format_value(-1));
    assert!(!is_valid_video_pixel_format_value(
        VIDEO_PIXEL_FORMAT_MAX.as_i32() + 1
    ));
}

#[test]
fn every_variant_is_valid() {
    // The enum only holds valid values, so the enum form is always true.
    assert!(is_valid_video_pixel_format(VideoPixelFormat::Unknown));
    assert!(is_valid_video_pixel_format(VideoPixelFormat::I420));
    assert!(is_valid_video_pixel_format(VideoPixelFormat::P410Le));
}

#[test]
fn from_i32_round_trips_every_valid_number() {
    for value in 0..=VIDEO_PIXEL_FORMAT_MAX.as_i32() {
        if let Some(format) = VideoPixelFormat::from_i32(value) {
            assert_eq!(format.as_i32(), value);
        }
    }
    assert_eq!(VideoPixelFormat::from_i32(45), Some(VideoPixelFormat::Y210));
}

#[test]
fn pixel_format_to_string_and_display() {
    assert_eq!(
        video_pixel_format_to_string(VideoPixelFormat::I420),
        "PIXEL_FORMAT_I420"
    );
    assert_eq!(
        video_pixel_format_to_string(VideoPixelFormat::P010Le),
        "PIXEL_FORMAT_P010LE"
    );
    assert_eq!(
        VideoPixelFormat::Yuv420AP10.to_string(),
        "PIXEL_FORMAT_YUV420AP10"
    );
}

#[test]
fn chroma_sampling_to_string() {
    assert_eq!(
        video_chroma_sampling_to_string(VideoChromaSampling::Unknown),
        "unknown chroma sampling"
    );
    assert_eq!(
        video_chroma_sampling_to_string(VideoChromaSampling::K420),
        "4:2:0"
    );
    assert_eq!(
        video_chroma_sampling_to_string(VideoChromaSampling::K422),
        "4:2:2"
    );
    assert_eq!(
        video_chroma_sampling_to_string(VideoChromaSampling::K444),
        "4:4:4"
    );
    assert_eq!(
        video_chroma_sampling_to_string(VideoChromaSampling::K400),
        "4:0:0"
    );
}

#[test]
fn chroma_sampling_of_formats() {
    assert_eq!(
        video_pixel_format_to_chroma_sampling(VideoPixelFormat::I420),
        VideoChromaSampling::K420
    );
    assert_eq!(
        video_pixel_format_to_chroma_sampling(VideoPixelFormat::Y210),
        VideoChromaSampling::K422
    );
    assert_eq!(
        video_pixel_format_to_chroma_sampling(VideoPixelFormat::Y16),
        VideoChromaSampling::K400
    );
    assert_eq!(
        video_pixel_format_to_chroma_sampling(VideoPixelFormat::Argb),
        VideoChromaSampling::Unknown
    );
}

#[test]
fn bit_depth_of_formats() {
    assert_eq!(bit_depth(VideoPixelFormat::I420), 8);
    assert_eq!(bit_depth(VideoPixelFormat::P010Le), 10);
    assert_eq!(bit_depth(VideoPixelFormat::Yuv420P12), 12);
    assert_eq!(bit_depth(VideoPixelFormat::Rgbaf16), 16);
}

#[test]
fn predicates_of_formats() {
    assert!(is_yuv_planar(VideoPixelFormat::Nv12));
    assert!(!is_yuv_planar(VideoPixelFormat::Uyvy));
    assert!(is_rgb(VideoPixelFormat::Bgra));
    assert!(!is_rgb(VideoPixelFormat::Y410));
    assert!(is_opaque(VideoPixelFormat::I420));
    assert!(!is_opaque(VideoPixelFormat::I420A));
}
