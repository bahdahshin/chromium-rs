// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/media_preview/camera_preview/video_format_comparison.{h,cc}`.
//!
//! The C++ namespace `video_format_comparison` is this module.

use ash_system_s1::video_capture_types::VideoCaptureFormat;
use ui_gfx_s1::geometry::size::Size;

/// C++ `kDefaultFrameRate`.
pub const DEFAULT_FRAME_RATE: f32 = 30.0;

/// C++ `kDefaultAspectRatio`: `16.0 / 9.0` is computed as a double and then
/// narrowed to float.
pub const DEFAULT_ASPECT_RATIO: f32 = (16.0_f64 / 9.0_f64) as f32;

const ASPECT_RATIO_FITNESS_WEIGHT: f32 = 100.0;
const WIDTH_FITNESS_WEIGHT: f32 = 20.0;
const FRAME_RATE_FITNESS_WEIGHT: f32 = 20.0;
const PUNISHMENT_DISCOUNT: f32 = 0.09;

/// C++ `GetFrameAspectRatio`: width divided by height, as a float.
pub fn get_frame_aspect_ratio(frame_size: &Size) -> f32 {
    frame_size.width() as f32 / frame_size.height() as f32
}

fn get_aspect_ratio_fitness(format: &VideoCaptureFormat) -> f32 {
    let distance_from_default =
        (get_frame_aspect_ratio(&format.frame_size) - DEFAULT_ASPECT_RATIO).abs();
    (1.0 - distance_from_default).max(0.0)
}

fn get_fitness_value(value: f32, target: f32) -> f32 {
    if value > target {
        let fitness = 1.0 - value / target * PUNISHMENT_DISCOUNT;
        fitness.max(0.0)
    } else {
        value / target
    }
}

fn get_format_fitness(format: &VideoCaptureFormat, view_width: i32, target_frame_rate: f32) -> f32 {
    let aspect_ratio_fitness = get_aspect_ratio_fitness(format) * ASPECT_RATIO_FITNESS_WEIGHT;
    let width_fitness = get_fitness_value(format.frame_size.width() as f32, view_width as f32)
        * WIDTH_FITNESS_WEIGHT;
    let frame_rate_fitness =
        get_fitness_value(format.frame_rate, target_frame_rate) * FRAME_RATE_FITNESS_WEIGHT;
    aspect_ratio_fitness + width_fitness + frame_rate_fitness
}

/// C++ `GetClosestVideoFormat`. Returns the first format with the highest
/// fitness, or the default format when no fitness is above zero.
pub fn get_closest_video_format(
    formats: &[VideoCaptureFormat],
    view_width: i32,
    target_frame_rate: f32,
) -> VideoCaptureFormat {
    let mut chosen_fitness = 0.0_f32;
    let mut chosen_format = VideoCaptureFormat::default();
    for format in formats {
        let fitness = get_format_fitness(format, view_width, target_frame_rate);
        if fitness > chosen_fitness {
            chosen_fitness = fitness;
            chosen_format = *format;
        }
    }
    chosen_format
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s4::video_types::VideoPixelFormat;

    fn format(
        width: i32,
        height: i32,
        frame_rate: f32,
        pixel_format: VideoPixelFormat,
    ) -> VideoCaptureFormat {
        VideoCaptureFormat {
            frame_size: Size::new(width, height),
            frame_rate,
            pixel_format,
        }
    }

    #[test]
    fn frame_rate_test() {
        let pixel_format = VideoPixelFormat::I420;
        let view_width = 400;
        let target_frame_rate = 30.0;
        let f1 = format(844, 400, 24.0, pixel_format);
        let f2 = format(844, 400, 60.0, pixel_format);
        assert_eq!(
            get_closest_video_format(&[f1, f2], view_width, target_frame_rate),
            f2
        );
        assert_eq!(
            get_closest_video_format(&[f2, f1], view_width, target_frame_rate),
            f2
        );
        let f3 = format(1280, 720, 24.0, pixel_format);
        let f4 = format(1280, 720, 60.0, pixel_format);
        assert_eq!(
            get_closest_video_format(&[f3, f4], view_width, target_frame_rate),
            f4
        );
        assert_eq!(
            get_closest_video_format(&[f4, f3], view_width, target_frame_rate),
            f4
        );
        let f5 = format(1280, 720, 26.0, pixel_format);
        assert_eq!(
            get_closest_video_format(&[f4, f5], view_width, target_frame_rate),
            f5
        );
        assert_eq!(
            get_closest_video_format(&[f5, f4], view_width, target_frame_rate),
            f5
        );
    }

    #[test]
    fn frame_rate_test2() {
        let pixel_format = VideoPixelFormat::I420;
        let view_width = 400;
        let target_frame_rate = 30.0;
        let f1 = format(844, 400, 24.0, pixel_format);
        let f2 = format(844, 400, 120.0, pixel_format);
        assert_eq!(
            get_closest_video_format(&[f1, f2], view_width, target_frame_rate),
            f1
        );
        assert_eq!(
            get_closest_video_format(&[f2, f1], view_width, target_frame_rate),
            f1
        );
    }

    #[test]
    fn width_view_test() {
        let pixel_format = VideoPixelFormat::I420;
        let target_frame_rate = 30.0;
        let mut view_width = 400;
        let f1 = format(1280, 720, 30.0, pixel_format);
        let f2 = format(640, 360, 30.0, pixel_format);
        assert_eq!(
            get_closest_video_format(&[f1, f2], view_width, target_frame_rate),
            f2
        );
        assert_eq!(
            get_closest_video_format(&[f2, f1], view_width, target_frame_rate),
            f2
        );
        view_width = 800;
        let f3 = format(1280, 720, 60.0, pixel_format);
        let f4 = format(640, 360, 60.0, pixel_format);
        assert_eq!(
            get_closest_video_format(&[f3, f4], view_width, target_frame_rate),
            f3
        );
        assert_eq!(
            get_closest_video_format(&[f4, f3], view_width, target_frame_rate),
            f3
        );
    }

    #[test]
    fn choose_the_closest_format() {
        let formats = [
            format(160, 120, 15.0, VideoPixelFormat::I420),
            format(160, 120, 30.0, VideoPixelFormat::Nv12),
            format(640, 480, 30.0, VideoPixelFormat::Nv12),
            format(640, 480, 30.0, VideoPixelFormat::I420),
            format(3840, 2160, 30.0, VideoPixelFormat::Y16),
            format(844, 400, 30.0, VideoPixelFormat::Nv12),
            format(1280, 720, 30.0, VideoPixelFormat::I420),
        ];
        // Aspect ratio is the main decider here (it has the most weight).
        assert_eq!(get_closest_video_format(&formats, 130, 10.0), formats[6]);
        assert_eq!(get_closest_video_format(&formats, 300, 10.0), formats[6]);
        assert_eq!(get_closest_video_format(&formats, 280, 30.0), formats[6]);
        assert_eq!(get_closest_video_format(&formats, 700, 30.0), formats[6]);
        assert_eq!(get_closest_video_format(&formats, 280, 40.0), formats[6]);
    }
}
