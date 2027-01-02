// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capabilities/bucket_utility.cc`.
//!
//! The buckets round raw frame rates and sizes to a small set of values, so
//! that the reported statistics do not reveal exact device values.

use ui_gfx_s1::geometry::size::Size;

const FRAME_RATE_BUCKETS: [i32; 32] = [
    5, 10, 20, 25, 30, 40, 50, 60, 70, 80, 90, 100, 120, 150, 200, 250, 300, 350, 400, 450, 500,
    550, 600, 650, 700, 750, 800, 850, 900, 950, 1000, 1500,
];

const SIZE_BUCKETS: [i32; 33] = [
    50, 100, 144, 240, 256, 280, 360, 426, 480, 640, 720, 854, 960, 1080, 1280, 1440, 1920, 2160,
    2560, 2880, 3160, 3840, 4128, 4320, 5120, 6144, 7360, 7680, 8000, 9000, 10000, 11000, 11520,
];

const WEBRTC_PIXELS_BUCKETS: [i32; 4] = [1280 * 720, 1920 * 1080, 2560 * 1440, 3840 * 2160];

const WEBRTC_PIXELS_BOUNDARIES: [i32; 3] = [
    (WEBRTC_PIXELS_BUCKETS[0] + WEBRTC_PIXELS_BUCKETS[1]) / 2,
    (WEBRTC_PIXELS_BUCKETS[1] + WEBRTC_PIXELS_BUCKETS[2]) / 2,
    (WEBRTC_PIXELS_BUCKETS[2] + WEBRTC_PIXELS_BUCKETS[3]) / 2,
];

/// `GetSizeBucket`. A dimension below 75% of the smallest size bucket gives an
/// empty size. A dimension above the largest bucket gives the largest bucket.
pub fn get_size_bucket(raw_size: Size) -> Size {
    // 0.75 * 50, the smallest size bucket.
    const MIN_SIZE_BUCKET_PERCENT: f64 = 0.75;
    let min_size = MIN_SIZE_BUCKET_PERCENT * f64::from(SIZE_BUCKETS[0]);
    if f64::from(raw_size.width()) < min_size || f64::from(raw_size.height()) < min_size {
        return Size::new(0, 0);
    }
    // The first bucket that is >= each dimension (std::ranges::lower_bound).
    let width = lower_bound_bucket(&SIZE_BUCKETS, raw_size.width());
    let height = lower_bound_bucket(&SIZE_BUCKETS, raw_size.height());
    Size::new(width, height)
}

/// The first bucket that is >= `value`, or the last bucket when none is.
fn lower_bound_bucket(buckets: &[i32], value: i32) -> i32 {
    let index = buckets.partition_point(|&bucket| bucket < value);
    bucket_at(buckets, index.min(buckets.len().saturating_sub(1)))
}

/// The bucket at `index`. Empty tables are not used, so the fallback is 0.
fn bucket_at(buckets: &[i32], index: usize) -> i32 {
    buckets.get(index).copied().unwrap_or(0)
}

/// `GetFpsBucket`. Rounds the frame rate to the nearest bucket. A tie goes to
/// the higher bucket.
pub fn get_fps_bucket(raw_fps: f64) -> i32 {
    // Rounding to an integer: a value outside the i32 range saturates.
    let rounded_fps = raw_fps.round() as i32;
    // The first bucket that is strictly larger than the rounded frame rate.
    let upper = FRAME_RATE_BUCKETS.partition_point(|&bucket| bucket <= rounded_fps);
    if upper == FRAME_RATE_BUCKETS.len() {
        // No bucket is larger: the last bucket.
        return bucket_at(&FRAME_RATE_BUCKETS, upper.saturating_sub(1));
    }
    if upper == 0 {
        return bucket_at(&FRAME_RATE_BUCKETS, upper);
    }
    let higher_bucket = bucket_at(&FRAME_RATE_BUCKETS, upper);
    let previous_bucket = bucket_at(&FRAME_RATE_BUCKETS, upper - 1);
    let rounded = i64::from(rounded_fps);
    if (i64::from(previous_bucket) - rounded).abs() < (i64::from(higher_bucket) - rounded).abs() {
        return previous_bucket;
    }
    higher_bucket
}

/// `GetWebrtcPixelsBucket`: the pixel count of the bucket for `pixels`.
pub fn get_webrtc_pixels_bucket(pixels: i32) -> i32 {
    bucket_at(
        &WEBRTC_PIXELS_BUCKETS,
        get_webrtc_pixels_bucket_index(pixels),
    )
}

/// `GetWebrtcPixelsBucketIndex`: the index of the first boundary that is >=
/// `pixels`. The index is in `0..=3`.
pub fn get_webrtc_pixels_bucket_index(pixels: i32) -> usize {
    WEBRTC_PIXELS_BOUNDARIES.partition_point(|&boundary| boundary < pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_below_minimum_is_empty() {
        // 0.75 * 50 = 37.5
        assert_eq!(get_size_bucket(Size::new(37, 480)), Size::new(0, 0));
        assert_eq!(get_size_bucket(Size::new(480, 37)), Size::new(0, 0));
        assert_eq!(get_size_bucket(Size::new(0, 0)), Size::new(0, 0));
    }

    #[test]
    fn size_rounds_up_to_bucket() {
        assert_eq!(get_size_bucket(Size::new(38, 38)), Size::new(50, 50));
        assert_eq!(get_size_bucket(Size::new(50, 50)), Size::new(50, 50));
        assert_eq!(get_size_bucket(Size::new(51, 101)), Size::new(100, 144));
        assert_eq!(
            get_size_bucket(Size::new(1920, 1080)),
            Size::new(1920, 1080)
        );
        assert_eq!(
            get_size_bucket(Size::new(1921, 1081)),
            Size::new(2160, 1280)
        );
    }

    #[test]
    fn size_above_largest_bucket_uses_largest() {
        assert_eq!(
            get_size_bucket(Size::new(11521, 11521)),
            Size::new(11520, 11520)
        );
        assert_eq!(get_size_bucket(Size::new(20000, 50)), Size::new(11520, 50));
    }

    #[test]
    fn fps_rounds_to_nearest_bucket() {
        assert_eq!(get_fps_bucket(0.4), 5);
        assert_eq!(get_fps_bucket(7.0), 5);
        assert_eq!(get_fps_bucket(7.4), 5);
        assert_eq!(get_fps_bucket(8.0), 10);
        assert_eq!(get_fps_bucket(29.0), 30);
        assert_eq!(get_fps_bucket(30.0), 30);
        assert_eq!(get_fps_bucket(31.0), 30);
    }

    #[test]
    fn fps_tie_goes_to_higher_bucket() {
        // 15 is between 10 and 20, and is 5 away from both.
        assert_eq!(get_fps_bucket(15.0), 20);
        // 7.5 rounds to 8 first, which is closer to 10 than to 5.
        assert_eq!(get_fps_bucket(7.5), 10);
    }

    #[test]
    fn fps_above_largest_bucket_uses_largest() {
        assert_eq!(get_fps_bucket(1600.0), 1500);
        assert_eq!(get_fps_bucket(1500.0), 1500);
    }

    #[test]
    fn webrtc_pixels_boundaries() {
        assert_eq!(WEBRTC_PIXELS_BOUNDARIES, [1_497_600, 2_880_000, 5_990_400]);
        assert_eq!(get_webrtc_pixels_bucket_index(0), 0);
        assert_eq!(get_webrtc_pixels_bucket_index(1_497_600), 0);
        assert_eq!(get_webrtc_pixels_bucket_index(1_497_601), 1);
        assert_eq!(get_webrtc_pixels_bucket_index(2_880_000), 1);
        assert_eq!(get_webrtc_pixels_bucket_index(5_990_401), 3);
    }

    #[test]
    fn webrtc_pixels_bucket_values() {
        assert_eq!(get_webrtc_pixels_bucket(640 * 480), 1280 * 720);
        assert_eq!(get_webrtc_pixels_bucket(1280 * 720), 1280 * 720);
        assert_eq!(get_webrtc_pixels_bucket(1920 * 1080), 1920 * 1080);
        assert_eq!(get_webrtc_pixels_bucket(2560 * 1440), 2560 * 1440);
        assert_eq!(get_webrtc_pixels_bucket(7680 * 4320), 3840 * 2160);
    }
}
