// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/content/capture_resolution_chooser_unittest.cc`.

use ui_gfx_s1::geometry::size::Size;

use crate::capture_resolution_chooser::CaptureResolutionChooser;

// 16:9 maximum and minimum frame sizes.
const MAX_FRAME_WIDTH: i32 = 3840;
const MAX_FRAME_HEIGHT: i32 = 2160;
const MIN_FRAME_WIDTH: i32 = 320;
const MIN_FRAME_HEIGHT: i32 = 180;

// The smallest non-empty size for I420 video.
const SMALLEST_NON_EMPTY_WIDTH: i32 = 2;
const SMALLEST_NON_EMPTY_HEIGHT: i32 = 2;

/// Checks that `size` is between `min_size` and `max_size` (inclusive) and has
/// the aspect ratio of `max_size`.
#[track_caller]
fn expect_is_within_bounds_and_same_aspect_ratio(min_size: Size, max_size: Size, size: Size) {
    assert!(min_size.width() <= size.width());
    assert!(min_size.height() <= size.height());
    assert!(max_size.width() >= size.width());
    assert!(max_size.height() >= size.height());
    let expected = f64::from(max_size.width()) / f64::from(max_size.height());
    let actual = f64::from(size.width()) / f64::from(size.height());
    assert!(
        (expected - actual).abs() <= 0.01,
        "aspect ratio {actual} is not {expected} within 0.01"
    );
}

/// Checks that the snapped frame sizes are computed correctly for `chooser`,
/// and that they are found when searched for.
#[track_caller]
fn test_snapped_frame_sizes(chooser: &mut CaptureResolutionChooser, smallest_size: Size) {
    let sizes: [[i32; 2]; 17] = [
        [MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT],
        [3520, 1980],
        [3200, 1800],
        [2880, 1620],
        [2560, 1440],
        [2240, 1260],
        [1920, 1080],
        [1760, 990],
        [1600, 900],
        [1440, 810],
        [1280, 720],
        [1120, 630],
        [960, 540],
        [800, 450],
        [640, 360],
        [480, 270],
        [320, 180],
    ];
    let size_of = |entry: [i32; 2]| Size::new(entry[0], entry[1]);

    let largest_size = Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT);
    chooser.set_source_size(largest_size);

    // No size is larger than the largest size.
    for i in 1..4 {
        assert_eq!(
            largest_size,
            chooser.find_larger_frame_size(largest_size.get_area().unwrap_or(0), i)
        );
        assert_eq!(
            largest_size,
            chooser.find_larger_frame_size(largest_size.get_area().unwrap_or(0) * 2, i)
        );
    }

    // No size is smaller than the smallest size.
    for i in 1..4 {
        assert_eq!(
            smallest_size,
            chooser.find_smaller_frame_size(smallest_size.get_area().unwrap_or(0), i)
        );
        assert_eq!(
            smallest_size,
            chooser.find_smaller_frame_size(smallest_size.get_area().unwrap_or(0) / 2, i)
        );
    }

    // The "find Nth lower size" logic.
    for skips in 1..4usize {
        for i in skips..sizes.len() {
            assert_eq!(
                size_of(sizes[i]),
                chooser.find_smaller_frame_size(
                    size_of(sizes[i - skips]).get_area().unwrap_or(0),
                    skips as i32
                )
            );
        }
    }

    // The "find Nth higher size" logic.
    for skips in 1..4usize {
        for i in skips..sizes.len() {
            assert_eq!(
                size_of(sizes[i - skips]),
                chooser.find_larger_frame_size(
                    size_of(sizes[i]).get_area().unwrap_or(0),
                    skips as i32
                )
            );
        }
    }

    // The "find nearest size" logic.
    for window in sizes.windows(3) {
        let (prev, curr, next) = (window[0], window[1], window[2]);
        let size = size_of(curr);
        let a_somewhat_smaller_area =
            Size::new((prev[0] + 3 * curr[0]) / 4, (prev[1] + 3 * curr[1]) / 4)
                .get_area()
                .unwrap_or(0);
        assert_eq!(
            size,
            chooser.find_nearest_frame_size(a_somewhat_smaller_area)
        );
        let area = size.get_area().unwrap_or(0);
        assert_eq!(size, chooser.find_nearest_frame_size(area - 1));
        assert_eq!(size, chooser.find_nearest_frame_size(area + 1));
        let a_somewhat_larger_area =
            Size::new((next[0] + 3 * curr[0]) / 4, (next[1] + 3 * curr[1]) / 4)
                .get_area()
                .unwrap_or(0);
        assert_eq!(
            size,
            chooser.find_nearest_frame_size(a_somewhat_larger_area)
        );
    }
}

/// Checks that setting the target frame area gives the right capture sizes
/// for `chooser`.
#[track_caller]
fn test_targeted_frame_areas(chooser: &mut CaptureResolutionChooser, smallest_size: Size) {
    let area = |w: i32, h: i32| w * h;

    chooser.set_source_size(Size::new(1280, 720));

    // The capture size cannot be larger than the source size, even though the
    // chooser allows a larger maximum frame size.
    chooser.set_target_frame_area(area(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT));
    assert_eq!(Size::new(1280, 720), *chooser.capture_size());
    chooser.set_target_frame_area(1280 * 720 + 1);
    assert_eq!(Size::new(1280, 720), *chooser.capture_size());
    chooser.set_target_frame_area(1280 * 720 - 1);
    assert_eq!(Size::new(1280, 720), *chooser.capture_size());
    chooser.set_target_frame_area(1120 * 630 + 1);
    assert_eq!(Size::new(1120, 630), *chooser.capture_size());
    chooser.set_target_frame_area(1120 * 630 - 1);
    assert_eq!(Size::new(1120, 630), *chooser.capture_size());
    chooser.set_target_frame_area(800 * 450 + 1);
    assert_eq!(Size::new(800, 450), *chooser.capture_size());
    chooser.set_target_frame_area(800 * 450 - 1);
    assert_eq!(Size::new(800, 450), *chooser.capture_size());
    chooser.set_target_frame_area(640 * 360 + 1);
    assert_eq!(Size::new(640, 360), *chooser.capture_size());
    chooser.set_target_frame_area(640 * 360 - 1);
    assert_eq!(Size::new(640, 360), *chooser.capture_size());
    let smallest_area = smallest_size.get_area().unwrap_or(0);
    chooser.set_target_frame_area(smallest_area + 1);
    assert_eq!(smallest_size, *chooser.capture_size());
    chooser.set_target_frame_area(smallest_area - 1);
    assert_eq!(smallest_size, *chooser.capture_size());
    chooser.set_target_frame_area(smallest_area / 2);
    assert_eq!(smallest_size, *chooser.capture_size());
    chooser.set_target_frame_area(0);
    assert_eq!(smallest_size, *chooser.capture_size());

    // When the source size grows, larger capture sizes are allowed.
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT));
    chooser.set_target_frame_area(area(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT));
    assert_eq!(
        Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT),
        *chooser.capture_size()
    );
    chooser.set_target_frame_area(3200 * 1800 + 1);
    assert_eq!(Size::new(3200, 1800), *chooser.capture_size());
    chooser.set_target_frame_area(3200 * 1800 - 1);
    assert_eq!(Size::new(3200, 1800), *chooser.capture_size());
    chooser.set_target_frame_area(640 * 360 + 1);
    assert_eq!(Size::new(640, 360), *chooser.capture_size());
    chooser.set_target_frame_area(640 * 360 - 1);
    assert_eq!(Size::new(640, 360), *chooser.capture_size());
    chooser.set_target_frame_area(0);
    assert_eq!(smallest_size, *chooser.capture_size());
}

/// Checks that there is only one snapped frame size, by searching nearest,
/// smaller and larger sizes around `the_one_size`.
#[track_caller]
fn expect_only_one_snapped_frame_size(chooser: &CaptureResolutionChooser, the_one_size: Size) {
    let area = the_one_size.get_area().unwrap_or(0);
    for i in 1..4 {
        assert_eq!(the_one_size, chooser.find_nearest_frame_size(area * i));
        assert_eq!(the_one_size, chooser.find_smaller_frame_size(area, i));
        assert_eq!(the_one_size, chooser.find_larger_frame_size(area, i));
    }
}

#[test]
fn default_capture_size_if_never_set_constraints() {
    // Without constraints, the chooser starts with the default capture size.
    let mut chooser = CaptureResolutionChooser::new();
    let default_size = CaptureResolutionChooser::default_capture_size();
    assert_eq!(default_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(MIN_FRAME_WIDTH, MIN_FRAME_HEIGHT));
    assert_eq!(default_size, *chooser.capture_size());
    chooser.set_source_size(Size::default());
    assert_eq!(default_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT));
    assert_eq!(default_size, *chooser.capture_size());
    expect_only_one_snapped_frame_size(&chooser, default_size);
}

#[test]
fn reasonable_capture_size_when_missing_source_size() {
    // Without a source size, the chooser still gives a reasonable size.
    let mut chooser = CaptureResolutionChooser::new();
    let default_size = CaptureResolutionChooser::default_capture_size();
    assert_eq!(default_size, *chooser.capture_size());

    // Constraints around the default size keep the default capture size.
    chooser.set_constraints(
        Size::new(MIN_FRAME_WIDTH, MIN_FRAME_HEIGHT),
        Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT),
        false,
    );
    assert_eq!(default_size, *chooser.capture_size());

    // Fixed constraints below the default size change the capture size to
    // meet the range.
    chooser.set_constraints(
        Size::new(MIN_FRAME_WIDTH, MIN_FRAME_HEIGHT),
        Size::new(MIN_FRAME_WIDTH, MIN_FRAME_HEIGHT),
        false,
    );
    assert_eq!(
        Size::new(MIN_FRAME_WIDTH, MIN_FRAME_HEIGHT),
        *chooser.capture_size()
    );

    // Wide constraints again keep the capture size, since the new range
    // includes it.
    chooser.set_constraints(
        Size::new(MIN_FRAME_WIDTH, MIN_FRAME_HEIGHT),
        Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT),
        false,
    );
    assert_eq!(
        Size::new(MIN_FRAME_WIDTH, MIN_FRAME_HEIGHT),
        *chooser.capture_size()
    );

    // A source size in the middle of the range becomes the capture size.
    let middle_size = Size::new(
        (MIN_FRAME_WIDTH + MAX_FRAME_WIDTH) / 2,
        (MIN_FRAME_HEIGHT + MAX_FRAME_HEIGHT) / 2,
    );
    chooser.set_source_size(middle_size);
    assert_eq!(middle_size, *chooser.capture_size());
}

#[test]
fn fixed_resolution_policy_capture_size_always_fixed() {
    let the_one_frame_size = Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT);
    let mut chooser = CaptureResolutionChooser::new();
    chooser.set_constraints(the_one_frame_size, the_one_frame_size, false);
    assert_eq!(the_one_frame_size, *chooser.capture_size());
    chooser.set_source_size(the_one_frame_size);
    assert_eq!(the_one_frame_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH + 424, MAX_FRAME_HEIGHT - 101));
    assert_eq!(the_one_frame_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH - 202, MAX_FRAME_HEIGHT + 56));
    assert_eq!(the_one_frame_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(MIN_FRAME_WIDTH, MIN_FRAME_HEIGHT));
    assert_eq!(the_one_frame_size, *chooser.capture_size());
    expect_only_one_snapped_frame_size(&chooser, the_one_frame_size);

    // Changing the target frame area does not change the computed size.
    chooser.set_target_frame_area(0);
    assert_eq!(the_one_frame_size, *chooser.capture_size());
    chooser.set_target_frame_area(the_one_frame_size.get_area().unwrap_or(0) / 2);
    assert_eq!(the_one_frame_size, *chooser.capture_size());
}

#[test]
fn fixed_aspect_ratio_policy_capture_size_has_same_aspect_ratio() {
    let min_size = Size::new(MIN_FRAME_WIDTH, MIN_FRAME_HEIGHT);
    let max_size = Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT);
    let mut chooser = CaptureResolutionChooser::new();
    chooser.set_constraints(min_size, max_size, true);

    // Starting condition.
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());

    // Maximum size in, maximum size out.
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT));
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());

    // Various source sizes within the bounds.
    chooser.set_source_size(Size::new(640, 480));
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(480, 640));
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(640, 640));
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());

    // A bad source size does not update the size.
    let unchanged_size = *chooser.capture_size();
    chooser.set_source_size(Size::new(0, 0));
    assert_eq!(unchanged_size, *chooser.capture_size());

    // A source size above the upper bounds is scaled down, keeping the aspect
    // ratio.
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH * 2, MAX_FRAME_HEIGHT * 2));
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH * 2, MAX_FRAME_HEIGHT));
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT * 2));
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());

    // A source size below the lower bounds is scaled up, keeping the aspect
    // ratio.
    chooser.set_source_size(Size::new(MIN_FRAME_WIDTH / 2, MIN_FRAME_HEIGHT / 2));
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(MIN_FRAME_WIDTH / 2, MAX_FRAME_HEIGHT));
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(MIN_FRAME_WIDTH, MIN_FRAME_HEIGHT / 2));
    expect_is_within_bounds_and_same_aspect_ratio(min_size, max_size, *chooser.capture_size());

    // With the fixed aspect ratio policy, the smallest computed size has 180
    // lines and the aspect ratio of the maximum size.
    let smallest_size = Size::new(180 * MAX_FRAME_WIDTH / MAX_FRAME_HEIGHT, 180);
    test_snapped_frame_sizes(&mut chooser, smallest_size);
    test_targeted_frame_areas(&mut chooser, smallest_size);
}

#[test]
fn any_within_limit_policy_capture_size_is_anything_within_limits() {
    let min_size = Size::new(SMALLEST_NON_EMPTY_WIDTH, SMALLEST_NON_EMPTY_HEIGHT);
    let max_size = Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT);
    let mut chooser = CaptureResolutionChooser::new();
    chooser.set_constraints(min_size, max_size, false);

    // Starting condition.
    assert_eq!(
        CaptureResolutionChooser::default_capture_size(),
        *chooser.capture_size()
    );

    // Maximum size in, maximum size out.
    chooser.set_source_size(max_size);
    assert_eq!(max_size, *chooser.capture_size());

    // Various source sizes within the bounds.
    chooser.set_source_size(Size::new(640, 480));
    assert_eq!(Size::new(640, 480), *chooser.capture_size());
    chooser.set_source_size(Size::new(480, 640));
    assert_eq!(Size::new(480, 640), *chooser.capture_size());
    chooser.set_source_size(Size::new(640, 640));
    assert_eq!(Size::new(640, 640), *chooser.capture_size());
    chooser.set_source_size(Size::new(2, 2));
    assert_eq!(Size::new(2, 2), *chooser.capture_size());

    // A bad source size does not update the size.
    let unchanged_size = *chooser.capture_size();
    chooser.set_source_size(Size::new(0, 0));
    assert_eq!(unchanged_size, *chooser.capture_size());

    // A source size above the upper bounds is scaled down.
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH * 2, MAX_FRAME_HEIGHT * 2));
    assert_eq!(max_size, *chooser.capture_size());
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH * 2, MAX_FRAME_HEIGHT));
    assert_eq!(
        Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT / 2),
        *chooser.capture_size()
    );
    chooser.set_source_size(Size::new(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT * 2));
    assert_eq!(
        Size::new(MAX_FRAME_WIDTH / 2, MAX_FRAME_HEIGHT),
        *chooser.capture_size()
    );

    // With the any-within-limit policy, the smallest computed size has 90 lines
    // and the aspect ratio of the maximum size.
    let smallest_size = Size::new(90 * MAX_FRAME_WIDTH / MAX_FRAME_HEIGHT, 90);
    test_snapped_frame_sizes(&mut chooser, smallest_size);
    test_targeted_frame_areas(&mut chooser, smallest_size);
}
